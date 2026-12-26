//! What must not reach the disk. The page scripts say what is typed in secret fields. It stays in memory here,
//! and everything that the app sends is compared with it before it is saved.

use crate::address::Data;
use crate::credentials::clean_body;
use crate::log::{Body, LeftOut};
use crate::page_messages::{FieldNumber, TypedBy, TypedText, Words};
use crate::targets::PageScript;
use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD;
use std::time::{Duration, Instant};

/// Shorter ones are in almost any text.
const SHORTEST: usize = 3;
/// Each key makes a new value. Short ones are in many texts, and an app that sends one of them does so soon.
const HALF_TYPED_FOR: Duration = Duration::from_secs(10);
const LONG_ENOUGH_TO_KEEP: usize = 6;
/// Longer numbers are never part of another one by chance.
const LONGEST_CODE: usize = 11;
const SHORTEST_IN_PIECES: usize = 4;
const MOST_FIELDS_FOR_ONE_CODE: usize = 12;
/// A text can be written in a text, which is written in a text.
const DEEPEST: usize = 8;

#[derive(Debug)]
pub(crate) struct Privacy {
    data: Data,
    /// In the order in which the user came to the fields.
    fields: Vec<Field>,
    /// Something secret was typed that no page script could read, so nobody can look for it.
    is_unseen: bool,
}

pub(crate) type FieldName = (PageScript, FieldNumber, TypedBy);

#[derive(Debug)]
struct Field {
    of: FieldName,
    now: Secret,
    before: Vec<(Secret, Option<Instant>)>,
}

#[derive(Debug)]
struct Secret {
    text: TypedText,
    /// Without what differs between the ways to write it.
    folded: TypedText,
    in_base64: Vec<TypedText>,
}

impl Privacy {
    pub(crate) const fn new(data: Data) -> Self {
        Self { data, fields: Vec::new(), is_unseen: false }
    }

    pub(crate) const fn data(&self) -> Data {
        self.data
    }

    pub(crate) const fn on_unseen(&mut self) {
        self.is_unseen = true;
    }

    pub(crate) fn on_typed(&mut self, of: FieldName, text: TypedText) {
        let now = Secret::new(text);
        let Some(field) = self.fields.iter_mut().find(|field| field.of == of) else {
            self.fields.push(Field { of, now, before: Vec::new() });
            return;
        };
        let before = std::mem::replace(&mut field.now, now);
        let is_brief = before.folded.0.len() < LONG_ENOUGH_TO_KEEP && before.text.is_continued_by(&field.now.text);
        let until = is_brief.then(|| Instant::now().checked_add(HALF_TYPED_FOR));
        field.before.retain(|(_, until)| until.is_none_or(|until| until > Instant::now()));
        field.before.push((before, until.flatten()));
    }

    /// Whether something typed in a secret field is in the text, however the app has written it.
    pub(crate) fn holds_secret(&self, text: &str) -> bool {
        if self.is_unseen {
            return true;
        }
        if self.fields.is_empty() {
            return false;
        }
        let Some(plain) = decoded(text) else { return true };
        let joined = without_separators(&plain);
        let is_in = |TypedText(secret): &TypedText| {
            let is_number = secret.bytes().all(|byte| byte.is_ascii_digit());
            match secret.len() {
                0..SHORTEST => false,
                ..=LONGEST_CODE if is_number => holds_number(&plain, secret) || holds_number(&joined, secret),
                _ => joined.contains(secret.as_str()),
            }
        };
        let holds = |secret: &Secret| is_in(&secret.folded) || secret.in_base64.iter().any(is_in);
        self.fields.iter().any(|field| {
            let before = field.before.iter().filter(|(_, until)| until.is_none_or(|until| until > Instant::now()));
            holds(&field.now) || before.into_iter().any(|(secret, _)| holds(secret))
        }) || self.codes().iter().any(is_in)
    }

    /// A code or card number is often typed in several fields.
    fn codes(&self) -> Vec<TypedText> {
        let pieces_by = |by| {
            let fields = self.fields.iter().filter(move |field| field.of.2 == by);
            let pieces = fields.map(|field| field.now.folded.0.as_str());
            let is_piece = |piece: &&str| {
                !piece.is_empty() && (piece.len() < SHORTEST || piece.bytes().all(|byte| byte.is_ascii_digit()))
            };
            pieces.filter(is_piece).collect::<Vec<_>>()
        };
        let mut codes = Vec::new();
        for pieces in [pieces_by(TypedBy::Value), pieces_by(TypedBy::Keys)] {
            for run in (2..=pieces.len().min(MOST_FIELDS_FOR_ONE_CODE)).flat_map(|length| pieces.windows(length)) {
                let code = run.concat();
                if code.len() >= SHORTEST_IN_PIECES {
                    codes.push(TypedText(code));
                }
                if run.len() >= SHORTEST_IN_PIECES && run.iter().all(|piece| piece.len() == 1) {
                    codes.push(TypedText(run.join(",")));
                }
            }
        }
        codes
    }

