//! The messages between the page script and this program. This is their only definition:
//! `page/src/generated.ts` is written from it, and a test fails when the two differ.

use crate::address::Origin;
use crate::reading::Line;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What the page script needs to know before it starts.
#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageSettings {
    /// The page script records nothing anywhere else.
    pub(crate) origin: Origin,
    pub(crate) words: WordsAre,
    /// The attribute with the app's own name for a control, such as `data-feature`.
    pub(crate) name_attribute: AttributeName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WordsAre {
    Recorded,
    LeftOut,
}

/// An attribute name that is safe inside a CSS selector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(try_from = "String")]
pub(crate) struct AttributeName(String);

impl Default for AttributeName {
    fn default() -> Self {
        Self("data-feature".to_owned())
    }
}

impl TryFrom<String> for AttributeName {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(allowed) {
            return Ok(Self(name));
        }
        Err(format!("{name:?} has something other than small letters, digits and dashes"))
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum ToPage {
    OpenPopup {
        mark: MarkNumber,
        place: Place,
        words: WordsAre,
        /// What the user can add to instead. The newest is first.
        events: Vec<SavedEvent>,
    },
    Saved {
        folder: String,
    },
    NotSaved {
        because: String,
    },
    /// To the frame where F9 was pressed, if the popup was in another one: the app gets its keys back.
    PopupClosed {},
}

/// An event with its words, as the popup lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct SavedEvent {
    pub(crate) mark: MarkNumber,
    /// When F9 was pressed.
    pub(crate) at: Millis,
    /// Its beginning is enough to recognise it.
    pub(crate) text: String,
}

/// Whether the open page belongs to the recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    Recorded,
    Elsewhere,
}

/// The first press of F9 in a recording is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct MarkNumber(pub(crate) u32);

impl MarkNumber {
    /// Where a recording keeps what was saved with it.
    pub(crate) fn folder(self) -> String {
        format!("event-{}", self.0)
    }

    /// The same, if it was added to an earlier event.
    pub(crate) fn folder_in(self, event: Self) -> String {
        format!("{}/added-{}", event.folder(), self.0)
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum FromPage {
    Inputs {
        inputs: Vec<TimedInput>,
    },
    MarkAsked {
        at: Millis,
        secrets: Secrets,
    },
    Described {
        text: Description,
        /// An earlier event of this recording. `None` makes a new one.
        adds_to: Option<MarkNumber>,
    },
    Cancelled {},
    /// A text of the page changed and was back a moment later.
    TextFlickered {
        at: Millis,
        element: Element,
        text: Words,
        seen: Vec<Words>,
        lasted: Millis,
    },
    /// Something was typed in a secret field of any page. It is only kept in memory.
    SecretTyped {
        field: FieldNumber,
        by: TypedBy,
        text: TypedText,
    },
    /// The same in a field that no script can read.
    SecretUnseen {},
    /// The popup is gone, after its words were sent.
    Closed {},
}

impl FromPage {
    pub(crate) fn parse(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

/// A line of a recording. Most of what it can hold is defined here, so it is parsed here too.
pub(crate) fn parse_line(text: &str) -> Result<Line, serde_json::Error> {
    serde_json::from_str(text)
}

/// When a line of a recording happened, read without the rest of it. It stands behind the number.
pub(crate) fn time_of_line(text: &str) -> Option<Millis> {
    let (_, from_time) = text.split_once(",\"at\":")?;
    let (time, _) = from_time.split_once(',')?;
    let Ok(time) = time.parse() else { return None };
    Some(Millis(time))
}

/// Each page script counts the secret fields it has seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct FieldNumber(pub(crate) u32);

/// An app can handle the keys itself and show dots or nothing, so the value alone isn't enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum TypedBy {
    Value,
    Keys,
}

/// Something typed in a secret field. It can't be written anywhere: not as JSON, and a debug text doesn't show it.
#[derive(PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct TypedText(pub(crate) String);

impl fmt::Debug for TypedText {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str("TypedText")
    }
}

/// Whether a password or card number can be read on the screen at this moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Secrets {
    Hidden,
    Readable,
    /// A frame with another address is on the screen, and nothing sees into it.
    Unknown,
}

/// What the user wrote in the popup. Never empty.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(try_from = "String")]
pub(crate) struct Description(pub(crate) String);

impl TryFrom<String> for Description {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        match text.trim() {
            "" => Err("the description is empty"),
            trimmed => Ok(Self(trimmed.to_owned())),
        }
    }
}

/// Milliseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct Millis(pub(crate) f64);

#[derive(Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct TimedInput {
    pub(crate) at: Millis,
    pub(crate) input: Input,
}

