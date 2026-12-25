// Which fields hold a password, one-time code or card number. When in doubt, a field is secret.

import { innermostFocus, isFrame, scriptIn } from "./frames.ts";
import type { Secrets, TypedBy } from "./generated.ts";
import { send } from "./messages.ts";

const SECRET_AUTOCOMPLETE =
  /(?:^|\s)(?:cc-\S+|current-password|new-password|one-time-code)(?:\s|$)/iu;

/** For fields whose app doesn't say what they are for. */
const SECRET_NAME =
  /passw|passphrase|passcode|pwd|secret|token|api.?key|private.?key|card.?n(?:um|o)|cc.?n(?:um|o)|cvc|cvv|security.?code|mfa|2fa|one.?time.?code|(?:^|[^a-z])(?:otp|pin(?:$|[^a-z]))|otp(?:$|[^a-z])/iu;
/** Their value isn't typed. */
const NOT_TYPED = new Set([
  "button",
  "checkbox",
  "color",
  "file",
  "image",
  "radio",
  "range",
  "reset",
  "submit",
]);

/** Fields that once were for a password. "Show password" turns them into plain text fields. */
const wasPassword = new WeakSet<Element>();

// By name, not by class: an element that the app moved here from a frame has the classes of that frame.
const isPassword = (element: Element): boolean =>
  element.localName === "input" && element.getAttribute("type")?.toLowerCase() === "password";

const nameOf = (element: Element): string =>
  `${element.getAttribute("name") ?? ""} ${element.getAttribute("id") ?? ""}`;

const isTypedIn = (element: Element): boolean =>
  element.localName === "textarea" ||
  (element.localName === "input" &&
    !NOT_TYPED.has(element.getAttribute("type")?.toLowerCase() ?? ""));

export const isSecret = (element: Element): boolean => {
  if (isPassword(element)) {
    wasPassword.add(element);
  }
  return (
    wasPassword.has(element) ||
    SECRET_AUTOCOMPLETE.test(element.getAttribute("autocomplete") ?? "") ||
    (isTypedIn(element) && SECRET_NAME.test(nameOf(element)))
  );
};

/** `undefined` for an element that isn't a field. */
const valueOf = (element: Element): string | undefined =>
  "value" in element && typeof element.value === "string" ? element.value : undefined;

const numbers = new WeakMap<Element, number>();
let lastNumber = 0;

/** The program keeps the text in memory, and compares with it what the app sends. */
const tell = (field: number, by: TypedBy, text: string): void => {
  send({ kind: "secret-typed", field, by, text });
};

const numberOf = (field: Element): number => {
  const known = numbers.get(field);
  if (known !== undefined) {
    return known;
  }
  lastNumber += 1;
  numbers.set(field, lastNumber);
  return lastNumber;
};

/** The keys since the user came to a field. The app can handle them itself, so that they never become its value. */
let keys = "";

const noteKey = (field: Element, { key, ctrlKey, altKey, metaKey }: KeyboardEvent): void => {
  const isText = /^.$/su.test(key) && !metaKey && (!ctrlKey || altKey);
  if (key === "Backspace") {
    keys = keys.replace(/.$/su, "");
  } else if (isText) {
    keys += key;
    tell(numberOf(field), "keys", keys);
  }
};

/** Components with a field inside that no script can see, in which something was typed. */
const hiding = new Set<Element>();
/** What was typed in one of them since the user last went to another place in it. */
let unseen = { field: 0, text: "" };
/** The next key can write in the middle of what is there, or replace it. */
let isMovedInside = false;

const startUnseen = (): void => {
  lastNumber += 1;
  unseen = { field: lastNumber, text: "" };
  isMovedInside = false;
  keys = "";
};

const noteUnseen = (component: Element, { inputType, data }: InputEvent): void => {
  hiding.add(component);
  const { field, text } = unseen;
  const isErased = inputType === "deleteContentBackward" && text !== "";
  const isAdded = /^insert(?:Text|FromPaste|FromDrop)$/u.test(inputType) && data !== null;
  if (isMovedInside || (!isErased && !isAdded)) {
    send({ kind: "secret-unseen" });
    return;
  }
  unseen = { field, text: isAdded ? text + data : text.replace(/.$/su, "") };
  tell(field, "value", unseen.text);
};

