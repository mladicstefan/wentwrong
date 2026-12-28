//! F9: the mark in the recording, its evidence, the popup, and the trace that runs until then.

use crate::address::Data;
use crate::chromium::{
    BringToFront, CaptureScreenshot, CloseStream, EndTracing, GetAccessibilityTree, ReadPage, ReadStream, StartTracing,
    StreamHandle, TraceConfig,
};
use crate::log::{Dropped, LeftOut, Part, PartName, Recorded, Source, TabNumber, now};
use crate::page::words;
use crate::page_messages::{Description, MarkNumber, Millis, Place, SavedEvent, Secrets, ToPage};
use crate::pipe::PipeError;
use crate::session::{Session, SessionError, Waiting};
use crate::steps::shortened;
use crate::targets::PageScript;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::time::{Duration, Instant};

/// The app is stopped while the user waits for the popup, so it opens after this even without a screenshot.
const POPUP_WAITS_AT_MOST: Duration = Duration::from_secs(3);
const EVIDENCE_TAKES_AT_MOST: Duration = Duration::from_secs(20);
/// Characters of an event in the list of the popup.
const LISTED: usize = 40;
const TRACE_BUFFER_KB: u32 = 64 * 1024;
const TRACE_CHUNK: u32 = 1024 * 1024;
const TRACED: [&str; 5] =
    ["devtools.timeline", "loading", "blink.user_timing", "latencyInfo", "disabled-by-default-v8.cpu_profiler"];

#[derive(Debug, Default)]
pub(crate) struct Marks {
    last: u32,
    /// Those with words, so the user can add to them. The newest is last.
    events: Vec<SavedEvent>,
    open: Option<Mark>,
    /// The frame where F9 was pressed. It keeps keys from the app until the popup is gone.
    asked_in: Option<PageScript>,
    popup_in: Option<PageScript>,
    trace: Trace,
}

#[derive(Debug)]
struct Mark {
    number: MarkNumber,
    /// When F9 was pressed.
    at: Millis,
    source: Source,
    place: Place,
    /// Where the popup is.
    top: PageScript,
    parts: BTreeMap<PartName, Part>,
    popup: Popup,
    /// The earlier event that the user chose in the popup.
    adds_to: Option<MarkNumber>,
    /// Missing parts count as failed after this.
    evidence_until: Instant,
}

#[derive(Debug, PartialEq, Eq)]
enum Popup {
    WaitsForScreenshot { until: Instant },
    Open,
    Sent,
}

/// Chromium keeps the newest part of the trace in a ring until it is told to end.
#[derive(Debug, Default)]
enum Trace {
    #[default]
    Off,
    Running,
    /// Without a mark it is thrown away.
    Ending {
        mark: Option<MarkNumber>,
    },
    Reading {
        mark: MarkNumber,
        stream: StreamHandle,
        file: File,
    },
}

impl Marks {
    pub(crate) fn is_open_in(&self, tab: Option<TabNumber>) -> bool {
        self.open.as_ref().is_some_and(|mark| mark.source.tab == tab)
    }

    /// Whether the popup was opened by this page script. Its last words can come after its mark is done.
    pub(crate) fn is_popup_in(&self, script: &PageScript) -> bool {
        self.popup_in.as_ref() == Some(script)
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        let mark = self.open.as_ref()?;
        let evidence = (mark.parts.len() < PartName::ALL.len()).then_some(mark.evidence_until);
        match mark.popup {
            Popup::WaitsForScreenshot { until } => Some(until),
            Popup::Open | Popup::Sent => evidence,
        }
    }
}

