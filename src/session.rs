//! What happens while the window is open: turns what Chromium and the page say into the recording.

use crate::address::{Address, Data, Origin};
use crate::chromium::{
    CallFunction, CaptureScreenshot, CloseStream, Command, ConsoleCalled, DocumentOpened, EndTracing, Event,
    ExceptionDetails, FrameNavigated, GetAccessibilityTree, GetResponseBody, GetVersion, Inside, Navigate, ReadPage,
    ReadStream, RemoteObject, SessionId, StartTracing,
};
use crate::log::{
    Argument, Body, Dropped, EventId, LeftOut, PartName, Recorded, Recording, Source, Stack, TabNumber, now,
};
use crate::marks::Marks;
use crate::page::Browser;
use crate::page_messages::{FromPage, MarkNumber, Millis, Place, TimedInput, Words};
use crate::pipe::{Answer, CommandId, Message, PipeError};
use crate::privacy::Privacy;
use crate::programs;
use crate::requests::{Requests, To};
use crate::settings::Settings;
use crate::targets::{Kind, PageScript, Target, Targets};
use std::collections::HashMap;
use std::io;
use std::time::{Duration, Instant};

/// The server's answers, and what the app sends.
pub(crate) const LONGEST_BODY: usize = 5_000_000;
const START_TAKES_AT_MOST: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub(crate) enum SessionError {
    #[error(transparent)]
    Pipe(#[from] PipeError),
    #[error("the recording can't be written: {0}")]
    Disk(#[from] io::Error),
    #[error("Chromium did not get ready within {} seconds", START_TAKES_AT_MOST.as_secs())]
    Silent,
    #[error("Chromium closed before it was ready. Is another recording still open?")]
    Closed,
}

/// What an answer is for.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Waiting {
    Version,
    /// One of the commands that prepare a tab, frame or worker.
    SetUp,
    /// Opening the start address.
    Open,
    /// A message to the popup.
    Popup,
    /// Something that may come too late, such as a word to a tab that has just closed.
    Nothing,
    /// A word to the frame where F9 was pressed. The app can have removed it.
    FrameLowered(Option<TabNumber>),
    Body(EventId, Source),
    Part(MarkNumber, PartName),
    TraceStart,
    TraceEnd,
    TraceChunk,
    TraceClosed,
}

/// The start address opens once the first tab is ready, so that nothing of it is missed.
#[derive(Debug)]
pub(crate) enum Start {
    WaitsForTab { until: Instant },
    SetsUp { until: Instant, tab: SessionId, left: usize },
    Done,
}

pub(crate) struct Session<'a> {
    pub(crate) browser: Browser,
    pub(crate) recording: Recording,
    pub(crate) settings: &'a Settings,
    /// With the tab, frame or worker that has to answer.
    waiting: HashMap<CommandId, (Option<SessionId>, Waiting)>,
    pub(crate) targets: Targets,
    pub(crate) marks: Marks,
    pub(crate) requests: Requests,
    pub(crate) privacy: Privacy,
    pub(crate) start: Start,
}

impl<'a> Session<'a> {
    pub(crate) fn start(browser: Browser, recording: Recording, settings: &'a Settings) -> Result<Self, SessionError> {
        let start = Instant::now();
        let mut session = Self {
            browser,
            recording,
            settings,
            waiting: HashMap::new(),
            targets: Targets::default(),
            marks: Marks::default(),
            requests: Requests::default(),
            privacy: Privacy::new(settings.app.data),
            start: Start::WaitsForTab { until: start.checked_add(START_TAKES_AT_MOST).unwrap_or(start) },
        };
        let asked = session.browser.send(None, &GetVersion {})?;
        session.wait_for(asked, None, Waiting::Version);
        Ok(session)
    }

    pub(crate) fn add(&mut self, at: Millis, source: Source, event: &Recorded) -> io::Result<EventId> {
        self.recording.add(at, source, event)
    }

    pub(crate) fn problem(&mut self, because: String) -> Result<(), SessionError> {
        let _ = self.add(now(), Source::default(), &Recorded::Problem { because })?;
        Ok(())
    }

