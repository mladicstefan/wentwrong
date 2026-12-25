//! The private pipe to Chromium: JSON messages, each ended by a zero byte.
//! Everything that comes in leaves this file as a type.

use crate::chromium::{Command, Event, Inside, SessionId};
use serde::de::{DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::fmt;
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
    /// `None` once Chromium closes. What it has already said can still be read.
    to: Option<W>,
    last: u64,
}

impl<W: Write> Commands<W> {
    pub(crate) fn new(to: W) -> Self {
        Self { to: Some(to), last: 0 }
    }

    /// Without this pipe Chromium closes.
    pub(crate) fn close(&mut self) {
        self.to = None;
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
        match self.to.as_mut().map_or(Ok(()), |to| to.write_all(&bytes)) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => self.close(),
            written => written?,
        }
        Ok(id)
    }
}

#[derive(Debug)]
pub(crate) enum Message {
    Answer(CommandId, Answer),
    /// With the tab, frame or worker that sent it. Without one it comes from the browser itself.
    Event(Option<SessionId>, Event),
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

    /// For commands of which only a refusal matters.
    pub(crate) fn done(self) -> Result<(), String> {
        self.0.map(|_| ())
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
    #[serde(rename_all = "camelCase")]
    struct Received<'a> {
        id: Option<CommandId>,
        #[serde(borrow)]
        method: Option<&'a str>,
        #[serde(borrow)]
        params: Option<&'a RawValue>,
        result: Option<Box<RawValue>>,
        error: Option<Refusal>,
        session_id: Option<SessionId>,
    }
    let unreadable = |error| PipeError::Unreadable { what: "a message".to_owned(), error };
    let received: Received<'_> = serde_json::from_slice(bytes).map_err(unreadable)?;
    Ok(match received {
        Received { id: Some(id), error: Some(Refusal { message }), .. } => {
            Some(Message::Answer(id, Answer(Err(message))))
        }
        Received { id: Some(id), result: Some(result), .. } => Some(Message::Answer(id, Answer(Ok(result)))),
        Received { method: Some(method), params: Some(params), session_id, .. } => {
            event(method, params)?.map(|event| Message::Event(session_id, event))
        }
        Received { .. } => None,
    })
}

fn event(method: &str, params: &RawValue) -> Result<Option<Event>, PipeError> {
    Ok(Some(match method {
        "Target.attachedToTarget" => Event::Attached(read(method, params)?),
        "Target.detachedFromTarget" => Event::Detached(read(method, params)?),
        "Tracing.tracingComplete" => Event::TracingComplete(read(method, params)?),
        _ => return Ok(inside(method, params)?.map(|inside| Event::Inside(Box::new(inside)))),
    }))
}

fn inside(method: &str, params: &RawValue) -> Result<Option<Inside>, PipeError> {
    Ok(Some(match method {
        "Runtime.bindingCalled" => Inside::PageMessage(read(method, params)?),
        "Runtime.executionContextCreated" => Inside::ContextCreated(read(method, params)?),
        "Runtime.executionContextDestroyed" => Inside::ContextDestroyed(read(method, params)?),
        "Runtime.executionContextsCleared" => Inside::ContextsCleared(read(method, params)?),
        "Inspector.targetCrashed" => Inside::Crashed(read(method, params)?),
        "Page.documentOpened" => Inside::DocumentOpened(read(method, params)?),
        "Page.frameNavigated" => Inside::FrameNavigated(read(method, params)?),
        "Page.navigatedWithinDocument" => Inside::NavigatedWithinDocument(read(method, params)?),
        "Runtime.consoleAPICalled" => Inside::Console(read(method, params)?),
        "Runtime.exceptionThrown" => Inside::Exception(read(method, params)?),
        "Network.requestWillBeSent" => Inside::RequestSent(read(method, params)?),
        "Network.responseReceived" => Inside::ResponseReceived(read(method, params)?),
        "Network.loadingFinished" => Inside::LoadingFinished(read(method, params)?),
        "Network.loadingFailed" => Inside::LoadingFailed(read(method, params)?),
        "Network.eventSourceMessageReceived" => Inside::ServerMessage(read(method, params)?),
        "Network.webSocketCreated" => Inside::SocketCreated(read(method, params)?),
        "Network.webSocketWillSendHandshakeRequest" => Inside::SocketAsked(read(method, params)?),
        "Network.webSocketHandshakeResponseReceived" => Inside::SocketAnswered(read(method, params)?),
        "Network.webSocketFrameSent" => Inside::SocketSent(read(method, params)?),
        "Network.webSocketFrameReceived" => Inside::SocketGot(read(method, params)?),
        "Network.webSocketFrameError" => Inside::SocketFailed(read(method, params)?),
        "Network.webSocketClosed" => Inside::SocketClosed(read(method, params)?),
        _ => return Ok(None),
    }))
}

/// One level of a JSON text that the app sent. What is inside stays text.
#[derive(Debug)]
pub(crate) enum Json<'a> {
    /// In their order, also when a name comes twice.
    Object(Vec<(String, &'a str)>),
    List(Vec<&'a str>),
    Text(String),
    /// A number, `true`, `false`, `null`, or no JSON at all.
    Other,
}

impl<'a> Json<'a> {
    pub(crate) fn parse(text: &'a str) -> Self {
        let parsed = match text.trim_ascii_start().bytes().next() {
            Some(b'{') => serde_json::from_str(text).map(|Fields(fields)| Self::Object(fields)),
            Some(b'[') => serde_json::from_str::<Vec<&RawValue>>(text)
                .map(|items| Self::List(items.into_iter().map(RawValue::get).collect())),
            Some(b'"') => serde_json::from_str(text).map(Self::Text),
            _ => Ok(Self::Other),
        };
        match parsed {
            Ok(json) => json,
            Err(_) => Self::Other,
        }
    }
}

struct Fields<'a>(Vec<(String, &'a str)>);

impl<'de> Deserialize<'de> for Fields<'de> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Fields<'de>;

            fn expecting(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut fields = Vec::new();
                while let Some((name, value)) = map.next_entry::<String, &RawValue>()? {
                    fields.push((name, value.get()));
                }
                Ok(Fields(fields))
            }
        }
        from.deserialize_map(InOrder)
    }
}

#[cfg(test)]
mod tests {
    use super::{Commands, Event, Message, next_message};
    use crate::chromium::GetVersion;

    #[test]
    fn a_closed_window_is_no_error_while_there_is_still_something_to_read() {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let mut commands = Commands::new(writer);
        for _ in 0..2 {
            let _ = commands.send(None, &GetVersion {}).unwrap();
        }
    }

    #[test]
    fn unknown_events_are_skipped_and_broken_ones_are_errors() {
        let mut input = b"{\"method\":\"Page.unknown\",\"params\":{}}\0{\"id\":7,\"result\":{}}\0\
            {\"method\":\"Tracing.tracingComplete\",\"params\":{\"stream\":\"1\"}}\0{\"id\":8,\"resu"
            .as_slice();
        assert!(matches!(next_message(&mut input), Ok(Some(Message::Answer(..)))));
        assert!(matches!(next_message(&mut input), Ok(Some(Message::Event(None, Event::TracingComplete(_))))));
        assert!(matches!(next_message(&mut input), Ok(None)));
        for broken in ["{\0", "\0", "{\"method\":\"Runtime.bindingCalled\",\"params\":{\"payload\":1}}\0"] {
            let _ = next_message(&mut broken.as_bytes()).expect_err(broken);
        }
    }
}
