//! The private pipe to Chromium: JSON messages, each ended by a zero byte.
//! Everything that comes in leaves this file as a type.

use crate::chromium::{Command, Event, SessionId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;
use std::io::{self, BufRead, Write};

#[derive(Debug, thiserror::Error)]
pub(crate) enum PipeError {
    #[error("the connection to Chromium broke: {0}")]
    Broken(#[from] io::Error),
    #[error("Chromium sent something unreadable in {what}: {error}")]
    Unreadable { what: String, error: serde_json::Error },
    #[error("Chromium refused {what}: {because}")]
    Refused { what: &'static str, because: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct CommandId(u64);

/// Sends commands.
#[derive(Debug)]
pub(crate) struct Commands<W> {
    to: W,
    last: u64,
}

impl<W: Write> Commands<W> {
    pub(crate) fn new(to: W) -> Self {
        Self { to, last: 0 }
    }

    /// Without a session the command goes to the browser itself, with one to that page.
    pub(crate) fn send<C: Command>(&mut self, session: Option<&SessionId>, params: &C) -> Result<CommandId, PipeError> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Sent<'a, C> {
            id: CommandId,
            method: &'a str,
            params: &'a C,
            #[serde(skip_serializing_if = "Option::is_none")]
            session_id: Option<&'a SessionId>,
        }
        self.last = self.last.saturating_add(1);
        let id = CommandId(self.last);
        let sent = Sent { id, method: C::METHOD, params, session_id: session };
        let unreadable = |error| PipeError::Unreadable { what: C::METHOD.to_owned(), error };
        let mut bytes = serde_json::to_vec(&sent).map_err(unreadable)?;
        bytes.push(0);
        self.to.write_all(&bytes)?;
        Ok(id)
    }
}

#[derive(Debug)]
pub(crate) enum Message {
    Answer(CommandId, Answer),
    Event(Event),
}

/// What Chromium said to a command. Which type it holds is known to whoever sent the command.
#[derive(Debug)]
pub(crate) struct Answer(Result<Box<RawValue>, String>);

impl Answer {
    pub(crate) fn to<C: Command>(self) -> Result<C::Answer, PipeError> {
        let Self(answer) = self;
        let raw = answer.map_err(|because| PipeError::Refused { what: C::METHOD, because })?;
        read(C::METHOD, &raw)
    }
}

fn read<T: DeserializeOwned>(what: &str, raw: &RawValue) -> Result<T, PipeError> {
    serde_json::from_str(raw.get()).map_err(|error| PipeError::Unreadable { what: what.to_owned(), error })
}

/// The next message this program listens to, or `None` when Chromium has closed.
pub(crate) fn next_message(from: &mut impl BufRead) -> Result<Option<Message>, PipeError> {
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if from.read_until(0, &mut bytes)? == 0 {
            return Ok(None);
        }
        if bytes.pop() != Some(0) {
            return Ok(None); // closed in the middle of a message
        }
        if let Some(message) = parse(&bytes)? {
            return Ok(Some(message));
        }
    }
}

fn parse(bytes: &[u8]) -> Result<Option<Message>, PipeError> {
    #[derive(Deserialize)]
    struct Refusal {
        message: String,
    }
    #[derive(Deserialize)]
    struct Received<'a> {
        id: Option<CommandId>,
        #[serde(borrow)]
        method: Option<&'a str>,
        #[serde(borrow)]
        params: Option<&'a RawValue>,
        result: Option<Box<RawValue>>,
        error: Option<Refusal>,
    }
    let unreadable = |error| PipeError::Unreadable { what: "a message".to_owned(), error };
    let received: Received<'_> = serde_json::from_slice(bytes).map_err(unreadable)?;
    Ok(match received {
        Received { id: Some(id), error: Some(Refusal { message }), .. } => {
            Some(Message::Answer(id, Answer(Err(message))))
        }
        Received { id: Some(id), result: Some(result), .. } => Some(Message::Answer(id, Answer(Ok(result)))),
        Received { method: Some(method), params: Some(params), .. } => event(method, params)?.map(Message::Event),
        Received { .. } => None,
    })
}

fn event(method: &str, params: &RawValue) -> Result<Option<Event>, PipeError> {
    Ok(Some(match method {
        "Runtime.bindingCalled" => Event::PageMessage(read(method, params)?),
        "Runtime.executionContextCreated" => Event::ContextCreated(read(method, params)?),
        "Page.frameNavigated" => Event::FrameNavigated(read(method, params)?),
        "Page.navigatedWithinDocument" => Event::NavigatedWithinDocument(read(method, params)?),
        "Runtime.consoleAPICalled" => Event::Console(read(method, params)?),
        "Runtime.exceptionThrown" => Event::Exception(read(method, params)?),
        "Network.requestWillBeSent" => Event::RequestSent(read(method, params)?),
        "Network.responseReceived" => Event::ResponseReceived(read(method, params)?),
        "Network.loadingFinished" => Event::LoadingFinished(read(method, params)?),
        "Network.loadingFailed" => Event::LoadingFailed(read(method, params)?),
        "Network.eventSourceMessageReceived" => Event::ServerMessage(read(method, params)?),
        "Tracing.tracingComplete" => Event::TracingComplete(read(method, params)?),
        "Target.detachedFromTarget" => Event::Detached(read(method, params)?),
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::{Event, Message, next_message};

    #[test]
    fn unknown_events_are_skipped_and_broken_ones_are_errors() {
        let mut input = b"{\"method\":\"Page.unknown\",\"params\":{}}\0{\"id\":7,\"result\":{}}\0\
            {\"method\":\"Tracing.tracingComplete\",\"params\":{\"stream\":\"1\"}}\0{\"id\":8,\"resu"
            .as_slice();
        assert!(matches!(next_message(&mut input), Ok(Some(Message::Answer(..)))));
        assert!(matches!(next_message(&mut input), Ok(Some(Message::Event(Event::TracingComplete(_))))));
        assert!(matches!(next_message(&mut input), Ok(None)));
        for broken in ["{\0", "\0", "{\"method\":\"Runtime.bindingCalled\",\"params\":{\"payload\":1}}\0"] {
            let _ = next_message(&mut broken.as_bytes()).expect_err(broken);
        }
    }
}
