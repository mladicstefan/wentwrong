// While the popup is open, the app must not notice anything the user does.
// This script runs before the app's code, so its listeners on the window come first and can stop every event.

const HIDDEN_FROM_APP = `
  keydown keypress keyup beforeinput input change select copy cut paste
  compositionstart compositionupdate compositionend
  pointerdown pointermove pointerup pointercancel pointerover pointerout pointerenter pointerleave
  mousedown mousemove mouseup mouseover mouseout mouseenter mouseleave
  click dblclick auxclick contextmenu wheel dragstart drop
  touchstart touchmove touchend touchcancel gotpointercapture lostpointercapture
  focus blur focusin focusout
  textInput selectstart selectionchange beforecopy beforecut beforepaste
  pointerrawupdate scroll scrollend DOMActivate
`;

/** What ends a press. The app must hear the end of a press that began in it, or it drags on forever. */
const RELEASES = new Set(["pointerup", "mouseup", "pointercancel", "touchend", "touchcancel"]);

export type Shield = {
  start: () => void;
  isUp: () => boolean;
  raise: () => void;
  lower: () => void;
};

/** `onKey` sees every key first. It returns true for keys that the app must never get. */
export const makeShield = (onKey: (event: KeyboardEvent) => boolean): Shield => {
  let up = false;
  /** Keys that went down in the app. Only their repeating and their release are for the app too. */
  const pressed = new Set<string>();
  /** Until then, a key that nobody saw going down was pressed in another page of the app. */
  let hadPopup = false;

  let isPressedInApp = false;

  const hidesKey = (event: KeyboardEvent): boolean => {
    // Before `onKey`, because Escape lowers the shield and still belongs to the popup.
    const wasUp = up;
    const isMine = onKey(event);
    const { type, code, repeat } = event;
    if (type === "keydown" && !repeat) {
      if (wasUp || isMine) {
        pressed.delete(code);
      } else {
        pressed.add(code);
      }
      return wasUp || isMine;
    }
    const isForApp = pressed.has(code) || !hadPopup;
    if (type === "keyup") {
      pressed.delete(code);
      return isMine || !isForApp;
    }
    if (!isForApp && !up) {
      event.preventDefault();
    }
    return wasUp || isMine || !isForApp;
  };

  const hides = (event: Event): boolean => {
    if (event instanceof KeyboardEvent) {
      return hidesKey(event);
    }
    const isRelease = RELEASES.has(event.type);
    const endsInApp = isRelease && isPressedInApp;
    if (event.type === "pointerdown") {
      isPressedInApp = !up;
    } else if (isRelease && event.type !== "pointerup") {
      isPressedInApp = false;
    }
    return up && !endsInApp;
  };

  const start = (): void => {
    for (const name of HIDDEN_FROM_APP.trim().split(/\s+/u)) {
      addEventListener(
        name,
        (event) => {
          if (event.isTrusted && hides(event)) {
            event.stopImmediatePropagation();
          }
        },
        { capture: true, passive: !name.startsWith("key") },
      );
    }
  };
  return {
    start,
    isUp: () => up,
    raise: () => {
      up = true;
      hadPopup = true;
    },
    lower: () => {
      up = false;
    },
  };
};
