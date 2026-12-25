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

/** The page script at the top of the tab, or `undefined` if the app doesn't own the whole way up. */
export const scriptAtTop = (): Window["recorder"] => {
  let view: Window = globalThis.window;
  while (view.parent !== view) {
    if (view.frameElement === null) {
      return undefined;
    }
    view = view.parent;
  }
  return view.recorder;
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
