// Written from src/page_messages.rs by `cargo test`. Change the types there.

export type Origin = string;

export type AttributeName = string;

export type WordsAre = "recorded" | "left-out";

export type PageSettings = { 
/**
 * The page script records nothing anywhere else.
 */
origin: Origin, words: WordsAre, 
/**
 * The attribute with the app's own name for a control, such as `data-feature`.
 */
nameAttribute: AttributeName, };

export type MarkNumber = number;

export type SavedEvent = { mark: MarkNumber, 
/**
 * When F9 was pressed.
 */
at: Millis, 
/**
 * Its beginning is enough to recognise it.
 */
text: string, };

export type Place = "recorded" | "elsewhere";

export type ToPage = { "kind": "open-popup", mark: MarkNumber, place: Place, words: WordsAre, 
/**
 * What the user can add to instead. The newest is first.
 */
events: Array<SavedEvent>, } | { "kind": "saved", folder: string, } | { "kind": "not-saved", because: string, } | { "kind": "popup-closed", };

export type Millis = number;

export type Secrets = "hidden" | "readable" | "unknown";

export type Description = string;

export type FieldNumber = number;

export type TypedBy = "value" | "keys";

export type TypedText = string;

export type Words = { "is": "recorded", text: string, } | { "is": "left-out", };

export type Bounds = { x: number, y: number, width: number, height: number, };

export type Element = { 
/**
 * The app's own name for it.
 */
id: string | null, role: string, name: Words, 
/**
 * Its place in the page, as a CSS selector. ` >>> ` goes into a frame or a component.
 * It begins with `?` inside a frame whose own page can't be seen.
 */
path: string, 
/**
 * `None` for a secret field, because some grow with their text.
 */
bounds: Bounds | null, };

export type HeldKey = "alt" | "control" | "meta" | "shift";

export type Held = Array<HeldKey>;

export type Pointer = "mouse" | "pen" | "touch";

export type Key = { "is": "named", name: string, code: string, } | { "is": "text", text: string, code: string, } | { "is": "character", } | { "is": "secret", };

export type Input = { "input": "pointer-move", x: number, y: number, } | { "input": "pointer-down", x: number, y: number, button: number, pointer: Pointer, element: Element, } | { "input": "pointer-up", x: number, y: number, button: number, pointer: Pointer, element: Element, } | { "input": "pointer-cancel", pointer: Pointer, } | { "input": "wheel", x: number, y: number, right: number, down: number, held: Held, } | { "input": "scroll", left: number, top: number, element: Element, } | { "input": "key-down", key: Key, held: Held, 
/**
 * The key is being held down. Older recordings don't say it.
 */
repeat: boolean, element: Element, } | { "input": "key-up", key: Key, element: Element, } | { "input": "paste", text: Words, element: Element, } | { "input": "size", width: number, height: number, scale: number, };

export type TimedInput = { at: Millis, input: Input, };

export type FromPage = { "kind": "inputs", inputs: Array<TimedInput>, } | { "kind": "mark-asked", at: Millis, secrets: Secrets, } | { "kind": "described", text: Description, 
/**
 * An earlier event of this recording. `None` makes a new one.
 */
adds_to: MarkNumber | null, } | { "kind": "cancelled", } | { "kind": "text-flickered", at: Millis, element: Element, text: Words, seen: Array<Words>, lasted: Millis, } | { "kind": "secret-typed", field: FieldNumber, by: TypedBy, text: TypedText, } | { "kind": "secret-unseen", } | { "kind": "closed", };