/// Places count from the corner of the tab, also inside a frame.
/// They keep their fractions. A replayed drag was a pixel off without them.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "input", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Input {
    PointerMove {
        x: f64,
        y: f64,
    },
    PointerDown {
        x: f64,
        y: f64,
        button: i8,
        pointer: Pointer,
        element: Element,
    },
    PointerUp {
        x: f64,
        y: f64,
        button: i8,
        pointer: Pointer,
        element: Element,
    },
    PointerCancel {
        pointer: Pointer,
    },
    Wheel {
        x: f64,
        y: f64,
        right: f64,
        down: f64,
        held: Held,
    },
    Scroll {
        left: f64,
        top: f64,
        element: Element,
    },
    KeyDown {
        key: Key,
        held: Held,
        /// The key is being held down. Older recordings don't say it.
        #[serde(default)]
        repeat: bool,
        element: Element,
    },
    KeyUp {
        key: Key,
        element: Element,
    },
    Paste {
        text: Words,
        element: Element,
    },
    Size {
        width: i32,
        height: i32,
        scale: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Pointer {
    Mouse,
    Pen,
    Touch,
}

/// Keys held down at the same time.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct Held(pub(crate) Vec<HeldKey>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub(crate) enum HeldKey {
    Alt,
    Control,
    Meta,
    Shift,
}

/// `Secret {}` and not `Secret`: serde lets extra fields through in a variant without braces.
///
/// A pressed key. Only `Text` can hold a character, so a key in a password field has no place for one.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "is", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Key {
    /// A key that writes nothing, such as Enter.
    Named {
        name: String,
        code: String,
    },
    Text {
        text: String,
        code: String,
    },
    /// A character, left out because the data may be real.
    Character {},
    /// Something typed in a field for a password, one-time code or card. Sent once per visit to the field,
    /// so the recording doesn't even tell the length.
    Secret {},
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(tag = "is", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Words {
    Recorded { text: String },
    LeftOut {},
}

/// A control, named in every way a replay or a reader could look for it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct Element {
    /// The app's own name for it.
    pub(crate) id: Option<String>,
    pub(crate) role: String,
    pub(crate) name: Words,
    /// Its place in the page, as a CSS selector. ` >>> ` goes into a frame or a component.
    /// It begins with `?` inside a frame whose own page can't be seen.
    pub(crate) path: String,
    /// `None` for a secret field, because some grow with their text.
    bounds: Option<Bounds>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub(crate) struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ts_rs::{Config, TS};

    #[test]
    fn the_page_script_has_the_same_types() {
        let config = Config::default();
        let types = [
            Origin::decl(&config),
            AttributeName::decl(&config),
            WordsAre::decl(&config),
            PageSettings::decl(&config),
            MarkNumber::decl(&config),
            SavedEvent::decl(&config),
            Place::decl(&config),
            ToPage::decl(&config),
            Millis::decl(&config),
            Secrets::decl(&config),
            Description::decl(&config),
            FieldNumber::decl(&config),
            TypedBy::decl(&config),
            TypedText::decl(&config),
            Words::decl(&config),
            Bounds::decl(&config),
            Element::decl(&config),
            HeldKey::decl(&config),
            Held::decl(&config),
            Pointer::decl(&config),
            Key::decl(&config),
            Input::decl(&config),
            TimedInput::decl(&config),
            FromPage::decl(&config),
        ];
        let text = types.iter().fold(
            "// Written from src/page_messages.rs by `cargo test`. Change the types there.\n".to_owned(),
            |text, one| format!("{text}\nexport {one}\n"),
        );
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/page/src/generated.ts");
        let before = std::fs::read_to_string(path).unwrap_or_else(|error| error.to_string());
        std::fs::write(path, &text).unwrap();
        assert!(before == text, "page/src/generated.ts was out of date and is now written anew");
    }

    #[test]
    fn a_message_with_a_wrong_or_extra_value_is_refused() {
        let element = r#"{"id":null,"role":"button","name":{"is":"left-out"},"path":"body","bounds":null}"#;
        let key = |key: &str| {
            format!(
                r#"{{"kind":"inputs","inputs":[{{"at":1,"input":{{"input":"key-up","key":{key},"element":{element}}}}}]}}"#
            )
        };
        let _ = FromPage::parse(&key(r#"{"is":"secret"}"#)).unwrap();
        for wrong in [
            key(r#"{"is":"secret","text":"a"}"#),
            key(r#"{"is":"character","code":"KeyA"}"#),
            key(r#"{"is":"text","text":"a"}"#),
            r#"{"kind":"described","text":" \n "}"#.to_owned(),
            r#"{"kind":"cancelled","more":1}"#.to_owned(),
            r#"{"kind":"unknown"}"#.to_owned(),
            r#"{"kind":"inputs","inputs":[{"at":1,"input":{"input":"pointer-move","x":"1","y":1}}]}"#.to_owned(),
            String::new(),
        ] {
            let _ = FromPage::parse(&wrong).expect_err(&wrong);
        }
    }
}
