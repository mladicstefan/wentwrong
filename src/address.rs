//! Web addresses. An [`Address`] is the only form in which one can reach the recording.

use crate::credentials::{LEFT_OUT, clean_address};
use crate::privacy::Privacy;
use serde::Serialize;

/// How the app's data is treated. Everything that could show real data depends on this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Data {
    /// Left out, also from screenshots and the page.
    MayBeReal,
    /// Saved. Also when nobody said anything: a report without evidence helps nobody.
    #[default]
    MadeUp,
}

/// Scheme, host and port, written the way Chromium writes them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(transparent)]
pub(crate) struct Origin(String);

impl Origin {
    /// Of a page, frame or worker, which can also be a file that the app made itself (`blob:`).
    pub(crate) fn of_document(url: &str) -> Option<Self> {
        Self::of(url.strip_prefix("blob:").unwrap_or(url))
    }

    /// `None` for anything that is not a plain `http` or `https` address. A host that Chromium would
    /// rewrite matches nothing, so nothing is recorded there by mistake.
    pub(crate) fn of(url: &str) -> Option<Self> {
        let (scheme, rest) = url.split_once("://")?;
        let scheme = scheme.to_ascii_lowercase();
        let default_port = match scheme.as_str() {
            "http" => ":80",
            "https" => ":443",
            _ => return None,
        };
        let authority = rest.split(['/', '\\', '?', '#']).next()?;
        let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host).to_ascii_lowercase();
        let host = host.strip_suffix(default_port).unwrap_or(&host);
        let allowed = |c: char| c.is_ascii_alphanumeric() || ".-:[]_".contains(c);
        let plain = !host.is_empty() && !host.starts_with(':') && host.chars().all(allowed);
        plain.then(|| Self(format!("{scheme}://{host}")))
    }
}

/// An address without what must not be saved: never a login or token, and what follows `?` or `#` only for made-up data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct Address(String);

impl Address {
    pub(crate) fn into_text(self) -> String {
        self.0
    }

    pub(crate) fn new(url: &str, privacy: &Privacy) -> Self {
        // A `data:` address holds the whole file, so only its type is an address.
        if let Some((kind, _)) = url.split_once(',').filter(|_| url.starts_with("data:")) {
            return Self(kind.to_owned());
        }
        let without_login = url.split_once("://").and_then(|(scheme, rest)| {
            let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
            let (authority, path) = rest.split_at_checked(end)?;
            let (_, host) = authority.rsplit_once('@')?;
            Some(format!("{scheme}://{host}{path}"))
        });
        let whole = without_login.unwrap_or_else(|| url.to_owned());
        if privacy.holds_secret(&whole) {
            return Self(
                Origin::of(&whole).map_or_else(|| LEFT_OUT.to_owned(), |Origin(origin)| format!("{origin}/{LEFT_OUT}")),
            );
        }
        Self(clean_address(match privacy.data() {
            Data::MadeUp => &whole,
            Data::MayBeReal => whole.split(['?', '#']).next().unwrap_or_default(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Address, Data, Origin, Privacy};

    #[test]
    fn only_the_same_place_has_the_same_origin() {
        let start = Origin::of("http://localhost:3100/jobs").unwrap();
        for same in ["HTTP://LocalHost:3100", "http://me:secret@localhost:3100/?a", "http://localhost:3100#b"] {
            assert_eq!(Origin::of(same).as_ref(), Some(&start), "{same}");
        }
        for other in [
            "https://localhost:3100/",
            "http://localhost/",
            "http://localhost:3100.evil.example/",
            "http://evil.example\\@localhost:3100/",
            "http://evil.example/@localhost:3100",
            "http://evil.example?@localhost:3100",
            "http://evil.example#@localhost:3100",
        ] {
            assert_ne!(Origin::of(other).as_ref(), Some(&start), "{other}");
        }
        for none in ["", "about:blank", "file:///etc", "chrome://settings", "http://", "http://:80", "http://a b/"] {
            assert_eq!(Origin::of(none), None, "{none}");
        }
        assert_eq!(Origin::of("http://a.example:80/"), Origin::of("http://a.example"));
        assert_eq!(Origin::of("https://a.example:443/"), Origin::of("https://a.example"));
    }

    #[test]
    fn an_address_never_holds_what_must_not_be_saved() {
        let [real, made_up] = [Data::MayBeReal, Data::MadeUp].map(Privacy::new);
        for privacy in [&real, &made_up] {
            for url in ["https://me:SECRET@a.example/b", "https://SECRET@a.example", "data:text/plain,SECRET"] {
                let Address(saved) = Address::new(url, privacy);
                assert!(!saved.contains("SECRET"), "{saved}");
            }
        }
        let Address(saved) = Address::new("https://a.example/b;jsessionid=SECRET?c", &real);
        assert!(!saved.contains("SECRET"), "{saved}");
        for url in ["https://a.example/b?SECRET", "https://a.example#SECRET", "/b?c#SECRET", "?SECRET"] {
            let Address(saved) = Address::new(url, &real);
            assert!(!saved.contains("SECRET"), "{saved}");
            let Address(saved) = Address::new(url, &made_up);
            assert_eq!(saved, url);
        }
    }
}
