//! What the app sends. It can hold a password that the user typed, so it is recorded only after
//! every open page of the app has said that it holds none. The password itself never leaves the page.

use crate::chromium::{Argument, AskPage, PostData, Request, SocketPayload};
use crate::credentials::clean_body;
use crate::log::{Body, EventId, LeftOut, Recorded, Side, Source};
use crate::page_messages::Millis;
use crate::session::{LONGEST_BODY, Session, SessionError, Waiting};
use std::collections::HashMap;

#[derive(Debug)]
pub(crate) struct Outgoing {
    pub(crate) request: EventId,
    pub(crate) at: Millis,
    pub(crate) source: Source,
    pub(crate) of: Of,
    pub(crate) text: Result<String, LeftOut>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Of {
    Request,
    Socket,
}

/// Waits for the answer of each page.
#[derive(Debug)]
pub(crate) struct Checked {
    outgoing: Outgoing,
    left: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CheckId(u64);

#[derive(Debug, Default)]
pub(crate) struct Checks {
    open: HashMap<u64, Checked>,
    last: u64,
}

pub(crate) fn text_of_request(request: &mut Request) -> Result<String, LeftOut> {
    let entries = request.post_data_entries.take().unwrap_or_default();
    let parts: Option<Vec<Vec<u8>>> =
        entries.into_iter().map(|PostData { bytes }| bytes.map(|bytes| bytes.0)).collect();
    match parts {
        Some(parts) if !parts.is_empty() => text(parts.concat()),
        _ => Err(LeftOut::FileOrTooLong),
    }
}

pub(crate) fn text_of_message(message: SocketPayload) -> Result<String, LeftOut> {
    if message.is_text() { text(message.payload_data.into_bytes()) } else { Err(LeftOut::NotText) }
}

fn text(bytes: Vec<u8>) -> Result<String, LeftOut> {
    if bytes.len() > LONGEST_BODY {
        return Err(LeftOut::TooLong);
    }
    // Nobody can see whether a password is in a picture or something compressed.
    match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(text),
        Ok(_) | Err(_) => Err(LeftOut::NotText),
    }
}

impl Session<'_> {
    pub(crate) fn on_outgoing(&mut self, outgoing: Outgoing) -> Result<(), SessionError> {
        let Ok(text) = &outgoing.text else { return self.record_outgoing(outgoing) };
        let pages = self.targets.page_scripts_in_app();
        if pages.is_empty() {
            return self.record_outgoing(Outgoing { text: Err(LeftOut::NotChecked), ..outgoing });
        }
        self.checks.last = self.checks.last.saturating_add(1);
        let id = self.checks.last;
        let text = text.clone();
        let _ = self.checks.open.insert(id, Checked { outgoing, left: pages.len() });
        for (session, context) in pages {
            let asked = self.browser.send(
                Some(&session),
                &AskPage {
                    function_declaration: "text => recorder.holdsSecret(text)",
                    execution_context_id: context,
                    arguments: vec![Argument { value: text.clone() }],
                    return_by_value: true,
                },
            )?;
            self.wait_for(asked, Some(session), Waiting::Check(CheckId(id)));
        }
        Ok(())
    }

    /// One page has answered, or `None` if it can't any more.
    pub(crate) fn on_checked(&mut self, id: CheckId, holds: Option<bool>) -> Result<(), SessionError> {
        let CheckId(id) = id;
        let Some(mut checked) = self.checks.open.remove(&id) else { return Ok(()) };
        checked.left = checked.left.saturating_sub(1);
        let outgoing = &mut checked.outgoing;
        match holds {
            Some(false) => {}
            Some(true) => outgoing.text = Err(LeftOut::HoldsSecret),
            None if matches!(outgoing.text, Err(LeftOut::HoldsSecret)) => {}
            None => outgoing.text = Err(LeftOut::NotChecked),
        }
        if checked.left == 0 {
            return self.record_outgoing(checked.outgoing);
        }
        let _ = self.checks.open.insert(id, checked);
        Ok(())
    }

    fn record_outgoing(&mut self, outgoing: Outgoing) -> Result<(), SessionError> {
        let Outgoing { request, at, source, of, text } = outgoing;
        let body = match text.and_then(|text| clean_body(&text).ok_or(LeftOut::HoldsSecret)) {
            Ok(text) => Body::Text { text },
            Err(because) => Body::LeftOut { because },
        };
        let event = match of {
            Of::Request => Recorded::RequestBody { request, body },
            Of::Socket => Recorded::SocketMessage { request, from: Side::App, body },
        };
        let _ = self.add(at, source, &event)?;
        Ok(())
    }
}
