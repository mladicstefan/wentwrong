//! Takes logins, tokens and cookies out of headers, addresses and what the app sends.
//! What the user typed in a secret field is found by its value instead, see `outgoing.rs`.

use crate::address::{Address, Data};
use crate::chromium::RawHeaders;
use crate::page_messages::Words;
use crate::pipe::Json;
use std::collections::BTreeMap;

const LEFT_OUT: &str = "[left out]";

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

fn is_credential(name: &str) -> bool {
    let plain: String = name.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    plain == "auth" || plain.ends_with("otp") || CREDENTIALS.iter().any(|word| plain.contains(word))
}

pub(crate) fn clean_headers(headers: RawHeaders, data: Data) -> BTreeMap<String, Words> {
    let clean = |(name, value): (String, String)| {
        let name = name.to_ascii_lowercase();
        let value = if data == Data::MadeUp && HARMLESS_HEADERS.contains(&name.as_str()) {
            Words::Recorded { text: value }
        } else if data == Data::MadeUp && ADDRESS_HEADERS.contains(&name.as_str()) {
            Words::Recorded { text: Address::new(&value, data).into_text() }
        } else {
            Words::LeftOut {}
        };
        (name, value)
    };
    headers.into_iter().map(clean).collect()
}

/// `a=1&token=2`, as in a form or behind the `?` of an address.
pub(crate) fn clean_fields(text: &str) -> String {
    let clean = |field: &str| {
        let end = field.strip_suffix(['&', '?', '#']).map_or(field.len(), str::len);
        let (field, separator) = field.split_at_checked(end).unwrap_or((field, ""));
        match field.split_once('=') {
            Some((name, _)) if is_credential(name) => format!("{name}={LEFT_OUT}{separator}"),
            _ => format!("{field}{separator}"),
        }
    };
    text.split_inclusive(['&', '?', '#']).map(clean).collect()
}

/// What the app sent, without the values that belong to a login. `None` if they can't be told apart from the rest.
pub(crate) fn clean_body(text: &str) -> Option<String> {
    if let Some(clean) = clean_json(text) {
        return Some(clean);
    }
    let mut names = text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
    if !names.any(is_credential) {
        return Some(text.to_owned());
    }
    let is_form = !text.contains(|c: char| c.is_whitespace() || c == '"') && text.contains('=');
    is_form.then(|| clean_fields(text))
}

/// `None` if it isn't an object or a list. Everything but the values of a login stays as it was written.
fn clean_json(text: &str) -> Option<String> {
    match Json::parse(text) {
        Json::Object(fields) => {
            let clean = |(name, value): (String, &str)| {
                let value = if is_credential(&name) { quoted(LEFT_OUT) } else { clean_value(value) };
                format!("{}:{value}", quoted(&name))
            };
            Some(format!("{{{}}}", fields.into_iter().map(clean).collect::<Vec<_>>().join(",")))
        }
        Json::List(items) => Some(format!("[{}]", items.into_iter().map(clean_value).collect::<Vec<_>>().join(","))),
        Json::Text(_) | Json::Other => None,
    }
}

fn clean_value(value: &str) -> String {
    // A text can hold JSON again.
    let clean = match Json::parse(value) {
        Json::Text(inner) => clean_json(&inner).map(|clean| quoted(&clean)),
        Json::Object(_) | Json::List(_) => clean_json(value),
        Json::Other => None,
    };
    clean.unwrap_or_else(|| value.to_owned())
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "null".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{clean_body, clean_fields, clean_headers};
    use crate::address::Data;
    use crate::page_messages::Words;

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
            "",
        ] {
            assert_eq!(clean_body(text).as_deref(), Some(text));
        }
        assert_eq!(clean_fields("/jobs?id=7&token=GONE#at=3"), "/jobs?id=7&token=[left out]#at=3");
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
        let made_up = format!("{:?}", clean_headers(headers(), Data::MadeUp));
        assert!(!made_up.contains("GONE") && made_up.contains("KEPT") && made_up.contains("x-api-key"), "{made_up}");
        assert!(clean_headers(headers(), Data::MayBeReal).values().all(|value| *value == Words::LeftOut {}));
    }
}
