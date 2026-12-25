// Pages inside pages. The page script runs in every frame, and the scripts of the app's own frames can see each other.
// Frames with another address stay closed to them.

declare global {
  interface Window {
    readonly recorder?: typeof import("./main.ts");
  }
}

/** Everything that shows another page inside this one. */
const FRAMES = "iframe, frame, object, embed, fencedframe";

export const isFrame = (element: Element): boolean => element.matches(FRAMES);

/** The page script inside a frame, or `undefined` if the frame isn't the app's own. */
export const scriptIn = (frame: Element): Window["recorder"] =>
  frame instanceof HTMLIFrameElement && frame.contentDocument !== null
    ? frame.contentWindow?.recorder
    : undefined;

/** The pages of the app around this frame, from the inside out. */
export const pagesAround = (): Window[] => {
  const pages: Window[] = [];
  let view: Window = globalThis.window;
  while (view.frameElement !== null) {
    view = view.parent;
    pages.push(view);
  }
  return pages;
};

/** The page script at the top of the tab, or `undefined` if the app doesn't own the whole way up. */
export const scriptAtTop = (): Window["recorder"] => {
  const view = pagesAround().at(-1) ?? globalThis.window;
  return view.parent === view ? view.recorder : undefined;
};

/** What has the focus in this page, also inside open components. */
export const innermostFocus = (): Element | null => {
  let element = document.activeElement;
  while (element?.shadowRoot?.activeElement) {
    element = element.shadowRoot.activeElement;
  }
  return element;
};

/** Scrolls nothing. */
export const focusOn = (element: Element | null): void => {
  if (element instanceof HTMLElement || element instanceof SVGElement) {
    element.focus({ preventScroll: true });
  }
};

const pixels = (length: string): number => Number(length.replace("px", ""));

/** How far the corner of this frame is from the corner of the tab. */
export const cornerOfFrame = (): { left: number; top: number } => {
  let [left, top] = [0, 0];
  let frame = globalThis.window.frameElement;
  while (frame !== null) {
    const box = frame.getBoundingClientRect();
    const { paddingLeft, paddingTop } = getComputedStyle(frame);
    left += box.left + frame.clientLeft + pixels(paddingLeft);
    top += box.top + frame.clientTop + pixels(paddingTop);
    frame = frame.ownerDocument.defaultView?.frameElement ?? null;
  }
  return { left, top };
};
