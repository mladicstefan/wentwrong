// Notes every input: pointer, keys, scrolling, pasted text and the size of the window.
import type { HeldKey, Input, Key, PageSettings, Pointer, TimedInput } from "./generated.ts";
import { describe, words } from "./element.ts";
import { cornerOfFrame } from "./frames.ts";
import { isSecret, mayHideField, noteUnseen } from "./secrets.ts";
import { send } from "./messages.ts";

const MOVES_WAIT_MS = 250;
const INSERTED_WITHOUT_KEYS = new Set([
  "insertFromDrop",
  "insertFromPaste",
  "insertFromYank",
  "insertReplacementText",
  "insertCompositionText",
]);

const timeOf = (event: Event): number => Math.round(performance.timeOrigin + event.timeStamp);

let queue: TimedInput[] = [];
let lastSecret: Element | null = null;
/** Keys that went down in a secret field. Fast typists release them in the next one. */
const secretKeys = new Set<string>();

export const flush = (): void => {
  if (queue.length > 0) {
    send({ kind: "inputs", inputs: queue });
    queue = [];
  }
};

/** Everything but a move goes out at once, so the log keeps its order. */
const note = (at: number, input: Input): void => {
  queue.push({ at, input });
  if (input.input !== "pointer-move") {
    flush();
  }
};

/** The innermost element that got the event, also inside an open shadow tree. */
export const targetOf = (event: Event): Element => {
  const [inner] = event.composedPath();
  return inner instanceof Element ? inner : document.documentElement;
};

const HELD: readonly (readonly [string, HeldKey])[] = [
  ["Alt", "alt"],
  ["Control", "control"],
  ["Meta", "meta"],
  ["Shift", "shift"],
];
const heldOf = (event: KeyboardEvent | WheelEvent): HeldKey[] =>
  HELD.filter(([name]) => event.getModifierState(name)).map(([, held]) => held);

const pointerOf = (event: PointerEvent): Pointer =>
  event.pointerType === "touch" || event.pointerType === "pen" ? event.pointerType : "mouse";

const placeOf = (event: MouseEvent, corner = cornerOfFrame()): { x: number; y: number } => ({
  x: event.clientX + corner.left,
  y: event.clientY + corner.top,
});

/** `undefined`: nothing to note, because it would tell more about a secret. */
const keyOf = (event: KeyboardEvent, target: Element, settings: PageSettings): Key | undefined => {
  const { key, code } = event;
  const isRest =
    event.type === "keyup" ? secretKeys.delete(code) : event.repeat && secretKeys.has(code);
  if (isRest) {
    return undefined;
  }
  const leavesField = key === "Enter" || key === "Tab" || key === "Escape";
  if (!leavesField && (isSecret(target) || mayHideField(target))) {
    if (!isSecret(target) && key.length === 1) {
      noteUnseen();
    }
    const known = lastSecret === target;
    lastSecret = target;
    secretKeys.add(code);
    return known ? undefined : { is: "secret" };
  }
  lastSecret = null;
  // Keys that write nothing have a name such as `Enter` or `F5`.
  if (/^[A-Z][\dA-Za-z]+$/u.test(key)) {
    return { is: "named", name: key, code };
  }
  // Control with a letter is a shortcut, but Control and Alt together type symbols on many keyboards.
  const isShortcut = event.ctrlKey !== event.altKey || event.metaKey;
  return settings.words === "recorded" || isShortcut
    ? { is: "text", text: key, code }
    : { is: "character" };
};

const noteSize = (at: number): void => {
  note(at, { input: "size", width: innerWidth, height: innerHeight, scale: devicePixelRatio });
};

const listen = <Name extends keyof WindowEventMap>(
  name: Name,
  listener: (event: WindowEventMap[Name], at: number) => void,
): void => {
  addEventListener(
    name,
    (event) => {
      // The app can make events too. Only those of the user are recorded.
      if (event.isTrusted) {
        listener(event, timeOf(event));
      }
    },
    { capture: true, passive: true },
  );
};

/** The shield has to be made first: its listeners stop what belongs to the popup before it gets here. */
export const recordInput = (settings: PageSettings): void => {
  const notePress = (
    input: "pointer-down" | "pointer-up",
    event: PointerEvent,
    at: number,
  ): void => {
    note(at, {
      input,
      ...placeOf(event),
      button: event.button,
      pointer: pointerOf(event),
      element: describe(targetOf(event), settings),
    });
  };

  listen("pointerdown", (event, at) => {
    notePress("pointer-down", event, at);
  });
  listen("pointerup", (event, at) => {
    notePress("pointer-up", event, at);
  });
  listen("pointercancel", (event, at) => {
    note(at, { input: "pointer-cancel", pointer: pointerOf(event) });
  });
  listen("pointermove", (event) => {
    const corner = cornerOfFrame();
    for (const move of event.getCoalescedEvents()) {
      note(timeOf(move), { input: "pointer-move", ...placeOf(move, corner) });
    }
  });
  listen("wheel", (event, at) => {
    const [right, down] = [event.deltaX, event.deltaY];
    note(at, {
      input: "wheel",
      ...placeOf(event),
      right,
      down,
      held: heldOf(event),
    });
  });
  listen("scroll", (event, at) => {
    const target = targetOf(event);
    // How far a field has scrolled tells how long its text is.
    if (isSecret(target)) {
      return;
    }
    const [left, top] = [target.scrollLeft, target.scrollTop];
    note(at, {
      input: "scroll",
      left,
      top,
      element: describe(target, settings),
    });
  });
  listen("keydown", (event, at) => {
    const target = targetOf(event);
    const key = keyOf(event, target, settings);
    if (key !== undefined) {
      const element = describe(target, settings);
      note(at, { input: "key-down", key, held: heldOf(event), element });
    }
  });
  listen("keyup", (event, at) => {
    const target = targetOf(event);
    const key = keyOf(event, target, settings);
    if (key !== undefined) {
      note(at, { input: "key-up", key, element: describe(target, settings) });
    }
  });
  listen("input", (event, at) => {
    const target = targetOf(event);
    if (
      event instanceof InputEvent &&
      INSERTED_WITHOUT_KEYS.has(event.inputType) &&
      !isSecret(target) &&
      !mayHideField(target)
    ) {
      const text = event.data ?? event.dataTransfer?.getData("text/plain") ?? "";
      note(at, {
        input: "paste",
        text: words(text, settings),
        element: describe(target, settings),
      });
    }
  });
  listen("pagehide", flush);
  if (globalThis.window === globalThis.window.top) {
    listen("resize", (_, at) => {
      noteSize(at);
    });
    noteSize(Math.round(performance.timeOrigin + performance.now()));
  }
  setInterval(flush, MOVES_WAIT_MS);
};
