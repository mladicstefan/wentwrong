//! The parts of Chromium's protocol that this program uses, as types.
//! Names and meaning: <https://chromedevtools.github.io/devtools-protocol/>

use crate::page_messages::Millis;
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

pub(crate) trait Command: Serialize {
    const METHOD: &'static str;
    type Answer: DeserializeOwned;
}

/// One line per command: its name in the protocol, its fields and its answer.
macro_rules! commands {
    ($($(#[$note:meta])* $name:ident $(<$life:lifetime>)? = $method:literal
        { $($(#[$field_note:meta])* $field:ident: $type:ty),* } -> $answer:ty;)*) => {$(
        $(#[$note])*
        #[derive(Debug, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(crate) struct $name $(<$life>)? { $($(#[$field_note])* pub(crate) $field: $type),* }

        impl $(<$life>)? Command for $name $(<$life>)? {
            const METHOD: &'static str = $method;
            type Answer = $answer;
        }
    )*};
}

commands! {
    GetVersion = "Browser.getVersion" {} -> Version;
    /// New tabs, frames and workers wait until this program has set them up, so nothing of them is missed.
    AttachToAll = "Target.setAutoAttach" { auto_attach: bool, wait_for_debugger_on_start: bool, flatten: bool } -> Nothing;
    DetachFrom<'a> = "Target.detachFromTarget" { session_id: &'a SessionId } -> Nothing;
    RunIfWaiting = "Runtime.runIfWaitingForDebugger" {} -> Nothing;
    BringToFront = "Page.bringToFront" {} -> Nothing;
    EnablePage = "Page.enable" {} -> Nothing;
    EnableRuntime = "Runtime.enable" {} -> Nothing;
    EnableNetwork = "Network.enable" { max_post_data_size: u32 } -> Nothing;
    /// Needed for call stacks across `await`.
    EnableDebugger = "Debugger.enable" {} -> Ignored;
    /// Without it, a `debugger` line in the app would stop the page.
    SkipAllPauses = "Debugger.setSkipAllPauses" { skip: bool } -> Nothing;
    SetAsyncCallStackDepth = "Runtime.setAsyncCallStackDepth" { max_depth: u32 } -> Nothing;
    AddBinding<'a> = "Runtime.addBinding" { name: &'a str, execution_context_name: &'a str } -> Nothing;
    AddScript<'a> = "Page.addScriptToEvaluateOnNewDocument" {
        source: &'a str, world_name: &'a str, run_immediately: bool
    } -> Ignored;
    Navigate<'a> = "Page.navigate" { url: &'a str } -> Navigated;
    CallFunction<'a> = "Runtime.callFunctionOn" {
        function_declaration: &'a str, execution_context_id: ContextId, arguments: Vec<Argument>
    } -> Returned;
    ReadPage<'a> = "Runtime.callFunctionOn" {
        function_declaration: &'a str, execution_context_id: ContextId, return_by_value: bool
    } -> PageText;
    CaptureScreenshot<'a> = "Page.captureScreenshot" { format: &'a str, quality: u8 } -> Screenshot;
    GetAccessibilityTree = "Accessibility.getFullAXTree" {} -> Ignored;
    GetResponseBody<'a> = "Network.getResponseBody" { request_id: &'a RequestId } -> ResponseBody;
    StartTracing<'a> = "Tracing.start" {
        transfer_mode: &'a str, stream_compression: &'a str, trace_config: TraceConfig<'a>
    } -> Nothing;
    EndTracing = "Tracing.end" {} -> Nothing;
    ReadStream<'a> = "IO.read" { handle: &'a StreamHandle, size: u32 } -> Chunk;
    CloseStream<'a> = "IO.close" { handle: &'a StreamHandle } -> Nothing;
}

macro_rules! names {
    ($($name:ident($inner:ty)),*) => {$(
        #[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub(crate) struct $name(pub(crate) $inner);
    )*};
}
names!(SessionId(String), FrameId(String), RequestId(String), StreamHandle(String), ContextId(u64));