impl Session<'_> {
    pub(crate) fn on_mark(
        &mut self,
        at: Millis,
        secrets: Secrets,
        source: Source,
        asked_in: PageScript,
    ) -> Result<(), SessionError> {
        // Another tab still waits for the user's words. They are not thrown away.
        if let Some(open) = self.marks.open.as_ref().filter(|open| open.source != source && open.popup != Popup::Sent) {
            let other = open.top.session.clone();
            let shown = self.browser.send(Some(&other), &BringToFront {})?;
            self.wait_for(shown, Some(other), Waiting::Nothing);
            return self.tell_closed(&asked_in);
        }
        self.drop_mark(Dropped::PressedAgain)?;
        self.on_popup_closed()?;
        let Some((top, place)) = self.targets.top_of(source.tab) else {
            self.problem("F9 was pressed in a tab without a page for the popup".to_owned())?;
            return self.tell_closed(&asked_in);
        };
        self.marks.popup_in = Some(top.clone());
        self.marks.asked_in = Some(asked_in).filter(|asked_in| *asked_in != top);
        self.marks.last = self.marks.last.saturating_add(1);
        let number = MarkNumber(self.marks.last);
        let _ = self.add(at, source, &Recorded::Mark { mark: number, place })?;

        let all = |because| PartName::ALL.map(|part| (part, Part::LeftOut { because })).into();
        let pictures = |because| {
            [PartName::Screenshot, PartName::Accessibility].map(|part| (part, Part::LeftOut { because })).into()
        };
        let parts = match (self.data(), place, secrets) {
            (Data::MayBeReal, ..) => all(LeftOut::DataMayBeReal),
            (Data::MadeUp, Place::Elsewhere, _) => all(LeftOut::PageIsElsewhere),
            (Data::MadeUp, Place::Recorded, Secrets::Readable) => pictures(LeftOut::PasswordOnScreen),
            (Data::MadeUp, Place::Recorded, Secrets::Unknown) => pictures(LeftOut::FrameOnScreen),
            (Data::MadeUp, Place::Recorded, Secrets::Hidden) => BTreeMap::new(),
        };
        let start = Instant::now();
        let after = |wait| start.checked_add(wait).unwrap_or(start);
        self.marks.open = Some(Mark {
            number,
            at,
            source,
            place,
            top: top.clone(),
            parts,
            popup: Popup::WaitsForScreenshot { until: after(POPUP_WAITS_AT_MOST) },
            adds_to: None,
            evidence_until: after(EVIDENCE_TAKES_AT_MOST),
        });
        // The page first, before the popup becomes a part of it.
        for part in PartName::ALL {
            if !self.has(part) {
                self.collect(number, part, &top)?;
            }
        }
        self.advance()
    }

    fn has(&self, part: PartName) -> bool {
        self.marks.open.as_ref().is_some_and(|mark| mark.parts.contains_key(&part))
    }

    fn collect(&mut self, mark: MarkNumber, part: PartName, top: &PageScript) -> Result<(), SessionError> {
        let to = Some(&top.session);
        let asked = match part {
            PartName::Screenshot => self.browser.send(to, &CaptureScreenshot { format: "webp", quality: 80 })?,
            PartName::Page => self.browser.send(
                to,
                &ReadPage {
                    function_declaration: "() => recorder.readPage()",
                    execution_context_id: top.context.clone(),
                    return_by_value: true,
                },
            )?,
            PartName::Accessibility => self.browser.send(to, &GetAccessibilityTree {})?,
            PartName::Trace => return self.end_trace_for(mark),
        };
        self.wait_for(asked, Some(top.session.clone()), Waiting::Part(mark, part));
        Ok(())
    }

    /// Saves one part, unless its mark is gone.
    pub(crate) fn on_part(
        &mut self,
        mark: MarkNumber,
        part: PartName,
        bytes: Result<Vec<u8>, String>,
    ) -> Result<(), SessionError> {
        // Too late: the mark is gone, or this part already counts as failed.
        if self.marks.open.as_ref().is_none_or(|open| open.number != mark || open.parts.contains_key(&part)) {
            return Ok(());
        }
        let saved = bytes.and_then(|bytes| {
            let written = self.recording.part_file(mark, part).and_then(|mut file| file.write_all(&bytes));
            written.map_err(|error| error.to_string())
        });
        self.finish_part(mark, part, saved)
    }

    fn finish_part(&mut self, mark: MarkNumber, part: PartName, saved: Result<(), String>) -> Result<(), SessionError> {
        if let Some(open) = self.marks.open.as_mut().filter(|open| open.number == mark) {
            // A part that already failed for being late stays failed.
            let _ = open.parts.entry(part).or_insert_with(|| match saved {
                Ok(()) => Part::Recorded { file: part.file() },
                Err(because) => Part::Failed { because },
            });
        }
        self.advance()
    }

    /// Opens the popup once the screenshot is done, and finishes the mark once everything is there.
    fn advance(&mut self) -> Result<(), SessionError> {
        let Some(mark) = &mut self.marks.open else { return Ok(()) };
        if matches!(mark.popup, Popup::WaitsForScreenshot { .. }) && mark.parts.contains_key(&PartName::Screenshot) {
            mark.popup = Popup::Open;
            let message = ToPage::OpenPopup {
                mark: mark.number,
                place: mark.place,
                words: words(self.settings.app.data),
                events: self.marks.events.iter().rev().cloned().collect(),
            };
            let top = mark.top.clone();
            return self.tell_popup(&top, &message);
        }
        if mark.popup != Popup::Sent || mark.parts.len() < PartName::ALL.len() {
            return Ok(());
        }
        let Some(mark) = self.marks.open.take() else { return Ok(()) };
        self.add_evidence(mark)
    }

    fn add_evidence(&mut self, mark: Mark) -> Result<(), SessionError> {
        if let Some(event) = mark.adds_to
            && let Err(error) = self.recording.move_parts(mark.number, event)
        {
            self.problem(format!("{} stays outside {}: {error}", mark.number.folder(), event.folder()))?;
        }
        let _ = self.add(now(), mark.source, &Recorded::Evidence { mark: mark.number, parts: mark.parts })?;
        self.recording.settle()?;
        self.tell_saved(&mark.top)
    }

    /// The page can be gone by now.
    fn tell_saved(&mut self, top: &PageScript) -> Result<(), SessionError> {
        let folder = self.recording.folder().display().to_string();
        let told = self.browser.tell(top, &ToPage::Saved { folder })?;
        self.wait_for(told, Some(top.session.clone()), Waiting::Nothing);
        Ok(())
    }

    fn tell_popup(&mut self, top: &PageScript, message: &ToPage) -> Result<(), SessionError> {
        let told = self.browser.tell(top, message)?;
        self.wait_for(told, Some(top.session.clone()), Waiting::Popup);
        Ok(())
    }

    fn tell_closed(&mut self, script: &PageScript) -> Result<(), SessionError> {
        let told = self.browser.tell(script, &ToPage::PopupClosed {})?;
        self.wait_for(told, Some(script.session.clone()), Waiting::Nothing);
        Ok(())
    }

    /// The app gets its keys back in the frame where F9 was pressed.
    pub(crate) fn on_popup_closed(&mut self) -> Result<(), SessionError> {
        let Some(asked_in) = self.marks.asked_in.take() else { return Ok(()) };
        let tab = self.targets.get(&asked_in.session).and_then(|target| target.source.tab);
        let told = self.browser.tell(&asked_in, &ToPage::PopupClosed {})?;
        self.wait_for(told, Some(asked_in.session), Waiting::FrameLowered(tab));
        Ok(())
    }

    /// Then nobody else gives the keys back to the pages around it.
    pub(crate) fn on_asking_frame_gone(&mut self, tab: Option<TabNumber>) -> Result<(), SessionError> {
        self.targets.top_of(tab).map_or(Ok(()), |(top, _)| self.tell_closed(&top))
    }

    pub(crate) fn on_popup_failed(&mut self, because: &str) -> Result<(), SessionError> {
        self.problem(format!("the popup failed: {because}"))?;
        self.on_popup_closed()
    }

    pub(crate) fn on_described(
        &mut self,
        text: Description,
        adds_to: Option<MarkNumber>,
        script: &PageScript,
    ) -> Result<(), SessionError> {
        let is_there = adds_to.is_none_or(|event| self.marks.events.iter().any(|saved| saved.mark == event));
        let is_from_popup = |mark: &&mut Mark| is_there && mark.popup == Popup::Open && mark.top == *script;
        let Some(mark) = self.marks.open.as_mut().filter(is_from_popup) else {
            let because = "this event is gone. Copy your text, then press Esc and F9 again".to_owned();
            let told = self.browser.tell(script, &ToPage::NotSaved { because })?;
            self.wait_for(told, Some(script.session.clone()), Waiting::Nothing);
            return Ok(());
        };
        mark.popup = Popup::Sent;
        mark.adds_to = adds_to;
        let (number, source, top) = (mark.number, mark.source, mark.top.clone());
        let event = SavedEvent { mark: number, at: mark.at, text: shortened(&text.0, LISTED) };
        // On disk before anything else, so the words are safe even if the rest fails.
        let written = self.add(now(), source, &Recorded::Described { mark: number, text, adds_to });
        if let Err(error) = written.and_then(|_| self.recording.settle()) {
            self.tell_popup(&top, &ToPage::NotSaved { because: error.to_string() })?;
            if let Some(mark) = &mut self.marks.open {
                mark.popup = Popup::Open;
            }
            return Ok(());
        }
        if adds_to.is_none() {
            self.marks.events.push(event);
        }
        self.advance()
    }

    /// Ends the open mark. Its words stay if they were already sent, its files go if not.
    pub(crate) fn drop_mark(&mut self, because: Dropped) -> Result<(), SessionError> {
        let Some(mut mark) = self.marks.open.take() else { return Ok(()) };
        if mark.popup == Popup::Sent {
            let lost = match because {
                Dropped::Cancelled | Dropped::PressedAgain => "F9 was pressed again before it was saved",
                Dropped::PageWasLoadedAgain => "the page was loaded again before it was saved",
                Dropped::TabClosed => "the tab was closed before it was saved",
                Dropped::PageCrashed => "the page crashed before it was saved",
                Dropped::ChromiumClosed => "Chromium was closed before it was saved",
            };
            for part in PartName::ALL {
                let _ = mark.parts.entry(part).or_insert_with(|| Part::Failed { because: lost.to_owned() });
            }
            return self.add_evidence(mark);
        }
        self.recording.delete_parts(mark.number)?;
        let _ = self.add(now(), mark.source, &Recorded::MarkDropped { mark: mark.number, because })?;
        Ok(())
    }

    pub(crate) fn on_mark_deadline(&mut self, reached: Instant) -> Result<(), SessionError> {
        let Some(mark) = &self.marks.open else { return Ok(()) };
        let number = mark.number;
        let late = |limit: Duration| Err(format!("no answer within {} seconds", limit.as_secs()));
        if matches!(mark.popup, Popup::WaitsForScreenshot { until } if until <= reached) {
            self.finish_part(number, PartName::Screenshot, late(POPUP_WAITS_AT_MOST))?;
        }
        if self.marks.open.as_ref().is_some_and(|mark| mark.evidence_until <= reached) {
            for part in PartName::ALL {
                self.finish_part(number, part, late(EVIDENCE_TAKES_AT_MOST))?;
            }
        }
        Ok(())
    }

    /// Runs the trace while the app is open in any tab. It covers all of Chromium.
    pub(crate) fn trace_only_the_app(&mut self) -> Result<(), SessionError> {
        match (&self.marks.trace, self.targets.app_is_open(), self.data()) {
            (Trace::Off, true, Data::MadeUp) => {
                let started = self.browser.send(
                    None,
                    &StartTracing {
                        transfer_mode: "ReturnAsStream",
                        stream_compression: "gzip",
                        trace_config: TraceConfig {
                            record_mode: "recordContinuously",
                            trace_buffer_size_in_kb: TRACE_BUFFER_KB,
                            included_categories: &TRACED,
                            excluded_categories: &["*"],
                        },
                    },
                )?;
                self.wait_for(started, None, Waiting::TraceStart);
                self.marks.trace = Trace::Running;
            }
            (Trace::Running, false, _) => self.end_trace(None)?,
            _ => {}
        }
        Ok(())
    }

    fn end_trace_for(&mut self, mark: MarkNumber) -> Result<(), SessionError> {
        if matches!(self.marks.trace, Trace::Running) {
            return self.end_trace(Some(mark));
        }
        self.finish_part(mark, PartName::Trace, Err("no trace was running yet".to_owned()))
    }

    fn end_trace(&mut self, mark: Option<MarkNumber>) -> Result<(), SessionError> {
        let asked = self.browser.send(None, &EndTracing {})?;
        self.wait_for(asked, None, Waiting::TraceEnd);
        self.marks.trace = Trace::Ending { mark };
        Ok(())
    }

    pub(crate) fn on_trace_complete(&mut self, stream: Option<StreamHandle>) -> Result<(), SessionError> {
        let Trace::Ending { mark } = std::mem::take(&mut self.marks.trace) else { return Ok(()) };
        let wanted = mark.filter(|mark| self.marks.open.as_ref().is_some_and(|open| open.number == *mark));
        match (stream, wanted) {
            (Some(stream), Some(mark)) => match self.recording.part_file(mark, PartName::Trace) {
                Ok(file) => {
                    self.marks.trace = Trace::Reading { mark, stream, file };
                    self.read_trace()
                }
                Err(error) => {
                    self.close_trace(&stream)?;
                    self.finish_part(mark, PartName::Trace, Err(error.to_string()))
                }
            },
            (Some(stream), None) => self.close_trace(&stream),
            (None, Some(mark)) => {
                self.finish_part(mark, PartName::Trace, Err("Chromium gave no trace".to_owned()))?;
                self.trace_only_the_app()
            }
            (None, None) => self.trace_only_the_app(),
        }
    }

    fn read_trace(&mut self) -> Result<(), SessionError> {
        if let Trace::Reading { stream, .. } = &self.marks.trace {
            let asked = self.browser.send(None, &ReadStream { handle: stream, size: TRACE_CHUNK })?;
            self.wait_for(asked, None, Waiting::TraceChunk);
        }
        Ok(())
    }

    fn close_trace(&mut self, stream: &StreamHandle) -> Result<(), SessionError> {
        let asked = self.browser.send(None, &CloseStream { handle: stream })?;
        self.wait_for(asked, None, Waiting::TraceClosed);
        self.trace_only_the_app()
    }

    pub(crate) fn on_trace_chunk(
        &mut self,
        chunk: Result<crate::chromium::Chunk, PipeError>,
    ) -> Result<(), SessionError> {
        let Trace::Reading { mark, stream, mut file } = std::mem::take(&mut self.marks.trace) else { return Ok(()) };
        let written = chunk
            .map_err(|error| error.to_string())
            .and_then(|chunk| file.write_all(&chunk.data.0).map(|()| chunk.eof).map_err(|error| error.to_string()));
        let done = match written {
            Ok(false) => {
                self.marks.trace = Trace::Reading { mark, stream, file };
                return self.read_trace();
            }
            Ok(true) => Ok(()),
            Err(because) => Err(because),
        };
        self.close_trace(&stream)?;
        self.finish_part(mark, PartName::Trace, done)
    }
}
