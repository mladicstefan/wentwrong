// The page script. Rust starts it in every page before the app's own code, in a world of its own.
import { type Popup, openPopup } from "./popup.ts";
import { flush, recordInput } from "./input.ts";
import { readMessage, readSettings, send } from "./messages.ts";
import { scriptAtTop } from "./frames.ts";
import { watchPasswordFields } from "./secrets.ts";
import { makeShield } from "./shield.ts";

export { holdsSecret, secretsOnScreen } from "./secrets.ts";
export { readPage } from "./page.ts";

/** Written in front of this script by `src/page.rs`. */
declare const recorderSettings: string;

const HOTKEY = "F9";

let popup: Popup | undefined;
/** What had the focus when F9 was pressed. A frame forgets it when the popup opens in another one. */
let focused: Element | null = null;

const innermostFocus = (): Element | null => {
  let element = document.activeElement;
  while (element?.shadowRoot?.activeElement) {
    element = element.shadowRoot.activeElement;
  }
  return element;
};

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
      shield.raise();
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

/** Called by the program. */
export const receive = (text: string): void => {
  const message = readMessage(text);
  switch (message.kind) {
    case "open-popup": {
      // F9 can have been pressed in a frame.
      shield.raise();
      try {
        popup = openPopup(message, () => {
          popup = undefined;
          shield.lower();
        });
      } finally {
        // A page that isn't HTML can't show it. The app must get its keys back.
        if (popup === undefined) {
          shield.lower();
          send({ kind: "cancelled" });
        }
      }
      break;
    }
    case "popup-closed": {
      if (focused instanceof HTMLElement) {
        focused.focus({ preventScroll: true });
      }
      shield.lowerFromElsewhere();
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

const settings = readSettings(recorderSettings);
// Everywhere, because F9 works in every frame.
shield.start();
// An empty frame has no address of its own, but it has the origin of the page that made it.
if (globalThis.origin === settings.origin) {
  watchPasswordFields();
  recordInput(settings);
}
