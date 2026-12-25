"use strict";
var recorder = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name2 in all)
      __defProp(target, name2, { get: all[name2], enumerable: true });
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
    holdsSecret: () => holdsSecret,
    readPage: () => readPage,
    receive: () => receive,
    secretsOnScreen: () => secretsOnScreen
  });

  // page/src/frames.ts
  var FRAMES = "iframe, frame, object, embed, fencedframe";
  var isFrame = (element) => element.matches(FRAMES);
  var scriptIn = (frame) => frame instanceof HTMLIFrameElement && frame.contentDocument !== null ? frame.contentWindow?.recorder : void 0;
  var scriptAtTop = () => {
    let view = globalThis.window;
    while (view.parent !== view) {
      if (view.frameElement === null) {
        return void 0;
      }
      view = view.parent;
    }
    return view.recorder;
  };
  var pixels = (length) => Number(length.replace("px", ""));
  var cornerOfFrame = () => {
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
    if (kind === "popup-closed") {
      return { kind };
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
  var make = (name2, properties = {}, children = []) => {
    const element = Object.assign(document.createElement(name2), properties);
    element.append(...children);
    return element;
  };
  var name = (button, does, key) => {
    button.replaceChildren(`${does} `, make("kbd", { textContent: key }));
  };
  var included = ({ place, words: words2 }) => {
    if (place === "elsewhere") {
      return "This page is outside the recorded app. Only your description is saved.";
    }
    return words2 === "recorded" ? "Saved with it: what you did, a screenshot, the page, requests and errors." : "Saved with it: what you did and errors. Left out: what you typed, page text and a screenshot.";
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
    const hint = make("p", { id: "hint", className: "included", textContent: included(opened) });
    const status = make("p", { role: "status" });
    const leave = make("button", { type: "submit" });
    const save = make("button", { type: "submit", className: "main" });
    name(leave, "Cancel", "Esc");
    name(save, "Save", "Ctrl Enter");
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
    const close = () => {
      dialog.close();
      if (focused2 instanceof HTMLElement && isFrame(focused2)) {
        focused2.focus({ preventScroll: true });
      }
      send({ kind: state === "writing" ? "cancelled" : "closed" });
      host.remove();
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
        status.textContent = "Saving\u2026";
        send({ kind: "described", text: text.value });
      }
    });
    const focused2 = document.activeElement;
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
  var typed = /* @__PURE__ */ new Map();
  var isTypedUnseen = false;
  var noteUnseen = () => {
    isTypedUnseen = true;
  };
  var remember = (element) => {
    if ((element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement) && element.value !== "" && isSecret(element)) {
      typed.set(element, element.value);
    }
  };
  var watchPasswordFields = () => {
    const observer = new MutationObserver((changes) => {
      for (const { target, oldValue } of changes) {
        if (target instanceof Element && oldValue?.toLowerCase() === "password") {
          wasPassword.add(target);
        }
      }
    });
    const observe = () => {
      observer.observe(document, {
        attributeFilter: ["type"],
        attributeOldValue: true,
        subtree: true
      });
    };
    observe();
    addEventListener("readystatechange", observe, { capture: true, passive: true });
    addEventListener(
      "input",
      (event) => {
        const [field] = event.composedPath();
        if (field instanceof Element) {
          remember(field);
        }
      },
      { capture: true, passive: true }
    );
    for (const name2 of ["focusin", "pointerdown"]) {
      addEventListener(
        name2,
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
  var isVisible = (element) => {
    const { width, height } = element.getBoundingClientRect();
    return width > 0 && height > 0;
  };
  var secretsOnScreen = () => {
    const elements = everyElement(document);
    const inFrames = new Set(
      elements.filter((element) => isFrame(element) && isVisible(element)).map((frame) => scriptIn(frame)?.secretsOnScreen() ?? "unknown")
    );
    if (inFrames.has("readable") || elements.some((element) => isReadable(element))) {
      return "readable";
    }
    return inFrames.has("unknown") ? "unknown" : "hidden";
  };
  var SHORTEST_SECRET = 3;
  var inBase64 = (text) => btoa(String.fromCodePoint(...new TextEncoder().encode(text)));
  var spellings = (secret) => [
    secret,
    JSON.stringify(secret).slice(1, -1),
    encodeURIComponent(secret),
    new URLSearchParams({ "": secret }).toString().slice(1),
    inBase64(secret)
  ];
  var holdsSecret = (text) => {
    for (const element of everyElement(document)) {
      remember(element);
    }
    const secrets = [...typed.values()];
    const pieces = secrets.filter((secret) => secret.length < SHORTEST_SECRET).join("");
    return isTypedUnseen || [...secrets, pieces].filter((secret) => secret.length >= SHORTEST_SECRET).flatMap((secret) => spellings(secret)).some((secret) => text.includes(secret));
  };

  // page/src/element.ts
  var CONTROLS = "a[href], button, input, select, textarea, summary, label, [contenteditable], [role], [tabindex]";
  var LONGEST_NAME = 100;
  var words = (text, settings2) => settings2.words === "recorded" ? { is: "recorded", text } : { is: "left-out" };
  var describe = (target, settings2) => {
    const { nameAttribute } = settings2;
    const named = nameAttribute === null ? null : target.closest(`[${nameAttribute}]`);
    const control = target.closest(CONTROLS) ?? target;
    return {
      id: nameAttribute === null ? null : named?.getAttribute(nameAttribute) ?? null,
      role: roleOf(control),
      name: settings2.words === "recorded" ? words(nameOf(control), settings2) : { is: "left-out" },
      path: pathOf(target),
      bounds: isSecret(target) ? null : boundsOf(target, cornerOfFrame())
    };
  };
  var boundsOf = (element, corner) => {
    const { x, y, width, height } = element.getBoundingClientRect();
    return { x: x + corner.left, y: y + corner.top, width, height };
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
    const name2 = candidates.map((text) => (text ?? "").replaceAll(/\s+/gu, " ").trim()).find(Boolean);
    return (name2 ?? "").slice(0, LONGEST_NAME);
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
      const view = current.ownerDocument.defaultView ?? globalThis.window;
      const parent = current.parentNode;
      const sameKind = [...parent?.children ?? []].filter((child) => child.localName === localName);
      const step = sameKind.length > 1 ? `${localName}:nth-of-type(${sameKind.indexOf(current) + 1})` : localName;
      if (parentElement !== null) {
        steps.unshift(" > ", step);
        current = parentElement;
      } else if (parent instanceof view.ShadowRoot) {
        steps.unshift(" >>> ", step);
        current = parent.host;
      } else if (view.frameElement === null) {
        return [step, ...steps].join("");
      } else {
        steps.unshift(" >>> ", step);
        current = view.frameElement;
      }
    }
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
  var heldOf = (event) => HELD.filter(([name2]) => event.getModifierState(name2)).map(([, held]) => held);
  var pointerOf = (event) => event.pointerType === "touch" || event.pointerType === "pen" ? event.pointerType : "mouse";
  var placeOf = (event, corner = cornerOfFrame()) => ({
    x: event.clientX + corner.left,
    y: event.clientY + corner.top
  });
  var keyOf = (event, target, settings2) => {
    const { key, code } = event;
    const isRest = event.type === "keyup" ? secretKeys.delete(code) : event.repeat && secretKeys.has(code);
    if (isRest) {
      return void 0;
    }
    const leavesField = key === "Enter" || key === "Tab" || key === "Escape";
    if (!leavesField && (isSecret(target) || mayHideField(target))) {
      if (!isSecret(target) && key.length === 1) {
        noteUnseen();
      }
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
    return settings2.words === "recorded" || isShortcut ? { is: "text", text: key, code } : { is: "character" };
  };
  var noteSize = (at) => {
    note(at, { input: "size", width: innerWidth, height: innerHeight, scale: devicePixelRatio });
  };
  var listen = (name2, listener) => {
    addEventListener(
      name2,
      (event) => {
        if (event.isTrusted) {
          listener(event, timeOf(event));
        }
      },
      { capture: true, passive: true }
    );
  };
  var recordInput = (settings2) => {
    const notePress = (input, event, at) => {
      note(at, {
        input,
        ...placeOf(event),
        button: event.button,
        pointer: pointerOf(event),
        element: describe(targetOf(event), settings2)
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
      const corner = cornerOfFrame();
      for (const move of event.getCoalescedEvents()) {
        note(timeOf(move), { input: "pointer-move", ...placeOf(move, corner) });
      }
    });
    listen("wheel", (event, at) => {
      const [right, down] = [event.deltaX, event.deltaY];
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
      const [left, top] = [target.scrollLeft, target.scrollTop];
      note(at, {
        input: "scroll",
        left,
        top,
        element: describe(target, settings2)
      });
    });
    listen("keydown", (event, at) => {
      const target = targetOf(event);
      const key = keyOf(event, target, settings2);
      if (key !== void 0) {
        const element = describe(target, settings2);
        note(at, { input: "key-down", key, held: heldOf(event), element });
      }
    });
    listen("keyup", (event, at) => {
      const target = targetOf(event);
      const key = keyOf(event, target, settings2);
      if (key !== void 0) {
        note(at, { input: "key-up", key, element: describe(target, settings2) });
      }
    });
    listen("input", (event, at) => {
      const target = targetOf(event);
      if (event instanceof InputEvent && INSERTED_WITHOUT_KEYS.has(event.inputType) && !isSecret(target) && !mayHideField(target)) {
        const text = event.data ?? event.dataTransfer?.getData("text/plain") ?? "";
        note(at, {
          input: "paste",
          text: words(text, settings2),
          element: describe(target, settings2)
        });
      }
    });
    listen("pagehide", flush);
    if (globalThis.window === globalThis.window.top) {
      listen("resize", (_, at) => {
        noteSize(at);
      });
      noteSize(Math.round(performance.timeOrigin + performance.now()));
    }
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
    let hasStrangeKeys = false;
    const hidesKey = (event) => {
      const isNewPress = event.type === "keydown" && !event.repeat;
      const wasUp = up;
      const isMine = onKey2(event);
      const wasHeld = held.has(event.code);
      if (wasUp || isMine) {
        if (event.type === "keydown") {
          held.add(event.code);
        }
        return event.type !== "keyup" || wasHeld || isMine;
      }
      if (isNewPress || event.type === "keyup") {
        held.delete(event.code);
      }
      hasStrangeKeys &&= !isNewPress;
      if ((wasHeld || hasStrangeKeys) && !isNewPress) {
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
      for (const name2 of HIDDEN_FROM_APP.trim().split(/\s+/u)) {
        addEventListener(
          name2,
          (event) => {
            if (event.isTrusted && hides(event)) {
              event.stopImmediatePropagation();
            }
          },
          { capture: true, passive: !name2.startsWith("key") }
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
      },
      lowerFromElsewhere: () => {
        up = false;
        hasStrangeKeys = true;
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
  var BOUNDS = "data-recorder-bounds";
  var addBounds = (from, to, corner) => {
    const { x, y, width, height } = boundsOf(from, corner);
    if (width > 0 && height > 0 && !isSecret(from)) {
      to.setAttribute(BOUNDS, [x, y, width, height].map((length) => Math.round(length)).join(" "));
    }
  };
  var readPage = () => {
    const quiet = document.implementation.createHTMLDocument();
    const copy = quiet.importNode(document.documentElement, true);
    const originals = document.documentElement.querySelectorAll("*");
    const copies = [...copy.querySelectorAll("*")];
    const corner = cornerOfFrame();
    for (const [index, original] of originals.entries()) {
      const twin = copies[index];
      if (twin !== void 0) {
        copyState(original, twin);
        addBounds(original, twin, corner);
        const inside = scriptIn(original)?.readPage();
        if (inside !== void 0) {
          twin.setAttribute("srcdoc", inside);
        }
      }
    }
    return new XMLSerializer().serializeToString(copy);
  };

  // page/src/main.ts
  var HOTKEY = "F9";
  var popup;
  var focused = null;
  var innermostFocus = () => {
    let element = document.activeElement;
    while (element?.shadowRoot?.activeElement) {
      element = element.shadowRoot.activeElement;
    }
    return element;
  };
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
        focused = innermostFocus();
        send({
          kind: "mark-asked",
          at: Math.round(performance.timeOrigin + event.timeStamp),
          secrets: scriptAtTop()?.secretsOnScreen() ?? "unknown"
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
        shield.raise();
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
      case "popup-closed": {
        if (focused instanceof HTMLElement) {
          focused.focus({ preventScroll: true });
        }
        shield.lowerFromElsewhere();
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
  var settings = readSettings(recorderSettings);
  shield.start();
  if (globalThis.origin === settings.origin) {
    watchPasswordFields();
    recordInput(settings);
  }
  return __toCommonJS(main_exports);
})();
