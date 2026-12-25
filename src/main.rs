//! Opens a web app in its own Chromium window and records what happens there. F9 marks a bug.

mod address;
mod chromium;
mod credentials;
mod log;
mod marks;
mod outgoing;
mod page;
mod page_messages;
mod pipe;
mod programs;
mod requests;
mod session;
mod settings;
mod tabs;
mod targets;

use log::Recording;
use page::Browser;
use pipe::{Message, PipeError, next_message};
use programs::Chromium;
use session::{Next, Session, SessionError};
use settings::{Settings, SettingsError};
use std::io::{self, BufReader, PipeWriter, Write};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

type Inbox = Receiver<Result<Message, PipeError>>;

const A_WHILE: Duration = Duration::from_hours(1);

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error("{0} could not be started: {1}. Set CHROMIUM to the path of your Chromium")]
    NoChromium(String, io::Error),
    #[error("the recording can't be written: {0}")]
    Disk(#[from] io::Error),
    #[error("the settings can't be written for the page: {0}")]
    ForPage(#[from] serde_json::Error),
    #[error(transparent)]
    Session(#[from] SessionError),
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        // Nothing is left to tell if even this can't be written.
        Err(error) => match writeln!(io::stderr(), "{error}") {
            Ok(()) | Err(_) => ExitCode::FAILURE,
        },
    }
}

fn run() -> Result<(), Failure> {
    let settings = Settings::read()?;
    let profile = settings.folder.join("chromium");
    log::private_folder(&profile)?;
    let recording = Recording::create(&settings.folder.join("recordings"))?;
    let Chromium { mut process, to, from } = programs::start_chromium(&settings.chromium, &profile)
        .map_err(|error| Failure::NoChromium(settings.chromium.display().to_string(), error))?;
    writeln!(io::stdout(), "Recording to {}", recording.folder().display())?;

    // `record` owns `to`. When it ends, Chromium closes, and then the other thread ends too.
    let result = thread::scope(|scope| {
        let (outbox, inbox) = mpsc::channel();
        let _reader = scope.spawn(move || {
            let mut from = BufReader::new(from);
            while let Some(message) = next_message(&mut from).transpose() {
                let broken = matches!(message, Err(PipeError::Broken(_)));
                // An error here means that `record` has ended.
                match outbox.send(message) {
                    Ok(()) if !broken => {}
                    Ok(()) | Err(_) => break,
                }
            }
        });
        record(to, &inbox, recording, &settings)
    });
    let _status = process.wait()?;
    result
}

fn record(to: PipeWriter, inbox: &Inbox, recording: Recording, settings: &Settings) -> Result<(), Failure> {
    let mut session = Session::start(Browser::new(to, settings)?, recording, settings)?;
    loop {
        let now = Instant::now();
        let wait = session.deadline().map_or(A_WHILE, |until| until.saturating_duration_since(now));
        let next = match inbox.recv_timeout(wait) {
            Ok(message) => match session.on_message(message) {
                // The window was closed while something was still on its way to it.
                Err(SessionError::Pipe(PipeError::Broken(error))) if error.kind() == io::ErrorKind::BrokenPipe => {
                    Next::Stop
                }
                other => other?,
            },
            Err(RecvTimeoutError::Timeout) => {
                session.on_deadline(Instant::now())?;
                Next::GoOn
            }
            Err(RecvTimeoutError::Disconnected) => Next::Stop,
        };
        if next == Next::Stop {
            return match session.finish() {
                // What was still on its way to the closed window doesn't matter.
                Err(SessionError::Pipe(PipeError::Broken(_))) => Ok(()),
                other => Ok(other?),
            };
        }
    }
}
