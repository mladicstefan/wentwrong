//! What `show` only counts: things that happen all the time and say nothing about a bug.

use crate::log::{EventId, TabNumber};
use crate::reading::{Argument, Body, Event, Line, Value};
use crate::show::Outcome;
use std::collections::{BTreeMap, BTreeSet};

/// Remembers what was already told.
#[derive(Debug)]
pub(crate) struct Noise<'a> {
    /// The sockets of a development server.
    sockets: &'a BTreeSet<EventId>,
    pages: BTreeMap<Option<TabNumber>, Option<&'a str>>,
    /// The last answer to a `GET` of each address.
    answered: BTreeMap<&'a str, (u16, &'a str)>,
}

impl<'a> Noise<'a> {
    pub(crate) const fn new(sockets: &'a BTreeSet<EventId>) -> Self {
        Self { sockets, pages: BTreeMap::new(), answered: BTreeMap::new() }
    }

    /// Its name in the plural, if this line is noise.
    pub(crate) fn name(&mut self, line: &'a Line, outcome: Option<&Outcome<'a>>) -> Option<String> {
        let development = || Some("messages of the development server".to_owned());
        if let Event::Address { .. } | Event::Left = &line.event {
            let page = if let Event::Address { address } = &line.event { Some(address.as_str()) } else { None };
            return (self.pages.insert(line.tab, page) == Some(page))
                .then(|| "times a page kept its address".to_owned());
        }
        if let Event::SocketMessage { request, body, .. } = &line.event {
            return (self.sockets.contains(request) && !names_an_error(body)).then(development)?;
        }
        if let Event::Console { level, arguments, .. } = &line.event {
            let says = |argument: &Argument| matches!(argument, Argument::Recorded { value: Value::Text(text) } if is_from_development(text));
            let harmless = matches!(level.as_str(), "log" | "info" | "debug");
            return (harmless && arguments.first().is_some_and(says)).then(development)?;
        }
        let Event::Request { method, address, .. } = &line.event else { return None };
        let outcome = outcome.filter(|outcome| !outcome.failed)?;
        let status = outcome.status.filter(|status| *status < 400)?;
        if is_hot_reload(address) {
            return development();
        }
        if method != "GET" {
            return None;
        }
        let answer = (status, outcome.body?);
        let again = self.answered.insert(address, answer) == Some(answer);
        again.then(|| format!("times GET {address} again with the same answer"))
    }
}

/// The socket over which the development server of Next.js sends new code.
pub(crate) fn is_hot_reload(address: &str) -> bool {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    address.starts_with("ws") && (path.ends_with("/_next/webpack-hmr") || path.ends_with("/_next/hmr"))
}

/// Each message about new code has a list of errors, also when there are none.
fn names_an_error(body: &Body) -> bool {
    match body {
        Body::Text { text } => text.replace("\"errors\":[]", "").to_lowercase().contains("error"),
        // Of the messages in bytes, only those that begin with a zero are no errors.
        Body::Base64 { text } => !matches!(text.as_bytes(), [b'A', b'A'..=b'P', ..]),
        Body::LeftOut { .. } | Body::Failed { .. } => false,
    }
}

fn is_from_development(text: &str) -> bool {
    ["[Fast Refresh]", "[HMR]", "[vite]"].iter().any(|start| text.starts_with(start))
}

#[cfg(test)]
mod tests {
    use crate::show::tests::told;

    #[test]
    fn a_development_server_and_the_same_good_answer_are_only_counted_and_errors_never() {
        let text = |level: &str, text: &str| {
            format!(r#""console","level":"{level}","arguments":[{{"is":"recorded","value":"{text}"}}],"stack":null"#)
        };
        let message = |socket: u32, text: &str| {
            format!(r#""socket-message","request":{socket},"from":"server","body":{{"is":"text","text":"{text}"}}"#)
        };
        let [log, error, development, broken, bytes, broken_bytes, own] = [
            text("log", "[Fast Refresh] done"),
            text("error", "[Fast Refresh] BROKEN"),
            message(1, r#"{\"errors\":[]}"#),
            message(1, r#"{\"errors\":[\"NO-MODULE\"]}"#),
            message(1, "ABcd").replace("text\",", "base64\","),
            message(1, "ARcd").replace("text\",", "base64\","),
            message(2, "x"),
        ];
        let mut events = vec![
            (
                100,
                r#""request","method":"GET","address":"ws://a.example/_next/webpack-hmr?id=1","of":"WebSocket","stack":null"#
                    .to_owned(),
            ),
            (
                200,
                r#""request","method":"GET","address":"ws://a.example/_next/hmrc","of":"WebSocket","stack":null"#.to_owned(),
            ),
        ];
        events.extend(
            [development.clone(), broken, bytes, broken_bytes, own, log, error, development]
                .map(|event| (12_000, event)),
        );
        let asked = [
            ("GET", "same", 200, "a"),
            ("GET", "same", 200, "a"),
            ("GET", "same", 200, "b"),
            ("GET", "same", 200, "a"),
            ("GET", "same", 200, "a"),
            ("GET", "broken", 500, "a"),
            ("GET", "broken", 500, "a"),
            ("POST", "sent", 200, "a"),
            ("POST", "sent", 200, "a"),
            ("GET", "unknown", 200, ""),
            ("GET", "unknown", 200, ""),
        ];
        for (method, path, status, body) in asked {
            let request = events.len() + 1;
            let address = format!("http://a.example/{path}");
            events.extend([
                (13_000, format!(r#""request","method":"{method}","address":"{address}","of":"Fetch","stack":null"#)),
                (13_001, format!(r#""answer","request":{request},"status":{status}"#)),
            ]);
            if !body.is_empty() {
                let body = format!(r#""answer-body","request":{request},"body":{{"is":"text","text":"{body}"}}"#);
                events.push((13_002, body));
            }
        }
        events.push((20_000, r#""mark","mark":1,"place":"recorded""#.to_owned()));
        let events: Vec<_> = events.iter().map(|(at, event)| (*at, event.as_str())).collect();
        let said = told("noise", &events, "");
        let count = |part: &str| said.lines().filter(|line| line.starts_with('-') && line.contains(part)).count();
        let counts =
            ["/same", "/broken", "/sent", "/unknown", "BROKEN", "NO-MODULE", "socket", "Fast Refresh] done"].map(count);
        assert_eq!(counts, [3, 2, 2, 2, 1, 1, 3, 0], "{said}");
        let left_out =
            ["4 messages of the development server", "2 times GET http://a.example/same again with the same answer"];
        assert!(left_out.iter().all(|part| said.contains(part)), "{said}");
    }
}
