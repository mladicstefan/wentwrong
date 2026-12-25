//! What happens while the window is open: turns what Chromium and the page say into the recording.

use crate::address::{Address, Data, Origin};
use crate::chromium::{
    CallFunction, CaptureScreenshot, CloseStream, Command, ConsoleCalled, Context, ContextId, EndTracing, Event,
    ExceptionDetails, FrameId, FrameNavigated, GetAccessibilityTree, GetResponseBody, Navigate, ReadPage, ReadStream,
    RemoteObject, StartTracing, Version,
};
use crate::log::{Argument, Body, Dropped, EventId, LeftOut, PartName, Recorded, Recording, Stack, now};
use crate::marks::Marks;
use crate::page::{Page, WORLD};
use crate::page_messages::{FromPage, Millis, Place, TimedInput, Words};
use crate::pipe::{Answer, CommandId, Message, PipeError};
use crate::requests::Requests;
use crate::settings::Settings;
use std::collections::{HashMap, HashSet};
use std::io;
use std::time::Instant;

const LONGEST_ANSWER: usize = 5_000_000;

#[derive(Debug, thiserror::Error)]
pub(crate) enum SessionError {
    #[error(transparent)]
    Pipe(#[from] PipeError),
    #[error("the recording can't be written: {0}")]
    Disk(#[from] io::Error),
}

/// What an answer is for.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Waiting {
    /// Opening the start address.
    Open,
    /// A message to the popup.
    Popup,
    Body(EventId),
    Part(crate::page_messages::MarkNumber, PartName),
    TraceStart,
    TraceEnd,
    TraceChunk,
    TraceClosed,
}

pub(crate) struct Session<'a> {
    pub(crate) page: Page,
    pub(crate) recording: Recording,
    pub(crate) settings: &'a Settings,
    pub(crate) waiting: HashMap<CommandId, Waiting>,
    pub(crate) place: Place,
    pub(crate) marks: Marks,
    requests: Requests,
    main_frame: Option<FrameId>,
    /// The places where the app's own code runs, and where the page script runs.
    app_contexts: HashSet<ContextId>,
    recorder_contexts: HashSet<ContextId>,
}

/// Whether to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    GoOn,
    Stop,
}

impl<'a> Session<'a> {
    pub(crate) fn start(
        page: Page,
        version: Version,
        recording: Recording,
        settings: &'a Settings,
    ) -> Result<Self, SessionError> {
        let mut session = Self {
            page,
            recording,
            settings,
            waiting: HashMap::new(),
            place: Place::Elsewhere,
            marks: Marks::default(),
            requests: Requests::default(),
            main_frame: None,
            app_contexts: HashSet::new(),
            recorder_contexts: HashSet::new(),
        };
        let _ = session.add(
            now(),
            &Recorded::Started {
                format: 1,
                recorder: env!("CARGO_PKG_VERSION"),
                browser: version.product,
                address: Address::new(&settings.start.url, settings.app.data),
                data: settings.app.data,
            },
        )?;
        let opened = session.page.open(&settings.start.url)?;
        session.wait_for(opened, Waiting::Open);
        Ok(session)
    }

    pub(crate) fn add(&mut self, at: Millis, event: &Recorded) -> io::Result<EventId> {
        self.recording.add(at, event)
    }

    pub(crate) fn problem(&mut self, because: String) -> Result<(), SessionError> {
        let _ = self.add(now(), &Recorded::Problem { because })?;
        Ok(())
    }

    pub(crate) fn wait_for(&mut self, id: CommandId, what: Waiting) {
        let _ = self.waiting.insert(id, what);
    }

    pub(crate) const fn data(&self) -> Data {
        self.settings.app.data
    }

