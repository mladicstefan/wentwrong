// The edge of the page script: what leaves for the program, and what comes in from it.
import type { FromPage, PageSettings, ToPage } from "./generated.ts";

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
  const { kind, mark, place, words, folder, because }: Fields = readFields(text);
  if (
    kind === "open-popup" &&
    typeof mark === "number" &&
    (place === "recorded" || place === "elsewhere") &&
    (words === "recorded" || words === "left-out")
  ) {
    return { kind, mark, place, words };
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
    "because" | "folder" | "kind" | "mark" | "nameAttribute" | "origin" | "place" | "words",
    unknown
  >
>;

const readFields = (text: string): Fields => {
  const parsed: unknown = JSON.parse(text);
  if (typeof parsed !== "object" || parsed === null) {
    throw new TypeError("the message is not an object");
  }
  return parsed;
};
