//! What the user did, in few words: many recorded lines become one step.

use crate::page_messages::{Element, Input, Key, Words};
use std::fmt;

/// Longest piece of a text or address, in characters.
pub(crate) const LONG: usize = 300;
pub(crate) const NAME: usize = 40;
/// A press that ends this near is a click, in pixels.
const NEAR: f64 = 3.0;

/// One thing that happened. Many recorded lines can tell of the same thing.
#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Mouse { from: Spot, to: Spot },
    Wheel,
    Scroll { what: Control, from: Spot, to: Spot },
    Press { what: Control, at: Spot, button: i8 },
    Click { what: Control, at: Spot, button: i8 },
    Release { what: Control, at: Spot, button: i8 },
    Typed { what: Control, text: String },
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot(f64, f64);

impl fmt::Display for Spot {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{:.0},{:.0}", self.0, self.1)
    }
}

impl Step {
    /// Takes `next` in if it goes on with the same thing. Otherwise gives it back.
    pub(crate) fn join(&mut self, next: Self) -> Option<Self> {
        match (&mut *self, next) {
            (Self::Mouse { to, .. }, Self::Mouse { to: end, .. }) => *to = end,
            (Self::Wheel | Self::Scroll { .. }, Self::Wheel) => {}
            (Self::Wheel, next @ Self::Scroll { .. }) => *self = next,
            (Self::Scroll { what, to, .. }, Self::Scroll { what: same, to: end, .. }) if *what == same => *to = end,
            (Self::Typed { what, text }, Self::Typed { what: same, text: more }) if *what == same => {
                text.push_str(&more);
            }
            (Self::Press { what, at, button }, Self::Release { what: same, at: end, button: other })
                if *what == same && *button == other && (at.0 - end.0).abs() < NEAR && (at.1 - end.1).abs() < NEAR =>
            {
                *self = Self::Click { what: same, at: *at, button: other };
            }
            (_, next) => return Some(next),
        }
        None
    }
}

impl fmt::Display for Step {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mouse { from, to: end } => write!(to, "mouse {from} to {end}"),
            Self::Wheel => write!(to, "wheel"),
            Self::Scroll { what, from, to: end } if from == end => write!(to, "scroll {what} to {end}"),
            Self::Scroll { what, from, to: end } => write!(to, "scroll {what} {from} to {end}"),
            Self::Press { what, at, button } => write!(to, "{}press {at} {what}", side(*button)),
            Self::Click { what, at, button } => write!(to, "{}click {at} {what}", side(*button)),
            Self::Release { what, at, button } => write!(to, "{}release {at} {what}", side(*button)),
            Self::Typed { what, text } => write!(to, "type \"{text}\" in {what}"),
            Self::Other(text) => to.write_str(text),
        }
    }
}

/// Two controls can have the same name, but never the same path at the same time.
#[derive(Debug, PartialEq)]
pub(crate) struct Control {
    path: String,
    name: String,
}

impl fmt::Display for Control {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(&self.name)
    }
}

/// What a recorded line becomes.
pub(crate) enum Becomes {
    Step(Step),
    /// Part of the line of its request.
    Told,
    /// Only counted.
    LeftOut(String),
}

pub(crate) fn step_of(input: &Input) -> Becomes {
    let step = match input {
        Input::PointerMove { x, y } => Step::Mouse { from: Spot(*x, *y), to: Spot(*x, *y) },
        Input::PointerDown { x, y, element, button, .. } => {
            Step::Press { what: label(element), at: Spot(*x, *y), button: *button }
        }
        Input::PointerUp { x, y, element, button, .. } => {
            Step::Release { what: label(element), at: Spot(*x, *y), button: *button }
        }
        Input::PointerCancel { .. } => Step::Other("press ended by the browser".to_owned()),
        Input::Wheel { .. } => Step::Wheel,
        Input::Scroll { left, top, element } => {
            Step::Scroll { what: label(element), from: Spot(*left, *top), to: Spot(*left, *top) }
        }
        Input::KeyDown { key, held, repeat, element } => {
            let what = label(element);
            let with = held.0.iter().fold(String::new(), |with, key| format!("{with}{key:?}+"));
            match key {
                // Some laptops send `WakeUp` for their Fn key, about 25 times a second.
                Key::Named { name, .. } if matches!(name.as_str(), "Shift" | "WakeUp") => {
                    return Becomes::LeftOut(format!("presses of {name}"));
                }
                Key::Named { name: key, .. } | Key::Text { text: key, .. } if *repeat => {
                    Step::Other(format!("hold {with}{key} in {what}"))
                }
                Key::Named { name, .. } if with == format!("{name}+") => Step::Other(format!("key {name} in {what}")),
                Key::Named { name, .. } => Step::Other(format!("key {with}{name} in {what}")),
                Key::Text { text, .. } if with.is_empty() || with == "Shift+" => {
                    Step::Typed { what, text: text.clone() }
                }
                Key::Text { text, .. } => Step::Other(format!("key {with}{text} in {what}")),
                Key::Character {} => Step::Other(format!("type something that was not recorded in {what}")),
                Key::Secret {} => Step::Other(format!("type a secret in {what}")),
            }
        }
        Input::KeyUp { .. } => return Becomes::LeftOut("key releases".to_owned()),
        Input::Paste { text, element } => Step::Other(format!("paste {} in {}", words(text), label(element))),
        Input::Size { width, height, scale } => Step::Other(format!("window is {width}x{height}, scale {scale}")),
    };
    Becomes::Step(step)
}

