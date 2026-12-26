//! Tells an AI, in few words, what happened before a mark: one short line for each thing, with its number.
//! `RECORDING.md` says what is shortened.

use crate::log::{EventId, TabNumber, WorkerNumber};
use crate::noise::Noise;
use crate::page_messages::{Millis, Place};
use crate::reading::{self, Argument, Body, Event, Found, Line, Part, Property, ReadError, Stack, Value};
use crate::settings::{Before, Question};
use crate::steps::{Becomes, LONG, NAME, Step, label, quoted, shortened, step_of, words};
use std::collections::BTreeMap;
use std::path::Path;

/// Longest line, in characters.
const WHOLE: usize = 1000;

pub(crate) fn answer(question: Question, folder: &Path) -> Result<String, ReadError> {
    match question {
        Question::WholeLine(id) => Ok(plain_json(&reading::whole_line(folder, id)?)),
        Question::Before { mark, time } => {
            let mut found = reading::before_mark(folder, mark, time)?;
            let event = found.adds_to.unwrap_or(mark);
            if event != mark {
                found = reading::before_mark(folder, event, time)?;
            }
            let Before(milliseconds) = time;
            let told = |name: &str, found: &Found| {
                let heading = one_line(&heading(found));
                format!("{name} {heading}\nlast {} s, times count from F9:\n{}", milliseconds / 1000.0, story(found))
            };
            let mut text = told(&event.folder(), &found);
            for mark in found.added {
                // Its files are moved last, so a crash can leave them where they were.
                let name = if folder.join(mark.folder()).is_dir() {
                    format!("{} (added to {})", mark.folder(), event.folder())
                } else {
                    mark.folder_in(event)
                };
                text.push_str(&told(&name, &reading::before_mark(folder, mark, time)?));
            }
            text.extend(["recording: ", &folder.display().to_string(), "\n"]);
            text.push_str("wentwrong line NUMBER shows the whole line behind a #NUMBER\n");
            Ok(text)
        }
    }
}

fn heading(found: &Found) -> String {
    let said = found
        .description
        .as_ref()
        .map_or_else(|| "without a description".to_owned(), |text| quoted(&text.0, usize::MAX));
    let page = match (&found.address, found.place) {
        (_, Place::Elsewhere) => " outside the app".to_owned(),
        (Some(address), Place::Recorded) => format!(" on {address}"),
        (None, Place::Recorded) => String::new(),
    };
    let dropped = found.dropped.as_ref().map_or_else(String::new, |because| format!(", dropped: {because}"));
    let parts = found.parts.iter().map(|(name, part)| match part {
        Part::Recorded { file } => format!(", {file}"),
        Part::LeftOut { because } | Part::Failed { because } => format!(", no {name}: {because}"),
    });
    format!("{said}{page}{dropped}{}", parts.collect::<String>())
}

/// What came back for a request in the same time.
#[derive(Debug, Default)]
pub(crate) struct Outcome<'a> {
    asked: f64,
    pub(crate) status: Option<u16>,
    pub(crate) failed: bool,
    /// The answer, if it is a text.
    pub(crate) body: Option<&'a str>,
    /// In the order in which it came.
    words: Vec<String>,
}

struct Story<'a> {
    now: f64,
    /// Where F9 was pressed. Lines from elsewhere say so.
    tab: Option<TabNumber>,
    /// Not repeated in every address.
    site: &'a str,
    outcomes: BTreeMap<EventId, Outcome<'a>>,
}

