// Notes a text that changes and is back a moment later. It is too fast to describe, and nothing else shows it.
import { describe, words } from "./element.ts";
import type { PageSettings } from "./generated.ts";
import { flush } from "./input.ts";
import { innermostFocus } from "./frames.ts";
import { isSecret, mayHideField } from "./secrets.ts";
import { send } from "./messages.ts";

const MOMENT_MS = 1000;
const LONGEST_TEXT = 200;
const MOST_STEPS = 5;
/** An animation would fill the recording, and a table that flickers would slow the app. */
const MOST_PER_PLACE = 20;
const MOST_AT_ONCE = 5;
const NOT_A_TEXT = "input, textarea, [contenteditable], script, style";

type Change = { from: string; to: string };
type Frame = Document["timeline"]["currentTime"];
type Step = { text: string; since: number; frame: Frame };
type Flicker = { text: string; seen: string[]; since: number };

/** The last texts of each place, the newest at the end. */
const steps = new WeakMap<Node, Step[]>();
const noted = new WeakMap<Node, number>();

export const watchTexts = (settings: PageSettings): void => {
  const observer = new MutationObserver((records) => {
    const now = performance.now();
    const focused = innermostFocus();
    // An app can show the last letter of a password for a moment.
    const isTypingSecret = focused !== null && (isSecret(focused) || mayHideField(focused));
    let sent = 0;
    for (const [node, change] of changesIn(records)) {
      if (isTypingSecret) {
        steps.delete(node);
        continue;
      }
      const flicker = follow(node, change, now);
      const place = node instanceof Element ? node : node.parentElement;
      const times = noted.get(node) ?? 0;
      if (
        flicker !== undefined &&
        place !== null &&
        times < MOST_PER_PLACE &&
        sent < MOST_AT_ONCE &&
        isShown(place)
      ) {
        sent += 1;
        noted.set(node, times + 1);
        flush();
        send({
          kind: "text-flickered",
          at: Math.round(performance.timeOrigin + flicker.since),
          element: describe(place, settings),
          text: words(flicker.text, settings),
          seen: flicker.seen.map((text) => words(text, settings)),
          lasted: Math.round(now - flicker.since),
        });
      }
    }
  });
  const observe = (): void => {
    observer.observe(document, {
      subtree: true,
      childList: true,
      characterData: true,
      characterDataOldValue: true,
    });
  };
  observe();
  // A tab that the app opens can get its address without a new window. Then only the document is new.
  addEventListener("readystatechange", observe, { capture: true, passive: true });
};

/** What one call reports happened before anything was drawn, so it is one change for each place. */
const changesIn = (records: readonly MutationRecord[]): Map<Node, Change> => {
  const changes = new Map<Node, Change>();
  for (const { target, oldValue, removedNodes, addedNodes } of records) {
    const known = changes.get(target);
    if (target instanceof Text) {
      changes.set(target, { from: known?.from ?? oldValue ?? "", to: target.data });
    } else if (target instanceof Element) {
      changes.set(target, {
        from: (known?.from ?? "") + textOf(removedNodes),
        to: (known?.to ?? "") + textOf(addedNodes),
      });
    }
  }
  return changes;
};

/** A field can hold a secret, so nothing around it counts as a text. */
const textOf = (nodes: NodeList): string =>
  [...nodes]
    .filter(
      (node) =>
        node instanceof Text ||
        (node instanceof Element &&
          !node.matches(NOT_A_TEXT) &&
          node.querySelector(NOT_A_TEXT) === null),
    )
    .map((node) => node.textContent)
    .join("");

/** What was seen in between, once an earlier text is back. */
const follow = (node: Node, { from, to }: Change, now: number): Flicker | undefined => {
  if (from === to) {
    return undefined;
  }
  if (from.length > LONGEST_TEXT || to.length > LONGEST_TEXT) {
    steps.delete(node);
    return undefined;
  }
  const frame = document.timeline.currentTime;
  const known = steps.get(node) ?? [];
  const all = known.at(-1)?.text === from ? known : [{ text: from, since: 0, frame: null }];
  // What came and went before the next frame was never seen.
  const seen = all.filter((step) => step.frame !== frame);
  const between = seen.slice(seen.findLastIndex(({ text }) => text === to) + 1);
  const since = between[0]?.since ?? now;
  const isBack = between.length > 0 && between.length < seen.length && now - since < MOMENT_MS;
  steps.set(node, [...(isBack ? [] : seen.slice(-MOST_STEPS)), { text: to, since: now, frame }]);
  return isBack ? { text: to, seen: between.map(({ text }) => text), since } : undefined;
};

const isShown = (place: Element): boolean =>
  place.checkVisibility() &&
  !isSecret(place) &&
  !(place instanceof HTMLElement && place.isContentEditable);
