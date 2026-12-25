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
nameAttribute: AttributeName | null, };

export type MarkNumber = number;

export type Place = "recorded" | "elsewhere";

export type ToPage = { "kind": "open-popup", mark: MarkNumber, place: Place, words: WordsAre, } | { "kind": "saved", mark: MarkNumber, folder: string, } | { "kind": "not-saved", because: string, };

export type Millis = number;

export type Secrets = "hidden" | "readable";

export type Description = string;

export type Words = { "is": "recorded", text: string, } | { "is": "left-out", };

export type Element = { 
/**
 * The app's own name for it.
 */
id: string | null, role: string, name: Words, 
/**
 * Its place in the page, as a CSS selector.
 */
path: string, };

export type HeldKey = "alt" | "control" | "meta" | "shift";

export type Held = Array<HeldKey>;

export type Pointer = "mouse" | "pen" | "touch";

export type Key = { "is": "named", name: string, code: string, } | { "is": "text", text: string, code: string, } | { "is": "character", } | { "is": "secret", };

export type Input = { "input": "pointer-move", x: number, y: number, } | { "input": "pointer-down", x: number, y: number, button: number, pointer: Pointer, element: Element, } | { "input": "pointer-up", x: number, y: number, button: number, pointer: Pointer, element: Element, } | { "input": "pointer-cancel", pointer: Pointer, } | { "input": "wheel", x: number, y: number, right: number, down: number, held: Held, } | { "input": "scroll", left: number, top: number, element: Element, } | { "input": "key-down", key: Key, held: Held, element: Element, } | { "input": "key-up", key: Key, element: Element, } | { "input": "paste", text: Words, element: Element, } | { "input": "size", width: number, height: number, scale: number, };

export type TimedInput = { at: Millis, input: Input, };

export type FromPage = { "kind": "inputs", inputs: Array<TimedInput>, } | { "kind": "mark-asked", at: Millis, secrets: Secrets, } | { "kind": "described", text: Description, } | { "kind": "cancelled", };