/// The app's own name for a control, or what a user would call it.
pub(crate) fn label(element: &Element) -> Control {
    let own = element.id.as_ref().map(|id| shortened(id, NAME));
    let name = match &element.name {
        Words::Recorded { text } if !text.is_empty() => {
            format!("{} {}", own.as_ref().unwrap_or(&element.role), quoted(text, NAME))
        }
        Words::Recorded { .. } | Words::LeftOut {} => {
            own.unwrap_or_else(|| format!("{} {}", element.role, element.path))
        }
    };
    Control { path: element.path.clone(), name }
}

const fn side(button: i8) -> &'static str {
    match button {
        0 => "",
        1 => "middle ",
        2 => "right ",
        _ => "side ",
    }
}

pub(crate) fn words(words: &Words) -> String {
    match words {
        Words::Recorded { text } => quoted(text, LONG),
        Words::LeftOut {} => "(left out)".to_owned(),
    }
}

pub(crate) fn quoted(text: &str, longest: usize) -> String {
    format!("\"{}\"", shortened(text, longest).replace('\\', r"\\").replace('"', "\\\""))
}

pub(crate) fn shortened(text: &str, longest: usize) -> String {
    text.char_indices()
        .nth(longest)
        .map_or_else(|| text.to_owned(), |(end, _)| format!("{}…", text.get(..end).unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::{Becomes, Step, step_of};
    use crate::page_messages::parse_line;
    use crate::reading::Event;

    /// The steps of these inputs. `#a` is a control with the name `a`.
    fn steps(inputs: &[&str]) -> Vec<String> {
        let mut steps: Vec<Step> = Vec::new();
        for input in inputs {
            let element = |id| {
                format!(r#""element":{{"id":"{id}","role":"","name":{{"is":"left-out"}},"path":"{id}","bounds":null}}"#)
            };
            let input = input.replace("#a", &element("a")).replace("#b", &element("b"));
            let line = parse_line(&format!(r#"{{"id":1,"at":1,"event":{{"kind":"input","input":{input}}}}}"#)).unwrap();
            let Event::Input(input) = line.event else { panic!("{input}") };
            let Becomes::Step(next) = step_of(&input) else { continue };
            let rest = if let Some(last) = steps.last_mut() { last.join(next) } else { Some(next) };
            steps.extend(rest);
        }
        steps.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn only_what_goes_on_with_the_same_thing_becomes_one_step() {
        let key = |text: &str, held: &str| {
            format!(r#""key-down","key":{{"is":"text","text":"{text}","code":""}},"held":[{held}],#a"#)
        };
        let [small, big, all] = [key("a", ""), key("B", r#""shift""#), key("a", r#""control""#)];
        let same_name = r#""element":{"id":"a","role":"","name":{"is":"left-out"},"path":"elsewhere","bounds":null}"#;
        let said = steps(&[
            r#""pointer-move","x":1,"y":1"#,
            r#""pointer-move","x":5,"y":6"#,
            r#""pointer-down","x":5,"y":6,"button":0,"pointer":"mouse",#a"#,
            r#""pointer-up","x":6,"y":6,"button":0,"pointer":"mouse",#a"#,
            r#""pointer-down","x":5,"y":6,"button":2,"pointer":"mouse",#a"#,
            r#""pointer-up","x":6,"y":6,"button":2,"pointer":"mouse",#a"#,
            r#""pointer-down","x":5,"y":6,"button":0,"pointer":"mouse",#a"#,
            r#""pointer-move","x":90,"y":6"#,
            r#""pointer-up","x":90,"y":6,"button":0,"pointer":"mouse",#b"#,
            &small,
            &big,
            &small.replace("#a", same_name),
            &small.replace("#a", r#""repeat":true,#a"#),
            r#""key-down","key":{"is":"named","name":"WakeUp","code":""},"held":[],#a"#,
            r#""key-down","key":{"is":"secret"},"held":[],#a"#,
            &all,
            r#""wheel","x":1,"y":1,"right":0,"down":9,"held":[]"#,
            r#""scroll","left":0,"top":10,#a"#,
            r#""wheel","x":1,"y":1,"right":0,"down":9,"held":[]"#,
            r#""scroll","left":0,"top":30,#a"#,
            r#""scroll","left":0,"top":5,#b"#,
        ]);
        let expected = [
            "mouse 1,1 to 5,6",
            "click 5,6 a",
            "right click 5,6 a",
            "press 5,6 a",
            "mouse 90,6 to 90,6",
            "release 90,6 b",
            "type \"aB\" in a",
            "type \"a\" in a",
            "hold a in a",
            "type a secret in a",
            "key Control+a in a",
            "scroll a 0,10 to 0,30",
            "scroll b to 0,5",
        ];
        assert_eq!(said, expected);
    }
}