    pub(crate) fn wait_for(&mut self, id: CommandId, from: Option<SessionId>, what: Waiting) {
        let _ = self.waiting.insert(id, (from, what));
    }

    pub(crate) fn take_waiting(&mut self, session: &SessionId) -> Vec<Waiting> {
        let is_from = |(from, _): &(Option<SessionId>, Waiting)| from.as_ref() == Some(session);
        self.waiting.extract_if(|_, waiting| is_from(waiting)).map(|(_, (_, waiting))| waiting).collect()
    }

    pub(crate) const fn data(&self) -> Data {
        self.privacy.data()
    }

    /// When [`Session::on_deadline`] wants to be called.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        match self.start {
            Start::WaitsForTab { until } | Start::SetsUp { until, .. } => Some(until),
            Start::Done => self.marks.deadline(),
        }
    }

    pub(crate) fn on_deadline(&mut self, reached: Instant) -> Result<(), SessionError> {
        match self.start {
            Start::WaitsForTab { until } | Start::SetsUp { until, .. } if until <= reached => Err(SessionError::Silent),
            Start::WaitsForTab { .. } | Start::SetsUp { .. } => Ok(()),
            Start::Done => self.on_mark_deadline(reached),
        }
    }

    /// Chromium is gone. The recording says what is missing because of that.
    pub(crate) fn finish(&mut self) -> Result<(), SessionError> {
        if !matches!(self.start, Start::Done) {
            return Err(SessionError::Closed);
        }
        self.drop_mark(Dropped::ChromiumClosed)?;
        let because = "Chromium was closed first";
        for (_, waiting) in std::mem::take(&mut self.waiting).into_values() {
            self.on_lost(waiting, because)?;
        }
        Ok(self.requests.end(None, because, &mut self.recording)?)
    }

    pub(crate) fn on_message(&mut self, message: Result<Message, PipeError>) -> Result<(), SessionError> {
        match message {
            Ok(Message::Event(session, event)) => self.on_event(session, event)?,
            Ok(Message::Answer(id, answer)) => {
                if let Some((from, waiting)) = self.waiting.remove(&id) {
                    self.on_answer(from.as_ref(), waiting, answer)?;
                }
            }
            Err(PipeError::Broken(error)) => return Err(PipeError::Broken(error).into()),
            Err(error @ (PipeError::Unreadable { .. } | PipeError::Refused { .. })) => {
                self.problem(error.to_string())?;
            }
        }
        Ok(())
    }

    fn on_answer(&mut self, from: Option<&SessionId>, waiting: Waiting, answer: Answer) -> Result<(), SessionError> {
        match waiting {
            Waiting::Version => {
                programs::stop_crash_reports(&self.settings.folder)?;
                let started = Recorded::Started {
                    format: 2,
                    recorder: env!("CARGO_PKG_VERSION"),
                    browser: answer.to::<GetVersion>()?.product,
                    address: Address::new(&self.settings.start.url, &self.privacy),
                    data: self.data(),
                };
                let _ = self.add(now(), Source::default(), &started)?;
                let asked = self.browser.attach_to_all(None)?;
                self.wait_for(asked, None, Waiting::SetUp);
                Ok(())
            }
            Waiting::SetUp => self.on_set_up(from, answer),
            Waiting::Open => match answer.to::<Navigate<'_>>() {
                Ok(opened) => {
                    opened.error_text.map_or(Ok(()), |error| self.problem(format!("page not opened: {error}")))
                }
                Err(error) => self.problem(error.to_string()),
            },
            Waiting::Popup => match answer.to::<CallFunction<'_>>().map(|returned| returned.exception_details) {
                Ok(None) => Ok(()),
                Ok(Some(details)) => self.on_popup_failed(&self.own_failure(&details)),
                Err(error) => self.on_popup_failed(&error.to_string()),
            },
            Waiting::Nothing => Ok(()),
            Waiting::FrameLowered(tab) => answer.done().or_else(|_| self.on_asking_frame_gone(tab)),
            Waiting::Body(request, source) => {
                let body = match answer.to::<GetResponseBody<'_>>() {
                    Ok(body) if body.body.len() > LONGEST_BODY => Body::LeftOut { because: LeftOut::TooLong },
                    Ok(body) if body.base64_encoded => Body::Base64 { text: body.body },
                    Ok(body) => Body::Text { text: body.body },
                    Err(error) => Body::Failed { because: error.to_string() },
                };
                let _ = self.add(now(), source, &Recorded::AnswerBody { request, body })?;
                Ok(())
            }
            Waiting::Part(mark, part) => {
                let bytes = match part {
                    PartName::Screenshot => answer.to::<CaptureScreenshot<'_>>().map(|shot| shot.data.0),
                    PartName::Page => answer.to::<ReadPage<'_>>().map(|page| page.result.value.into_bytes()),
                    PartName::Accessibility => {
                        answer.to::<GetAccessibilityTree>().map(|tree| tree.get().as_bytes().to_vec())
                    }
                    PartName::Trace => return Ok(()), // comes in chunks
                };
                self.on_part(mark, part, bytes.map_err(|error| error.to_string()))
            }
            Waiting::TraceStart => self.check::<StartTracing<'_>>(answer),
            Waiting::TraceEnd => self.check::<EndTracing>(answer),
            Waiting::TraceClosed => self.check::<CloseStream<'_>>(answer),
            Waiting::TraceChunk => self.on_trace_chunk(answer.to::<ReadStream<'_>>()),
        }
    }

    /// Whoever had to answer is gone.
    pub(crate) fn on_lost(&mut self, waiting: Waiting, because: &str) -> Result<(), SessionError> {
        match waiting {
            Waiting::Body(request, source) => {
                let body = Body::Failed { because: because.to_owned() };
                let _ = self.add(now(), source, &Recorded::AnswerBody { request, body })?;
                Ok(())
            }
            Waiting::Part(mark, part) => self.on_part(mark, part, Err(because.to_owned())),
            Waiting::Version
            | Waiting::SetUp
            | Waiting::Open
            | Waiting::Popup
            | Waiting::Nothing
            | Waiting::FrameLowered(_)
            | Waiting::TraceStart
            | Waiting::TraceEnd
            | Waiting::TraceChunk
            | Waiting::TraceClosed => Ok(()),
        }
    }

    fn check<C: Command>(&mut self, answer: Answer) -> Result<(), SessionError> {
        match answer.to::<C>() {
            Ok(_) => Ok(()),
            Err(error) => self.problem(error.to_string()),
        }
    }

    fn on_event(&mut self, from: Option<SessionId>, event: Event) -> Result<(), SessionError> {
        match event {
            Event::Attached(attached) => self.on_attached(from.as_ref(), &attached)?,
            Event::Detached(detached) => self.on_detached(&detached.session_id)?,
            Event::TracingComplete(complete) => self.on_trace_complete(complete.stream)?,
            Event::Inside(inside) => {
                if let Some(session) = from {
                    self.on_inside(&session, *inside)?;
                }
            }
        }
        Ok(())
    }

    fn on_inside(&mut self, session: &SessionId, event: Inside) -> Result<(), SessionError> {
        let app = &self.settings.start.origin;
        let Some(target) = self.targets.get(session) else { return Ok(()) };
        let source = target.source;
        let mut to = To {
            session,
            parent: target.parent.as_ref(),
            source,
            recording: &mut self.recording,
            privacy: &self.privacy,
            settings: self.settings,
        };
        match event {
            Inside::PageMessage(message) => {
                let script = PageScript { session: session.clone(), context: message.execution_context_id };
                match (target.page_script(&script.context), FromPage::parse(&message.payload)) {
                    (Some(place), Ok(said)) => self.on_page(said, source, place, script)?,
                    (Some(_), Err(error)) => {
                        self.problem(format!("the page script sent something unreadable: {error}"))?;
                    }
                    (None, _) => self.problem("a message came from outside the page script".to_owned())?,
                }
            }
            Inside::ContextCreated(created) => target.add_context(created.context, app),
            Inside::ContextDestroyed(gone) => target.remove_context(&gone.execution_context_id),
            Inside::ContextsCleared(_) => target.clear_contexts(),
            Inside::Crashed(_) => self.on_crashed(session)?,
            Inside::DocumentOpened(DocumentOpened { frame }) => {
                if let Some(context) = target.page_script_in(&frame.id) {
                    let script = PageScript { session: session.clone(), context };
                    let restarted = self.browser.restart(&script)?;
                    self.wait_for(restarted, Some(script.session), Waiting::Nothing);
                }
            }
            Inside::FrameNavigated(FrameNavigated { frame }) => {
                if let Kind::Tab { main_frame, .. } = &mut target.kind
                    && frame.parent_id.is_none()
                {
                    *main_frame = Some(frame.id);
                    if self.marks.is_open_in(source.tab) {
                        self.drop_mark(Dropped::PageWasLoadedAgain)?;
                    }
                    self.on_address(session, &format!("{}{}", frame.url, frame.url_fragment))?;
                }
            }
            Inside::NavigatedWithinDocument(moved) => {
                if matches!(&target.kind, Kind::Tab { main_frame, .. } if main_frame.as_ref() == Some(&moved.frame_id))
                {
                    self.on_address(session, &moved.url)?;
                }
            }
            Inside::Console(called) => {
                if target.is_app_code(&called.execution_context_id) {
                    self.on_console(source, called)?;
                }
            }
            Inside::Exception(thrown) => {
                let context = thrown.exception_details.execution_context_id.as_ref();
                if context.is_some_and(|id| target.page_script(id).is_some()) {
                    self.problem(format!("the page script failed: {}", self.own_failure(&thrown.exception_details)))?;
                } else if context.is_some_and(|id| target.is_app_code(id)) {
                    self.on_exception(source, thrown.timestamp, thrown.exception_details)?;
                }
            }
            Inside::RequestSent(sent) => {
                let is_app = target.is_app_document(&sent.document_url, sent.frame_id.as_ref(), app);
                self.requests.sent(sent, is_app, &mut to)?;
            }
            Inside::ResponseReceived(got) => self.requests.answered(got, &mut to)?,
            Inside::LoadingFinished(finished) => {
                if let Some(request) = self.requests.finished(&finished, &mut to)? {
                    let asked = GetResponseBody { request_id: &finished.request_id };
                    let asked = self.browser.send(Some(session), &asked)?;
                    self.wait_for(asked, Some(session.clone()), Waiting::Body(request, source));
                }
            }
            Inside::LoadingFailed(failed) => self.requests.failed(failed, &mut to)?,
            Inside::ServerMessage(message) => self.requests.message(message, &mut to)?,
            Inside::SocketCreated(created) => self.requests.socket_created(created, &to),
            Inside::SocketAsked(asked) => self.requests.socket_asked(asked, &mut to)?,
            Inside::SocketAnswered(got) => self.requests.socket_answered(got, &mut to)?,
            Inside::SocketSent(frame) => self.requests.socket_sent(frame, &mut to)?,
            Inside::SocketGot(frame) => self.requests.socket_got(frame, &mut to)?,
            Inside::SocketFailed(failed) => self.requests.socket_failed(failed, &mut to)?,
            Inside::SocketClosed(closed) => self.requests.socket_closed(&closed, &mut to)?,
        }
        Ok(())
    }

    fn on_page(
        &mut self,
        said: FromPage,
        source: Source,
        place: Place,
        script: PageScript,
    ) -> Result<(), SessionError> {
        match said {
            FromPage::Inputs { inputs } if place == Place::Recorded => {
                for TimedInput { at, input } in inputs {
                    let _ = self.add(at, source, &Recorded::Input(input))?;
                }
            }
            FromPage::TextFlickered { at, mut element, text, seen, lasted } if place == Place::Recorded => {
                // The page can show a typed password in a text.
                element.name = self.privacy.words_of_page(element.name);
                let text = self.privacy.words_of_page(text);
                let seen = seen.into_iter().map(|text| self.privacy.words_of_page(text)).collect();
                let _ = self.add(at, source, &Recorded::TextFlickered { element, text, seen, lasted })?;
            }
            FromPage::MarkAsked { at, secrets } => self.on_mark(at, secrets, source, script)?,
            FromPage::Described { text, adds_to } => self.on_described(text, adds_to, &script)?,
            FromPage::Cancelled {} if self.marks.is_popup_in(&script) => {
                self.drop_mark(Dropped::Cancelled)?;
                self.on_popup_closed()?;
            }
            FromPage::Closed {} if self.marks.is_popup_in(&script) => self.on_popup_closed()?,
            FromPage::Inputs { .. } | FromPage::TextFlickered { .. } | FromPage::Cancelled {} | FromPage::Closed {} => {
            }
            FromPage::SecretTyped { field, by, text } => self.privacy.on_typed((script, field, by), text),
            FromPage::SecretUnseen {} => self.privacy.on_unseen(),
        }
        Ok(())
    }

    fn on_address(&mut self, session: &SessionId, url: &str) -> Result<(), SessionError> {
        let is_app = Origin::of_document(url).as_ref() == Some(&self.settings.start.origin);
        let Some(Target { source, kind: Kind::Tab { place, .. }, .. }) = self.targets.get(session) else {
            return Ok(());
        };
        let source = *source;
        let before = std::mem::replace(place, if is_app { Place::Recorded } else { Place::Elsewhere });
        if is_app {
            let address = Address::new(url, &self.privacy);
            let _ = self.add(now(), source, &Recorded::Address { address })?;
        } else if before == Place::Recorded {
            let _ = self.add(now(), source, &Recorded::Left)?;
        }
        self.trace_only_the_app()
    }

    fn on_console(&mut self, source: Source, called: ConsoleCalled) -> Result<(), SessionError> {
        let privacy = &self.privacy;
        let arguments = called.args.into_iter().map(|argument| console_argument(argument, privacy)).collect();
        let stack = called.stack_trace.map(|trace| Stack::new(trace, privacy));
        let _ = self.add(called.timestamp, source, &Recorded::Console { level: called.level, arguments, stack })?;
        Ok(())
    }

    fn on_exception(&mut self, source: Source, at: Millis, details: ExceptionDetails) -> Result<(), SessionError> {
        let text = self.privacy.words(describe(&details));
        let stack = details.stack_trace.map(|trace| Stack::new(trace, &self.privacy));
        let of = details.exception.and_then(|exception| exception.class_name);
        let _ = self.add(at, source, &Recorded::Error { of, text, stack })?;
        Ok(())
    }

    /// An error of the recorder itself. Its text can hold something from the page.
    fn own_failure(&self, details: &ExceptionDetails) -> String {
        match self.privacy.words(describe(details)) {
            Words::Recorded { text } => text,
            Words::LeftOut {} => {
                details.exception.as_ref().and_then(|thrown| thrown.class_name.clone()).unwrap_or_default()
            }
        }
    }
}

fn describe(details: &ExceptionDetails) -> String {
    let thrown = details.exception.as_ref().and_then(|exception| {
        let value = exception.value.as_ref().map(|value| value.get().to_owned());
        exception.description.clone().or(value)
    });
    thrown.map_or_else(|| details.text.clone(), |thrown| format!("{}: {thrown}", details.text))
}

fn console_argument(argument: RemoteObject, privacy: &Privacy) -> Argument {
    let text = argument.description.unwrap_or_else(|| "undefined".to_owned());
    match (privacy.data(), argument.value.or(argument.preview)) {
        (Data::MadeUp, Some(value)) if !privacy.holds_secret(value.get()) => Argument::Recorded { value },
        (Data::MadeUp, None) if !privacy.holds_secret(&text) => Argument::Described { text },
        (Data::MadeUp | Data::MayBeReal, _) => Argument::LeftOut,
    }
}
