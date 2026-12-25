"use strict";
var recorder = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

  // page/src/main.ts
  var main_exports = {};
  __export(main_exports, {
    readPage: () => readPage,
    receive: () => receive
  });

  // page/src/messages.ts
  var send = (message) => {
    sendToRecorder(JSON.stringify(message));
  };
  var readSettings = (text) => {
    const { origin, words: words2, nameAttribute = null } = readFields(text);
    if (typeof origin === "string" && (words2 === "recorded" || words2 === "left-out") && (typeof nameAttribute === "string" || nameAttribute === null)) {
      return { origin, words: words2, nameAttribute };
    }
    throw new TypeError("the settings are wrong");
  };
  var readMessage = (text) => {
    const { kind, mark, place, words: words2, folder, because } = readFields(text);
    if (kind === "open-popup" && typeof mark === "number" && (place === "recorded" || place === "elsewhere") && (words2 === "recorded" || words2 === "left-out")) {
      return { kind, mark, place, words: words2 };
    }
    if (kind === "saved" && typeof folder === "string") {
      return { kind, folder };
    }
    if (kind === "not-saved" && typeof because === "string") {
      return { kind, because };
    }
    throw new TypeError("the message is unknown");
  };
  var readFields = (text) => {
    const parsed = JSON.parse(text);
    if (typeof parsed !== "object" || parsed === null) {
      throw new TypeError("the message is not an object");
    }
    return parsed;
  };

  // page/src/popup.ts
  var STYLE = `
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
  var make = (name, properties = {}, children = []) => {
    const element = Object.assign(document.createElement(name), properties);
    element.append(...children);
    return element;
  };
  var included = ({ place, words: words2 }) => {
    if (place === "elsewhere") {
      return "This page is outside the recorded app. Only your description is saved.";
    }
    return words2 === "recorded" ? "Saved with it: what you did, a screenshot, the page, server answers and errors." : "Saved with it: what you did and errors. Left out: what you typed, page text and a screenshot.";
  };
  var openPopup = (opened, closed) => {
    const host = make("div");
    const root = host.attachShadow({ mode: "closed" });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(STYLE);
    root.adoptedStyleSheets = [sheet];
    const title = make("h2", {
      id: "title",
      textContent: `Event ${opened.mark}`
    });
    const text = make("textarea", {
      id: "text",
      required: true
    });
    const label = make("label", {
      htmlFor: "text",
      textContent: "What went wrong?"
    });
    const hint = make("p", { id: "hint", textContent: included(opened) });
    const status = make("p", { role: "status" });
    const leave = make("button", { type: "submit", textContent: "Cancel (Esc)" });
    const save = make("button", { type: "submit", textContent: "Save (Ctrl Enter)" });
    const question = make("div", {}, [label, text, hint]);
    const form = make("form", { noValidate: true }, [
      question,
      status,
      make("div", { className: "buttons" }, [leave, save])
    ]);
    const dialog = make("dialog", {}, [title, form]);
    dialog.setAttribute("aria-labelledby", "title");
    text.setAttribute("aria-describedby", "hint");
    let state = "writing";
    const finish = () => {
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
        status.textContent = "Saving\u2026";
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
      }
    };
  };

  // page/src/element.ts
  var CONTROLS = "a[href], button, input, select, textarea, summary, label, [contenteditable], [role], [tabindex]";
  var LONGEST_NAME = 100;
  var words = (text, settings) => settings.words === "recorded" ? { is: "recorded", text } : { is: "left-out" };
  var describe = (target, settings) => {
    const { nameAttribute } = settings;
    const named = nameAttribute === null ? null : target.closest(`[${nameAttribute}]`);
    const control = target.closest(CONTROLS) ?? target;
    return {
      id: nameAttribute === null ? null : named?.getAttribute(nameAttribute) ?? null,
      role: roleOf(control),
      name: settings.words === "recorded" ? words(nameOf(control), settings) : { is: "left-out" },
      path: pathOf(target)
    };
  };
  var roleOf = (element) => {
    const role = element.getAttribute("role");
    if (role !== null) {
      return role;
    }
    return element instanceof HTMLInputElement ? `input ${element.type}` : element.localName;
  };
  var nameOf = (element) => {
    const labelledBy = (element.getAttribute("aria-labelledby") ?? "").split(/\s+/u).map(
      (id) => id === "" ? "" : document.querySelector(`#${CSS.escape(id)}`)?.textContent ?? ""
    ).join(" ");
    const candidates = [
      labelledBy,
      element.getAttribute("aria-label"),
      labelsOf(element),
      // The text inside a field is what someone typed.
      isField(element) ? null : element.textContent,
      element.getAttribute("placeholder"),
      element.getAttribute("title")
    ];
    const name = candidates.map((text) => (text ?? "").replaceAll(/\s+/gu, " ").trim()).find(Boolean);
    return (name ?? "").slice(0, LONGEST_NAME);
  };
  var isField = (element) => element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement || element instanceof HTMLElement && element.isContentEditable;
  var labelsOf = (element) => {
    const labels = element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement || element instanceof HTMLButtonElement ? [...element.labels ?? []] : [];
    return labels.map((label) => label.textContent).join(" ");
  };
  var pathOf = (element) => {
    const steps = [];
    let current = element;
    for (; ; ) {
      const { parentElement, localName } = current;
      const parent = current.parentNode;
      const sameKind = [...parent?.children ?? []].filter((child) => child.localName === localName);
      const step = sameKind.length > 1 ? `${localName}:nth-of-type(${sameKind.indexOf(current) + 1})` : localName;
      if (parentElement !== null) {
        steps.unshift(" > ", step);
        current = parentElement;
      } else if (parent instanceof ShadowRoot) {
        steps.unshift(" >>> ", step);
        current = parent.host;
      } else {
        return [step, ...steps].join("");
      }
    }
  };

  // page/src/secrets.ts
  var SECRET_AUTOCOMPLETE = /(?:^|\s)(?:cc-\S+|current-password|new-password|one-time-code)(?:\s|$)/iu;
  var SECRET_NAME = /passw|pwd|card.?num|cvc|cvv|one.?time.?code|(?:^|[^a-z])otp/iu;
  var wasPassword = /* @__PURE__ */ new WeakSet();
  var isPassword = (element) => element instanceof HTMLInputElement && element.type === "password";
  var isSecret = (element) => {
    if (isPassword(element)) {
      wasPassword.add(element);
    }
    return wasPassword.has(element) || SECRET_AUTOCOMPLETE.test(element.getAttribute("autocomplete") ?? "") || element instanceof HTMLInputElement && SECRET_NAME.test(`${element.name} ${element.id}`);
  };
  var watchPasswordFields = () => {
    new MutationObserver((changes) => {
      for (const { target, oldValue } of changes) {
        if (target instanceof Element && oldValue?.toLowerCase() === "password") {
          wasPassword.add(target);
        }
      }
    }).observe(document, {
      attributeFilter: ["type"],
      attributeOldValue: true,
      subtree: true
    });
    for (const name of ["focusin", "pointerdown"]) {
      addEventListener(
        name,
        (event) => {
          const [field] = event.composedPath();
          if (field instanceof Element && isPassword(field)) {
            wasPassword.add(field);
          }
        },
        { capture: true, passive: true }
      );
    }
  };
  var mayHideField = (element) => element.localName.includes("-") || element instanceof HTMLElement && element.tabIndex < 0 && !element.hasAttribute("tabindex") && !element.isContentEditable && element !== document.body && element !== document.documentElement;
  var everyElement = (root) => {
    const elements = [...root.querySelectorAll("*")];
    const inside = elements.flatMap(
      ({ shadowRoot }) => shadowRoot === null ? [] : everyElement(shadowRoot)
    );
    return elements.concat(inside);
  };
  var isReadable = (element) => (element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) && isSecret(element) && !isPassword(element) && element.value !== "";
  var isVisibleFrame = (element) => {
    const { width, height } = element.getBoundingClientRect();
    return element.localName === "iframe" && width > 0 && height > 0;
  };
  var secretsOnScreen = () => {
    const elements = everyElement(document);
    if (elements.some((element) => isReadable(element))) {
      return "readable";
    }
    return elements.some((element) => isVisibleFrame(element)) ? "unknown" : "hidden";
  };

  // page/src/input.ts
  var MOVES_WAIT_MS = 250;
  var INSERTED_WITHOUT_KEYS = /* @__PURE__ */ new Set([
    "insertFromDrop",
    "insertFromPaste",
    "insertFromYank",
    "insertReplacementText",
    "insertCompositionText"
  ]);
  var timeOf = (event) => Math.round(performance.timeOrigin + event.timeStamp);
  var queue = [];
  var lastSecret = null;
  var secretKeys = /* @__PURE__ */ new Set();
  var flush = () => {
    if (queue.length > 0) {
      send({ kind: "inputs", inputs: queue });
      queue = [];
    }
  };
  var note = (at, input) => {
    queue.push({ at, input });
    if (input.input !== "pointer-move") {
      flush();
    }
  };
  var targetOf = (event) => {
    const [inner] = event.composedPath();
    return inner instanceof Element ? inner : document.documentElement;
  };
  var HELD = [
    ["Alt", "alt"],
    ["Control", "control"],
    ["Meta", "meta"],
    ["Shift", "shift"]
  ];
  var heldOf = (event) => HELD.filter(([name]) => event.getModifierState(name)).map(([, held]) => held);
  var pointerOf = (event) => event.pointerType === "touch" || event.pointerType === "pen" ? event.pointerType : "mouse";
  var placeOf = (event) => ({
    x: Math.round(event.clientX),
    y: Math.round(event.clientY)
  });
  var keyOf = (event, target, settings) => {
    const { key, code } = event;
    const isRest = event.type === "keyup" ? secretKeys.delete(code) : event.repeat && secretKeys.has(code);
    if (isRest) {
      return void 0;
    }
    const leavesField = key === "Enter" || key === "Tab" || key === "Escape";
    if (!leavesField && (isSecret(target) || mayHideField(target))) {
      const known = lastSecret === target;
      lastSecret = target;
      secretKeys.add(code);
      return known ? void 0 : { is: "secret" };
    }
    lastSecret = null;
    if (/^[A-Z][\dA-Za-z]+$/u.test(key)) {
      return { is: "named", name: key, code };
    }
    const isShortcut = event.ctrlKey !== event.altKey || event.metaKey;
    return settings.words === "recorded" || isShortcut ? { is: "text", text: key, code } : { is: "character" };
  };
  var noteSize = (at) => {
    note(at, { input: "size", width: innerWidth, height: innerHeight, scale: devicePixelRatio });
  };
  var listen = (name, listener) => {
    addEventListener(
      name,
      (event) => {
        if (event.isTrusted) {
          listener(event, timeOf(event));
        }
      },
      { capture: true, passive: true }
    );
  };
  var recordInput = (settings) => {
    const notePress = (input, event, at) => {
      note(at, {
        input,
        ...placeOf(event),
        button: event.button,
        pointer: pointerOf(event),
        element: describe(targetOf(event), settings)
      });
    };
    listen("pointerdown", (event, at) => {
      notePress("pointer-down", event, at);
    });
    listen("pointerup", (event, at) => {
      notePress("pointer-up", event, at);
    });
    listen("pointercancel", (event, at) => {
      note(at, { input: "pointer-cancel", pointer: pointerOf(event) });
    });
    listen("pointermove", (event) => {
      for (const move of event.getCoalescedEvents()) {
        note(timeOf(move), { input: "pointer-move", ...placeOf(move) });
      }
    });
    listen("wheel", (event, at) => {
      const [right, down] = [Math.round(event.deltaX), Math.round(event.deltaY)];
      note(at, {
        input: "wheel",
        ...placeOf(event),
        right,
        down,
        held: heldOf(event)
      });
    });
    listen("scroll", (event, at) => {
      const target = targetOf(event);
      if (isSecret(target)) {
        return;
      }
      const [left, top] = [Math.round(target.scrollLeft), Math.round(target.scrollTop)];
      note(at, {
        input: "scroll",
        left,
        top,
        element: describe(target, settings)
      });
    });
    listen("keydown", (event, at) => {
      const target = targetOf(event);
      const key = keyOf(event, target, settings);
      if (key !== void 0) {
        const element = describe(target, settings);
        note(at, { input: "key-down", key, held: heldOf(event), element });
      }
    });
    listen("keyup", (event, at) => {
      const target = targetOf(event);
      const key = keyOf(event, target, settings);
      if (key !== void 0) {
        note(at, { input: "key-up", key, element: describe(target, settings) });
      }
    });
    listen("input", (event, at) => {
      const target = targetOf(event);
      if (event instanceof InputEvent && INSERTED_WITHOUT_KEYS.has(event.inputType) && !isSecret(target) && !mayHideField(target)) {
        const text = event.data ?? event.dataTransfer?.getData("text/plain") ?? "";
        note(at, {
          input: "paste",
          text: words(text, settings),
          element: describe(target, settings)
        });
      }
    });
    listen("resize", (_, at) => {
      noteSize(at);
    });
    listen("pagehide", flush);
    noteSize(Math.round(performance.timeOrigin + performance.now()));
    setInterval(flush, MOVES_WAIT_MS);
  };

  // page/src/shield.ts
  var HIDDEN_FROM_APP = `
  keydown keypress keyup beforeinput input change select copy cut paste
  compositionstart compositionupdate compositionend
  pointerdown pointermove pointerup pointercancel pointerover pointerout pointerenter pointerleave
  mousedown mousemove mouseup mouseover mouseout mouseenter mouseleave
  click dblclick auxclick contextmenu wheel dragstart drop
  touchstart touchmove touchend touchcancel gotpointercapture lostpointercapture
  focus blur focusin focusout
  textInput selectstart selectionchange beforecopy beforecut beforepaste
  pointerrawupdate scroll scrollend DOMActivate
`;
  var RELEASES = /* @__PURE__ */ new Set(["pointerup", "mouseup", "pointercancel", "touchend", "touchcancel"]);
  var makeShield = (onKey2) => {
    let up = false;
    const held = /* @__PURE__ */ new Set();
    let isPressedInApp = false;
    const hidesKey = (event) => {
      const isNewPress = event.type === "keydown" && !event.repeat;
      const isMine = onKey2(event);
      const wasHeld = held.has(event.code);
      if (up || isMine) {
        if (event.type === "keydown") {
          held.add(event.code);
        }
        return event.type !== "keyup" || wasHeld || isMine;
      }
      if (isNewPress || event.type === "keyup") {
        held.delete(event.code);
      }
      if (wasHeld && !isNewPress) {
        event.preventDefault();
        return true;
      }
      return false;
    };
    const hides = (event) => {
      if (event instanceof KeyboardEvent) {
        return hidesKey(event);
      }
      const isRelease = RELEASES.has(event.type);
      const endsInApp = isRelease && isPressedInApp;
      if (event.type === "pointerdown") {
        isPressedInApp = !up;
      } else if (isRelease && event.type !== "pointerup") {
        isPressedInApp = false;
      }
      return up && !endsInApp;
    };
    const start = () => {
      for (const name of HIDDEN_FROM_APP.trim().split(/\s+/u)) {
        addEventListener(
          name,
          (event) => {
            if (event.isTrusted && hides(event)) {
              event.stopImmediatePropagation();
            }
          },
          { capture: true, passive: !name.startsWith("key") }
        );
      }
    };
    return {
      start,
      isUp: () => up,
      raise: () => {
        up = true;
      },
      lower: () => {
        up = false;
      }
    };
  };

  // page/src/page.ts
  var copyState = (from, to) => {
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
  var readPage = () => {
    const quiet = document.implementation.createHTMLDocument();
    const copy = quiet.importNode(document.documentElement, true);
    const originals = document.documentElement.querySelectorAll("*");
    const copies = [...copy.querySelectorAll("*")];
    for (const [index, original] of originals.entries()) {
      const twin = copies[index];
      if (twin !== void 0) {
        copyState(original, twin);
      }
    }
    return new XMLSerializer().serializeToString(copy);
  };

  // page/src/main.ts
  var HOTKEY = "F9";
  var popup;
  var onKey = (event) => {
    const isHotkey = event.key === HOTKEY && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    if (event.type !== "keydown") {
      return isHotkey;
    }
    if (isHotkey) {
      event.preventDefault();
      if (!event.repeat && !shield.isUp()) {
        flush();
        shield.raise();
        send({
          kind: "mark-asked",
          at: Math.round(performance.timeOrigin + event.timeStamp),
          secrets: secretsOnScreen()
        });
      }
    } else if (popup === void 0 && shield.isUp()) {
      event.preventDefault();
    } else if (popup !== void 0 && event.key === "Escape") {
      event.preventDefault();
      popup.leave();
    } else if (popup !== void 0 && event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      popup.save();
    }
    return isHotkey;
  };
  var shield = makeShield(onKey);
  var receive = (text) => {
    const message = readMessage(text);
    switch (message.kind) {
      case "open-popup": {
        try {
          popup = openPopup(message, () => {
            popup = void 0;
            shield.lower();
          });
        } finally {
          if (popup === void 0) {
            shield.lower();
            send({ kind: "cancelled" });
          }
        }
        break;
      }
      case "saved": {
        popup?.saved(message.folder);
        break;
      }
      case "not-saved": {
        popup?.notSaved(message.because);
        break;
      }
    }
  };
  if (globalThis.window === globalThis.window.top) {
    const settings = readSettings(recorderSettings);
    shield.start();
    if (location.origin === settings.origin) {
      watchPasswordFields();
      recordInput(settings);
    }
  }
  return __toCommonJS(main_exports);
})();
