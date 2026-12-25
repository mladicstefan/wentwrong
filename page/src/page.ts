// The page as text, without what must not be saved.
import { boundsOf } from "./element.ts";
import { cornerOfFrame, scriptIn } from "./frames.ts";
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

/** Says where an element was: left, top, width and height in the tab. */
const BOUNDS = "data-recorder-bounds";

const addBounds = (from: Element, to: Element, corner: { left: number; top: number }): void => {
  const { x, y, width, height } = boundsOf(from, corner);
  if (width > 0 && height > 0 && !isSecret(from)) {
    to.setAttribute(BOUNDS, [x, y, width, height].map((length) => Math.round(length)).join(" "));
  }
};

/** With the app's own frames inside it. */
export const readPage = (): string => {
  // A document without a window: nothing in the copy runs or loads.
  const quiet = document.implementation.createHTMLDocument();
  const copy = quiet.importNode(document.documentElement, true);
  const originals = document.documentElement.querySelectorAll("*");
  const copies = [...copy.querySelectorAll("*")];
  const corner = cornerOfFrame();
  for (const [index, original] of originals.entries()) {
    const twin = copies[index];
    if (twin !== undefined) {
      copyState(original, twin);
      addBounds(original, twin, corner);
      const inside = scriptIn(original)?.readPage();
      if (inside !== undefined) {
        twin.setAttribute("srcdoc", inside);
      }
    }
  }
  return new XMLSerializer().serializeToString(copy);
};
