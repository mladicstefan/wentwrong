//! The app's requests and web sockets, and the server's answers. A replay needs the answers to run without the server.

use crate::address::{Address, Data, Origin};
use crate::chromium::{
    Initiator, LoadingFailed, LoadingFinished, RawHeaders, RequestId, RequestSent, Response, ResponseReceived, Seconds,
    ServerMessage, SessionId, SocketAnswered, SocketAsked, SocketClosed, SocketCreated, SocketFailed, SocketFrame,
    SocketPayload, Ticks,
};
use crate::credentials::clean_headers;
use crate::log::{Body, EventId, LeftOut, Recorded, Recording, Side, Source, Stack};
use crate::outgoing::{Of, Outgoing, text_of_message, text_of_request};
use crate::page_messages::{Millis, Words};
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
    pub(crate) source: Source,
    pub(crate) recording: &'a mut Recording,
    pub(crate) settings: &'a Settings,
}

impl To<'_> {
    fn key(&self, id: &RequestId) -> Key {
        (self.session.clone(), id.clone())
    }

    const fn data(&self) -> Data {
        self.settings.app.data
    }

    fn stack(&self, initiator: Option<Initiator>) -> Option<Stack> {
        initiator.and_then(|initiator| initiator.stack).map(|trace| Stack::new(trace, self.data()))
    }
}

impl Requests {
    /// Gives back what the app sent with it. It still has to be checked.
    pub(crate) fn sent(
        &mut self,
        mut sent: RequestSent,
        is_app: bool,
        to: &mut To<'_>,
    ) -> io::Result<Option<Outgoing>> {
        let key = to.key(&sent.request_id);
        if let Some(response) = sent.redirect_response {
            self.answer(&key, sent.timestamp, response, to)?;
        }
        if !is_app {
            let _ = self.open.remove(&key);
            return Ok(None);
        }
        let clock = Clock { started: sent.timestamp, started_at: sent.wall_time };
        let at = clock.at(sent.timestamp);
        let is_data = matches!(sent.kind.as_deref(), Some("XHR" | "Fetch"));
        let text = sent.request.has_post_data.then(|| match to.data() {
            Data::MadeUp => text_of_request(&mut sent.request),
            Data::MayBeReal => Err(LeftOut::DataMayBeReal),
        });
        let request = Recorded::Request {
            method: sent.request.method,
            address: Address::new(&sent.request.url, to.data()),
            of: sent.kind,
            headers: clean_headers(sent.request.headers, to.data()),
            stack: to.stack(Some(sent.initiator)),
        };
        let event = to.recording.add(at, to.source, &request)?;
        let _ = self.open.insert(key, Open { event, source: to.source, clock, is_data });
        Ok(text.map(|text| Outgoing { request: event, at, source: to.source, of: Of::Request, text }))
    }

    pub(crate) fn answered(&self, got: ResponseReceived, to: &mut To<'_>) -> io::Result<()> {
        self.answer(&to.key(&got.request_id), got.timestamp, got.response, to)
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
        let headers = clean_headers(headers, to.data());
        let answer = Recorded::Answer { request: open.event, status, content, headers };
        let _ = to.recording.add(open.clock.at(at), open.source, &answer)?;
        Ok(())
    }

    /// Gives back the request whose answer should now be fetched and recorded.
    pub(crate) fn finished(&mut self, finished: &LoadingFinished, to: &mut To<'_>) -> io::Result<Option<EventId>> {
        let Some(open) = self.open.remove(&to.key(&finished.request_id)).filter(|open| open.is_data) else {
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
        if let Some(open) = self.open.remove(&to.key(&failed.request_id)) {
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
        let request = Recorded::Request {
            method: "GET".to_owned(),
            address: Address::new(&created.url, to.data()),
            of: Some("WebSocket".to_owned()),
            headers: clean_headers(asked.request.headers, to.data()),
            stack: to.stack(created.initiator),
        };
        let event = to.recording.add(clock.at(asked.timestamp), to.source, &request)?;
        let _ = self.open.insert(key, Open { event, source: to.source, clock, is_data: false });
        Ok(())
    }

    pub(crate) fn socket_answered(&self, got: SocketAnswered, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&got.request_id);
        self.add_answer(&key, got.timestamp, got.response.status, String::new(), got.response.headers, to)
    }

    /// Gives back the message. It still has to be checked.
    pub(crate) fn socket_sent(&self, frame: SocketFrame, to: &To<'_>) -> Option<Outgoing> {
        let open = self.open.get(&to.key(&frame.request_id))?;
        let text = match to.data() {
            Data::MadeUp => text_of_message(frame.response),
            Data::MayBeReal => Err(LeftOut::DataMayBeReal),
        };
        let at = open.clock.at(frame.timestamp);
        Some(Outgoing { request: open.event, at, source: open.source, of: Of::Socket, text })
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
    pub(crate) fn socket_failed(&self, failed: SocketFailed, to: &mut To<'_>) -> io::Result<()> {
        if let Some(open) = self.open.get(&to.key(&failed.request_id)) {
            let event = Recorded::RequestFailed { request: open.event, because: failed.error_message };
            let _ = to.recording.add(open.clock.at(failed.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    pub(crate) fn socket_closed(&mut self, closed: &SocketClosed, to: &mut To<'_>) -> io::Result<()> {
        let key = to.key(&closed.request_id);
        let _ = self.new_sockets.remove(&key);
        if let Some(open) = self.open.remove(&key) {
            let event = Recorded::SocketClosed { request: open.event };
            let _ = to.recording.add(open.clock.at(closed.timestamp), open.source, &event)?;
        }
        Ok(())
    }

    /// The tab, frame or worker is gone.
    pub(crate) fn forget(&mut self, session: &SessionId) {
        self.open.retain(|(of, _), _| of != session);
        self.new_sockets.retain(|(of, _), _| of != session);
    }
}