/** The innermost element that got the event, also inside an open component. */
export const targetOf = (event: Event): Element => {
  const [inner] = event.composedPath();
  if (inner instanceof Element) {
    return inner;
  }
  // An element that the app moved here from a frame has the classes of that frame.
  return (
    (event instanceof UIEvent || event instanceof ClipboardEvent ? innermostFocus() : null) ??
    document.documentElement
  );
};

const MOVES = /^(?:Arrow|Home$|End$|Page)/u;

const onKeyDown = (event: KeyboardEvent): void => {
  const field = targetOf(event);
  if (event.isTrusted && (isSecret(field) || mayHideField(field))) {
    noteKey(field, event);
  }
  // Enter often leads to the next field, and nobody can see that inside a component.
  if (event.key === "Tab" || event.key === "Enter") {
    startUnseen();
  } else if (MOVES.test(event.key) || (event.ctrlKey && !event.altKey) || event.metaKey) {
    isMovedInside = true;
  }
};

/** Remembers a password field even if it is shown as text before anyone types in it. */
export const watchSecretFields = (): void => {
  const observer = new MutationObserver((changes) => {
    for (const { target, oldValue } of changes) {
      if (target instanceof Element && oldValue?.toLowerCase() === "password") {
        wasPassword.add(target);
      }
    }
  });
  const observe = (): void => {
    observer.observe(document, {
      attributeFilter: ["type"],
      attributeOldValue: true,
      subtree: true,
    });
  };
  const options = { capture: true, passive: true };
  observe();
  // A tab that the app opens can get its address without a new window. Then only the document is new.
  addEventListener("readystatechange", observe, options);
  // The observer can't see into a component. There a field is remembered once the user gets to it.
  for (const name of ["focusin", "pointerdown"]) {
    addEventListener(
      name,
      (event) => {
        startUnseen();
        const [field] = event.composedPath();
        if (field instanceof Element && isPassword(field)) {
          wasPassword.add(field);
        }
      },
      options,
    );
  }
  addEventListener("keydown", onKeyDown, options);
  addEventListener(
    "paste",
    (event) => {
      const field = targetOf(event);
      if (event.isTrusted && isSecret(field)) {
        // Whole, because the app can spread it over several fields.
        keys = event.clipboardData?.getData("text/plain") ?? "";
        tell(numberOf(field), "keys", keys);
      }
    },
    options,
  );
  addEventListener(
    "input",
    (event) => {
      const field = targetOf(event);
      const text = valueOf(field);
      if (text !== undefined && isSecret(field)) {
        tell(numberOf(field), "value", text);
      } else if (
        text === undefined &&
        event.isTrusted &&
        event instanceof InputEvent &&
        !(field instanceof HTMLElement && field.isContentEditable)
      ) {
        noteUnseen(field, event);
      }
    },
    options,
  );
};

/**
 * Whether a key pressed here could go to a field that the page script can't see.
 * An element that can't have the focus itself, but gets keys, hides the real field in a closed shadow tree.
 */
export const mayHideField = (element: Element): boolean =>
  element.localName.includes("-") ||
  (element instanceof HTMLElement &&
    element.tabIndex < 0 &&
    !element.hasAttribute("tabindex") &&
    !element.isContentEditable &&
    element !== document.body &&
    element !== document.documentElement);

/** Every element, also inside open shadow trees. */
const everyElement = (root: Document | ShadowRoot): Element[] => {
  const elements = [...root.querySelectorAll("*")];
  const inside = elements.flatMap(({ shadowRoot }) =>
    shadowRoot === null ? [] : everyElement(shadowRoot),
  );
  return elements.concat(inside);
};

export const framesInside = (): Element[] =>
  everyElement(document).filter((element) => isFrame(element));

/** Chromium shows a password field as dots, so only other secret fields can be read. */
const isReadable = (element: Element): boolean =>
  isSecret(element) && !isPassword(element) && Boolean(valueOf(element));

const isVisible = (element: Element): boolean => {
  const { width, height } = element.getBoundingClientRect();
  return width > 0 && height > 0;
};

/** In this page and in all frames inside it. */
export const secretsOnScreen = (): Secrets => {
  const elements = everyElement(document);
  const inFrames = new Set(
    elements
      .filter((element) => isFrame(element) && isVisible(element))
      .map((frame) => scriptIn(frame)?.secretsOnScreen() ?? "unknown"),
  );
  if (
    inFrames.has("readable") ||
    elements.some((element) => isReadable(element)) ||
    [...hiding].some((component) => isVisible(component))
  ) {
    return "readable";
  }
  return inFrames.has("unknown") ? "unknown" : "hidden";
};
