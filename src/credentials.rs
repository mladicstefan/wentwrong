//! Takes logins, tokens and cookies out of headers, addresses and what the app sends.
//! What the user typed in a secret field is found by its value instead, see `privacy.rs`.

use crate::address::{Address, Data};
use crate::chromium::RawHeaders;
use crate::page_messages::Words;
use crate::pipe::Json;
use crate::privacy::{Privacy, decode};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub(crate) const LEFT_OUT: &str = "[left out]";
/// A text can hold JSON, which holds a form, and so on. Nothing honest goes deeper.
const DEEPEST: u8 = 64;

/// A name with one of these in it can belong to a login. Compared without case, `-` and `_`.
const CREDENTIALS: [&str; 22] = [
    "passw",
    "pwd",
    "passphrase",
    "passcode",
    "secret",
    "token",
    "apikey",
    "accesskey",
    "privatekey",
    "credential",
    "authorization",
    "cookie",
    "sessionid",
    "jwt",
    "bearer",
    "csrf",
    "xsrf",
    "onetimecode",
    "cardnumber",
    "cardnum",
    "cvc",
    "cvv",
];

/// These belong to a login only as a whole name, or as its last word, and only with a text or a number as value.
const SHORT_CREDENTIALS: [&str; 7] = ["pass", "pin", "refresh", "session", "sid", "sig", "signature"];
/// These are a login only in an address.
const IN_ADDRESSES: [&str; 2] = ["code", "key"];

/// The headers whose value can't be a login. Of all others only the name is kept.
const HARMLESS_HEADERS: [&str; 46] = [
    "accept",
    "accept-encoding",
    "accept-language",
    "accept-ranges",
    "access-control-allow-credentials",
    "access-control-allow-headers",
    "access-control-allow-methods",
    "access-control-allow-origin",
    "access-control-expose-headers",
    "access-control-max-age",
    "access-control-request-headers",
    "access-control-request-method",
    "age",
    "allow",
    "cache-control",
    "connection",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-length",
    "content-range",
    "content-security-policy",
    "content-type",
    "date",
    "etag",
    "expires",
    "host",
    "if-match",
    "if-modified-since",
    "if-none-match",
    "keep-alive",
    "last-modified",
    "origin",
    "pragma",
    "range",
    "retry-after",
    "sec-ch-ua",
    "sec-ch-ua-mobile",
    "sec-ch-ua-platform",
    "server",
    "transfer-encoding",
    "upgrade",
    "upgrade-insecure-requests",
    "user-agent",
    "vary",
    "x-content-type-options",
];
const ADDRESS_HEADERS: [&str; 3] = ["content-location", "location", "referer"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Name {
    Credential,
    /// Its value decides.
    MaybeCredential,
    Other,
}

fn kind_of(name: &str) -> Name {
    let plain: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let last = name.rsplit(|c: char| !c.is_ascii_alphanumeric()).find(|word| !word.is_empty()).unwrap_or_default();
    // `Pass` in `newPass`
    let in_camel_case = last.rfind(|c: char| c.is_ascii_uppercase()).and_then(|at| last.get(at..)).unwrap_or(last);
    let is_short = |word: &str| SHORT_CREDENTIALS.contains(&word.to_ascii_lowercase().as_str());
    if plain == "auth" || plain.ends_with("otp") || CREDENTIALS.iter().any(|word| plain.contains(word)) {
        Name::Credential
    } else if is_short(last) || is_short(in_camel_case) {
        Name::MaybeCredential
    } else {
        Name::Other
    }
}

pub(crate) fn clean_headers(headers: RawHeaders, privacy: &Privacy) -> BTreeMap<String, Words> {
    let clean = |(name, value): (String, String)| {
        let name = name.to_ascii_lowercase();
        let value = if privacy.data() == Data::MadeUp && ADDRESS_HEADERS.contains(&name.as_str()) {
            Words::Recorded { text: Address::new(&value, privacy).into_text() }
        } else if HARMLESS_HEADERS.contains(&name.as_str()) {
            privacy.words(value)
        } else {
            Words::LeftOut {}
        };
        (name, value)
    };
    headers.into_iter().map(clean).collect()
}

/// An address without the values that belong to a login.
pub(crate) fn clean_address(text: &str) -> String {
    clean_fields(text, &IN_ADDRESSES, DEEPEST)
}

/// `a=1&token=2`, as in a form or behind the `?` of an address.
fn clean_fields(text: &str, also: &[&str], deeper: u8) -> String {
    let clean_field = |field: &str| {
        let end = field.strip_suffix(['&', '?', '#']).map_or(field.len(), str::len);
        let (field, separator) = field.split_at_checked(end).unwrap_or((field, ""));
        let (name, value) = field.split_once('=').unwrap_or(("", field));
        let plain_name = from_form(name);
        let is_login = kind_of(&plain_name) != Name::Other || also.contains(&plain_name.to_ascii_lowercase().as_str());
        let plain = from_form(value);
        let is_clean = !is_login && matches!(clean(&plain, deeper), Some(Cow::Borrowed(_)));
        match (is_clean, name) {
            (true, _) => format!("{field}{separator}"),
            (false, "") => format!("{LEFT_OUT}{separator}"),
            (false, _) => format!("{name}={LEFT_OUT}{separator}"),
        }
    };
    text.split_inclusive(['&', '?', '#']).map(clean_field).collect()
}

/// What the app sent, without the values that belong to a login. `None` if they can't be told apart from the rest.
pub(crate) fn clean_body(text: &str) -> Option<String> {
    clean(text, DEEPEST).map(Cow::into_owned)
}

/// Borrowed if there was nothing to take out.
fn clean(text: &str, deeper: u8) -> Option<Cow<'_, str>> {
    let deeper = deeper.checked_sub(1)?;
    match Json::parse(text) {
        Json::Object(fields) => {
            // `{"name":"token","value":1}`
            let is_pair =
                fields.iter().any(|(name, value)| matches!(name.as_str(), "name" | "key") && is_login_name(value));
            let clean_one = |(name, value): &(String, &str)| {
                let is_text_or_number = value.starts_with(|c: char| c == '"' || c == '-' || c.is_ascii_digit());
                match kind_of(name) {
                    Name::Other if is_pair && name == "value" => Some(quoted(LEFT_OUT)),
                    Name::Credential => Some(quoted(LEFT_OUT)),
                    Name::MaybeCredential if is_text_or_number => Some(quoted(LEFT_OUT)),
                    Name::MaybeCredential | Name::Other => clean_value(value, deeper),
                }
            };
            let cleaned: Vec<Option<String>> = fields.iter().map(clean_one).collect();
            if cleaned.iter().all(Option::is_none) {
                return Some(Cow::Borrowed(text));
            }
            let write = |((name, before), clean): ((String, &str), Option<String>)| {
                format!("{}:{}", quoted(&name), clean.as_deref().unwrap_or(before))
            };
            let fields: Vec<String> = fields.into_iter().zip(cleaned).map(write).collect();
            Some(Cow::Owned(format!("{{{}}}", fields.join(","))))
        }
        Json::List(items) => {
            // `["authorization", "Bearer 1"]`
            let is_pair = items.len() == 2 && items.first().is_some_and(|name| is_login_name(name));
            let clean_one = |(at, item): (usize, &&str)| {
                if is_pair && at == 1 { Some(quoted(LEFT_OUT)) } else { clean_value(item, deeper) }
            };
            let cleaned: Vec<Option<String>> = items.iter().enumerate().map(clean_one).collect();
            if cleaned.iter().all(Option::is_none) {
                return Some(Cow::Borrowed(text));
            }
            let write = |(before, clean): (&str, Option<String>)| clean.unwrap_or_else(|| before.to_owned());
            let items: Vec<String> = items.into_iter().zip(cleaned).map(write).collect();
            Some(Cow::Owned(format!("[{}]", items.join(","))))
        }
        Json::Text(_) | Json::Other => {
            let is_form = text.contains('=') && !text.contains(|c: char| c.is_whitespace() || c == '"' || c == '<');
            if is_form {
                let clean = clean_fields(text, &[], deeper);
                return Some(if clean == text { Cow::Borrowed(text) } else { Cow::Owned(clean) });
            }
            (!names_a_login(text)).then_some(Cow::Borrowed(text))
        }
    }
}

