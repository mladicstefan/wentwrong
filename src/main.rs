//! Opens a web app in its own Chromium window and records what happens there. F9 marks a bug.
//! `show` and `line` read a recording.

mod address;
mod chromium;
mod credentials;
mod log;
mod marks;
mod noise;
mod page;
mod page_messages;
mod pipe;
mod privacy;
mod programs;
mod reading;
mod requests;
mod session;
mod settings;
mod show;
mod steps;
mod tabs;
mod targets;

use address::Data;
use log::Recording;
use page::Browser;
use pipe::{Message, PipeError, next_message};
use programs::Chromium;
use reading::ReadError;
use session::{Session, SessionError};
use settings::{Asked, RECORDINGS, Settings, SettingsError};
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
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("the answer can't be written: {0}")]
    Output(io::Error),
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
    match Asked::read()? {
        Asked::Record(settings) => start(&settings),
        Asked::Read(question, source) => {
            let answer = show::answer(question, &reading::recording(source)?)?;
            io::stdout().write_all(answer.as_bytes()).map_err(Failure::Output)
        }
    }
}

fn start(settings: &Settings) -> Result<(), Failure> {
    let recording = Recording::create(&settings.folder.join(RECORDINGS))?;
    let Chromium { mut process, to, from } = programs::start_chromium(&settings.chromium, &settings.folder)
        .map_err(|error| Failure::NoChromium(settings.chromium.display().to_string(), error))?;
    let warning = match settings.app.data {
        Data::MadeUp => {
            "WARNING: does this app show personal data, such as names or emails of real people?
Everything is saved: screenshots, the page, what you type, what the app sends and what the server answers.
If it does, close the window, delete this recording and start again with --real-data, which leaves all of that out."
        }
        Data::MayBeReal => {
            "Left out as personal data: screenshots, page text, typed text and answers of the server.
Still saved: addresses without what follows ? or #, and your own names for controls."
        }
    };
    writeln!(io::stdout(), "Recording to {}\n{warning}", recording.folder().display())?;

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
        record(to, &inbox, recording, settings)
    });
    let _status = process.wait()?;
    // Again, for a second start that ended before Chromium ran, because the first one still does.
    programs::stop_crash_reports(&settings.folder)?;
    result
}

fn record(to: PipeWriter, inbox: &Inbox, recording: Recording, settings: &Settings) -> Result<(), Failure> {
    let mut session = Session::start(Browser::new(to, settings)?, recording, settings)?;
    loop {
        let now = Instant::now();
        let wait = session.deadline().map_or(A_WHILE, |until| until.saturating_duration_since(now));
        match inbox.recv_timeout(wait) {
            Ok(message) => session.on_message(message)?,
            Err(RecvTimeoutError::Timeout) => session.on_deadline(Instant::now())?,
            // Chromium is gone, and everything that it said has been read.
            Err(RecvTimeoutError::Disconnected) => return Ok(session.finish()?),
        }
    }
}
