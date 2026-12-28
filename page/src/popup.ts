// The popup where the user says what went wrong. It lives in the page, but the app can't see into it.
import type { MarkNumber, Place, SavedEvent, WordsAre } from "./generated.ts";
import { focusOn, innermostFocus } from "./frames.ts";
import { send } from "./messages.ts";

const STYLE = `
  :host { all: initial; }
  dialog {
    color-scheme: light dark;
    --back: light-dark(#ffffff, #1c1d21);
    --raised: light-dark(#f4f5f7, #26282d);
    --line: light-dark(#d5d8de, #3d4048);
    --field-line: light-dark(#7a808c, #878d99);
    --text: light-dark(#17181c, #f1f2f4);
    --quiet: light-dark(#565b66, #b3b8c2);
    --accent: light-dark(#b3261e, #ff8a80);
    --good: light-dark(#1b6e3a, #7ed99a);
    background: var(--back); color: var(--text);
    font: 15px/1.5 system-ui, sans-serif;
    border: 1px solid var(--line); border-radius: 14px;
    box-shadow: 0 1px 2px rgb(0 0 0 / 12%), 0 16px 48px rgb(0 0 0 / 28%);
    box-sizing: border-box; width: min(27rem, 100vw - 16px); max-height: calc(100vh - 16px);
    padding: 20px; margin: auto 20px 20px auto;
  }
  @media (width < 34rem) { dialog { margin: auto; padding: 16px; } }
  @media (prefers-reduced-motion: no-preference) {
    dialog { animation: arrive 140ms ease-out; }
    @keyframes arrive { from { opacity: 0; transform: translateY(8px); } }
  }
  dialog::backdrop { background: rgb(0 0 0 / 24%); }
  /* The wheel must not scroll the app behind the popup. */
  dialog, dialog::backdrop { overflow: auto; overscroll-behavior: contain; }
  h2 { display: flex; align-items: center; gap: 8px; font-size: 13px; font-weight: 600; color: var(--quiet); margin: 0 0 12px; }
  h2::before { content: ""; width: 10px; height: 10px; border-radius: 50%; background: var(--accent); }
  .saved h2 { color: var(--good); }
  .saved h2::before { background: var(--good); }
  p { margin: 0; overflow-wrap: anywhere; }
  label { display: block; font-size: 19px; line-height: 1.3; font-weight: 650; margin-bottom: 10px; }
  textarea {
    box-sizing: border-box; display: block; width: 100%; min-height: 6.5rem; padding: 10px 12px;
    font: inherit; color: inherit; background: var(--raised);
    border: 1px solid var(--field-line); border-radius: 9px; resize: vertical;
  }
  .belongs { font-size: 14px; margin: 14px 0 4px; }
  select {
    box-sizing: border-box; width: 100%; min-height: 44px; padding: 4px 10px; text-overflow: ellipsis;
    font: inherit; color: inherit; background: var(--raised);
    border: 1px solid var(--field-line); border-radius: 9px;
  }
  .included { font-size: 13px; color: var(--quiet); margin-top: 10px; }
  [role="status"]:not(:empty) { margin-top: 12px; font-size: 14px; }
  .saved [role="status"] {
    margin-top: 0; padding: 10px 12px; border-radius: 9px; background: var(--raised);
    font: 13px/1.5 ui-monospace, monospace;
  }
  .buttons { display: flex; flex-wrap: wrap; justify-content: end; gap: 8px; margin-top: 16px; }
  button {
    display: inline-flex; align-items: center; gap: 10px; min-height: 44px; padding: 4px 16px;
    font: inherit; font-weight: 600; color: inherit; background: transparent;
    border: 1px solid var(--field-line); border-radius: 9px; cursor: pointer;
  }
  button:hover { background: var(--raised); }
  .main { color: var(--back); background: var(--text); border-color: transparent; }
  .main:hover { background: color-mix(in oklab, var(--text) 85%, var(--back)); }
  kbd { font: 12px/1 system-ui, sans-serif; padding: 4px 6px; border: 1px solid; border-radius: 5px; }
  :focus-visible { outline: 3px solid light-dark(#1a5fd0, #9cc2ff); outline-offset: 2px; }
  [hidden] { display: none; }
`;

const make = <Name extends keyof HTMLElementTagNameMap>(
  name: Name,
  properties: Partial<HTMLElementTagNameMap[Name]> = {},
  children: readonly HTMLElement[] = [],
): HTMLElementTagNameMap[Name] => {
  const element = Object.assign(document.createElement(name), properties);
  element.append(...children);
  return element;
};

/** A button says which key does the same. */
const name = (button: HTMLButtonElement, does: string, key: string): void => {
  button.replaceChildren(`${does} `, make("kbd", { textContent: key }));
};