    /// What the app sent, without the logins in it.
    pub(crate) fn body(&self, text: Result<String, LeftOut>) -> Body {
        let clean = text.and_then(|text| {
            let clean = (!self.holds_secret(&text)).then(|| clean_body(&text)).flatten();
            clean.ok_or(LeftOut::HoldsSecret)
        });
        match clean {
            Ok(text) => Body::Text { text },
            Err(because) => Body::LeftOut { because },
        }
    }

    /// The same for words that the page script has already looked at.
    pub(crate) fn words_of_page(&self, words: Words) -> Words {
        match words {
            Words::Recorded { text } => self.words(text),
            Words::LeftOut {} => Words::LeftOut {},
        }
    }

    /// Words of the page itself.
    pub(crate) fn words(&self, text: String) -> Words {
        match self.data {
            Data::MadeUp if !self.holds_secret(&text) => Words::Recorded { text },
            Data::MadeUp | Data::MayBeReal => Words::LeftOut {},
        }
    }
}

impl Secret {
    fn new(text: TypedText) -> Self {
        // One that is written in itself too often is only found as it is.
        let plain = decoded(&text.0).unwrap_or_else(|| text.0.to_lowercase());
        let folded = TypedText(without_separators(&plain));
        // The app can write it as JSON or for an address before it turns the whole into base64.
        let spelled = [text.0.clone(), in_json(&text.0), in_address(&text.0)];
        let in_base64 = spelled.iter().flat_map(|text| (0..3).filter_map(|before| in_base64(before, text))).collect();
        Self { text, folded, in_base64 }
    }
}

impl TypedText {
    /// Whether the other one is this one and one more character, at any place.
    fn is_continued_by(&self, Self(next): &Self) -> bool {
        let Self(text) = self;
        let length = text.chars().count();
        let same = |(one, other): &(char, char)| one == other;
        let at_start = text.chars().zip(next.chars()).take_while(same).count();
        let at_end = text.chars().rev().zip(next.chars().rev()).take_while(same).count();
        next.chars().count() == length.saturating_add(1) && at_start.saturating_add(at_end) >= length
    }
}

