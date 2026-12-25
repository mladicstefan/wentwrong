// Which fields hold a password, one-time code or card number. When in doubt, a field is secret.

import { isFrame, scriptIn } from "./frames.ts";
import type { Secrets } from "./generated.ts";

const SECRET_AUTOCOMPLETE =
  /(?:^|\s)(?:cc-\S+|current-password|new-password|one-time-code)(?:\s|$)/iu;

/** For fields whose app doesn't say what they are for. */
const SECRET_NAME = /passw|pwd|card.?num|cvc|cvv|one.?time.?code|(?:^|[^a-z])otp/iu;

/** Fields that once were for a password. "Show password" turns them into plain text fields. */
const wasPassword = new WeakSet<Element>();

const isPassword = (element: Element): boolean =>
  element instanceof HTMLInputElement && element.type === "password";

export const isSecret = (element: Element): boolean => {
  if (isPassword(element)) {
    wasPassword.add(element);
  }
  return (
    wasPassword.has(element) ||
    SECRET_AUTOCOMPLETE.test(element.getAttribute("autocomplete") ?? "") ||
    (element instanceof HTMLInputElement && SECRET_NAME.test(`${element.name} ${element.id}`))
  );
};

/** The last text of each secret field. An app often empties the field before it sends what was in it. */
const typed = new Map<Element, string>();
/** Something was typed where the page script can't see it, so nobody can look for it later. */
let isTypedUnseen = false;

export const noteUnseen = (): void => {
  isTypedUnseen = true;
};

const remember = (element: Element): void => {
  if (
    (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) &&
    element.value !== "" &&
    isSecret(element)
  ) {
    typed.set(element, element.value);
  }
};

/** Remembers a password field even if it is shown as text before anyone types in it. */
export const watchPasswordFields = (): void => {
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
  observe();
  // A tab that the app opens can get its address without a new window. Then only the document is new.
  addEventListener("readystatechange", observe, { capture: true, passive: true });
  addEventListener(
    "input",
    (event) => {
      const [field] = event.composedPath();
      if (field instanceof Element) {
        remember(field);
      }
    },
    { capture: true, passive: true },
  );
  // The observer can't see into a component. There a field is remembered once the user gets to it.
  for (const name of ["focusin", "pointerdown"]) {
    addEventListener(
      name,
      (event) => {
        const [field] = event.composedPath();
        if (field instanceof Element && isPassword(field)) {
          wasPassword.add(field);
        }
      },
      { capture: true, passive: true },
    );
  }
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

/** Chromium shows a password field as dots, so only other secret fields can be read. */
const isReadable = (element: Element): boolean =>
  (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) &&
  isSecret(element) &&
  !isPassword(element) &&
  element.value !== "";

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
  if (inFrames.has("readable") || elements.some((element) => isReadable(element))) {
    return "readable";
  }
  return inFrames.has("unknown") ? "unknown" : "hidden";
};

/** Short ones would be found in almost any text. */
const SHORTEST_SECRET = 3;

const inBase64 = (text: string): string =>
  btoa(String.fromCodePoint(...new TextEncoder().encode(text)));

/** Every way in which an app usually writes a text into a request. */
const spellings = (secret: string): string[] => [
  secret,
  JSON.stringify(secret).slice(1, -1),
  encodeURIComponent(secret),
  new URLSearchParams({ "": secret }).toString().slice(1),
  inBase64(secret),
];

/** Whether something that the user typed in a secret field of this page is in the text. */
export const holdsSecret = (text: string): boolean => {
  for (const element of everyElement(document)) {
    remember(element);
  }
  const secrets = [...typed.values()];
  // A code is often typed in one field for each digit.
  const pieces = secrets.filter((secret) => secret.length < SHORTEST_SECRET).join("");
  return (
    isTypedUnseen ||
    [...secrets, pieces]
      .filter((secret) => secret.length >= SHORTEST_SECRET)
      .flatMap((secret) => spellings(secret))
      .some((secret) => text.includes(secret))
  );
};