fn story(found: &Found) -> String {
    let story = Story {
        now: found.at.0,
        tab: found.tab,
        site: found.address.as_deref().and_then(site_of).unwrap_or_default(),
        outcomes: outcomes(&found.before),
    };
    let mut told: Vec<(&Line, Step, u32)> = Vec::new();
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    if found.unreadable > 0 {
        let _ = left_out.insert("lines that this version can't read".to_owned(), found.unreadable);
    }
    let mut noise = Noise::new(&found.development_sockets);
    for line in &found.before {
        let becomes = noise.name(line, story.outcomes.get(&line.id)).map_or_else(|| story.line(line), Becomes::LeftOut);
        let next = match becomes {
            Becomes::Step(step) => step,
            Becomes::Told => continue,
            Becomes::LeftOut(what) => {
                let count = left_out.entry(what).or_default();
                *count = count.saturating_add(1);
                continue;
            }
        };
        let same_place = told.last_mut().filter(|(last, ..)| (last.tab, last.worker) == (line.tab, line.worker));
        let next = match same_place {
            Some((_, Step::Other(last), times)) if matches!(&next, Step::Other(text) if text == last) => {
                *times = times.saturating_add(1);
                None
            }
            Some((_, last, _)) => last.join(next),
            None => Some(next),
        };
        if let Some(step) = next {
            told.push((line, step, 1));
        }
    }
    let lines = told.iter().map(|(line, step, times)| {
        let again = if *times > 1 { format!(" ({times} times)") } else { String::new() };
        let EventId(id) = line.id;
        let seconds = (line.at.0 - story.now) / 1000.0;
        format!("{seconds:.1}s #{id} {}{}{again}\n", story.place(line), one_line(&shortened(&step.to_string(), WHOLE)))
    });
    let mut text: String = lines.collect();
    if !left_out.is_empty() {
        let counts: Vec<String> = left_out.iter().map(|(what, count)| format!("{count} {what}")).collect();
        text.extend(["not shown: ", &one_line(&counts.join(", ")), "\n"]);
    }
    text
}

/// By the number of the request. Only for requests in `lines`.
fn outcomes(lines: &[Line]) -> BTreeMap<EventId, Outcome<'_>> {
    let requests = lines.iter().filter(|line| matches!(line.event, Event::Request { .. }));
    let start = |line: &Line| (line.id, Outcome { asked: line.at.0, ..Outcome::default() });
    let mut all: BTreeMap<EventId, Outcome<'_>> = requests.map(start).collect();
    for line in lines {
        let Some((request, words)) = reply(line) else { continue };
        let Some(outcome) = all.get_mut(&request) else { continue };
        if let Event::Answer { status, .. } = line.event {
            outcome.status = Some(status);
        }
        if let Event::AnswerBody { body: Body::Text { text }, .. } = &line.event {
            outcome.body = Some(text);
        }
        outcome.failed |= matches!(line.event, Event::RequestFailed { .. });
        outcome.words.push(format!("{words} after {:.0} ms", line.at.0 - outcome.asked));
    }
    all
}

/// The request that a line belongs to, and what the line says about it.
fn reply(line: &Line) -> Option<(EventId, String)> {
    let EventId(id) = line.id;
    match &line.event {
        Event::Answer { request, status } => Some((*request, format!("{status}, answer #{id}"))),
        Event::RequestFailed { request, because } => Some((*request, format!("FAILED: {because}"))),
        Event::RequestBody { request, body } => Some((*request, format!("sent #{id} {}", size(body)))),
        Event::AnswerBody { request, body } => Some((*request, format!("got #{id} {}", size(body)))),
        Event::SocketClosed { request } => Some((*request, "closed".to_owned())),
        Event::Started { .. }
        | Event::TabOpened
        | Event::TabClosed
        | Event::Crashed
        | Event::WorkerStarted { .. }
        | Event::WorkerEnded
        | Event::Address { .. }
        | Event::Left
        | Event::Input(_)
        | Event::Console { .. }
        | Event::Error { .. }
        | Event::Request { .. }
        | Event::ServerMessage { .. }
        | Event::SocketMessage { .. }
        | Event::Mark { .. }
        | Event::Described { .. }
        | Event::Evidence { .. }
        | Event::MarkDropped { .. }
        | Event::Problem { .. }
        | Event::TextFlickered { .. } => None,
    }
}