/// Tells `null` from nothing.
fn present<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Ignored>, D::Error> {
    Ignored::deserialize(from).map(Some)
}

/// An answer whose content is saved or passed on without looking inside.
pub(crate) type Ignored = Box<RawValue>;

#[derive(Debug, Deserialize)]
pub(crate) struct Nothing {}

#[derive(Debug, Deserialize)]
pub(crate) struct Version {
    pub(crate) product: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TargetInfo {
    #[serde(rename = "type")]
    pub(crate) kind: String,
    pub(crate) url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Attached {
    pub(crate) session_id: SessionId,
    pub(crate) target_info: TargetInfo,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Navigated {
    pub(crate) error_text: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Argument {
    pub(crate) value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Returned {
    pub(crate) exception_details: Option<ExceptionDetails>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PageText {
    pub(crate) result: TextObject,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TextObject {
    pub(crate) value: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Screenshot {
    pub(crate) data: Base64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResponseBody {
    pub(crate) body: String,
    pub(crate) base64_encoded: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TraceConfig<'a> {
    pub(crate) record_mode: &'a str,
    pub(crate) trace_buffer_size_in_kb: u32,
    pub(crate) included_categories: &'a [&'a str],
    pub(crate) excluded_categories: &'a [&'a str],
}

#[derive(Debug, Deserialize)]
pub(crate) struct Chunk {
    pub(crate) data: Base64,
    pub(crate) eof: bool,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Base64(pub(crate) Vec<u8>);

impl TryFrom<String> for Base64 {
    type Error = base64::DecodeError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text).map(Self)
    }
}

/// The events this program listens to.
#[derive(Debug)]
pub(crate) enum Event {
    Attached(Attached),
    Detached(Detached),
    TracingComplete(TracingComplete),
    /// Something in a tab, frame or worker.
    Inside(Box<Inside>),
}

#[derive(Debug)]
pub(crate) enum Inside {
    PageMessage(BindingCalled),
    ContextCreated(ContextCreated),
    ContextDestroyed(ContextDestroyed),
    ContextsCleared(Nothing),
    Crashed(Nothing),
    DocumentOpened(DocumentOpened),
    FrameNavigated(FrameNavigated),
    NavigatedWithinDocument(NavigatedWithinDocument),
    Console(ConsoleCalled),
    Exception(ExceptionThrown),
    RequestSent(RequestSent),
    ResponseReceived(ResponseReceived),
    LoadingFinished(LoadingFinished),
    LoadingFailed(LoadingFailed),
    ServerMessage(ServerMessage),
    SocketCreated(SocketCreated),
    SocketAsked(SocketAsked),
    SocketAnswered(SocketAnswered),
    SocketSent(SocketFrame),
    SocketGot(SocketFrame),
    SocketFailed(SocketFailed),
    SocketClosed(SocketClosed),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BindingCalled {
    pub(crate) payload: String,
    pub(crate) execution_context_id: ContextId,
}

#[derive(Debug, Deserialize)]
pub(crate) struct ContextCreated {
    pub(crate) context: Context,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Context {
    pub(crate) id: ContextId,
    pub(crate) origin: String,
    pub(crate) name: String,
    /// Not in workers.
    pub(crate) aux_data: Option<ContextFrame>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContextFrame {
    pub(crate) frame_id: FrameId,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContextDestroyed {
    pub(crate) execution_context_id: ContextId,
}

#[derive(Debug, Deserialize)]
pub(crate) struct FrameNavigated {
    pub(crate) frame: Frame,
}

/// The app replaces a page with `document.open()`.
#[derive(Debug, Deserialize)]
pub(crate) struct DocumentOpened {
    pub(crate) frame: Frame,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Frame {
    pub(crate) id: FrameId,
    pub(crate) parent_id: Option<FrameId>,
    pub(crate) url: String,
    /// What follows `#`, with it. Chromium leaves it out of `url`.
    #[serde(default)]
    pub(crate) url_fragment: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NavigatedWithinDocument {
    pub(crate) frame_id: FrameId,
    pub(crate) url: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConsoleCalled {
    #[serde(rename = "type")]
    pub(crate) level: String,
    pub(crate) args: Vec<RemoteObject>,
    pub(crate) execution_context_id: ContextId,
    pub(crate) timestamp: Millis,
    pub(crate) stack_trace: Option<StackTrace>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RemoteObject {
    pub(crate) class_name: Option<String>,
    pub(crate) description: Option<String>,
    /// Any JSON value, also `null`. It is only ever saved as text.
    #[serde(default, deserialize_with = "present")]
    pub(crate) value: Option<Box<RawValue>>,
    /// The first fields of an object, as Chromium's console shows them.
    pub(crate) preview: Option<Box<RawValue>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExceptionThrown {
    pub(crate) timestamp: Millis,
    pub(crate) exception_details: ExceptionDetails,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExceptionDetails {
    pub(crate) text: String,
    pub(crate) exception: Option<RemoteObject>,
    pub(crate) execution_context_id: Option<ContextId>,
    pub(crate) stack_trace: Option<StackTrace>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StackTrace {
    /// Why this part ran, such as `await` or `setTimeout`. Only on a `parent`.
    pub(crate) description: Option<String>,
    pub(crate) call_frames: Vec<CallFrame>,
    pub(crate) parent: Option<Box<StackTrace>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CallFrame {
    pub(crate) function_name: String,
    pub(crate) url: String,
    pub(crate) line_number: u32,
    pub(crate) column_number: u32,
}

/// Seconds on Chromium's own clock, which starts anywhere.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Deserialize)]
#[serde(transparent)]
pub(crate) struct Ticks(pub(crate) f64);

/// Seconds since 1970.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(transparent)]
pub(crate) struct Seconds(pub(crate) f64);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestSent {
    pub(crate) request_id: RequestId,
    #[serde(rename = "documentURL")]
    pub(crate) document_url: String,
    pub(crate) request: Request,
    pub(crate) timestamp: Ticks,
    pub(crate) wall_time: Seconds,
    pub(crate) initiator: Initiator,
    pub(crate) redirect_response: Option<Response>,
    #[serde(rename = "type")]
    pub(crate) kind: Option<String>,
    pub(crate) frame_id: Option<FrameId>,
}

pub(crate) type RawHeaders = BTreeMap<String, String>;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request {
    pub(crate) url: String,
    pub(crate) method: String,
    pub(crate) headers: RawHeaders,
    #[serde(default)]
    pub(crate) has_post_data: bool,
    /// Missing for files and for bodies longer than `max_post_data_size`.
    pub(crate) post_data_entries: Option<Vec<PostData>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PostData {
    pub(crate) bytes: Option<Base64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Initiator {
    pub(crate) stack: Option<StackTrace>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) mime_type: String,
    pub(crate) headers: RawHeaders,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResponseReceived {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) response: Response,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadingFinished {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoadingFailed {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) error_text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ServerMessage {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) event_name: String,
    pub(crate) data: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketCreated {
    pub(crate) request_id: RequestId,
    pub(crate) url: String,
    pub(crate) initiator: Option<Initiator>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketAsked {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) wall_time: Seconds,
    pub(crate) request: SocketHeaders,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SocketHeaders {
    pub(crate) headers: RawHeaders,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketAnswered {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) response: SocketResponse,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SocketResponse {
    pub(crate) status: u16,
    pub(crate) headers: RawHeaders,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketFrame {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) response: SocketPayload,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketPayload {
    /// 1 is text. Everything else comes as base64.
    pub(crate) opcode: u8,
    pub(crate) payload_data: String,
}

impl SocketPayload {
    pub(crate) const fn is_text(&self) -> bool {
        self.opcode == 1
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketFailed {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
    pub(crate) error_message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SocketClosed {
    pub(crate) request_id: RequestId,
    pub(crate) timestamp: Ticks,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TracingComplete {
    pub(crate) stream: Option<StreamHandle>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Detached {
    pub(crate) session_id: SessionId,
}
