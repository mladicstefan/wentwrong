//! What the user asks for: on the command line, and in `recorder.toml` in the app's folder.

use crate::address::{Data, Origin};
use crate::log::EventId;
use crate::page_messages::{AttributeName, MarkNumber};
use serde::Deserialize;
use std::{env, fs, io, path::PathBuf};

pub(crate) const FILE: &str = "recorder.toml";
/// Inside the folder of this program.
pub(crate) const RECORDINGS: &str = "recordings";

const USAGE: &str = "\
msai-bug-recorder http://localhost:3100   records that app. F9 marks event 1, 2, 3
msai-bug-recorder show 1 [--before 10s]   shows what happened before event 1
msai-bug-recorder line 633                shows line 633 of the recording in full
show and line read the newest recording, or the one in --recording FOLDER";

#[derive(Debug, thiserror::Error)]
pub(crate) enum SettingsError {
    #[error("{USAGE}")]
    Usage,
    #[error("{0:?} is not an address that starts with http:// or https://")]
    NotAnAddress(String),
    #[error("neither XDG_STATE_HOME nor HOME is set, so there is no place for recordings")]
    NoHome,
    #[error("{FILE} could not be read: {0}")]
    Unreadable(io::Error),
    #[error("{FILE} has a mistake: {0}")]
    Wrong(#[from] toml::de::Error),
}

#[derive(Debug)]
pub(crate) enum Asked {
    Record(Settings),
    Read(Question, Source),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Question {
    Before { mark: MarkNumber, time: Before },
    WholeLine(EventId),
}

/// Which recording to read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// Of all in this folder.
    Newest(PathBuf),
    This(PathBuf),
}

/// How far to look back, in milliseconds. Never negative or endless.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Before(pub(crate) f64);

impl Before {
    const DEFAULT: Self = Self(10_000.0);

    fn parse(text: &str) -> Option<Self> {
        let Ok(seconds) = text.strip_suffix('s').unwrap_or(text).parse::<f64>() else { return None };
        (seconds.is_finite() && seconds >= 0.0).then_some(Self(seconds * 1000.0))
    }
}

#[derive(Debug)]
pub(crate) struct Settings {
    pub(crate) start: Start,
    pub(crate) app: AppSettings,
    /// The program that shows the page.
    pub(crate) chromium: PathBuf,
    /// Where recordings and the browser profile are kept.
    pub(crate) folder: PathBuf,
}

#[derive(Debug)]
pub(crate) struct Start {
    pub(crate) url: String,
    pub(crate) origin: Origin,
}

/// The content of `recorder.toml`. Without the file everything that could be private is left out.
#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct AppSettings {
    #[serde(default)]
    pub(crate) data: Data,
    pub(crate) name_attribute: Option<AttributeName>,
}

impl AppSettings {
    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }
}

impl Asked {
    pub(crate) fn read() -> Result<Self, SettingsError> {
        let arguments: Vec<String> = env::args().skip(1).collect();
        match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            [what @ ("show" | "line"), number, options @ ..] => {
                let (question, folder) = question(what, number, options).ok_or(SettingsError::Usage)?;
                let source = match folder {
                    Some(folder) => Source::This(folder),
                    None => Source::Newest(state_folder()?.join(RECORDINGS)),
                };
                Ok(Self::Read(question, source))
            }
            [url] if !matches!(*url, "show" | "line" | "help" | "-h" | "--help") => {
                Ok(Self::Record(Settings::read((*url).to_owned())?))
            }
            _ => Err(SettingsError::Usage),
        }
    }
}

/// `None` if any part of it makes no sense.
fn question(what: &str, number: &str, options: &[&str]) -> Option<(Question, Option<PathBuf>)> {
    let (mut time, mut folder) = (None, None);
    for option in options.chunks(2) {
        match option {
            ["--before", text] if what == "show" && time.is_none() => time = Some(Before::parse(text)?),
            ["--recording", path] if folder.is_none() => folder = Some(PathBuf::from(path)),
            _ => return None,
        }
    }
    let question = if what == "show" {
        let Ok(number) = number.parse() else { return None };
        Question::Before { mark: MarkNumber(number), time: time.unwrap_or(Before::DEFAULT) }
    } else {
        let Ok(number) = number.parse() else { return None };
        Question::WholeLine(EventId(number))
    };
    Some((question, folder))
}

fn folder_in(variable: &str) -> Option<PathBuf> {
    env::var_os(variable).filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// Where this program keeps everything.
fn state_folder() -> Result<PathBuf, SettingsError> {
    let state = folder_in("XDG_STATE_HOME")
        .or_else(|| folder_in("HOME").map(|home| home.join(".local/state")))
        .ok_or(SettingsError::NoHome)?;
    Ok(state.join("msai-bug-recorder"))
}

impl Settings {
    fn read(url: String) -> Result<Self, SettingsError> {
        let Some(origin) = Origin::of(&url) else {
            return Err(SettingsError::NotAnAddress(url));
        };
        let app = match fs::read_to_string(FILE) {
            Ok(text) => AppSettings::parse(&text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => AppSettings::default(),
            Err(error) => return Err(SettingsError::Unreadable(error)),
        };
        Ok(Self {
            start: Start { url, origin },
            app,
            chromium: folder_in("CHROMIUM").unwrap_or_else(|| "chromium".into()),
            folder: state_folder()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, Before, Question, question};
    use crate::address::Data;
    use crate::page_messages::MarkNumber;

    #[test]
    fn data_counts_as_real_unless_the_file_says_made_up() {
        for text in ["", "name-attribute = \"data-feature\"", "data = \"may-be-real\""] {
            assert_eq!(AppSettings::parse(text).unwrap().data, Data::MayBeReal, "{text}");
        }
        assert_eq!(AppSettings::parse("data = \"made-up\"").unwrap().data, Data::MadeUp);
        for wrong in ["data = \"madeup\"", "data = true", "dta = \"made-up\"", "name-attribute = \"a]b\"", "data ="] {
            let _ = AppSettings::parse(wrong).expect_err(wrong);
        }
    }

    #[test]
    fn a_question_is_understood_as_a_whole_or_refused() {
        let before = |time| Question::Before { mark: MarkNumber(2), time: Before(time) };
        assert_eq!(question("show", "2", &[]), Some((before(10_000.0), None)));
        let both = question("show", "2", &["--recording", "/a", "--before", "0.5s"]);
        assert_eq!(both, Some((before(500.0), Some("/a".into()))));
        for (what, number, options) in [
            ("show", "two", &[][..]),
            ("show", "-1", &[]),
            ("show", "2", &["--before"]),
            ("show", "2", &["--before", "-1s"]),
            ("show", "2", &["--before", "inf"]),
            ("show", "2", &["--before", "NaN"]),
            ("show", "2", &["--after", "1s"]),
            ("show", "2", &["--before", "1s", "--before", "2s"]),
            ("line", "2", &["--before", "1s"]),
        ] {
            assert_eq!(question(what, number, options), None, "{what} {number} {options:?}");
        }
    }
}