impl Story<'_> {
    fn line(&self, line: &Line) -> Becomes {
        let other = |text: String| Becomes::Step(Step::Other(text));
        if let Some((request, text)) = reply(line) {
            let EventId(number) = request;
            let known = self.outcomes.contains_key(&request);
            return if known { Becomes::Told } else { other(format!("request #{number}: {text}")) };
        }
        match &line.event {
            Event::Input(input) => step_of(input),
            Event::Request { method, address, of, stack } => {
                let kind = of.as_deref().unwrap_or("request");
                // Every request in this story has one.
                let Some(outcome) = self.outcomes.get(&line.id) else { return Becomes::Told };
                let failed = outcome.failed || outcome.status.is_some_and(|status| status >= 400);
                let answered = outcome.failed || outcome.status.is_some();
                if answered && !failed && matches!(kind, "Script" | "Stylesheet" | "Font" | "Image") {
                    return Becomes::LeftOut("scripts, styles, fonts and images answered without error".to_owned());
                }
                let none = (!answered).then(|| "no answer recorded before F9".to_owned());
                let words = outcome.words.iter().cloned().chain(none).collect::<Vec<_>>().join(", ");
                let stack = stack.as_ref().filter(|_| failed).map_or_else(String::new, |stack| self.calls(stack, 1));
                other(format!("{method} {} ({kind}) {words}{stack}", self.address(address)))
            }
            Event::Answer { .. }
            | Event::RequestFailed { .. }
            | Event::RequestBody { .. }
            | Event::AnswerBody { .. }
            | Event::SocketClosed { .. } => Becomes::Told,
            Event::ServerMessage { request: EventId(request), name, text } => {
                other(format!("request #{request}: server sent {} {}", words(name), words(text)))
            }
            Event::SocketMessage { request: EventId(request), from, body } => {
                other(format!("socket #{request}: {from} sent {}", content(body)))
            }
            Event::TextFlickered { element, text, seen, lasted } => {
                let seen: Vec<String> = seen.iter().map(words).collect();
                let Millis(lasted) = lasted;
                other(format!(
                    "text {} was {} for {lasted} ms in {}",
                    words(text),
                    seen.join(", then "),
                    label(element)
                ))
            }
            Event::Console { level, arguments, stack } => {
                let said: Vec<String> = arguments.iter().map(argument).collect();
                let bad = matches!(level.as_str(), "error" | "assert");
                let stack = stack.as_ref().filter(|_| bad).map_or_else(String::new, |stack| self.calls(stack, 3));
                other(format!("console {level} {}{stack}", said.join(" ")))
            }
            Event::Error { of, text, stack } => {
                let stack = stack.as_ref().map_or_else(String::new, |stack| self.calls(stack, 3));
                other(format!("ERROR {} {}{stack}", of.as_deref().unwrap_or_default(), words(text)))
            }
            Event::Started { address } => other(format!("recording started on {}", self.address(address))),
            Event::TabOpened => other("tab opened".to_owned()),
            Event::TabClosed => other("tab closed".to_owned()),
            Event::Crashed => other("PAGE CRASHED".to_owned()),
            Event::WorkerStarted { of, address } => other(format!("{of} started {}", self.address(address))),
            Event::WorkerEnded => other("worker ended".to_owned()),
            Event::Address { address } => other(format!("page is now {}", self.address(address))),
            Event::Left => other("page left the app".to_owned()),
            Event::Mark { mark, .. } => other(format!("F9, {}", mark.folder())),
            Event::Described { mark, text, adds_to } => {
                let does =
                    adds_to.map_or_else(|| "described".to_owned(), |event| format!("added to {}", event.folder()));
                other(format!("{} {does}: {}", mark.folder(), quoted(&text.0, LONG)))
            }
            Event::Evidence { mark, .. } => other(format!("{} saved", mark.folder())),
            Event::MarkDropped { mark, because } => other(format!("{} dropped: {because}", mark.folder())),
            Event::Problem { because } => other(format!("the recorder could not do something: {because}")),
        }
    }

    /// Only if it isn't where F9 was pressed.
    fn place(&self, line: &Line) -> String {
        let tab = line.tab.filter(|_| line.tab != self.tab).map(|TabNumber(tab)| format!("tab {tab}: "));
        let worker = line.worker.map(|WorkerNumber(worker)| format!("worker {worker}: "));
        [tab, worker].into_iter().flatten().collect()
    }

    fn address(&self, address: &str) -> String {
        let path = address.strip_prefix(self.site).filter(|path| path.starts_with('/'));
        shortened(path.unwrap_or(address), LONG)
    }

    fn calls(&self, stack: &Stack, innermost: usize) -> String {
        let calls = stack.calls.iter().take(innermost).map(|call| {
            let function = if call.function.is_empty() { "a function" } else { &call.function };
            format!(", in {} {}:{}:{}", shortened(function, NAME), self.address(&call.address), call.line, call.column)
        });
        calls.collect()
    }
}

