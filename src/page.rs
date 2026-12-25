//! Talks to the browser: sets up each tab, frame and worker, and sends commands.

use crate::address::Data;
use crate::chromium::{
    AddBinding, AddScript, Argument, AttachToAll, CallFunction, Command, EnableDebugger, EnableNetwork, EnablePage,
    EnableRuntime, RunIfWaiting, SessionId, SetAsyncCallStackDepth, SkipAllPauses,
};
use crate::page_messages::{PageSettings, ToPage, WordsAre};
use crate::pipe::{CommandId, Commands, PipeError};
use crate::settings::Settings;
use crate::targets::PageScript;
use std::io::PipeWriter;

const SCRIPT: &str = include_str!("../page/recorder.js");
/// The page script runs apart from the app's code, in a world with this name. The app can't see or call it.
pub(crate) const WORLD: &str = "recorder";
const ASYNC_CALLS: u32 = 32;
/// As in `session.rs`, for Chromium.
const LONGEST_BODY: u32 = 5_000_000;

#[derive(Debug)]
pub(crate) struct Browser {
    commands: Commands<PipeWriter>,
    script: String,
    /// What the app sends is given to this program only up to this length.
    longest_body: u32,
}

/// What runs in a target decides what it can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Runs {
    Page,
    Worker,
}

impl Browser {
    pub(crate) fn new(to: PipeWriter, settings: &Settings) -> Result<Self, serde_json::Error> {
        let longest_body = match settings.app.data {
            Data::MadeUp => LONGEST_BODY,
            Data::MayBeReal => 0,
        };
        Ok(Self { commands: Commands::new(to), script: script(settings)?, longest_body })
    }

    /// Without a session the command goes to the browser itself.
    pub(crate) fn send<C: Command>(&mut self, to: Option<&SessionId>, command: &C) -> Result<CommandId, PipeError> {
        self.commands.send(to, command)
    }

    /// Closes Chromium.
    pub(crate) fn close(&mut self) {
        self.commands.close();
    }

    pub(crate) fn attach_to_all(&mut self, inside: Option<&SessionId>) -> Result<CommandId, PipeError> {
        self.send(inside, &AttachToAll { auto_attach: true, wait_for_debugger_on_start: true, flatten: true })
    }

    /// Prepares a new target and then lets it run.
    pub(crate) fn set_up(&mut self, session: &SessionId, runs: Runs) -> Result<Vec<CommandId>, PipeError> {
        let to = Some(session);
        let commands = &mut self.commands;
        let mut sent = vec![
            commands.send(to, &EnableRuntime {})?,
            commands.send(to, &EnableNetwork { max_post_data_size: self.longest_body })?,
            commands.send(to, &EnableDebugger {})?,
            commands.send(to, &SkipAllPauses { skip: true })?,
            commands.send(to, &SetAsyncCallStackDepth { max_depth: ASYNC_CALLS })?,
        ];
        if runs == Runs::Page {
            sent.push(commands.send(to, &EnablePage {})?);
            sent.push(commands.send(to, &AddBinding { name: "sendToRecorder", execution_context_name: WORLD })?);
            sent.push(
                commands.send(to, &AddScript { source: &self.script, world_name: WORLD, run_immediately: true })?,
            );
        }
        sent.push(self.attach_to_all(to)?);
        sent.push(self.send(to, &RunIfWaiting {})?);
        Ok(sent)
    }

    /// The app has replaced the page, and with it everything that the page script listens to.
    pub(crate) fn restart(&mut self, script: &PageScript) -> Result<CommandId, PipeError> {
        let context = script.context.clone();
        let declaration = "() => recorder.start()";
        self.send(
            Some(&script.session),
            &CallFunction { function_declaration: declaration, execution_context_id: context, arguments: Vec::new() },
        )
    }

    pub(crate) fn tell(&mut self, script: &PageScript, message: &ToPage) -> Result<CommandId, PipeError> {
        let value = serde_json::to_string(message)
            .map_err(|error| PipeError::Unreadable { what: "a message to the page".to_owned(), error })?;
        self.send(
            Some(&script.session),
            &CallFunction {
                function_declaration: "text => recorder.receive(text)",
                execution_context_id: script.context.clone(),
                arguments: vec![Argument { value }],
            },
        )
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
    // A tab that the app opens begins as an empty page and can keep that window for its address,
    // so the script can meet itself there.
    Ok(format!("var recorder;\nif (!recorder) {{\nconst recorderSettings = {text};\n{SCRIPT}}}"))
}

pub(crate) const fn words(data: Data) -> WordsAre {
    match data {
        Data::MadeUp => WordsAre::Recorded,
        Data::MayBeReal => WordsAre::LeftOut,
    }
}
