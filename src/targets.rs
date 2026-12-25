//! Everything Chromium runs that can belong to the app: tabs, frames with a process of their own, and workers.

use crate::address::Origin;
use crate::chromium::{Context, ContextId, FrameId, SessionId};
use crate::log::{Source, TabNumber, WorkerNumber};
use crate::page::WORLD;
use crate::page_messages::Place;
use std::collections::HashMap;

/// A place where a page script runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PageScript {
    pub(crate) session: SessionId,
    pub(crate) context: ContextId,
}

#[derive(Debug, Default)]
pub(crate) struct Targets {
    open: HashMap<SessionId, Target>,
    tabs: u32,
    workers: u32,
}

#[derive(Debug)]
pub(crate) struct Target {
    pub(crate) source: Source,
    pub(crate) kind: Kind,
    /// Where the page is that started this worker or holds this frame.
    pub(crate) parent: Option<SessionId>,
    contexts: HashMap<ContextId, Known>,
}

#[derive(Debug)]
pub(crate) enum Kind {
    Tab {
        main_frame: Option<FrameId>,
        /// Whether its address belongs to the app.
        place: Place,
    },
    /// A frame that Chromium keeps in a process of its own, because it has another address than its page.
    Frame,
    Worker,
}

#[derive(Debug)]
struct Known {
    is_page_script: bool,
    place: Place,
    frame: Option<FrameId>,
}

impl Targets {
    pub(crate) fn add_tab(&mut self, session: SessionId) -> Source {
        self.tabs = self.tabs.saturating_add(1);
        let source = Source { tab: Some(TabNumber(self.tabs)), worker: None };
        self.add(session, None, source, Kind::Tab { main_frame: None, place: Place::Elsewhere })
    }

    pub(crate) fn add_worker(&mut self, session: SessionId, parent: Option<SessionId>, of: Source) -> Source {
        self.workers = self.workers.saturating_add(1);
        self.add(session, parent, Source { tab: of.tab, worker: Some(WorkerNumber(self.workers)) }, Kind::Worker)
    }

    pub(crate) fn add_frame(&mut self, session: SessionId, parent: Option<SessionId>, of: Source) -> Source {
        self.add(session, parent, of, Kind::Frame)
    }

    fn add(&mut self, session: SessionId, parent: Option<SessionId>, source: Source, kind: Kind) -> Source {
        let _ = self.open.insert(session, Target { source, kind, parent, contexts: HashMap::new() });
        source
    }

    pub(crate) fn get(&mut self, session: &SessionId) -> Option<&mut Target> {
        self.open.get_mut(session)
    }

    pub(crate) fn close(&mut self, session: &SessionId) -> Option<Target> {
        self.open.remove(session)
    }

    pub(crate) fn has_tabs(&self) -> bool {
        self.open.values().any(|target| matches!(target.kind, Kind::Tab { .. }))
    }

    pub(crate) fn app_is_open(&self) -> bool {
        self.open.values().any(|target| matches!(target.kind, Kind::Tab { place: Place::Recorded, .. }))
    }

    /// The page script at the top of a tab, where the popup opens, and whether the app is there.
    pub(crate) fn top_of(&self, tab: Option<TabNumber>) -> Option<(PageScript, Place)> {
        self.open.iter().filter(|(_, target)| target.source.tab == tab).find_map(|(session, target)| {
            let Kind::Tab { main_frame, .. } = &target.kind else { return None };
            let is_top = |known: &Known| {
                // A new tab has no address yet, and then its only page script is the top one.
                known.is_page_script && (main_frame.is_none() || known.frame == *main_frame)
            };
            let (context, known) = target.contexts.iter().find(|(_, known)| is_top(known))?;
            Some((PageScript { session: session.clone(), context: context.clone() }, known.place))
        })
    }
}

impl Target {
    pub(crate) fn add_context(&mut self, context: Context, app: &Origin) {
        let place =
            if Origin::of_document(&context.origin).as_ref() == Some(app) { Place::Recorded } else { Place::Elsewhere };
        let frame = context.aux_data.map(|aux| aux.frame_id);
        // The app names its own workers, and there is no page script in them.
        let is_page_script = context.name == WORLD && !matches!(self.kind, Kind::Worker);
        let known = Known { is_page_script, place, frame };
        let _ = self.contexts.insert(context.id, known);
    }

    pub(crate) fn remove_context(&mut self, context: &ContextId) {
        let _ = self.contexts.remove(context);
    }

    pub(crate) fn clear_contexts(&mut self) {
        self.contexts.clear();
    }

    /// Where a page script runs. `None` if it isn't one.
    pub(crate) fn page_script(&self, context: &ContextId) -> Option<Place> {
        self.contexts.get(context).filter(|known| known.is_page_script).map(|known| known.place)
    }

    pub(crate) fn page_script_in(&self, frame: &FrameId) -> Option<ContextId> {
        let is_in = |known: &Known| known.is_page_script && known.frame.as_ref() == Some(frame);
        self.contexts.iter().find(|(_, known)| is_in(known)).map(|(context, _)| context.clone())
    }

    pub(crate) fn is_app_code(&self, context: &ContextId) -> bool {
        self.contexts.get(context).is_some_and(|known| !known.is_page_script && known.place == Place::Recorded)
    }

    /// Whether a request with this document comes from the app.
    pub(crate) fn is_app_document(&self, url: &str, frame: Option<&FrameId>, app: &Origin) -> bool {
        // An empty frame or one with `srcdoc` has no address of its own. Chromium knows whose it is.
        let is_apps_own =
            || self.contexts.values().any(|known| known.frame.as_ref() == frame && known.place == Place::Recorded);
        matches!(self.kind, Kind::Worker)
            || Origin::of_document(url).as_ref() == Some(app)
            || (url.starts_with("about:") && frame.is_some() && is_apps_own())
    }
}