export type Popup = {
  /** Control and Enter. */
  save: () => void;
  /** Escape. */
  leave: () => void;
  saved: (folder: string) => void;
  notSaved: (because: string) => void;
};

export type Opened = {
  mark: MarkNumber;
  place: Place;
  words: WordsAre;
  events: readonly SavedEvent[];
};

const included = ({ place, words }: Opened): string => {
  if (place === "elsewhere") {
    return "This page is outside the recorded app. Only your description is saved.";
  }
  return words === "recorded"
    ? "Saved with it: what you did, a screenshot, the page, requests and errors."
    : "Saved with it: what you did and errors. Left out: what you typed, page text and a screenshot.";
};

/** `closed` runs once the popup is gone and the focus is back where it was. */
export const openPopup = (opened: Opened, closed: () => void): Popup => {
  const host = make("div");
  const root = host.attachShadow({ mode: "closed" });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(STYLE);
  root.adoptedStyleSheets = [sheet];

  const title = make("h2", {
    id: "title",
    textContent: `Event ${opened.mark}`,
  });
  const text = make("textarea", {
    id: "text",
    required: true,
  });
  const label = make("label", {
    htmlFor: "text",
    textContent: "What went wrong?",
  });
  const hint = make("p", { id: "hint", className: "included", textContent: included(opened) });
  // The newest event stands right below the new one, so one key reaches it.
  const target = make("select", { id: "event" }, [
    make("option", { textContent: `New event ${opened.mark}` }),
    ...opened.events.map(({ mark, at, text: said }) => {
      const time = new Date(at).toLocaleTimeString([], { timeStyle: "short" });
      return make("option", { textContent: `Add to event ${mark} (${time}): ${said}` });
    }),
  ]);
  const belongs = make("div", { hidden: opened.events.length === 0 }, [
    make("label", { htmlFor: "event", className: "belongs", textContent: "Save as" }),
    target,
  ]);
  const chosen = (): MarkNumber | null => opened.events[target.selectedIndex - 1]?.mark ?? null;
  const status = make("p", { role: "status" });
  // Only the form hears its buttons: the shield also stops their clicks. All of them submit the form.
  const leave = make("button", { type: "submit" });
  const save = make("button", { type: "submit", className: "main" });
  name(leave, "Cancel", "Esc");
  name(save, "Save", "Ctrl Enter");
  const question = make("div", {}, [label, text, belongs, hint]);
  const form = make("form", { noValidate: true }, [
    question,
    status,
    make("div", { className: "buttons" }, [leave, save]),
  ]);
  const dialog = make("dialog", {}, [title, form]);
  dialog.setAttribute("aria-labelledby", "title");
  text.setAttribute("aria-describedby", "hint");

  let state: "saved" | "saving" | "writing" = "writing";
  // Not in the `close` event: it comes later, and F9 or a key for the app could come before it.
  const close = (): void => {
    dialog.close();
    host.remove();
    // Chromium gives the focus back, but not to a frame, and in a field no key would write until the next click.
    selection?.removeAllRanges();
    // Without this a visible window shows no caret and takes no text. Headless Chromium, so our tests, does not show it.
    if (focused instanceof HTMLElement) {
      focused.blur();
    }
    focusOn(focused);
    // A field keeps its own.
    if (range !== undefined && !(focused !== null && "value" in focused)) {
      const { startContainer, startOffset, endContainer, endOffset } = range;
      selection?.setBaseAndExtent(startContainer, startOffset, endContainer, endOffset);
    }
    send({ kind: state === "writing" ? "cancelled" : "closed" });
    closed();
  };
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (event.submitter === leave) {
      close();
    } else if (state === "writing" && text.value.trim() === "") {
      status.textContent = "Write what went wrong first.";
      text.focus();
    } else if (state === "writing") {
      state = "saving";
      text.readOnly = true;
      target.disabled = true;
      status.textContent = "Saving…";
      send({ kind: "described", text: text.value, adds_to: chosen() });
    }
  });
  const focused = innermostFocus();
  const selection = getSelection();
  // It moves along if the app changes the text meanwhile.
  const range =
    selection !== null && selection.rangeCount > 0
      ? selection.getRangeAt(0).cloneRange()
      : undefined;
  root.append(dialog);
  document.documentElement.append(host);
  dialog.showModal();
  text.focus();

  return {
    save: () => {
      form.requestSubmit(save);
    },
    leave: close,
    saved: (folder) => {
      state = "saved";
      question.hidden = true;
      save.hidden = true;
      name(leave, "Close", "Esc");
      dialog.className = "saved";
      const to = chosen();
      title.textContent = to === null ? `Event ${opened.mark} saved` : `Saved to event ${to}`;
      status.textContent = folder;
      leave.focus();
    },
    notSaved: (because) => {
      state = "writing";
      text.readOnly = false;
      target.disabled = false;
      status.textContent = `Not saved: ${because}`;
      text.focus();
    },
  };
};
