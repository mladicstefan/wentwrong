//! Tabs, frames and workers come and go. Each is set up before its first line of code runs.

use crate::address::{Address, Origin};
use crate::chromium::{Attached, DetachFrom, Navigate, RunIfWaiting, SessionId};
use crate::log::{Dropped, Recorded, Source, now};
use crate::page::Runs;
use crate::pipe::{Answer, PipeError};
use crate::session::{Session, SessionError, Start, Waiting};
use crate::targets::Kind;

impl Session<'_> {
    pub(crate) fn on_attached(&mut self, inside: Option<&SessionId>, new: &Attached) -> Result<(), SessionError> {
        let Attached { session_id: session, target_info: info } = new;
        let parent = inside.and_then(|session| self.targets.get(session)).map(|parent| parent.source);
        let is_app = Origin::of_document(&info.url).as_ref() == Some(&self.settings.start.origin);
        // Shared and service workers are also announced by each page that uses them. Those are ignored.
        let runs = match (info.kind.as_str(), parent) {
            ("page", None) => {
                let source = self.targets.add_tab(session.clone());
                let _ = self.add(now(), source, &Recorded::TabOpened)?;
                Runs::Page
            }
            ("iframe", Some(parent)) => {
                let _ = self.targets.add_frame(session.clone(), inside.cloned(), parent);
                Runs::Page
            }
            ("worker", Some(_)) | ("shared_worker" | "service_worker", None) if is_app => {
                let source = self.targets.add_worker(session.clone(), inside.cloned(), parent.unwrap_or_default());
                let address = Address::new(&info.url, &self.privacy);
                let _ = self.add(now(), source, &Recorded::WorkerStarted { of: info.kind.clone(), address })?;
                Runs::Worker
            }
            _ => {
                let _ = self.browser.send(Some(session), &RunIfWaiting {})?;
                let _ = self.browser.send(inside, &DetachFrom { session_id: session })?;
                return Ok(());
            }
        };
        let sent = self.browser.set_up(session, runs)?;
        if let (Start::WaitsForTab { until }, Runs::Page, None) = (&self.start, runs, parent) {
            self.start = Start::SetsUp { until: *until, tab: session.clone(), left: sent.len() };
        }
        for id in sent {
            self.wait_for(id, Some(session.clone()), Waiting::SetUp);
        }
        Ok(())
    }

    pub(crate) fn on_set_up(&mut self, session: Option<&SessionId>, answer: Answer) -> Result<(), SessionError> {
        let done = answer.done();
        let Start::SetsUp { tab, left, .. } = &mut self.start else {
            return done.or_else(|because| self.problem(format!("not everything is recorded: {because}")));
        };
        if Some(&*tab) != session {
            return Ok(());
        }
        if let Err(because) = done {
            // Without its first tab there is nothing to record.
            return Err(PipeError::Refused { what: "the first tab", because }.into());
        }
        *left = left.saturating_sub(1);
        if *left == 0 {
            let tab = tab.clone();
            self.start = Start::Done;
            let opened = self.browser.send(Some(&tab), &Navigate { url: &self.settings.start.url })?;
            self.wait_for(opened, Some(tab), Waiting::Open);
        }
        Ok(())
    }

    pub(crate) fn on_detached(&mut self, session: &SessionId) -> Result<(), SessionError> {
        let Some(target) = self.targets.close(session) else { return Ok(()) };
        self.end_everything_in(session, "its page was closed first")?;
        let source: Source = target.source;
        match target.kind {
            Kind::Tab { .. } => {
                let _ = self.add(now(), source, &Recorded::TabClosed)?;
                if self.marks.is_open_in(source.tab) {
                    self.drop_mark(Dropped::TabClosed)?;
                }
                self.trace_only_the_app()?;
                if !self.targets.has_tabs() {
                    self.browser.close();
                }
            }
            Kind::Worker => {
                let _ = self.add(now(), source, &Recorded::WorkerEnded)?;
            }
            Kind::Frame => {}
        }
        Ok(())
    }

    pub(crate) fn on_crashed(&mut self, session: &SessionId) -> Result<(), SessionError> {
        let Some(target) = self.targets.get(session) else { return Ok(()) };
        match target.kind {
            Kind::Tab { .. } => {}
            // Chromium says this of a worker that simply ends.
            Kind::Worker => return Ok(()),
            // The page around it lives on.
            Kind::Frame => {
                target.clear_contexts();
                return self.end_everything_in(session, "its frame crashed first");
            }
        }
        let source = target.source;
        target.clear_contexts();
        self.end_everything_in(session, "its page crashed first")?;
        let _ = self.add(now(), source, &Recorded::Crashed)?;
        if self.marks.is_open_in(source.tab) {
            self.drop_mark(Dropped::PageCrashed)?;
        }
        Ok(())
    }

    /// Nothing more comes from there, so the recording says what is missing.
    fn end_everything_in(&mut self, session: &SessionId, because: &str) -> Result<(), SessionError> {
        for waiting in self.take_waiting(session) {
            self.on_lost(waiting, because)?;
        }
        Ok(self.requests.end(Some(session), because, &mut self.recording)?)
    }
}
