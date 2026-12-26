// The page script. Rust starts it in every page before the app's own code, in a world of its own.
import { type Popup, openPopup } from "./popup.ts";
import { flush, recordInput } from "./input.ts";
import { readMessage, readSettings, send } from "./messages.ts";
import { focusOn, innermostFocus, pagesAround, scriptAtTop, scriptIn } from "./frames.ts";
import { framesInside, watchSecretFields } from "./secrets.ts";
import { makeShield } from "./shield.ts";
import { watchTexts } from "./flicker.ts";

export { secretsOnScreen } from "./secrets.ts";
export { readPage } from "./page.ts";

/** Written in front of this script by `src/page.rs`. */
declare const recorderSettings: string;

const HOTKEY = "F9";

let popup: Popup | undefined;
/** What had the focus when F9 was pressed. A frame forgets it when the popup opens in another one. */
let focused: Element | null = null;

const onKey = (event: KeyboardEvent): boolean => {
  const isHotkey =
    event.key === HOTKEY && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
  if (event.type !== "keydown") {
    return isHotkey;
  }
  if (isHotkey) {
    event.preventDefault();
    if (!event.repeat && !shield.isUp()) {
      flush();
      raise();
      // The focus goes from here to the popup and back, also through the pages around this frame.
      for (const { recorder } of pagesAround()) {
        recorder?.raise();
      }
      focused = innermostFocus();
      send({
        kind: "mark-asked",
        at: Math.round(performance.timeOrigin + event.timeStamp),
        secrets: scriptAtTop()?.secretsOnScreen() ?? "unknown",
      });
    }
  } else if (popup === undefined && shield.isUp()) {
    // The popup is about to open. Until then a key would still write into the app.
    event.preventDefault();
  } else if (popup !== undefined && event.key === "Escape") {
    // Chromium's own Escape can close the app's dialog together with the popup.
    event.preventDefault();
    popup.leave();
  } else if (popup !== undefined && event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    popup.save();
  }
  return isHotkey;
};

const shield = makeShield(onKey);

/** Called by the scripts of the frames inside this page, which lower it again. */
export const { raise, lower } = shield;

/** Called by the program. */
export const receive = (text: string): void => {
  const message = readMessage(text);
  switch (message.kind) {
    case "open-popup": {
      // F9 can have been pressed in a frame.
      raise();
      try {
        popup = openPopup(message, () => {
          popup = undefined;
          lower();
        });
      } finally {
        // A page that isn't HTML can't show it. The app must get its keys back.
        if (popup === undefined) {
          lower();
          send({ kind: "cancelled" });
        }
      }
      break;
    }
    case "popup-closed": {
      globalThis.window.focus();
      focusOn(focused);
      for (const { recorder } of pagesAround()) {
        recorder?.lower();
      }
      lowerInside();
      break;
    }
    case "saved": {
      popup?.saved(message.folder);
      break;
    }
    case "not-saved": {
      popup?.notSaved(message.because);
      break;
    }
  }
};

/** In this page and in every frame of the app inside it. */
export const lowerInside = (): void => {
  lower();
  for (const frame of framesInside()) {
    scriptIn(frame)?.lowerInside();
  }
};

const settings = readSettings(recorderSettings);

/** Again by the program, when the app has replaced the page together with everything that listened to it. */
export const start = (): void => {
  // Everywhere, because F9 works in every frame, and what is typed in one can be sent by another.
  shield.start();
  watchSecretFields();
  // An empty frame has no address of its own, but it has the origin of the page that made it.
  if (globalThis.origin === settings.origin) {
    recordInput(settings);
    watchTexts(settings);
  }
};
start();
