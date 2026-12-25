// The page as text, without what must not be saved.
import { isSecret } from "./secrets.ts";

/** What an element holds right now is not in its attributes, so it is added. Secrets are taken out. */
const copyState = (from: Element, to: Element): void => {
  if (isSecret(from)) {
    to.removeAttribute("value");
    to.textContent = "";
  } else if (from instanceof HTMLInputElement && from.type !== "file") {
    to.setAttribute("value", from.value);
    to.toggleAttribute("checked", from.checked);
  } else if (from instanceof HTMLTextAreaElement) {
    to.textContent = from.value;
  } else if (from instanceof HTMLOptionElement) {
    to.toggleAttribute("selected", from.selected);
  }
};

export const readPage = (): string => {
  // A document without a window: nothing in the copy runs or loads.
  const quiet = document.implementation.createHTMLDocument();
  const copy = quiet.importNode(document.documentElement, true);
  const originals = document.documentElement.querySelectorAll("*");
  const copies = [...copy.querySelectorAll("*")];
  for (const [index, original] of originals.entries()) {
    const twin = copies[index];
    if (twin !== undefined) {
      copyState(original, twin);
    }
  }
  return new XMLSerializer().serializeToString(copy);
};
