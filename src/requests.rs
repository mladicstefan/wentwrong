//! The app's requests and the server's answers. A replay needs the answers to run without the server.

use crate::address::{Address, Data, Origin};
use crate::chromium::{
    LoadingFailed, LoadingFinished, RequestId, RequestSent, Response, ResponseReceived, Seconds, ServerMessage, Ticks,
};
use crate::log::{Body, EventId, LeftOut, Recorded, Recording, Stack};
use crate::page_messages::{Millis, Words};
use crate::settings::Settings;
use std::collections::HashMap;
use std::io;

const LONGEST_ANSWER: f64 = 5_000_000.0;

#[derive(Debug, Default)]
pub(crate) struct Requests {
    open: HashMap<RequestId, Open>,
}

#[derive(Debug)]
struct Open {
    event: EventId,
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

impl Requests {
    pub(crate) fn sent(&mut self, sent: RequestSent, to: &mut Recording, settings: &Settings) -> io::Result<()> {
        if let Some(response) = &sent.redirect_response {
            self.answer(&sent.request_id, sent.timestamp, response, to)?;
        }
        if Origin::of(&sent.document_url).as_ref() != Some(&settings.start.origin) {
            let _ = self.open.remove(&sent.request_id);
            return Ok(());
        }
        let clock = Clock { started: sent.timestamp, started_at: sent.wall_time };
        let is_data = matches!(sent.kind.as_deref(), Some("XHR" | "Fetch"));
        let request = Recorded::Request {
            method: sent.request.method,
            address: Address::new(&sent.request.url, settings.app.data),
            of: sent.kind,
            stack: sent.initiator.stack.map(|trace| Stack::new(trace, settings.app.data)),
        };
        let event = to.add(clock.at(sent.timestamp), &request)?;
        let _ = self.open.insert(sent.request_id, Open { event, clock, is_data });
        Ok(())
    }

    pub(crate) fn answered(&self, got: &ResponseReceived, to: &mut Recording) -> io::Result<()> {
        self.answer(&got.request_id, got.timestamp, &got.response, to)
    }

    fn answer(&self, id: &RequestId, at: Ticks, response: &Response, to: &mut Recording) -> io::Result<()> {
        if let Some(open) = self.open.get(id) {
            let content = response.mime_type.clone();
            let answer = Recorded::Answer { request: open.event, status: response.status, content };
            let _ = to.add(open.clock.at(at), &answer)?;
        }
        Ok(())
    }

    /// Gives back the request whose answer should now be fetched and recorded.
    pub(crate) fn finished(
        &mut self,
        finished: &LoadingFinished,
        to: &mut Recording,
        settings: &Settings,
    ) -> io::Result<Option<EventId>> {
        let Some(open) = self.open.remove(&finished.request_id).filter(|open| open.is_data) else {
            return Ok(None);
        };
        let because = match settings.app.data {
            Data::MayBeReal => LeftOut::DataMayBeReal,
            Data::MadeUp if finished.encoded_data_length > LONGEST_ANSWER => LeftOut::TooLong,
            Data::MadeUp => return Ok(Some(open.event)),
        };
        let left_out = Recorded::AnswerBody { request: open.event, body: Body::LeftOut { because } };
        let _ = to.add(open.clock.at(finished.timestamp), &left_out)?;
        Ok(None)
    }

    pub(crate) fn failed(&mut self, failed: LoadingFailed, to: &mut Recording) -> io::Result<()> {
        if let Some(open) = self.open.remove(&failed.request_id) {
            let event = Recorded::RequestFailed { request: open.event, because: failed.error_text };
            let _ = to.add(open.clock.at(failed.timestamp), &event)?;
        }
        Ok(())
    }

    pub(crate) fn message(&self, message: ServerMessage, to: &mut Recording, settings: &Settings) -> io::Result<()> {
        if let Some(open) = self.open.get(&message.request_id) {
            let text = match settings.app.data {
                Data::MadeUp => Words::Recorded { text: message.data },
                Data::MayBeReal => Words::LeftOut {},
            };
            let event = Recorded::ServerMessage { request: open.event, name: message.event_name, text };
            let _ = to.add(open.clock.at(message.timestamp), &event)?;
        }
        Ok(())
    }
}