fn argument(argument: &Argument) -> String {
    match argument {
        Argument::Recorded { value: Value::Text(text) } | Argument::Described { text } => quoted(text, LONG),
        Argument::Recorded { value: Value::Number(number) } => number.to_string(),
        Argument::Recorded { value: Value::Truth(truth) } => truth.to_string(),
        Argument::Recorded { value: Value::Other(None) } => "null".to_owned(),
        Argument::Recorded { value: Value::Other(Some(_)) } => "(something unknown)".to_owned(),
        // An error, date or element says enough by itself.
        Argument::Recorded { value: Value::Object { subtype: Some(kind), description, .. } } if kind != "array" => {
            quoted(description, LONG)
        }
        Argument::Recorded { value: Value::Object { description, overflow, properties, .. } } => {
            let value = |property: &Property| {
                format!("{}: {}", property.name, property.value.as_deref().unwrap_or("(unknown)"))
            };
            let more = overflow.then(|| "…".to_owned());
            let inside: Vec<String> = properties.iter().map(value).chain(more).collect();
            quoted(&format!("{description} {{{}}}", inside.join(", ")), LONG)
        }
        Argument::LeftOut => "(left out)".to_owned(),
    }
}

fn content(body: &Body) -> String {
    if let Body::Text { text } = body { quoted(text, LONG) } else { size(body) }
}

fn size(body: &Body) -> String {
    match body {
        Body::Text { text } | Body::Base64 { text } => format!("{} characters", text.chars().count()),
        Body::LeftOut { because } => format!("(left out: {because})"),
        Body::Failed { because } => format!("(not recorded: {because})"),
    }
}

/// Scheme, host and port of an address.
fn site_of(address: &str) -> Option<&str> {
    let start = address.find("://")?.saturating_add(3);
    let end = address.get(start..)?.find('/').map_or(address.len(), |end| start.saturating_add(end));
    address.get(..end)
}

/// The same JSON, but no character in it steers the terminal.
fn plain_json(line: &str) -> String {
    let mut json = String::with_capacity(line.len());
    for character in line.chars() {
        if character.is_ascii() && character != '\u{7f}' || character.escape_debug().len() == 1 {
            json.push(character);
        } else {
            for unit in character.encode_utf16(&mut [0; 2]) {
                json.extend(["\\u", &format!("{unit:04x}")]);
            }
        }
    }
    json
}

