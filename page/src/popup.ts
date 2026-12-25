// The popup where the user says what went wrong. It lives in the page, but the app can't see into it.
import type { MarkNumber, Place, WordsAre } from "./generated.ts";
import { send } from "./messages.ts";

const STYLE = `
  :host { all: initial; }
  dialog {
    color-scheme: light dark; background: Canvas; color: CanvasText;
    font: 16px/1.5 system-ui, sans-serif;
    border: 2px solid; border-radius: 8px; box-shadow: 0 8px 32px rgb(0 0 0 / 40%);
    box-sizing: border-box; width: min(30rem, 100vw - 16px); max-height: calc(100vh - 16px);
    padding: 16px; margin: auto 16px 16px auto;
  }
  @media (width < 34rem) { dialog { margin: auto; } }
  dialog::backdrop { background: rgb(0 0 0 / 20%); }
  /* The wheel must not scroll the app behind the popup. */
  dialog, dialog::backdrop { overflow: auto; overscroll-behavior: contain; }
  h2 { font-size: 1.25rem; margin: 0 0 8px; }
  p { margin: 8px 0; overflow-wrap: anywhere; }
  label { display: block; font-weight: 600; margin-bottom: 8px; }
  textarea { box-sizing: border-box; width: 100%; min-height: 6rem; font: inherit; resize: vertical; }
  .buttons { display: flex; flex-wrap: wrap; justify-content: end; gap: 8px; margin-top: 8px; }
  button { font: inherit; min-height: 44px; padding: 4px 16px; }
  :focus-visible { outline: 3px solid Highlight; outline-offset: 2px; }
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

export type Popup = {
  /** Control and Enter. */
  save: () => void;
  /** Escape. */
  leave: () => void;
  saved: (folder: string) => void;
  notSaved: (because: string) => void;
};

export type Opened = { mark: MarkNumber; place: Place; words: WordsAre };

const included = ({ place, words }: Opened): string => {
  if (place === "elsewhere") {
    return "This page is outside the recorded app. Only your description is saved.";
  }
  return words === "recorded"
    ? "Saved with it: what you did, a screenshot, the page, server answers and errors."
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
  const hint = make("p", { id: "hint", textContent: included(opened) });
  const status = make("p", { role: "status" });
  // Only the form hears its buttons: the shield also stops their clicks. All of them submit the form.
  const leave = make("button", { type: "submit", textContent: "Cancel (Esc)" });
  const save = make("button", { type: "submit", textContent: "Save (Ctrl Enter)" });
  const question = make("div", {}, [label, text, hint]);
  const form = make("form", { noValidate: true }, [
    question,
    status,
    make("div", { className: "buttons" }, [leave, save]),
  ]);
  const dialog = make("dialog", {}, [title, form]);
  dialog.setAttribute("aria-labelledby", "title");
  text.setAttribute("aria-describedby", "hint");

  let state: "saved" | "saving" | "writing" = "writing";
  const finish = (): void => {
    if (state === "writing") {
      send({ kind: "cancelled" });
    }
    host.remove();
    closed();
  };
  dialog.addEventListener("close", finish);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (event.submitter === leave) {
      dialog.close();
    } else if (state === "writing" && text.value.trim() === "") {
      status.textContent = "Write what went wrong first.";
      text.focus();
    } else if (state === "writing") {
      state = "saving";
      text.readOnly = true;
      status.textContent = "Saving…";
      send({ kind: "described", text: text.value });
    }
  });
  root.append(dialog);
  document.documentElement.append(host);
  dialog.showModal();
  text.focus();

  return {
    save: () => {
      form.requestSubmit(save);
    },
    leave: () => {
      // The app can take the popup out of its page. Then there is no dialog left to close.
      if (host.isConnected) {
        dialog.close();
      } else {
        finish();
      }
    },
    saved: (folder) => {
      state = "saved";
      question.hidden = true;
      save.hidden = true;
      leave.textContent = "Close (Esc)";
      title.textContent = `Event ${opened.mark} saved`;
      status.textContent = folder;
      leave.focus();
    },
    notSaved: (because) => {
      state = "writing";
      text.readOnly = false;
      status.textContent = `Not saved: ${because}`;
      text.focus();
    },
  };
};