    /// When [`Session::on_deadline`] wants to be called.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.marks.deadline()
    }

    pub(crate) fn on_message(&mut self, message: Result<Message, PipeError>) -> Result<Next, SessionError> {
        match message {
            Ok(Message::Event(event)) => return self.on_event(event),
            Ok(Message::Answer(id, answer)) => {
                if let Some(waiting) = self.waiting.remove(&id) {
                    self.on_answer(waiting, answer)?;
                }
            }
            Err(PipeError::Broken(error)) => return Err(PipeError::Broken(error).into()),
            Err(error @ (PipeError::Unreadable { .. } | PipeError::Refused { .. })) => {
                self.problem(error.to_string())?;
            }
        }
        Ok(Next::GoOn)
    }

    fn on_answer(&mut self, waiting: Waiting, answer: Answer) -> Result<(), SessionError> {
        match waiting {
            Waiting::Open => match answer.to::<Navigate<'_>>() {
                Ok(opened) => {
                    opened.error_text.map_or(Ok(()), |error| self.problem(format!("page not opened: {error}")))
                }
                Err(error) => self.problem(error.to_string()),
            },
            Waiting::Popup => match answer.to::<CallFunction<'_>>().map(|returned| returned.exception_details) {
                Ok(None) => Ok(()),
                Ok(Some(details)) => self.problem(format!("the popup failed: {}", describe(&details))),
                Err(error) => self.problem(format!("the popup failed: {error}")),
            },
            Waiting::Body(request) => {
                let body = match answer.to::<GetResponseBody<'_>>() {
                    Ok(body) if body.body.len() > LONGEST_ANSWER => Body::LeftOut { because: LeftOut::TooLong },
                    Ok(body) if body.base64_encoded => Body::Base64 { text: body.body },
                    Ok(body) => Body::Text { text: body.body },
                    Err(error) => Body::Failed { because: error.to_string() },
                };
                let _ = self.add(now(), &Recorded::AnswerBody { request, body })?;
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
                self.on_part(mark, part, bytes)
            }
            Waiting::TraceStart => self.check::<StartTracing<'_>>(answer),
            Waiting::TraceEnd => self.check::<EndTracing>(answer),
            Waiting::TraceClosed => self.check::<CloseStream<'_>>(answer),
            Waiting::TraceChunk => self.on_trace_chunk(answer.to::<ReadStream<'_>>()),
        }
    }

    fn check<C: Command>(&mut self, answer: Answer) -> Result<(), SessionError> {
        match answer.to::<C>() {
            Ok(_) => Ok(()),
            Err(error) => self.problem(error.to_string()),
        }
    }

    fn on_event(&mut self, event: Event) -> Result<Next, SessionError> {
        match event {
            Event::PageMessage(message) if self.recorder_contexts.contains(&message.execution_context_id) => {
                match FromPage::parse(&message.payload) {
                    Ok(said) => self.on_page(said, &message.execution_context_id)?,
                    Err(error) => self.problem(format!("the page script sent something unreadable: {error}"))?,
                }
            }
            Event::PageMessage(_) => self.problem("a message came from outside the page script".to_owned())?,
            Event::ContextCreated(created) => self.on_context(created.context),
            Event::FrameNavigated(FrameNavigated { frame }) if frame.parent_id.is_none() => {
                self.main_frame = Some(frame.id);
                self.app_contexts.clear();
                self.recorder_contexts.clear();
                self.drop_mark(Dropped::PageWasLoadedAgain)?;
                self.on_address(&format!("{}{}", frame.url, frame.url_fragment))?;
            }
            Event::NavigatedWithinDocument(moved) => {
                if self.main_frame.as_ref() == Some(&moved.frame_id) {
                    self.on_address(&moved.url)?;
                }
            }
            Event::Console(called) => self.on_console(called)?,
            Event::Exception(thrown) => self.on_exception(thrown.timestamp, thrown.exception_details)?,
            Event::RequestSent(sent) => self.requests.sent(sent, &mut self.recording, self.settings)?,
            Event::ResponseReceived(got) => self.requests.answered(&got, &mut self.recording)?,
            Event::LoadingFinished(finished) => {
                if let Some(request) = self.requests.finished(&finished, &mut self.recording, self.settings)? {
                    let asked = self.page.send(&GetResponseBody { request_id: &finished.request_id })?;
                    self.wait_for(asked, Waiting::Body(request));
                }
            }
            Event::LoadingFailed(failed) => self.requests.failed(failed, &mut self.recording)?,
            Event::ServerMessage(message) => self.requests.message(message, &mut self.recording, self.settings)?,
            Event::TracingComplete(complete) => self.on_trace_complete(complete.stream)?,
            Event::Detached(detached) if self.page.is(&detached.session_id) => return Ok(Next::Stop),
            Event::FrameNavigated(_) | Event::Detached(_) => {}
        }
        Ok(Next::GoOn)
    }

    fn on_page(&mut self, said: FromPage, from: &ContextId) -> Result<(), SessionError> {
        match said {
            FromPage::Inputs { inputs } if self.place == Place::Recorded => {
                for TimedInput { at, input } in inputs {
                    let _ = self.add(at, &Recorded::Input(input))?;
                }
            }
            FromPage::Inputs { .. } => {}
            FromPage::MarkAsked { at, secrets } => self.on_mark(at, secrets, from)?,
            FromPage::Described { text } => self.on_described(text)?,
            FromPage::Cancelled {} => self.drop_mark(Dropped::Cancelled)?,
        }
        Ok(())
    }

    fn on_context(&mut self, context: Context) {
        if context.name == WORLD {
            let _ = self.recorder_contexts.insert(context.id);
        } else if Origin::of(&context.origin).as_ref() == Some(&self.settings.start.origin) {
            let _ = self.app_contexts.insert(context.id);
        }
    }

    fn on_address(&mut self, url: &str) -> Result<(), SessionError> {
        let before = self.place;
        if Origin::of(url).as_ref() == Some(&self.settings.start.origin) {
            self.place = Place::Recorded;
            let address = Address::new(url, self.data());
            let _ = self.add(now(), &Recorded::Address { address })?;
        } else {
            self.place = Place::Elsewhere;
            if before == Place::Recorded {
                let _ = self.add(now(), &Recorded::Left)?;
            }
        }
        self.trace_only_the_app()
    }

    fn on_console(&mut self, called: ConsoleCalled) -> Result<(), SessionError> {
        if !self.app_contexts.contains(&called.execution_context_id) {
            return Ok(());
        }
        let data = self.data();
        let arguments = called.args.into_iter().map(|argument| console_argument(argument, data)).collect();
        let stack = called.stack_trace.map(|trace| Stack::new(trace, data));
        let _ = self.add(called.timestamp, &Recorded::Console { level: called.level, arguments, stack })?;
        Ok(())
    }

    fn on_exception(&mut self, at: Millis, details: ExceptionDetails) -> Result<(), SessionError> {
        let context = details.execution_context_id.as_ref();
        if context.is_some_and(|id| self.recorder_contexts.contains(id)) {
            return self.problem(format!("the page script failed: {}", describe(&details)));
        }
        if !context.is_some_and(|id| self.app_contexts.contains(id)) {
            return Ok(());
        }
        let data = self.data();
        let text = match data {
            Data::MadeUp => Words::Recorded { text: describe(&details) },
            Data::MayBeReal => Words::LeftOut {},
        };
        let stack = details.stack_trace.map(|trace| Stack::new(trace, data));
        let of = details.exception.and_then(|exception| exception.class_name);
        let _ = self.add(at, &Recorded::Error { of, text, stack })?;
        Ok(())
    }
}

fn describe(details: &ExceptionDetails) -> String {
    let thrown = details.exception.as_ref().and_then(|exception| {
        let value = exception.value.as_ref().map(|value| value.get().to_owned());
        exception.description.clone().or(value)
    });
    thrown.map_or_else(|| details.text.clone(), |thrown| format!("{}: {thrown}", details.text))
}

fn console_argument(argument: RemoteObject, data: Data) -> Argument {
    match (data, argument.value.or(argument.preview), argument.description) {
        (Data::MayBeReal, ..) => Argument::LeftOut,
        (Data::MadeUp, Some(value), _) => Argument::Recorded { value },
        (Data::MadeUp, None, text) => Argument::Described { text: text.unwrap_or_else(|| "undefined".to_owned()) },
    }
}