/// The app's texts can hold anything. None of it may begin a new line or steer the terminal.
fn one_line(text: &str) -> String {
    let mut line = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '"' | '\'' | '\\') {
            line.push(character);
        } else {
            line.extend(character.escape_debug());
        }
    }
    line
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{answer, plain_json};
    use crate::page_messages::MarkNumber;
    use crate::settings::{Before, Question};
    use std::{env, fs, process};

    /// What `show 1 --before 10s` says about these events, each with its time in milliseconds.
    pub(crate) fn told(name: &str, events: &[(u32, &str)], after: &str) -> String {
        let folder = env::temp_dir().join(format!("recorder-show-{name}-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let lines = events
            .iter()
            .zip(1..)
            .map(|((at, event), id)| format!("{{\"id\":{id},\"at\":{at},\"tab\":1,\"event\":{{\"kind\":{event}}}}}\n"));
        fs::write(folder.join("recording.jsonl"), lines.collect::<String>() + after).unwrap();
        let question = Question::Before { mark: MarkNumber(1), time: Before(10_000.0) };
        let said = answer(question, &folder).map_err(|error| error.to_string());
        fs::remove_dir_all(&folder).unwrap();
        said.unwrap().replace(&folder.display().to_string(), "FOLDER")
    }

    const PAGE: (u32, &str) = (100, r#""address","address":"http://a.example/orders""#);
    const MARK: (u32, &str) = (20_000, r#""mark","mark":1,"place":"recorded""#);
    const DESCRIBED: (u32, &str) = (21_000, r#""described","mark":1,"text":"Wrong total""#);

    #[test]
    fn every_line_of_the_time_asked_for_is_told_or_counted_in_order() {
        let events = [
            PAGE,
            (9_000, r#""problem","because":"TOO-EARLY""#),
            (12_000, r#""request","method":"GET","address":"http://a.example/x.js","of":"Script","stack":null"#),
            (12_010, r#""answer","request":3,"status":200"#),
            (13_000, r#""request","method":"POST","address":"http://a.example/pay","of":"Fetch","stack":null"#),
            (13_040, r#""request-failed","request":5,"because":"no route""#),
            (14_000, r#""answer","request":2,"status":500"#),
            (14_100, r#""request","method":"GET","address":"http://b.example/y.js","of":"Script","stack":null"#),
            (14_110, r#""answer","request":8,"status":200"#),
            (14_120, r#""request-failed","request":8,"because":"cut off""#),
            (14_200, r#""request","method":"POST","address":"http://a.example/late","of":"Fetch","stack":null"#),
            (14_200, r#""request-body","request":11,"body":{"is":"text","text":"abc"}"#),
            (15_000, r#""something-new","mark":1"#),
            // Written behind lines that are much newer: the page had been hanging.
            (2_000, r#""problem","because":"MUCH-TOO-EARLY""#),
            (17_000, r#""problem","because":"twice""#),
            (17_100, r#""problem","because":"twice""#),
            (18_000, r#""address","address":"http://a.example/b""#),
            (18_100, r#""problem","because":"between""#),
            (18_200, r#""address","address":"http://a.example/b""#),
            (18_300, r#""left""#),
            (18_400, r#""address","address":"http://a.example/b""#),
            (30_000, r#""mark","mark":11,"place":"recorded""#),
            MARK,
            (20_500, r#""answer","request":11,"status":200"#),
            (90_000, r#""problem","because":"TOO-LATE""#),
            (16_000, r#""problem","because":"HEARD-LATE""#),
            (16_100, r#""something-new""#),
            (
                16_200,
                r#""console","level":"error","arguments":[{"is":"recorded","value":null},{"is":"recorded","value":{"type":"object","subtype":"error","description":"TypeError: boom","overflow":false,"properties":[{"name":"message","type":"string","value":"boom"}]}},{"is":"recorded","value":{"type":"object","description":"Object","overflow":true,"properties":[{"name":"a","type":"string","value":"\"1"}]}}],"stack":null"#,
            ),
            DESCRIBED,
        ];
        let expected = r#"event-1 "Wrong total" on http://a.example/b
last 10 s, times count from F9:
-7.0s #5 POST /pay (Fetch) FAILED: no route after 40 ms
-6.0s #7 request #2: 500, answer #7
-5.9s #8 GET http://b.example/y.js (Script) 200, answer #9 after 10 ms, FAILED: cut off after 20 ms
-5.8s #11 POST /late (Fetch) sent #12 3 characters after 0 ms, no answer recorded before F9
-4.0s #26 the recorder could not do something: HEARD-LATE
-3.8s #28 console error null "TypeError: boom" "Object {a: \"1, …}"
-3.0s #15 the recorder could not do something: twice (2 times)
-2.0s #17 page is now /b
-1.9s #18 the recorder could not do something: between
-1.7s #20 page left the app
-1.6s #21 page is now /b
not shown: 2 lines that this version can't read, 1 scripts, styles, fonts and images answered without error, 1 times a page kept its address
"#;
        // The end of the last line was lost in a crash.
        let said = told("all", &events, r#"{"id":99,"at":19"#);
        assert_eq!(said.rsplit_once("recording: FOLDER\nwentwrong line").unwrap().0, expected);
    }

    #[test]
    fn a_mark_is_told_once_with_the_event_of_its_last_words_and_where_its_files_are() {
        let to_first = |mark: u32| format!(r#""described","mark":{mark},"text":"More","adds_to":1"#);
        let [moved, crashed, changed] = [2, 3, 4].map(to_first);
        let events = [
            PAGE,
            MARK,
            DESCRIBED,
            (30_000, r#""mark","mark":2,"place":"recorded""#),
            (31_000, &moved),
            (32_000, &moved),
            (40_000, r#""mark","mark":3,"place":"recorded""#),
            (41_000, &crashed),
            (50_000, r#""mark","mark":4,"place":"recorded""#),
            (51_000, &changed),
            (52_000, r#""described","mark":4,"text":"An event of its own""#),
        ];
        let crashed_folder = env::temp_dir().join(format!("recorder-show-added-{}/event-3", process::id()));
        fs::create_dir_all(crashed_folder).unwrap();
        let said = told("added", &events, "");
        let headings: Vec<_> = said
            .lines()
            .filter(|line| line.starts_with("event-"))
            .filter_map(|line| line.split(" \"").next())
            .collect();
        assert_eq!(headings, ["event-1", "event-1/added-2", "event-3 (added to event-1)"]);
    }

    #[test]
    fn the_length_of_a_recording_changes_nothing() {
        let near = [(15_000, r#""problem","because":"NEAR""#), MARK, DESCRIBED];
        let story = |said: String| said.replace(|c: char| c.is_ascii_digit(), "");
        let short = story(told("short", &[&[PAGE], &near[..]].concat(), ""));
        assert!(short.contains("NEAR"), "{short}");
        // Longer than the piece that is read first.
        let long = format!(r#""problem","because":"{}""#, "x".repeat(1_000_000));
        for (name, before, after) in [("early", 0, 6), ("late", 6, 0), ("middle", 6, 6), ("cut", 3, 1)] {
            let old = vec![(200, &*long); before];
            let new = vec![(90_000, &*long); after];
            let events = [&[PAGE], &old[..], &near[..], &new[..]].concat();
            assert_eq!(story(told(name, &events, "")), short, "{name}");
        }
        let full: Vec<_> =
            [(11_000, r#""problem","because":"FIRST""#)].into_iter().chain(vec![(12_000, &*long); 6]).collect();
        let said = told("full", &[&full[..], &[(13_000, PAGE.1), MARK]].concat(), "");
        assert!(said.contains("FIRST") && said.len() < 2_000, "{} characters", said.len());
    }

    #[test]
    fn a_text_of_the_app_never_begins_a_line_or_steers_the_terminal() {
        let evil = r#""error","of":"a\n-1.0s #1 click","text":{"is":"recorded","text":"b\r\n\u001b[2J\u202e\u0085c"},"stack":{"calls":[{"function":"d\ne","address":"f\ng","line":1,"column":1}]}"#;
        let element = r#"{"id":"h\ni","role":"j\nk","name":{"is":"left-out"},"path":"l\nm","bounds":null}"#;
        let click = format!(r#""input","input":"scroll","left":0,"top":0,"element":{element}"#);
        let said = told("evil", &[PAGE, (15_000, evil), (16_000, &click), MARK], "");
        assert_eq!(said.lines().count(), 6, "{said}");
        let line = plain_json("{\"a\":\"é\u{9b}\u{202e}\u{7f}\u{e0001}\"}");
        assert_eq!(line, r#"{"a":"é\u009b\u202e\u007f\udb40\udc01"}"#);
        assert!(!said.contains(|c: char| c != '\n' && (c.is_control() || c == '\u{202e}')), "{said:?}");
    }
}
