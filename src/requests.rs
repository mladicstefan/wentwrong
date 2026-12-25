//! The app's requests and web sockets, and the server's answers. A replay needs the answers to run without the server.

use crate::address::{Address, Data, Origin};
use crate::chromium::{
    Initiator, LoadingFailed, LoadingFinished, PostData, RawHeaders, Request, RequestId, RequestSent, Response,
    ResponseReceived, Seconds, ServerMessage, SessionId, SocketAnswered, SocketAsked, SocketClosed, SocketCreated,
    SocketFailed, SocketFrame, SocketPayload, Ticks,
};
use crate::credentials::clean_headers;
use crate::log::{Body, EventId, LeftOut, Recorded, Recording, Side, Source, Stack, now};
use crate::page_messages::{Millis, Words};
use crate::privacy::Privacy;
use crate::session::LONGEST_BODY;
use crate::settings::Settings;
use std::collections::HashMap;
use std::io;

/// Chromium numbers the requests of each tab, frame and worker on their own.
type Key = (SessionId, RequestId);

#[derive(Debug, Default)]
pub(crate) struct Requests {
    open: HashMap<Key, Open>,
    /// Web sockets that have not asked the server yet. Only then is it known whose they are.
    new_sockets: HashMap<Key, SocketCreated>,
}

#[derive(Debug)]
struct Open {
    event: EventId,
    source: Source,
    clock: Clock,
    /// Data for the app's code. Scripts, styles and pictures belong to the app itself.
    is_data: bool,
}

/// Turns Chromium's own clock into the time of day.
#[derive(Clone, Copy, Debug)]
struct Clock {
    started: Ticks,
    started_at: Seconds,
}

impl Clock {
    fn at(self, Ticks(ticks): Ticks) -> Millis {
        let (Ticks(started), Seconds(started_at)) = (self.started, self.started_at);
        Millis((started_at + (ticks - started)) * 1000.0)
    }
}

/// Where the events of one target go.
pub(crate) struct To<'a> {
    pub(crate) session: &'a SessionId,
    /// Where the page is that started this worker or holds this frame.
    pub(crate) parent: Option<&'a SessionId>,
    pub(crate) source: Source,
    pub(crate) recording: &'a mut Recording,
    pub(crate) privacy: &'a Privacy,
    pub(crate) settings: &'a Settings,
}

impl To<'_> {
    fn key(&self, id: &RequestId) -> Key {
        (self.session.clone(), id.clone())
    }

    const fn data(&self) -> Data {
        self.privacy.data()
    }

    fn stack(&self, initiator: Option<Initiator>) -> Option<Stack> {
        initiator.and_then(|initiator| initiator.stack).map(|trace| Stack::new(trace, self.privacy))
    }
}

impl Requests {
    /// The page asks for the code of a worker, but the worker itself gets the answer.
    fn known(&self, id: &RequestId, to: &To<'_>) -> Key {
        let own = to.key(id);
        let of_parent = to.parent.map(|parent| (parent.clone(), id.clone()));
        of_parent.filter(|key| !self.open.contains_key(&own) && self.open.contains_key(key)).unwrap_or(own)
    }

