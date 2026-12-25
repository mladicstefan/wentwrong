//! Finds a place in a recording. The file can be large, so it is read from its end, and only as far as needed.

use crate::log::{self, EventId, TabNumber, WorkerNumber};
use crate::page_messages::{Description, Input, MarkNumber, Millis, Place, Words, parse_line};
use crate::settings::{Before, Source};
use serde::Deserialize;
use serde::de::IgnoredAny;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const FIRST_PIECE: u64 = 4 * 1024 * 1024;
/// The recorder writes a line when it hears of something, so a line can come after a later one.
const LATEST: f64 = 5_000.0;

#[derive(Debug, thiserror::Error)]
pub(crate) enum ReadError {
    #[error("there is no recording in {0}")]
    NoRecording(PathBuf),
    #[error("{0} can't be read: {1}")]
    Unreadable(PathBuf, io::Error),
    #[error("event {mark} is not in {folder}{others}")]
    NoMark { mark: u32, folder: PathBuf, others: String },
    #[error("line {0} is not in {1}")]
    NoLine(u64, PathBuf),
}

/// One line of a recording, as far as a reader needs it. `log.rs` writes them.
#[derive(Debug, Deserialize)]
pub(crate) struct Line {
    pub(crate) id: EventId,
    pub(crate) at: Millis,
    pub(crate) tab: Option<TabNumber>,
    pub(crate) worker: Option<WorkerNumber>,
    pub(crate) event: Event,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum Event {
    Started { address: String },
    TabOpened,
    TabClosed,
    Crashed,
    WorkerStarted { of: String, address: String },
    WorkerEnded,
    Address { address: String },
    Left,
    Input(Input),
    Console { level: String, arguments: Vec<Argument>, stack: Option<Stack> },
    Error { of: Option<String>, text: Words, stack: Option<Stack> },
    Request { method: String, address: String, of: Option<String>, stack: Option<Stack> },
    RequestBody { request: EventId, body: Body },
    Answer { request: EventId, status: u16 },
    AnswerBody { request: EventId, body: Body },
    RequestFailed { request: EventId, because: String },
    ServerMessage { request: EventId, name: Words, text: Words },
    SocketMessage { request: EventId, from: String, body: Body },
    SocketClosed { request: EventId },
    Mark { mark: MarkNumber, place: Place },
    Described { mark: MarkNumber, text: Description },
    Evidence { mark: MarkNumber, parts: BTreeMap<String, Part> },
    MarkDropped { mark: MarkNumber, because: String },
    Problem { because: String },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Argument {
    Recorded { value: Value },
    Described { text: String },
    LeftOut,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Value {
    Text(String),
    Number(f64),
    Truth(bool),
    /// An object or a list.
    Other(IgnoredAny),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Body {
    Text { text: String },
    Base64 { text: String },
    LeftOut { because: String },
    Failed { because: String },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "is", rename_all = "kebab-case")]
pub(crate) enum Part {
    Recorded { file: String },
    LeftOut { because: String },
    Failed { because: String },
}

#[derive(Debug, Deserialize)]
pub(crate) struct Stack {
    pub(crate) calls: Vec<Call>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Call {
    pub(crate) function: String,
    pub(crate) address: String,
    pub(crate) line: u32,
    pub(crate) column: u32,
}

/// What was recorded up to a mark, and what was saved with it.
#[derive(Debug)]
pub(crate) struct Found {
    pub(crate) at: Millis,
    pub(crate) place: Place,
    pub(crate) tab: Option<TabNumber>,
    /// Of the page, when F9 was pressed.
    pub(crate) address: Option<String>,
    pub(crate) description: Option<Description>,
    pub(crate) parts: BTreeMap<String, Part>,
    pub(crate) dropped: Option<String>,
    /// In the order in which it happened, without the mark.
    pub(crate) before: Vec<Line>,
    /// Lines that this version can't read. They may belong here.
    pub(crate) unreadable: usize,
}

/// The folder of the recording to read.
pub(crate) fn recording(source: Source) -> Result<PathBuf, ReadError> {
    match source {
        Source::This(folder) => Ok(folder),
        Source::Newest(parent) => {
            let newest = all_in(&parent)?.pop();
            newest.ok_or(ReadError::NoRecording(parent))
        }
    }
}

/// The newest is last.
fn all_in(parent: &Path) -> Result<Vec<PathBuf>, ReadError> {
    let entries = match fs::read_dir(parent).and_then(Iterator::collect::<io::Result<Vec<_>>>) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(ReadError::Unreadable(parent.to_owned(), error)),
    };
    let mut started = Vec::new();
    for path in entries.iter().map(fs::DirEntry::path) {
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if let Ok(time) = name.parse::<u64>() {
            started.push((time, path));
        }
    }
    started.sort_unstable();
    Ok(started.into_iter().map(|(_, folder)| folder).collect())
}

pub(crate) fn whole_line(folder: &Path, id: EventId) -> Result<String, ReadError> {
    let EventId(number) = id;
    let start = format!("{{\"id\":{number},");
    let find = |text: &str, _| text.lines().find(|line| line.starts_with(&start)).map(|line| format!("{line}\n"));
    from_the_end(folder, find)?.ok_or_else(|| ReadError::NoLine(number, folder.to_owned()))
}

pub(crate) fn before_mark(folder: &Path, mark: MarkNumber, time: Before) -> Result<Found, ReadError> {
    let find = |text: &str, whole| find_mark(text, whole, mark, time);
    from_the_end(folder, find)?.ok_or_else(|| {
        let MarkNumber(number) = mark;
        ReadError::NoMark { mark: number, folder: folder.to_owned(), others: others_with(folder, mark) }
    })
}

/// Other recordings that have this mark too: the wanted one may not be the newest.
fn others_with(folder: &Path, mark: MarkNumber) -> String {
    let all = folder.parent().map_or_else(|| Ok(Vec::new()), all_in).unwrap_or_else(|_: ReadError| Vec::new());
    let others: Vec<String> = all
        .iter()
        .rev()
        .filter(|other| *other != folder && other.join(mark.folder()).is_dir())
        .take(3)
        .map(|other| format!("\n  --recording {}", other.display()))
        .collect();
    if others.is_empty() { String::new() } else { format!(". Older recordings with such an event:{}", others.concat()) }
}

/// Gives `find` the last whole lines, and more of them for as long as it finds nothing.
/// It also learns whether that was the whole recording.
fn from_the_end<T>(folder: &Path, find: impl Fn(&str, bool) -> Option<T>) -> Result<Option<T>, ReadError> {
    let path = folder.join(log::FILE);
    let read = || -> io::Result<Option<T>> {
        let mut file = File::open(&path)?;
        let length = file.metadata()?.len();
        let mut piece = FIRST_PIECE;
        loop {
            let start = length.saturating_sub(piece);
            let _ = file.seek(SeekFrom::Start(start))?;
            let mut bytes = Vec::new();
            let _ = Read::by_ref(&mut file).take(piece).read_to_end(&mut bytes)?;
            // The first line may have been cut here, and the last one by a crash.
            let first = if start == 0 { Some(0) } else { bytes.iter().position(|byte| *byte == b'\n') };
            let last = bytes.iter().rposition(|byte| *byte == b'\n');
            let lines = first.zip(last).and_then(|(first, last)| bytes.get(first..last)).unwrap_or_default();
            let text = str::from_utf8(lines).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            let found = find(text, start == 0);
            if found.is_some() || start == 0 {
                return Ok(found);
            }
            piece = piece.saturating_mul(8);
        }
    };
    read().map_err(|error| ReadError::Unreadable(path.clone(), error))
}

/// `None` as well if the time before the mark, or the address of its page, may begin before this text.
fn find_mark(text: &str, whole: bool, mark: MarkNumber, time: Before) -> Option<Found> {
    let MarkNumber(number) = mark;
    // Only to skip lines fast. What a line says is read from its type.
    let hint = format!("\"mark\":{number}");
    let (start, line) = text.rmatch_indices(&hint).find_map(|(place, _)| {
        let start = text.get(..place)?.rfind('\n').map_or(0, |end| end.saturating_add(1));
        let line = parse_line(text.get(start..)?.lines().next()?).into_iter().next()?;
        matches!(line.event, Event::Mark { mark, .. } if mark == MarkNumber(number)).then_some((start, line))
    })?;
    let Event::Mark { place, .. } = line.event else { return None };
    let Millis(now) = line.at;
    let mut found = Found {
        at: line.at,
        place,
        tab: line.tab,
        address: None,
        description: None,
        parts: BTreeMap::new(),
        dropped: None,
        before: Vec::new(),
        unreadable: 0,
    };

    let Before(time) = time;
    let mut covered = whole;
    let (earlier, later) = text.split_at_checked(start)?;
    for line in earlier.lines().rev() {
        match parse_line(line) {
            Ok(Line { at: Millis(at), .. }) if at < now - time - LATEST => {
                covered = true;
                break;
            }
            Ok(line) => found.before.push(line),
            Err(_) => found.unreadable = found.unreadable.saturating_add(1),
        }
    }
    // The mark itself is the first.
    let later = later.lines().skip(1);
    for line in later.flat_map(parse_line).take_while(|line| line.at <= Millis(now + LATEST)) {
        found.before.push(line);
    }
    found.before.retain(|line| (now - time..=now).contains(&line.at.0));
    found.before.sort_by(|one, other| one.at.0.total_cmp(&other.at.0).then(one.id.cmp(&other.id)));

    for line in text.get(start..)?.lines().filter(|line| line.contains(&hint)) {
        let Ok(line) = parse_line(line) else {
            found.unreadable = found.unreadable.saturating_add(1);
            continue;
        };
        if let Event::Described { mark: of, text } = line.event {
            found.description = (of == mark).then_some(text).or(found.description);
        } else if let Event::Evidence { mark: of, parts } = line.event {
            found.parts = if of == mark { parts } else { found.parts };
        } else if let Event::MarkDropped { mark: of, because } = line.event {
            found.dropped = (of == mark).then_some(because).or(found.dropped);
        }
    }
    let addresses = earlier.lines().rev().filter(|line| line.contains("\"kind\":\"address\"")).flat_map(parse_line);
    found.address = addresses
        .filter(|line| line.tab == found.tab)
        .find_map(|line| if let Event::Address { address } = line.event { Some(address) } else { None });
    (covered && (whole || found.address.is_some())).then_some(found)
}
