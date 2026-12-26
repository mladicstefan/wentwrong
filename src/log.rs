//! The recording on disk: `recording.jsonl` with one event per line, only ever added to,
//! and a folder with the evidence of each mark. `RECORDING.md` describes it for readers.

use crate::address::{Address, Data};
use crate::chromium::{Ignored, StackTrace};
use crate::page_messages::{Description, Element, Input, MarkNumber, Millis, Place, Words};
use crate::privacy::Privacy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEPT_FOR: Duration = Duration::from_hours(14 * 24);
pub(crate) const FILE: &str = "recording.jsonl";

/// The place of an event in its recording. It never changes, so a report or a replay can name an event by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct EventId(pub(crate) u64);

/// The first tab is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct TabNumber(pub(crate) u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct WorkerNumber(pub(crate) u32);

/// Where an event happened. Neither for what concerns the whole recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Source {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tab: Option<TabNumber>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) worker: Option<WorkerNumber>,
}

#[derive(Debug, Serialize)]
struct Line<'a> {
    id: EventId,
    at: Millis,
    #[serde(flatten)]
    source: Source,
    event: &'a Recorded,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum Recorded {
    Started {
        format: u32,
        recorder: &'static str,
        browser: String,
        address: Address,
        data: Data,
    },
    TabOpened,
    TabClosed,
    /// The page itself crashed. The tab is still there.
    Crashed,
    WorkerStarted {
        /// `worker`, `shared_worker` or `service_worker`.
        of: String,
        address: Address,
    },
    WorkerEnded,
    Address {
        address: Address,
    },
    /// The page left the app. Nothing more is recorded until it is back.
    Left,
    Input(Input),
    Console {
        level: String,
        arguments: Vec<Argument>,
        stack: Option<Stack>,
    },
    Error {
        of: Option<String>,
        text: Words,
        stack: Option<Stack>,
    },
    Request {
        method: String,
        address: Address,
        of: Option<String>,
        headers: BTreeMap<String, Words>,
        stack: Option<Stack>,
    },
    /// What the app sent with a request.
    RequestBody {
        request: EventId,
        body: Body,
    },
    Answer {
        request: EventId,
        status: u16,
        content: String,
        headers: BTreeMap<String, Words>,
    },
    AnswerBody {
        request: EventId,
        body: Body,
    },
    RequestFailed {
        request: EventId,
        because: String,
    },
    /// One message of a stream that the server keeps open.
    ServerMessage {
        request: EventId,
        name: Words,
        text: Words,
    },
    /// One message of a WebSocket.
    SocketMessage {
        request: EventId,
        from: Side,
        body: Body,
    },
    SocketClosed {
        request: EventId,
    },
    /// A text that was another one for a moment. `at` is when it changed.
    TextFlickered {
        element: Element,
        text: Words,
        seen: Vec<Words>,
        lasted: Millis,
    },
    /// The user pressed F9.
    Mark {
        mark: MarkNumber,
        place: Place,
    },
    Described {
        mark: MarkNumber,
        text: Description,
        /// The event that this mark belongs to, if it isn't one of its own.
        #[serde(skip_serializing_if = "Option::is_none")]
        adds_to: Option<MarkNumber>,
    },
    Evidence {
        mark: MarkNumber,
        parts: BTreeMap<PartName, Part>,
    },
    MarkDropped {
        mark: MarkNumber,
        because: Dropped,
    },
    /// Something the recorder itself could not do, so the recording may lack something here.
    Problem {
        because: String,
    },
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Side {
    App,
    Server,
}

#[derive(Debug, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Argument {
    /// As JSON, the way Chromium describes it.
    Recorded {
        value: Ignored,
    },
    Described {
        text: String,
    },
    LeftOut,
}

