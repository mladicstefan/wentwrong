//! F9: the mark in the recording, its evidence, the popup, and the trace that runs until then.

use crate::address::Data;
use crate::chromium::{
    CaptureScreenshot, CloseStream, ContextId, EndTracing, GetAccessibilityTree, ReadPage, ReadStream, StartTracing,
    StreamHandle, TraceConfig,
};
use crate::log::{Dropped, LeftOut, Part, PartName, Recorded, now};
use crate::page::words;
use crate::page_messages::{Description, MarkNumber, Millis, Place, Secrets, ToPage};
use crate::pipe::PipeError;
use crate::session::{Session, SessionError, Waiting};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::time::{Duration, Instant};

/// The app is stopped while the user waits for the popup, so it opens after this even without a screenshot.
const POPUP_WAITS_AT_MOST: Duration = Duration::from_secs(3);
const EVIDENCE_TAKES_AT_MOST: Duration = Duration::from_secs(20);
const TRACE_BUFFER_KB: u32 = 64 * 1024;
const TRACE_CHUNK: u32 = 1024 * 1024;
const TRACED: [&str; 5] =
    ["devtools.timeline", "loading", "blink.user_timing", "latencyInfo", "disabled-by-default-v8.cpu_profiler"];

#[derive(Debug, Default)]
pub(crate) struct Marks {
    last: u32,
    open: Option<Mark>,
    trace: Trace,
}