/// Whether this JSON value is the name of a login, and nothing longer.
fn is_login_name(value: &str) -> bool {
    match Json::parse(value) {
        Json::Text(name) => !name.contains(char::is_whitespace) && kind_of(&name) == Name::Credential,
        Json::Object(_) | Json::List(_) | Json::Other => false,
    }
}

/// One value inside JSON. `None` if there was nothing to take out.
fn clean_value(value: &str, deeper: u8) -> Option<String> {
    let left_out = || quoted(LEFT_OUT);
    match Json::parse(value) {
        // A text can hold JSON or a form again.
        Json::Text(inner) => match clean(&inner, deeper) {
            Some(Cow::Borrowed(_)) => None,
            Some(Cow::Owned(clean)) => Some(quoted(&clean)),
            None => Some(left_out()),
        },
        Json::Object(_) | Json::List(_) => match clean(value, deeper) {
            Some(Cow::Borrowed(_)) => None,
            Some(Cow::Owned(clean)) => Some(clean),
            None => Some(left_out()),
        },
        Json::Other => None,
    }
}

/// Whether a value for a login stands somewhere in a text of any other kind, such as `password: 1`, XML or a form with files.
fn names_a_login(text: &str) -> bool {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let mut before = "";
    let mut rest = text;
    while let Some(start) = rest.find(is_name) {
        let (gap, from_word) = rest.split_at_checked(start).unwrap_or_default();
        let end = from_word.find(|c| !is_name(c)).unwrap_or(from_word.len());
        let (word, after) = from_word.split_at_checked(end).unwrap_or_default();
        if kind_of(word) != Name::Other {
            let is_field = before.eq_ignore_ascii_case("name") && gap.trim().trim_matches(['"', '\'', '\\']) == "=";
            let next = after.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ']'));
            if is_field || gap.ends_with(['<', ':']) || next.starts_with([':', '=', '>']) {
                return true;
            }
        }
        before = word;
        rest = after;
    }
    false
}