#[derive(Debug, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Body {
    Text { text: String },
    Base64 { text: String },
    LeftOut { because: LeftOut },
    Failed { because: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PartName {
    Screenshot,
    Page,
    Accessibility,
    Trace,
}

impl PartName {
    pub(crate) const ALL: [Self; 4] = [Self::Screenshot, Self::Page, Self::Accessibility, Self::Trace];

    pub(crate) const fn file(self) -> &'static str {
        match self {
            Self::Screenshot => "screenshot.webp",
            Self::Page => "page.html",
            Self::Accessibility => "accessibility.json",
            Self::Trace => "trace.json.gz",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Part {
    Recorded { file: &'static str },
    LeftOut { because: LeftOut },
    Failed { because: String },
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LeftOut {
    DataMayBeReal,
    PageIsElsewhere,
    PasswordOnScreen,
    FrameOnScreen,
    TooLong,
    /// Chromium doesn't tell which of the two.
    FileOrTooLong,
    /// A picture, or something compressed. Nobody can see whether it holds a password.
    NotText,
    /// A typed password, code or card number may be in it, or another login.
    HoldsSecret,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Dropped {
    Cancelled,
    PressedAgain,
    PageWasLoadedAgain,
    TabClosed,
    PageCrashed,
    ChromiumClosed,
}

/// Who called whom. The first call is the innermost.
#[derive(Debug, Serialize)]
pub(crate) struct Stack {
    calls: Vec<Call>,
    /// What had started this code earlier, across `await`, timers and events.
    started_by: Option<Box<StartedBy>>,
}

#[derive(Debug, Serialize)]
struct StartedBy {
    through: Option<String>,
    stack: Stack,
}

/// Line and column count from 1, as in an editor.
#[derive(Debug, Serialize)]
struct Call {
    function: String,
    address: Address,
    line: u32,
    column: u32,
}

impl Stack {
    pub(crate) fn new(trace: StackTrace, privacy: &Privacy) -> Self {
        let calls = trace.call_frames.into_iter().map(|frame| Call {
            function: frame.function_name,
            address: Address::new(&frame.url, privacy),
            line: frame.line_number.saturating_add(1),
            column: frame.column_number.saturating_add(1),
        });
        Self {
            calls: calls.collect(),
            started_by: trace.parent.map(|mut parent| {
                let through = parent.description.take();
                Box::new(StartedBy { through, stack: Self::new(*parent, privacy) })
            }),
        }
    }
}

/// An open recording.
#[derive(Debug)]
pub(crate) struct Recording {
    folder: PathBuf,
    file: File,
    next: u64,
}

impl Recording {
    /// Starts a recording inside `parent` and deletes those that are too old.
    pub(crate) fn create(parent: &Path) -> io::Result<Self> {
        private_folder(parent)?;
        let now = since_1970();
        delete_old(parent, now.saturating_sub(KEPT_FOR))?;
        let folder = parent.join(now.as_millis().to_string());
        // Not `private_folder`: two recordings must never share one.
        DirBuilder::new().mode(0o700).create(&folder)?;
        let file = private_file(&folder.join(FILE))?;
        Ok(Self { folder, file, next: 1 })
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    pub(crate) fn add(&mut self, at: Millis, source: Source, event: &Recorded) -> io::Result<EventId> {
        let id = EventId(self.next);
        let mut line = serde_json::to_vec(&Line { id, at, source, event })?;
        line.push(b'\n');
        self.file.write_all(&line)?;
        self.next = self.next.saturating_add(1);
        Ok(id)
    }

    /// Returns once everything so far would survive a power cut.
    pub(crate) fn settle(&self) -> io::Result<()> {
        self.file.sync_data()
    }

    pub(crate) fn mark_folder(&self, mark: MarkNumber) -> PathBuf {
        self.folder.join(mark.folder())
    }

    pub(crate) fn part_file(&self, mark: MarkNumber, part: PartName) -> io::Result<File> {
        let folder = self.mark_folder(mark);
        private_folder(&folder)?;
        private_file(&folder.join(part.file()))
    }

    /// Moves what was saved with a mark into the event that it adds to.
    pub(crate) fn move_parts(&self, mark: MarkNumber, event: MarkNumber) -> io::Result<()> {
        let from = self.mark_folder(mark);
        if !from.is_dir() {
            return Ok(());
        }
        // The event has no folder if nothing could be saved with it.
        private_folder(&self.mark_folder(event))?;
        fs::rename(from, self.folder.join(mark.folder_in(event)))
    }

    pub(crate) fn delete_parts(&self, mark: MarkNumber) -> io::Result<()> {
        match fs::remove_dir_all(self.mark_folder(mark)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            Ok(()) | Err(_) => Ok(()),
        }
    }
}

pub(crate) fn now() -> Millis {
    Millis(since_1970().as_secs_f64() * 1000.0)
}

fn since_1970() -> Duration {
    // Only a clock set before 1970 gives an error, and then it says by how much.
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_else(|error| error.duration())
}

pub(crate) fn private_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

fn private_file(path: &Path) -> io::Result<File> {
    OpenOptions::new().append(true).create_new(true).mode(0o600).open(path)
}

/// Only folders that this program made: their name is the time they were started.
fn delete_old(parent: &Path, before: Duration) -> io::Result<()> {
    for entry in fs::read_dir(parent)? {
        let path = entry?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let Ok(started) = name.parse() else { continue };
        if Duration::from_millis(started) < before && path.join(FILE).is_file() {
            fs::remove_dir_all(&path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{FILE, KEPT_FOR, Recorded, Recording, Source, now, since_1970};
    use std::{env, fs, os::unix::fs::PermissionsExt, process};

    #[test]
    fn only_own_recordings_older_than_14_days_are_deleted() {
        let parent = env::temp_dir().join(format!("recorder-test-{}", process::id()));
        let name = |age| since_1970().saturating_sub(age).as_millis().to_string();
        let hour = std::time::Duration::from_hours(1);
        let make = |name: &str, file: &str| {
            fs::create_dir_all(parent.join(name)).unwrap();
            fs::write(parent.join(name).join(file), "").unwrap();
        };
        let (old, young) = (name(KEPT_FOR + hour), name(KEPT_FOR.saturating_sub(hour)));
        make(&old, FILE);
        make(&young, FILE);
        make("1", "someone-elses.txt");
        make("notes", FILE);

        let mut recording = Recording::create(&parent).unwrap();
        let _ = recording.add(now(), Source::default(), &Recorded::Left).unwrap();
        let mode = |path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let left = [&*old, &young, "1", "notes"].map(|name| parent.join(name).exists());
        let modes = (mode(recording.folder().to_owned()), mode(recording.folder().join(FILE)));
        fs::remove_dir_all(&parent).unwrap();
        assert_eq!(left, [false, true, true, true]);
        assert_eq!(modes, (0o700, 0o600), "others on this computer can read it");
    }
}
