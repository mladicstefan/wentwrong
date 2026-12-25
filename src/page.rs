//! The recorded page: opens it, and sends it commands.

use crate::address::Data;
use crate::chromium::{
    AddBinding, AddScript, Argument, AttachToTarget, CallFunction, Command, ContextId, EnableDebugger, EnableNetwork,
    EnablePage, EnableRuntime, GetTargets, GetVersion, Navigate, SessionId, SetAsyncCallStackDepth, SkipAllPauses,
    Version,
};
use crate::page_messages::{PageSettings, ToPage, WordsAre};
use crate::pipe::{CommandId, Commands, Message, PipeError};
use crate::settings::Settings;
use std::io::{self, PipeWriter};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("../page/recorder.js");
/// The page script runs apart from the app's code, in a world with this name. The app can't see or call it.
pub(crate) const WORLD: &str = "recorder";
const ASYNC_CALLS: u32 = 32;
const START_TAKES_AT_MOST: Duration = Duration::from_secs(30);

pub(crate) type Inbox = Receiver<Result<Message, PipeError>>;

#[derive(Debug, thiserror::Error)]
pub(crate) enum StartError {
    #[error("Chromium closed before it was ready. Is another recording still open?")]
    Closed,
    #[error("Chromium did not answer within {} seconds", START_TAKES_AT_MOST.as_secs())]
    Silent,
    #[error("Chromium has no tab to record")]
    NoTab,
    #[error("the settings can't be written for the page: {0}")]
    Settings(serde_json::Error),
    #[error(transparent)]
    Pipe(#[from] PipeError),
}

#[derive(Debug)]
pub(crate) struct Page {
    commands: Commands<PipeWriter>,
    session: SessionId,
}

impl Page {
    /// Prepares the first tab. Nothing is loaded before [`Page::open`].
    pub(crate) fn prepare(to: PipeWriter, inbox: &Inbox, settings: &Settings) -> Result<(Self, Version), StartError> {
        let mut commands = Commands::new(to);
        let deadline = Instant::now().checked_add(START_TAKES_AT_MOST);
        let version = ask(&mut commands, inbox, deadline, None, &GetVersion {})?;
        let targets = ask(&mut commands, inbox, deadline, None, &GetTargets {})?.target_infos;
        let tab = targets.into_iter().find(|target| target.kind == "page").ok_or(StartError::NoTab)?;
        let attach = AttachToTarget { target_id: tab.target_id, flatten: true };
        let session = ask(&mut commands, inbox, deadline, None, &attach)?.session_id;

        macro_rules! ask_page {
            ($command:expr) => {
                ask(&mut commands, inbox, deadline, Some(&session), &$command)?
            };
        }
        let _ = ask_page!(EnablePage {});
        let _ = ask_page!(EnableRuntime {});
        let _ = ask_page!(EnableNetwork { max_post_data_size: 0 });
        let _ = ask_page!(EnableDebugger {});
        let _ = ask_page!(SkipAllPauses { skip: true });
        let _ = ask_page!(SetAsyncCallStackDepth { max_depth: ASYNC_CALLS });
        let _ = ask_page!(AddBinding { name: "sendToRecorder", execution_context_name: WORLD });
        let _ = ask_page!(AddScript { source: script(settings).map_err(StartError::Settings)?, world_name: WORLD });
        Ok((Self { commands, session }, version))
    }

    pub(crate) fn open(&mut self, url: &str) -> Result<CommandId, PipeError> {
        self.send(&Navigate { url })
    }

    /// To the page.
    pub(crate) fn send<C: Command>(&mut self, command: &C) -> Result<CommandId, PipeError> {
        self.commands.send(Some(&self.session), command)
    }

    /// To the browser itself, for what isn't about one page.
    pub(crate) fn send_to_browser<C: Command>(&mut self, command: &C) -> Result<CommandId, PipeError> {
        self.commands.send(None, command)
    }

    pub(crate) fn tell(&mut self, context: &ContextId, message: &ToPage) -> Result<CommandId, PipeError> {
        let value = serde_json::to_string(message)
            .map_err(|error| PipeError::Unreadable { what: "a message to the page".to_owned(), error })?;
        self.send(&CallFunction {
            function_declaration: "text => recorder.receive(text)",
            execution_context_id: context.clone(),
            arguments: vec![Argument { value }],
        })
    }

    pub(crate) fn is(&self, session: &SessionId) -> bool {
        self.session == *session
    }
}

fn ask<C: Command>(
    commands: &mut Commands<PipeWriter>,
    inbox: &Inbox,
    deadline: Option<Instant>,
    session: Option<&SessionId>,
    command: &C,
) -> Result<C::Answer, StartError> {
    let asked = commands.send(session, command).map_err(|error| match error {
        PipeError::Broken(broken) if broken.kind() == io::ErrorKind::BrokenPipe => StartError::Closed,
        error @ (PipeError::Broken(_) | PipeError::Unreadable { .. } | PipeError::Refused { .. }) => {
            StartError::Pipe(error)
        }
    })?;
    loop {
        let left = deadline.map_or(Duration::ZERO, |end| end.saturating_duration_since(Instant::now()));
        match inbox.recv_timeout(left) {
            Ok(Ok(Message::Answer(id, answer))) if id == asked => return Ok(answer.to::<C>()?),
            Ok(Ok(Message::Answer(..) | Message::Event(_))) => {}
            Ok(Err(error)) => return Err(error.into()),
            Err(RecvTimeoutError::Timeout) => return Err(StartError::Silent),
            Err(RecvTimeoutError::Disconnected) => return Err(StartError::Closed),
        }
    }
}

/// The page script with its settings in front, as text inside a JavaScript string.
fn script(settings: &Settings) -> Result<String, serde_json::Error> {
    let for_page = PageSettings {
        origin: settings.start.origin.clone(),
        words: words(settings.app.data),
        name_attribute: settings.app.name_attribute.clone(),
    };
    let text = serde_json::to_string(&serde_json::to_string(&for_page)?)?;
    Ok(format!("const recorderSettings = {text};\n{SCRIPT}"))
}

pub(crate) const fn words(data: Data) -> WordsAre {
    match data {
        Data::MadeUp => WordsAre::Recorded,
        Data::MayBeReal => WordsAre::LeftOut,
    }
}
