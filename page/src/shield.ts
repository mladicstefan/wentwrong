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
`;

export type Shield = {
  isUp: () => boolean;
  raise: () => void;
  lower: () => void;
};

/** `onKey` sees every key first. It returns true for keys that the app must never get. */
export const makeShield = (onKey: (event: KeyboardEvent) => boolean): Shield => {
  let up = false;
  /** Keys pressed while the shield was up. Their release, or their repeating, must not reach the app later. */
  const held = new Set<string>();

  const belongsToPopup = (event: Event): boolean => {
    if (!(event instanceof KeyboardEvent)) {
      return up;
    }
    const isNewPress = event.type === "keydown" && !event.repeat;
    const isMine = onKey(event);
    if (up || isMine) {
      if (event.type === "keydown") {
        held.add(event.code);
      }
      return true;
    }
    const wasHeld = held.has(event.code) && !isNewPress;
    if (isNewPress || event.type === "keyup") {
      held.delete(event.code);
    }
    if (wasHeld) {
      event.preventDefault();
    }
    return wasHeld;
  };

  for (const name of HIDDEN_FROM_APP.trim().split(/\s+/u)) {
    addEventListener(
      name,
      (event) => {
        if (event.isTrusted && belongsToPopup(event)) {
          event.stopImmediatePropagation();
        }
      },
      { capture: true, passive: !name.startsWith("key") },
    );
  }
  return {
    isUp: () => up,
    raise: () => {
      up = true;
    },
    lower: () => {
      up = false;
    },
  };
};
