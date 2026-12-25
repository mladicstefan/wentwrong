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
  /** After the popup of another frame. */
  lowerFromElsewhere: () => void;
};

/** `onKey` sees every key first. It returns true for keys that the app must never get. */
export const makeShield = (onKey: (event: KeyboardEvent) => boolean): Shield => {
  let up = false;
  /** Keys pressed while the shield was up. Their release, or their repeating, must not reach the app later. */
  const held = new Set<string>();

  let isPressedInApp = false;
  /** The popup was in another frame. A key that is still down was pressed there, so its rest is not for the app. */
  let hasStrangeKeys = false;

  const hidesKey = (event: KeyboardEvent): boolean => {
    const isNewPress = event.type === "keydown" && !event.repeat;
    // Before `onKey`, because Escape lowers the shield and still belongs to the popup.
    const wasUp = up;
    const isMine = onKey(event);
    const wasHeld = held.has(event.code);
    if (wasUp || isMine) {
      if (event.type === "keydown") {
        held.add(event.code);
      }
      // The release of a key that went down in the app belongs to the app.
      return event.type !== "keyup" || wasHeld || isMine;
    }
    if (isNewPress || event.type === "keyup") {
      held.delete(event.code);
    }
    hasStrangeKeys &&= !isNewPress;
    if ((wasHeld || hasStrangeKeys) && !isNewPress) {
      event.preventDefault();
      return true;
    }
    return false;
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
    },
    lower: () => {
      up = false;
    },
    lowerFromElsewhere: () => {
      up = false;
      hasStrangeKeys = true;
    },
  };
};
