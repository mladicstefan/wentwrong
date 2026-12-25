// The edge of the page script: what leaves for the program, and what comes in from it.
import type { FromPage, PageSettings, SavedEvent, ToPage } from "./generated.ts";

/** Chromium puts this function only where the page script runs, so the app can't call it. */
declare const sendToRecorder: (text: string) => void;

/** Half of a character can't be read by the program. */
const whole = (_: string, value: unknown): unknown =>
  typeof value === "string" ? value.toWellFormed() : value;

export const send = (message: FromPage): void => {
  sendToRecorder(JSON.stringify(message, whole));
};

export const readSettings = (text: string): PageSettings => {
  const { origin, words, nameAttribute = null }: Fields = readFields(text);
  if (
    typeof origin === "string" &&
    (words === "recorded" || words === "left-out") &&
    (typeof nameAttribute === "string" || nameAttribute === null)
  ) {
    return { origin, words, nameAttribute };
  }
  throw new TypeError("the settings are wrong");
};

export const readMessage = (text: string): ToPage => {
  const { kind, mark, place, words, earlier, folder, because }: Fields = readFields(text);
  if (
    kind === "open-popup" &&
    typeof mark === "number" &&
    (place === "recorded" || place === "elsewhere") &&
    (words === "recorded" || words === "left-out") &&
    Array.isArray(earlier)
  ) {
    return { kind, mark, place, words, earlier: earlier.map((event) => readEvent(event)) };
  }
  if (kind === "popup-closed") {
    return { kind };
  }
  if (kind === "saved" && typeof folder === "string") {
    return { kind, folder };
  }
  if (kind === "not-saved" && typeof because === "string") {
    return { kind, because };
  }
  throw new TypeError("the message is unknown");
};

type Fields = Partial<
  Record<
    | "at"
    | "because"
    | "earlier"
    | "folder"
    | "kind"
    | "mark"
    | "nameAttribute"
    | "origin"
    | "place"
    | "text"
    | "words",
    unknown
  >
>;

const fieldsOf = (value: unknown): Fields => {
  if (typeof value !== "object" || value === null) {
    throw new TypeError("the message is not an object");
  }
  return value;
};

const readFields = (text: string): Fields => fieldsOf(JSON.parse(text));

const readEvent = (event: unknown): SavedEvent => {
  const { mark, at, text } = fieldsOf(event);
  if (typeof mark === "number" && typeof at === "number" && typeof text === "string") {
    return { mark, at, text };
  }
  throw new TypeError("an earlier event is wrong");
};