    pub(crate) fn sent(&mut self, mut sent: RequestSent, is_app: bool, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&sent.request_id);
        if let Some(response) = sent.redirect_response {
            self.answer(&key, sent.timestamp, response, to)?;
        }
        if !is_app {
            let _ = self.open.remove(&key);
            return Ok(());
        }
        let clock = Clock { started: sent.timestamp, started_at: sent.wall_time };
        let at = clock.at(sent.timestamp);
        let is_data = matches!(sent.kind.as_deref(), Some("XHR" | "Fetch"));
        let body = sent.request.has_post_data.then(|| match to.data() {
            Data::MadeUp => to.privacy.body(text_of_request(&mut sent.request)),
            Data::MayBeReal => Body::LeftOut { because: LeftOut::DataMayBeReal },
        });
        let request = Recorded::Request {
            method: sent.request.method,
            address: Address::new(&sent.request.url, to.privacy),
            of: sent.kind,
            headers: clean_headers(sent.request.headers, to.privacy),
            stack: to.stack(Some(sent.initiator)),
        };
        let event = to.recording.add(at, to.source, &request)?;
        let _ = self.open.insert(key, Open { event, source: to.source, clock, is_data });
        if let Some(body) = body {
            let _ = to.recording.add(at, to.source, &Recorded::RequestBody { request: event, body })?;
        }
        Ok(())
    }

    pub(crate) fn answered(&self, got: ResponseReceived, to: &mut To<'_>) -> io::Result<()> {
        self.answer(&self.known(&got.request_id, to), got.timestamp, got.response, to)
    }

    fn answer(&self, key: &Key, at: Ticks, response: Response, to: &mut To<'_>) -> io::Result<()> {
        self.add_answer(key, at, response.status, response.mime_type, response.headers, to)
    }

    fn add_answer(
        &self,
        key: &Key,
        at: Ticks,
        status: u16,
        content: String,
        headers: RawHeaders,
        to: &mut To<'_>,
    ) -> io::Result<()> {
        let Some(open) = self.open.get(key) else { return Ok(()) };
        let headers = clean_headers(headers, to.privacy);
        let answer = Recorded::Answer { request: open.event, status, content, headers };
        let _ = to.recording.add(open.clock.at(at), open.source, &answer)?;
        Ok(())
    }

    /// Gives back the request whose answer should now be fetched and recorded.
    pub(crate) fn finished(&mut self, finished: &LoadingFinished, to: &mut To<'_>) -> io::Result<Option<EventId>> {
        let Some(open) = self.open.remove(&self.known(&finished.request_id, to)).filter(|open| open.is_data) else {
            return Ok(None);
        };
        if to.data() == Data::MadeUp {
            return Ok(Some(open.event));
        }
        let body = Body::LeftOut { because: LeftOut::DataMayBeReal };
        let left_out = Recorded::AnswerBody { request: open.event, body };
        let _ = to.recording.add(open.clock.at(finished.timestamp), open.source, &left_out)?;
        Ok(None)
    }

    pub(crate) fn failed(&mut self, failed: LoadingFailed, to: &mut To<'_>) -> io::Result<()> {
        if let Some(open) = self.open.remove(&self.known(&failed.request_id, to)) {
            let event = Recorded::RequestFailed { request: open.event, because: failed.error_text };
            let _ = to.recording.add(open.clock.at(failed.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    pub(crate) fn message(&self, message: ServerMessage, to: &mut To<'_>) -> io::Result<()> {
        if let Some(open) = self.open.get(&to.key(&message.request_id)) {
            let words = |text| match to.data() {
                Data::MadeUp => Words::Recorded { text },
                Data::MayBeReal => Words::LeftOut {},
            };
            let (name, text) = (words(message.event_name), words(message.data));
            let event = Recorded::ServerMessage { request: open.event, name, text };
            let _ = to.recording.add(open.clock.at(message.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    pub(crate) fn socket_created(&mut self, created: SocketCreated, to: &To<'_>) {
        let _ = self.new_sockets.insert(to.key(&created.request_id), created);
    }

    pub(crate) fn socket_asked(&mut self, asked: SocketAsked, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&asked.request_id);
        let Some(created) = self.new_sockets.remove(&key) else { return Ok(()) };
        // Chromium writes this header itself, so it always tells who opened the socket.
        let origin = asked.request.headers.get("Origin").and_then(|origin| Origin::of(origin));
        if origin.as_ref() != Some(&to.settings.start.origin) {
            return Ok(());
        }
        let clock = Clock { started: asked.timestamp, started_at: asked.wall_time };
        self.open_socket(key, created, clock, asked.request.headers, to)
    }

    fn open_socket(
        &mut self,
        key: Key,
        created: SocketCreated,
        clock: Clock,
        headers: RawHeaders,
        to: &mut To<'_>,
    ) -> io::Result<()> {
        let request = Recorded::Request {
            method: "GET".to_owned(),
            address: Address::new(&created.url, to.privacy),
            of: Some("WebSocket".to_owned()),
            headers: clean_headers(headers, to.privacy),
            stack: to.stack(created.initiator),
        };
        let event = to.recording.add(clock.at(clock.started), to.source, &request)?;
        let _ = self.open.insert(key, Open { event, source: to.source, clock, is_data: false });
        Ok(())
    }

    /// It ended before it asked the server. Then only the code that opened it can tell whose it is.
    fn open_ended_socket(&mut self, key: &Key, at: Ticks, to: &mut To<'_>) -> io::Result<()> {
        let Some(created) = self.new_sockets.remove(key) else { return Ok(()) };
        let calls = created.initiator.iter().filter_map(|initiator| initiator.stack.as_ref());
        let mut origins = calls.flat_map(|stack| &stack.call_frames).map(|call| Origin::of_document(&call.url));
        if to.source.worker.is_none() && !origins.any(|origin| origin.as_ref() == Some(&to.settings.start.origin)) {
            return Ok(());
        }
        let Millis(now) = now();
        self.open_socket(
            key.clone(),
            created,
            Clock { started: at, started_at: Seconds(now / 1000.0) },
            RawHeaders::new(),
            to,
        )
    }

    pub(crate) fn socket_answered(&self, got: SocketAnswered, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&got.request_id);
        self.add_answer(&key, got.timestamp, got.response.status, String::new(), got.response.headers, to)
    }

    pub(crate) fn socket_sent(&self, frame: SocketFrame, to: &mut To<'_>) -> io::Result<()> {
        let Some(open) = self.open.get(&to.key(&frame.request_id)) else { return Ok(()) };
        let body = match to.data() {
            Data::MadeUp => to.privacy.body(text_of_message(frame.response)),
            Data::MayBeReal => Body::LeftOut { because: LeftOut::DataMayBeReal },
        };
        let event = Recorded::SocketMessage { request: open.event, from: Side::App, body };
        let _ = to.recording.add(open.clock.at(frame.timestamp), open.source, &event)?;
        Ok(())
    }

    pub(crate) fn socket_got(&self, frame: SocketFrame, to: &mut To<'_>) -> io::Result<()> {
        let Some(open) = self.open.get(&to.key(&frame.request_id)) else { return Ok(()) };
        let is_text = frame.response.is_text();
        let SocketPayload { payload_data: text, .. } = frame.response;
        let body = match to.data() {
            Data::MayBeReal => Body::LeftOut { because: LeftOut::DataMayBeReal },
            Data::MadeUp if text.len() > LONGEST_BODY => Body::LeftOut { because: LeftOut::TooLong },
            Data::MadeUp if is_text => Body::Text { text },
            Data::MadeUp => Body::Base64 { text },
        };
        let event = Recorded::SocketMessage { request: open.event, from: Side::Server, body };
        let _ = to.recording.add(open.clock.at(frame.timestamp), open.source, &event)?;
        Ok(())
    }

    /// A close follows, so the socket stays known.
    pub(crate) fn socket_failed(&mut self, failed: SocketFailed, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&failed.request_id);
        self.open_ended_socket(&key, failed.timestamp, to)?;
        if let Some(open) = self.open.get(&key) {
            // Chromium's words can hold what the server said.
            let because = match to.data() {
                Data::MadeUp => failed.error_message,
                Data::MayBeReal => "the WebSocket failed".to_owned(),
            };
            let event = Recorded::RequestFailed { request: open.event, because };
            let _ = to.recording.add(open.clock.at(failed.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    pub(crate) fn socket_closed(&mut self, closed: &SocketClosed, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&closed.request_id);
        self.open_ended_socket(&key, closed.timestamp, to)?;
        if let Some(open) = self.open.remove(&key) {
            let event = Recorded::SocketClosed { request: open.event };
            let _ = to.recording.add(open.clock.at(closed.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    /// No answer comes any more to one tab, frame or worker, or to all of them.
    pub(crate) fn end(&mut self, of: Option<&SessionId>, because: &str, recording: &mut Recording) -> io::Result<()> {
        let is_in = |(session, _): &Key| of.is_none_or(|of| of == session);
        self.new_sockets.retain(|key, _| !is_in(key));
        let mut ended: Vec<Open> = self.open.extract_if(|key, _| is_in(key)).map(|(_, open)| open).collect();
        ended.sort_by_key(|open| open.event);
        for open in ended {
            let event = Recorded::RequestFailed { request: open.event, because: because.to_owned() };
            let _ = recording.add(now(), open.source, &event)?;
        }
        Ok(())
    }
}

fn text_of_request(request: &mut Request) -> Result<String, LeftOut> {
    let entries = request.post_data_entries.take().unwrap_or_default();
    let parts: Option<Vec<Vec<u8>>> =
        entries.into_iter().map(|PostData { bytes }| bytes.map(|bytes| bytes.0)).collect();
    match parts {
        Some(parts) if !parts.is_empty() => text(parts.concat()),
        _ => Err(LeftOut::FileOrTooLong),
    }
}

fn text_of_message(message: SocketPayload) -> Result<String, LeftOut> {
    if message.is_text() { text(message.payload_data.into_bytes()) } else { Err(LeftOut::NotText) }
}

fn text(bytes: Vec<u8>) -> Result<String, LeftOut> {
    if bytes.len() > LONGEST_BODY {
        return Err(LeftOut::TooLong);
    }
    // Nobody can see whether a password is in a picture or something compressed.
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        Ok(_) | Err(_) => Err(LeftOut::NotText),
    }
}