#[derive(Debug)]
struct Mark {
    number: MarkNumber,
    place: Place,
    context: ContextId,
    parts: BTreeMap<PartName, Part>,
    popup: Popup,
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
    pub(crate) fn on_mark(&mut self, at: Millis, secrets: Secrets, context: &ContextId) -> Result<(), SessionError> {
        self.drop_mark(Dropped::PressedAgain)?;
        self.marks.last = self.marks.last.saturating_add(1);
        let number = MarkNumber(self.marks.last);
        let _ = self.add(at, &Recorded::Mark { mark: number, place: self.place })?;

        let all = |because| PartName::ALL.map(|part| (part, Part::LeftOut { because })).into();
        let pictures = |because| {
            [PartName::Screenshot, PartName::Accessibility].map(|part| (part, Part::LeftOut { because })).into()
        };
        let parts = match (self.data(), self.place, secrets) {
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
            place: self.place,
            context: context.clone(),
            parts,
            popup: Popup::WaitsForScreenshot { until: after(POPUP_WAITS_AT_MOST) },
            evidence_until: after(EVIDENCE_TAKES_AT_MOST),
        });
        // The page first, before the popup becomes a part of it.
        for part in PartName::ALL {
            if !self.has(part) {
                self.collect(number, part, context)?;
            }
        }
        self.advance()
    }

    fn has(&self, part: PartName) -> bool {
        self.marks.open.as_ref().is_some_and(|mark| mark.parts.contains_key(&part))
    }

    fn collect(&mut self, mark: MarkNumber, part: PartName, context: &ContextId) -> Result<(), SessionError> {
        let asked = match part {
            PartName::Screenshot => self.page.send(&CaptureScreenshot { format: "webp", quality: 80 })?,
            PartName::Page => self.page.send(&ReadPage {
                function_declaration: "() => recorder.readPage()",
                execution_context_id: context.clone(),
                return_by_value: true,
            })?,
            PartName::Accessibility => self.page.send(&GetAccessibilityTree {})?,
            PartName::Trace => return self.end_trace_for(mark),
        };
        self.wait_for(asked, Waiting::Part(mark, part));
        Ok(())
    }

    /// Saves one part, unless its mark is gone.
    pub(crate) fn on_part(
        &mut self,
        mark: MarkNumber,
        part: PartName,
        bytes: Result<Vec<u8>, PipeError>,
    ) -> Result<(), SessionError> {
        // Too late: the mark is gone, or this part already counts as failed.
        if self.marks.open.as_ref().is_none_or(|open| open.number != mark || open.parts.contains_key(&part)) {
            return Ok(());
        }
        let saved = bytes.map_err(|error| error.to_string()).and_then(|bytes| {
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
            let message =
                ToPage::OpenPopup { mark: mark.number, place: mark.place, words: words(self.settings.app.data) };
            let told = self.page.tell(&mark.context, &message)?;
            self.wait_for(told, Waiting::Popup);
            return Ok(());
        }
        if mark.popup != Popup::Sent || mark.parts.len() < PartName::ALL.len() {
            return Ok(());
        }
        let Some(mark) = self.marks.open.take() else { return Ok(()) };
        let _ = self.add(now(), &Recorded::Evidence { mark: mark.number, parts: mark.parts })?;
        self.recording.settle()?;
        let folder = self.recording.folder().display().to_string();
        let told = self.page.tell(&mark.context, &ToPage::Saved { folder })?;
        self.wait_for(told, Waiting::Popup);
        Ok(())
    }

    pub(crate) fn on_described(&mut self, text: Description) -> Result<(), SessionError> {
        let Some(mark) = self.marks.open.as_mut().filter(|mark| mark.popup == Popup::Open) else {
            return self.problem("a description came without a mark".to_owned());
        };
        mark.popup = Popup::Sent;
        let (number, context) = (mark.number, mark.context.clone());
        // On disk before anything else, so the words are safe even if the rest fails.
        let written = self.add(now(), &Recorded::Described { mark: number, text });
        if let Err(error) = written.and_then(|_| self.recording.settle()) {
            let told = self.page.tell(&context, &ToPage::NotSaved { because: error.to_string() })?;
            self.wait_for(told, Waiting::Popup);
            if let Some(mark) = &mut self.marks.open {
                mark.popup = Popup::Open;
            }
            return Ok(());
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
                Dropped::ChromiumClosed => "Chromium was closed before it was saved",
            };
            for part in PartName::ALL {
                let _ = mark.parts.entry(part).or_insert_with(|| Part::Failed { because: lost.to_owned() });
            }
            let _ = self.add(now(), &Recorded::Evidence { mark: mark.number, parts: mark.parts })?;
            return Ok(());
        }
        self.recording.delete_parts(mark.number)?;
        let _ = self.add(now(), &Recorded::MarkDropped { mark: mark.number, because })?;
        Ok(())
    }

    pub(crate) fn on_deadline(&mut self, reached: Instant) -> Result<(), SessionError> {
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

    /// Runs the trace while the app is on screen, and never anywhere else.
    pub(crate) fn trace_only_the_app(&mut self) -> Result<(), SessionError> {
        match (&self.marks.trace, self.place, self.data()) {
            (Trace::Off, Place::Recorded, Data::MadeUp) => {
                let started = self.page.send(&StartTracing {
                    transfer_mode: "ReturnAsStream",
                    stream_compression: "gzip",
                    trace_config: TraceConfig {
                        record_mode: "recordContinuously",
                        trace_buffer_size_in_kb: TRACE_BUFFER_KB,
                        included_categories: &TRACED,
                        excluded_categories: &["*"],
                    },
                })?;
                self.wait_for(started, Waiting::TraceStart);
                self.marks.trace = Trace::Running;
            }
            (Trace::Running, Place::Elsewhere, _) => self.end_trace(None)?,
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
        let asked = self.page.send(&EndTracing {})?;
        self.wait_for(asked, Waiting::TraceEnd);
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
            let asked = self.page.send(&ReadStream { handle: stream, size: TRACE_CHUNK })?;
            self.wait_for(asked, Waiting::TraceChunk);
        }
        Ok(())
    }

    fn close_trace(&mut self, stream: &StreamHandle) -> Result<(), SessionError> {
        let asked = self.page.send(&CloseStream { handle: stream })?;
        self.wait_for(asked, Waiting::TraceClosed);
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