fn in_json(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// As `encodeURIComponent` writes it.
fn in_address(text: &str) -> String {
    let write = |byte: u8| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => char::from(byte).to_string(),
        _ if b"-_.!~*'()".contains(&byte) => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(write).collect()
}

/// How it looks in base64 after 0, 1 or 2 other bytes: only the characters that nothing beside it can change.
fn in_base64(before: usize, text: &str) -> Option<TypedText> {
    const SHORTEST_IN_BASE64: usize = 4;
    let bytes: Vec<u8> = std::iter::repeat_n(0, before).chain(text.bytes()).collect();
    let own = bytes.len().checked_mul(8)?.checked_div(6)?;
    let encoded = STANDARD_NO_PAD.encode(&bytes);
    let own = encoded.get(before.checked_mul(8)?.div_ceil(6)..own)?;
    (own.len() >= SHORTEST_IN_BASE64).then(|| TypedText(without_separators(&own.to_lowercase())))
}

fn holds_number(text: &str, number: &str) -> bool {
    let is_digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    text.match_indices(number).any(|(at, _)| {
        let (before, rest) = text.split_at_checked(at).unwrap_or_default();
        let after = rest.strip_prefix(number).unwrap_or_default();
        !is_digit(before.chars().next_back()) && !is_digit(after.chars().next())
    })
}

/// Spaces, quotes and what stands for them differ between the ways to write a text. `-` and `_` are base64 in addresses.
fn without_separators(text: &str) -> String {
    let kept = |c: &char| !c.is_whitespace() && !matches!(c, '+' | '-' | '\\' | '"');
    text.chars().filter(kept).map(|c| if c == '_' { '/' } else { c }).collect()
}

/// In small letters, with `%41` and `\u0041` as the character they stand for. `None` if it goes on too deep.
fn decoded(text: &str) -> Option<String> {
    let mut bytes = text.as_bytes().to_vec();
    for _ in 0..DEEPEST {
        let next = decode(&bytes);
        if next.len() == bytes.len() {
            return Some(String::from_utf8_lossy(&bytes).to_lowercase());
        }
        bytes = next;
    }
    None
}

/// `%41` and `\u0041` as what they stand for, once.
pub(crate) fn decode(mut rest: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(rest.len());
    while let Some((first, after)) = rest.split_first() {
        if let Some((plain_byte, after)) = from_xml(rest) {
            plain.push(plain_byte);
            rest = after;
            continue;
        }
        let (length, digits) = match first {
            b'%' => (2, Some(after)),
            b'\\' => (4, after.strip_prefix(b"u")),
            _ => (0, None),
        };
        let Some((code, after)) = digits.and_then(|digits| hexadecimal(digits, length)) else {
            plain.push(*first);
            rest = after;
            continue;
        };
        match (u8::try_from(code), char::from_u32(code)) {
            (Ok(byte), _) if length == 2 => plain.push(byte),
            (_, Some(c)) => plain.extend(c.encode_utf8(&mut [0; 4]).bytes()),
            (_, None) => {} // half a character
        }
        rest = after;
    }
    plain
}

fn from_xml(text: &[u8]) -> Option<(u8, &[u8])> {
    const NAMES: [(&[u8], u8); 6] =
        [(b"&amp;", b'&'), (b"&lt;", b'<'), (b"&gt;", b'>'), (b"&quot;", b'"'), (b"&#39;", b'\''), (b"&apos;", b'\'')];
    NAMES.iter().find_map(|(name, plain)| Some((*plain, text.strip_prefix(*name)?)))
}

fn hexadecimal(text: &[u8], length: usize) -> Option<(u32, &[u8])> {
    let (digits, after) = text.split_at_checked(length)?;
    let code = digits
        .iter()
        .try_fold(0_u32, |code, digit| code.checked_mul(16)?.checked_add(char::from(*digit).to_digit(16)?))?;
    Some((code, after))
}

#[cfg(test)]
mod tests {
    use super::{Body, Data, FieldNumber, LeftOut, PageScript, Privacy, TypedBy, TypedText};
    use crate::chromium::{ContextId, SessionId};

    fn page() -> PageScript {
        PageScript { session: SessionId("1".to_owned()), context: ContextId(1) }
    }

    /// Each text in a field of its own.
    fn typed(texts: &[&str]) -> Privacy {
        let mut privacy = Privacy::new(Data::MadeUp);
        for (number, text) in (0..).zip(texts) {
            privacy.on_typed((page(), FieldNumber(number), TypedBy::Value), TypedText((*text).to_owned()));
        }
        privacy
    }

    #[test]
    fn a_typed_secret_is_found_in_every_spelling() {
        for (secret, spelled) in [
            ("Secret &1", "a=Secret+%261&b=2"),
            ("Secret &1", "a=Secret%20%261"),
            ("Secret &1", "%257B%2522a%2522%253A%2522secret%2520%25261%2522%257D"),
            ("Secret &1", r#"{"a":"\u0053ecret \u00261"}"#),
            ("Pa\"ss\\w", r#"{"a":"{\"b\":\"Pa\\\"ss\\\\w\"}"}"#),
            ("Pässwört", "p%C3%A4ssw%C3%B6rt"),
            ("4111111111111111", "card=4111-1111 1111+1111"),
            ("4111 1111 1111 1111", r#"{"n":4111111111111111}"#),
            ("Secret &1", "U2VjcmV0ICYx"),
            ("Secret &1", "Authorization: Basic bWU6U2VjcmV0ICYx"), // me:Secret &1
            ("Secret &1", "eyJhIjoiU2VjcmV0ICYxIn0"),
            ("a?>~~?>b", "YT8-fn4_PmI"),
            ("123456", r#"{"code":123456}"#),
            ("123456", "n: 123 456"),
            ("123456", "at 5 123456"),
        ] {
            assert!(typed(&[secret]).holds_secret(spelled), "{secret} in {spelled}");
        }
        let quoted = "a\"b\\c&d";
        for spelled in ["ImFcImJcXGMmZCI", "ImElMjJiJTVDYyUyNmQi", "a&quot;b\\c&amp;d"] {
            assert!(typed(&[quoted]).holds_secret(spelled), "{spelled}");
        }
        assert!(typed(&["5311", "2723", "8456", "9012"]).holds_secret(r#"{"n":"5311272384569012"}"#));
        assert!(typed(&["731", "942"]).holds_secret("code=731942"));
        let code = typed(&["x", "Other", "1", "2", "3", "4", "5", "6"]);
        assert!(code.holds_secret("code=123456") && code.holds_secret(r#"["1","2","3","4","5","6"]"#));
    }

    #[test]
    fn other_texts_are_not_taken_for_a_secret() {
        for (secret, other) in [
            ("123", r#"{"at":1798213148108,"n":51234}"#),
            ("ab", "ab"),
            ("Secret &1", "Secret 1"),
            ("Secret &1", "%zz\\u00zz%"),
            ("4", "444"),
        ] {
            assert!(!typed(&[secret]).holds_secret(other), "{secret} in {other}");
        }
        let code = typed(&["1", "2", "3", "4", "5", "6"]);
        for other in [r#"{"point":[1,2]}"#, r#"{"box":[11,22]}"#, r#"{"price":"1,250.00"}"#, r#"{"id":234}"#] {
            assert!(!code.holds_secret(other), "{other}");
        }
    }

    #[test]
    fn an_earlier_secret_is_still_known() {
        let mut privacy = typed(&["Secret-one"]);
        for text in ["", "S", "Secret-two", "Secret-two!"] {
            privacy.on_typed((page(), FieldNumber(0), TypedBy::Value), TypedText(text.to_owned()));
        }
        assert!(privacy.holds_secret("Secret-one") && privacy.holds_secret("Secret-two"));
        assert!(!format!("{privacy:?}").contains("Secret-"), "a debug text shows it");
        assert!(matches!(privacy.body(Ok("other".to_owned())), Body::Text { .. }));
        privacy.on_unseen();
        assert!(matches!(privacy.body(Ok("other".to_owned())), Body::LeftOut { because: LeftOut::HoldsSecret }));
    }
}