/// Without `%41` and `+`.
fn from_form(text: &str) -> String {
    let plain = decode(text.replace('+', " ").as_bytes());
    String::from_utf8_lossy(&plain).into_owned()
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "null".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{clean_address, clean_body, clean_headers};
    use crate::address::Data;
    use crate::page_messages::Words;
    use crate::privacy::Privacy;

    #[test]
    fn no_value_of_a_login_is_left_in_what_the_app_sends() {
        for text in [
            r#"{"user":"KEPT","password":"GONE"}"#,
            r#"{"a":[{"New-Password":{"b":"GONE"},"c":"KEPT"}],"access_token":"GONE"}"#,
            r#"{"API_KEY":["GONE"],"password":"GONE","password":"GONE","n":"KEPT"}"#,
            r#"{"p\u0061ssword":"GONE","n":"KEPT"}"#,
            r#"{"inner":"{\"clientSecret\":\"GONE\",\"n\":\"KEPT\"}"}"#,
            r#" [ {"otp":123456,"n":"KEPT"} ] "#.replace("123456", "\"GONE\"").as_str(),
            "user=KEPT&user%5Bpassword%5D=GONE&csrf-token=GONE",
            r#"{"pin":"GONE","user":{"pass":"GONE"},"n":"KEPT"}"#,
            r#"{"newPass":"GONE","a":[{"name":"csrf_token","value":"GONE"},{"name":"n","value":"KEPT"}]}"#,
            r#"[["authorization","Bearer GONE"],["n","KEPT"]]"#,
            r#"{"query":"mutation { login(password: \"GONE\") }","n":"KEPT"}"#,
            r#"{"body":"user=me&password=GONE","n":"KEPT"}"#,
            "n=KEPT&data=%7B%22password%22%3A%22GONE%22%7D",
            "n=KEPT&data=%7B%22a%22%3A%22password%3DGONE%22%7D",
            "n=KEPT&next=%2Flogin%3Ftoken%3DGONE",
        ] {
            let clean = clean_body(text).unwrap();
            assert!(!clean.contains("GONE") && clean.contains("KEPT"), "{clean}");
        }
        // Here nobody can tell where the value ends.
        for text in [
            "--x\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\nGONE\r\n--x--",
            r#"42["login",{"password":"GONE"}]"#,
            r#"{"password":"GONE""#,
            "password: GONE",
            "n=1\npassword=GONE",
            "<login><password>GONE</password></login>",
            "<login password='GONE'/>",
            "<a:Password Type='text'>GONE</a:Password>",
            "{\"n\":1}\n{\"password\":\"GONE\"}",
        ] {
            assert_eq!(clean_body(text), None, "{text}");
        }
    }

    #[test]
    fn everything_else_stays_as_it_was() {
        for text in [
            r#"{"n":1.50,"big":12345678901234567890,"a":[null,true,"é\n"],"n":{}}"#,
            "[]",
            "a=1&b=%20",
            "plain text",
            "the password of a token",
            r#"{ "session": {"id": 1}, "refresh": true, "text": "a=b, c" }"#,
            "a=%7B%20%22b%22%3A%201%7D",
            "",
        ] {
            assert_eq!(clean_body(text).as_deref(), Some(text));
        }
        assert_eq!(clean_address("/jobs?id=7&code=GONE#at=3"), "/jobs?id=7&code=[left out]#at=3");
    }

    #[test]
    fn a_text_that_goes_too_deep_is_left_out() {
        let deep = |depth| format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(clean_body(&deep(20)), Some(deep(20)));
        for depth in [100, 10_000] {
            assert!(clean_body(&deep(depth)).is_none_or(|clean| clean.contains("left out")), "{depth}");
        }
    }

    #[test]
    fn a_header_is_saved_only_if_it_is_known_to_be_harmless() {
        let headers = || {
            let names = ["Authorization", "Cookie", "Set-Cookie", "X-Api-Key", "X-Unknown", "Sec-WebSocket-Protocol"];
            let gone = names.map(|name| (name.to_owned(), "GONE".to_owned()));
            let referer = ("Referer".to_owned(), "http://me:GONE@a.example/?token=GONE".to_owned());
            let kept = ("Content-Type".to_owned(), "KEPT".to_owned());
            gone.into_iter().chain([referer, kept]).collect()
        };
        let made_up = format!("{:?}", clean_headers(headers(), &Privacy::new(Data::MadeUp)));
        assert!(!made_up.contains("GONE") && made_up.contains("KEPT") && made_up.contains("x-api-key"), "{made_up}");
        assert!(
            clean_headers(headers(), &Privacy::new(Data::MayBeReal)).values().all(|value| *value == Words::LeftOut {})
        );
    }
}
