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
    lower: () => lower,
    lowerInside: () => lowerInside,
    raise: () => raise,
    readPage: () => readPage,
    receive: () => receive,
    secretsOnScreen: () => secretsOnScreen,
    start: () => start
  });

  // page/src/frames.ts
  var FRAMES = "iframe, frame, object, embed, fencedframe";
  var isFrame = (element) => element.matches(FRAMES);
  var scriptIn = (frame) => frame instanceof HTMLIFrameElement && frame.contentDocument !== null ? frame.contentWindow?.recorder : void 0;
  var pagesAround = () => {
    const pages = [];
    let view = globalThis.window;
    while (view.frameElement !== null) {
      view = view.parent;
      pages.push(view);
    }
    return pages;
  };
  var scriptAtTop = () => {
    const view = pagesAround().at(-1) ?? globalThis.window;
    return view.parent === view ? view.recorder : void 0;
  };
  var innermostFocus = () => {
    let element = document.activeElement;
    while (element?.shadowRoot?.activeElement) {
      element = element.shadowRoot.activeElement;
    }
    return element;
  };
  var focusOn = (element) => {
    if (element instanceof HTMLElement || element instanceof SVGElement) {
      element.focus({ preventScroll: true });
    }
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
  var whole = (_, value) => typeof value === "string" ? value.toWellFormed() : value;
  var send = (message) => {
    sendToRecorder(JSON.stringify(message, whole));
  };
  var readSettings = (text) => {
    const { origin, words: words2, nameAttribute } = readFields(text);
    if (typeof origin === "string" && (words2 === "recorded" || words2 === "left-out") && typeof nameAttribute === "string") {
      return { origin, words: words2, nameAttribute };
    }
    throw new TypeError("the settings are wrong");
  };
  var readMessage = (text) => {
    const { kind, mark, place, words: words2, folder, because, events } = readFields(text);
    if (kind === "open-popup" && typeof mark === "number" && (place === "recorded" || place === "elsewhere") && (words2 === "recorded" || words2 === "left-out") && Array.isArray(events)) {
      return { kind, mark, place, words: words2, events: events.map((event) => readEvent(event)) };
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
  var readEvent = (event) => {
    const { mark, at, text } = fieldsOf(event);
    if (typeof mark === "number" && typeof at === "number" && typeof text === "string") {
      return { mark, at, text };
    }
    throw new TypeError("the event is wrong");
  };
  var readFields = (text) => fieldsOf(JSON.parse(text));
  var fieldsOf = (parsed) => {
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
    const target = make("select", { id: "event" }, [
      make("option", { textContent: `New event ${opened.mark}` }),
      ...opened.events.map(({ mark, at, text: said }) => {
        const time = new Date(at).toLocaleTimeString([], { timeStyle: "short" });
        return make("option", { textContent: `Add to event ${mark} (${time}): ${said}` });
      })
    ]);
    const belongs = make("div", { hidden: opened.events.length === 0 }, [
      make("label", { htmlFor: "event", className: "belongs", textContent: "Save as" }),
      target
    ]);
    const chosen = () => opened.events[target.selectedIndex - 1]?.mark ?? null;
    const status = make("p", { role: "status" });
    const leave = make("button", { type: "submit" });
    const save = make("button", { type: "submit", className: "main" });
    name(leave, "Cancel", "Esc");
    name(save, "Save", "Ctrl Enter");
    const question = make("div", {}, [label, text, belongs, hint]);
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
      host.remove();
      selection?.removeAllRanges();
      if (focused2 instanceof HTMLElement) {
        focused2.blur();
      }
      focusOn(focused2);
      if (range !== void 0 && !(focused2 !== null && "value" in focused2)) {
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
        status.textContent = "Saving\u2026";
        send({ kind: "described", text: text.value, adds_to: chosen() });
      }
    });
    const focused2 = innermostFocus();
    const selection = getSelection();
    const range = selection !== null && selection.rangeCount > 0 ? selection.getRangeAt(0).cloneRange() : void 0;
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
      }
    };
  };

  // page/src/secrets.ts
  var SECRET_AUTOCOMPLETE = /(?:^|\s)(?:cc-\S+|current-password|new-password|one-time-code)(?:\s|$)/iu;
  var SECRET_NAME = /passw|passphrase|passcode|pwd|secret|token|api.?key|private.?key|card.?n(?:um|o)|cc.?n(?:um|o)|cvc|cvv|security.?code|mfa|2fa|one.?time.?code|(?:^|[^a-z])(?:otp|pin(?:$|[^a-z]))|otp(?:$|[^a-z])/iu;
  var NOT_TYPED = /* @__PURE__ */ new Set([
    "button",
    "checkbox",
    "color",
    "file",
    "image",
    "radio",
    "range",
    "reset",
    "submit"
  ]);
  var wasPassword = /* @__PURE__ */ new WeakSet();
  var isPassword = (element) => element.localName === "input" && element.getAttribute("type")?.toLowerCase() === "password";
  var nameOf = (element) => `${element.getAttribute("name") ?? ""} ${element.getAttribute("id") ?? ""}`;
  var isTypedIn = (element) => element.localName === "textarea" || element.localName === "input" && !NOT_TYPED.has(element.getAttribute("type")?.toLowerCase() ?? "");
  var isSecret = (element) => {
    if (isPassword(element)) {
      wasPassword.add(element);
    }
    return wasPassword.has(element) || SECRET_AUTOCOMPLETE.test(element.getAttribute("autocomplete") ?? "") || isTypedIn(element) && SECRET_NAME.test(nameOf(element));
  };
  var valueOf = (element) => "value" in element && typeof element.value === "string" ? element.value : void 0;
  var numbers = /* @__PURE__ */ new WeakMap();
  var lastNumber = 0;
  var tell = (field, by, text) => {
    send({ kind: "secret-typed", field, by, text });
  };
  var numberOf = (field) => {
    const known = numbers.get(field);
    if (known !== void 0) {
      return known;
    }
    lastNumber += 1;
    numbers.set(field, lastNumber);
    return lastNumber;
  };
  var keys = "";
  var noteKey = (field, { key, ctrlKey, altKey, metaKey }) => {
    const isText = /^.$/su.test(key) && !metaKey && (!ctrlKey || altKey);
    if (key === "Backspace") {
      keys = keys.replace(/.$/su, "");
    } else if (isText) {
      keys += key;
      tell(numberOf(field), "keys", keys);
    }
  };
  var hiding = /* @__PURE__ */ new Set();
  var unseen = { field: 0, text: "" };
  var isMovedInside = false;
  var startUnseen = () => {
    lastNumber += 1;
    unseen = { field: lastNumber, text: "" };
    isMovedInside = false;
    keys = "";
  };
  var noteUnseen = (component, { inputType, data }) => {
    hiding.add(component);
    const { field, text } = unseen;
    const isErased = inputType === "deleteContentBackward" && text !== "";
    const isAdded = /^insert(?:Text|FromPaste|FromDrop)$/u.test(inputType) && data !== null;
    if (isMovedInside || !isErased && !isAdded) {
      send({ kind: "secret-unseen" });
      return;
    }
    unseen = { field, text: isAdded ? text + data : text.replace(/.$/su, "") };
    tell(field, "value", unseen.text);
  };
  var targetOf = (event) => {
    const [inner] = event.composedPath();
    if (inner instanceof Element) {
      return inner;
    }
    return (event instanceof UIEvent || event instanceof ClipboardEvent ? innermostFocus() : null) ?? document.documentElement;
  };
  var MOVES = /^(?:Arrow|Home$|End$|Page)/u;
  var onKeyDown = (event) => {
    const field = targetOf(event);
    if (event.isTrusted && (isSecret(field) || mayHideField(field))) {
      noteKey(field, event);
    }
    if (event.key === "Tab" || event.key === "Enter") {
      startUnseen();
    } else if (MOVES.test(event.key) || event.ctrlKey && !event.altKey || event.metaKey) {
      isMovedInside = true;
    }
  };
  var watchSecretFields = () => {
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
    const options = { capture: true, passive: true };
    observe();
    addEventListener("readystatechange", observe, options);
    for (const name2 of ["focusin", "pointerdown"]) {
      addEventListener(
        name2,
        (event) => {
          startUnseen();
          const [field] = event.composedPath();
          if (field instanceof Element && isPassword(field)) {
            wasPassword.add(field);
          }
        },
        options
      );
    }
    addEventListener("keydown", onKeyDown, options);
    addEventListener(
      "paste",
      (event) => {
        const field = targetOf(event);
        if (event.isTrusted && isSecret(field)) {
          keys = event.clipboardData?.getData("text/plain") ?? "";
          tell(numberOf(field), "keys", keys);
        }
      },
      options
    );
    addEventListener(
      "input",
      (event) => {
        const field = targetOf(event);
        const text = valueOf(field);
        if (text !== void 0 && isSecret(field)) {
          tell(numberOf(field), "value", text);
        } else if (text === void 0 && event.isTrusted && event instanceof InputEvent && !(field instanceof HTMLElement && field.isContentEditable)) {
          noteUnseen(field, event);
        }
      },
      options
    );
  };
  var mayHideField = (element) => element.localName.includes("-") || element instanceof HTMLElement && element.tabIndex < 0 && !element.hasAttribute("tabindex") && !element.isContentEditable && element !== document.body && element !== document.documentElement;
  var everyElement = (root) => {
    const elements = [...root.querySelectorAll("*")];
    const inside = elements.flatMap(
      ({ shadowRoot }) => shadowRoot === null ? [] : everyElement(shadowRoot)
    );
    return elements.concat(inside);
  };
  var framesInside = () => everyElement(document).filter((element) => isFrame(element));
  var isReadable = (element) => isSecret(element) && !isPassword(element) && Boolean(valueOf(element));
  var isVisible = (element) => {
    const { width, height } = element.getBoundingClientRect();
    return width > 0 && height > 0;
  };
  var secretsOnScreen = () => {
    const elements = everyElement(document);
    const inFrames = new Set(
      elements.filter((element) => isFrame(element) && isVisible(element)).map((frame) => scriptIn(frame)?.secretsOnScreen() ?? "unknown")
    );
    if (inFrames.has("readable") || elements.some((element) => isReadable(element)) || [...hiding].some((component) => isVisible(component))) {
      return "readable";
    }
    return inFrames.has("unknown") ? "unknown" : "hidden";
  };

  // page/src/element.ts
  var CONTROLS = "a[href], button, input, select, textarea, summary, label, [contenteditable], [role], [tabindex]";
  var LONGEST_NAME = 100;
  var words = (text, settings2) => settings2.words === "recorded" ? { is: "recorded", text } : { is: "left-out" };
  var describe = (target, settings2) => {
    const { nameAttribute } = settings2;
    const named = target.closest(`[${nameAttribute}]`);
    const control = target.closest(CONTROLS) ?? target;
    return {
      id: named?.getAttribute(nameAttribute) ?? null,
      role: roleOf(control),
      name: settings2.words === "recorded" ? words(nameOf2(control), settings2) : { is: "left-out" },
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
  var nameOf2 = (element) => {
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
    const steps2 = [];
    let current = element;
    for (; ; ) {
      const { parentElement, localName } = current;
      const view = current.ownerDocument.defaultView ?? globalThis.window;
      const parent = current.parentNode;
      const sameKind = [...parent?.children ?? []].filter((child) => child.localName === localName);
      const step = sameKind.length > 1 ? `${localName}:nth-of-type(${sameKind.indexOf(current) + 1})` : localName;
      if (parentElement !== null) {
        steps2.unshift(" > ", step);
        current = parentElement;
      } else if (parent instanceof view.ShadowRoot) {
        steps2.unshift(" >>> ", step);
        current = parent.host;
      } else if (view.frameElement === null) {
        return [view.parent === view ? "" : "? >>> ", step, ...steps2].join("");
      } else {
        steps2.unshift(" >>> ", step);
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
      const known = lastSecret === target;
      lastSecret = target;
      secretKeys.add(code);
      return known ? void 0 : { is: "secret" };
    }
    lastSecret = null;
    if (/^[A-Z][\dA-Za-z]+$/u.test(key)) {
      return { is: "named", name: key, code };
    }
    const isShortcut = event.ctrlKey && !event.altKey || event.metaKey;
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
        const held = heldOf(event);
        note(at, { input: "key-down", key, held, repeat: event.repeat, element });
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
    const pressed = /* @__PURE__ */ new Set();
    let hadPopup = false;
    let isPressedInApp = false;
    const hidesKey = (event) => {
      const wasUp = up;
      const isMine = onKey2(event);
      const { type, code, repeat } = event;
      if (type === "keydown" && !repeat) {
        if (wasUp || isMine) {
          pressed.delete(code);
        } else {
          pressed.add(code);
        }
        return wasUp || isMine;
      }
      const isForApp = pressed.has(code) || !hadPopup;
      if (type === "keyup") {
        pressed.delete(code);
        return isMine || !isForApp;
      }
      if (!isForApp && !up) {
        event.preventDefault();
      }
      return wasUp || isMine || !isForApp;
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
    const start2 = () => {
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
      start: start2,
      isUp: () => up,
      raise: () => {
        up = true;
        hadPopup = true;
      },
      lower: () => {
        up = false;
      }
    };
  };

  // page/src/flicker.ts
  var MOMENT_MS = 1e3;
  var LONGEST_TEXT = 200;
  var MOST_STEPS = 5;
  var MOST_PER_PLACE = 20;
  var MOST_AT_ONCE = 5;
  var NOT_A_TEXT = "input, textarea, [contenteditable], script, style";
  var steps = /* @__PURE__ */ new WeakMap();
  var noted = /* @__PURE__ */ new WeakMap();
  var watchTexts = (settings2) => {
    const observer = new MutationObserver((records) => {
      const now = performance.now();
      const focused2 = innermostFocus();
      const isTypingSecret = focused2 !== null && (isSecret(focused2) || mayHideField(focused2));
      let sent = 0;
      for (const [node, change] of changesIn(records)) {
        if (isTypingSecret) {
          steps.delete(node);
          continue;
        }
        const flicker = follow(node, change, now);
        const place = node instanceof Element ? node : node.parentElement;
        const times = noted.get(node) ?? 0;
        if (flicker !== void 0 && place !== null && times < MOST_PER_PLACE && sent < MOST_AT_ONCE && isShown(place)) {
          sent += 1;
          noted.set(node, times + 1);
          flush();
          send({
            kind: "text-flickered",
            at: Math.round(performance.timeOrigin + flicker.since),
            element: describe(place, settings2),
            text: words(flicker.text, settings2),
            seen: flicker.seen.map((text) => words(text, settings2)),
            lasted: Math.round(now - flicker.since)
          });
        }
      }
    });
    const observe = () => {
      observer.observe(document, {
        subtree: true,
        childList: true,
        characterData: true,
        characterDataOldValue: true
      });
    };
    observe();
    addEventListener("readystatechange", observe, { capture: true, passive: true });
  };
  var changesIn = (records) => {
    const changes = /* @__PURE__ */ new Map();
    for (const { target, oldValue, removedNodes, addedNodes } of records) {
      const known = changes.get(target);
      if (target instanceof Text) {
        changes.set(target, { from: known?.from ?? oldValue ?? "", to: target.data });
      } else if (target instanceof Element) {
        changes.set(target, {
          from: (known?.from ?? "") + textOf(removedNodes),
          to: (known?.to ?? "") + textOf(addedNodes)
        });
      }
    }
    return changes;
  };
  var textOf = (nodes) => [...nodes].filter(
    (node) => node instanceof Text || node instanceof Element && !node.matches(NOT_A_TEXT) && node.querySelector(NOT_A_TEXT) === null
  ).map((node) => node.textContent).join("");
  var follow = (node, { from, to }, now) => {
    if (from === to) {
      return void 0;
    }
    if (from.length > LONGEST_TEXT || to.length > LONGEST_TEXT) {
      steps.delete(node);
      return void 0;
    }
    const frame = document.timeline.currentTime;
    const known = steps.get(node) ?? [];
    const all = known.at(-1)?.text === from ? known : [{ text: from, since: 0, frame: null }];
    const seen = all.filter((step) => step.frame !== frame);
    const between = seen.slice(seen.findLastIndex(({ text }) => text === to) + 1);
    const since = between[0]?.since ?? now;
    const isBack = between.length > 0 && between.length < seen.length && now - since < MOMENT_MS;
    steps.set(node, [...isBack ? [] : seen.slice(-MOST_STEPS), { text: to, since: now, frame }]);
    return isBack ? { text: to, seen: between.map(({ text }) => text), since } : void 0;
  };
  var isShown = (place) => place.checkVisibility() && !isSecret(place) && !(place instanceof HTMLElement && place.isContentEditable);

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
  var onKey = (event) => {
    const isHotkey = event.key === HOTKEY && !event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey;
    if (event.type !== "keydown") {
      return isHotkey;
    }
    if (isHotkey) {
      event.preventDefault();
      if (!event.repeat && !shield.isUp()) {
        flush();
        raise();
        for (const { recorder } of pagesAround()) {
          recorder?.raise();
        }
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
  var { raise, lower } = shield;
  var receive = (text) => {
    const message = readMessage(text);
    switch (message.kind) {
      case "open-popup": {
        raise();
        try {
          popup = openPopup(message, () => {
            popup = void 0;
            lower();
          });
        } finally {
          if (popup === void 0) {
            lower();
            send({ kind: "cancelled" });
          }
        }
        break;
      }
      case "popup-closed": {
        globalThis.window.focus();
        focusOn(focused);
        for (const { recorder } of pagesAround()) {
          recorder?.lower();
        }
        lowerInside();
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
  var lowerInside = () => {
    lower();
    for (const frame of framesInside()) {
      scriptIn(frame)?.lowerInside();
    }
  };
  var settings = readSettings(recorderSettings);
  var start = () => {
    shield.start();
    watchSecretFields();
    if (globalThis.origin === settings.origin) {
      recordInput(settings);
      watchTexts(settings);
    }
  };
  start();
  return __toCommonJS(main_exports);
})();
