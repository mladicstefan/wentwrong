//! What the user asks for: the address on the command line, and `recorder.toml` in the app's folder.

use crate::address::{Data, Origin};
use crate::page_messages::AttributeName;
use serde::Deserialize;
use std::{env, fs, io, path::PathBuf};

pub(crate) const FILE: &str = "recorder.toml";

#[derive(Debug, thiserror::Error)]
pub(crate) enum SettingsError {
    #[error("no address given. Example: msai-bug-recorder http://localhost:3100")]
    NoAddress,
    #[error("more than one address given")]
    TooMany,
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

impl Settings {
    pub(crate) fn read() -> Result<Self, SettingsError> {
        let mut arguments = env::args().skip(1);
        let url = arguments.next().ok_or(SettingsError::NoAddress)?;
        if arguments.next().is_some() {
            return Err(SettingsError::TooMany);
        }
        let Some(origin) = Origin::of(&url) else {
            return Err(SettingsError::NotAnAddress(url));
        };
        let app = match fs::read_to_string(FILE) {
            Ok(text) => AppSettings::parse(&text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => AppSettings::default(),
            Err(error) => return Err(SettingsError::Unreadable(error)),
        };
        let folder = |variable| env::var_os(variable).filter(|value| !value.is_empty()).map(PathBuf::from);
        let state = folder("XDG_STATE_HOME")
            .or_else(|| folder("HOME").map(|home| home.join(".local/state")))
            .ok_or(SettingsError::NoHome)?;
        Ok(Self {
            start: Start { url, origin },
            app,
            chromium: folder("CHROMIUM").unwrap_or_else(|| "chromium".into()),
            folder: state.join("msai-bug-recorder"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::AppSettings;
    use crate::address::Data;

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
}
