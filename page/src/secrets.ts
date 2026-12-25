// Which fields hold a password, one-time code or card number. When in doubt, a field is secret.

const SECRET_AUTOCOMPLETE =
  /(?:^|\s)(?:cc-\S+|current-password|new-password|one-time-code)(?:\s|$)/iu;

/** Fields that once were for a password. "Show password" turns them into plain text fields. */
const wasPassword = new WeakSet<Element>();

const isPassword = (element: Element): boolean =>
  element instanceof HTMLInputElement && element.type === "password";

export const isSecret = (element: Element): boolean => {
  if (isPassword(element)) {
    wasPassword.add(element);
  }
  return (
    wasPassword.has(element) || SECRET_AUTOCOMPLETE.test(element.getAttribute("autocomplete") ?? "")
  );
};

/** Remembers a password field even if it is shown as text before anyone types in it. */
export const watchPasswordFields = (): void => {
  new MutationObserver((changes) => {
    for (const { target, oldValue } of changes) {
      if (target instanceof Element && oldValue?.toLowerCase() === "password") {
        wasPassword.add(target);
      }
    }
  }).observe(document, {
    attributeFilter: ["type"],
    attributeOldValue: true,
    subtree: true,
  });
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

/** Whether a secret can be read on the screen. Chromium shows a password field as dots. */
export const secretsAreReadable = (): boolean =>
  everyElement(document).some(
    (element) =>
      (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) &&
      isSecret(element) &&
      !isPassword(element) &&
      element.value !== "",
  );
