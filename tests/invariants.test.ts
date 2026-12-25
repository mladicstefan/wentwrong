import {
  MADE_UP,
  type Recorder,
  findOnDisk,
  inOrder,
  kindsOf,
  mark,
  record,
  startRecorder,
  typedText,
  until,
  untilShown,
} from "./recorder.ts";
import assert from "node:assert/strict";
import { setTimeout as sleep } from "node:timers/promises";
import { startApp } from "./app.ts";
import { test } from "node:test";

const clickInPopup = async ({ page, devtools }: Recorder, start: string): Promise<void> => {
  const { nodes } = await devtools.send("Accessibility.getFullAXTree");
  const backendNodeId = nodes.find((node) =>
    `${node.role?.value}: ${node.name?.value}`.startsWith(start),
  )?.backendDOMNodeId;
  assert.ok(backendNodeId !== undefined, `${start} is missing`);
  const { model } = await devtools.send("DOM.getBoxModel", { backendNodeId });
  const [left = 0, top = 0, right = 0, , , bottom = 0] = model.border;
  await page.mouse.click((left + right) / 2, (top + bottom) / 2);
};

/** Types a different secret in every kind of field that must stay secret. */
const typeSecrets = async ({ page }: Recorder): Promise<string[]> => {
  const fields = ["password", "early", "code", "card"];
  await inOrder(fields, (field) => page.locator(`#${field}`).pressSequentially(`Secret-${field}`));
  // Typed after "Show password" made it a plain text field.
  await page.locator("#show").click();
  await page.locator("#password").pressSequentially("-shown");
  // Fields that no script outside their component can see.
  const hidden = ["hidden-field", "hidden-div"];
  await inOrder(hidden, async (id) => {
    const host = page.locator(`#${id}`);
    await host.scrollIntoViewIfNeeded();
    const box = await host.boundingBox();
    assert.ok(box);
    await page.mouse.click(box.x + 20, box.y + box.height / 2);
    await page.keyboard.type(`Secret-${id}`);
  });
  // Inside a component, shown after the first click.
  const inner = page.locator("#inner");
  await inner.click();
  await inner.evaluate((field) => {
    field.setAttribute("type", "text");
  });
  await inner.pressSequentially("Secret-inner");
  // A fast typist releases the last key in the next field.
  await page.locator("#code").focus();
  await page.keyboard.down("7");
  await page.locator("#note").focus();
  await page.keyboard.up("7");
  return [...[...fields, ...hidden, "inner"].map((field) => `Secret-${field}`), "-shown"];
};

const PLANTED =
  "ADDRESS QUERY PAGE CONSOLE ERROR ANSWER LIVE SENT HEADER SOCKET REPLY WORKER SHARED SERVICE";

/** Uses everything that shows a planted text, and says which of them were recorded. */
const everything = async (recorder: Recorder): Promise<string[]> => {
  const { page } = recorder;
  await page.locator("#note").pressSequentially("TYPED-TEXT");
  await page.locator("#ask").click();
  await page.locator("#fail").click();
  await sleep(500);
  await mark(recorder, "MY-DESCRIPTION");
  const planted = PLANTED.split(" ").map((name) => `${name}-TEXT`);
  const recorded = (await recorder.disk()).filter(({ name }) => name.startsWith("recordings"));
  const found = planted.filter((text) => recorded.some(({ bytes }) => bytes.includes(text)));
  return typedText(await recorder.lines()) === "" ? found : [...found, "TYPED-TEXT"];
};

void test(
  "keeps every kind of password off the disk, even for made-up data",
  record(MADE_UP, async (recorder) => {
    const secrets = await typeSecrets(recorder);
    await recorder.page.locator("#note").pressSequentially("plain");
    await mark(recorder, "MY-DESCRIPTION");
    const typed = typedText(await recorder.lines());
    assert.equal(typed, "plain");
    const lines = await recorder.lines();
    const about = lines.filter((line) =>
      /"key-up".*"text":"7"|"scroll".*"role":"input/u.test(line),
    );
    assert.deepEqual(
      about,
      [],
      "a late release or the scrolling of a field tells something about it",
    );
    assert.deepEqual(await findOnDisk(recorder, [...secrets, "MY-DESCRIPTION"]), [
      "MY-DESCRIPTION in recordings/*/recording.jsonl",
    ]);
    const evidence = (await recorder.lines()).findLast((line) =>
      line.includes('"kind":"evidence"'),
    );
    assert.match(
      evidence ?? "",
      /"screenshot":\{"is":"left-out","because":"password-on-screen"\}/u,
    );
    assert.match(
      evidence ?? "",
      /"accessibility":\{"is":"left-out","because":"password-on-screen"\}/u,
    );
  }),
);

void test(
  "leaves out everything that could be real data with --real-data, whatever the file says",
  record({ ...MADE_UP, flags: ["--real-data"] }, async (recorder) => {
    assert.deepEqual(await everything(recorder), []);
    const recording = (await recorder.lines()).join("\n");
    assert.match(recording, /"of":"RangeError"/u, "the kind of error is still there");
    assert.match(recording, /"is":"character"/u, "that something was typed is still there");
  }),
);

void test(
  "saves all of it, and the app's own names, without any setting",
  record({}, async (recorder) => {
    const { page, lines } = recorder;
    await page.evaluate("document.getElementById('note').dataset.feature = 'own.name'");
    await page.locator("#note").click();
    await until("the name", async () =>
      (await lines()).some((line) => line.includes('"id":"own.name"')) ? true : undefined,
    );
    const all = `${PLANTED} TYPED`.split(" ").map((name) => `${name}-TEXT`);
    assert.deepEqual(await everything(recorder), all);
  }),
);

void test(
  "records nothing at any other address",
  record(MADE_UP, async (recorder) => {
    const other = await startApp();
    try {
      await recorder.page.goto(`${other.url}/ELSEWHERE`);
      await recorder.page.locator("#note").pressSequentially("elsewhere");
      await recorder.page.locator("#ask").click();
      await recorder.page.locator("#fail").click();
      await recorder.page.keyboard.press("F9");
      const shown = await untilShown(recorder.screen, "What went wrong?");
      assert.ok(shown.some((line) => line.includes("outside the recorded app")));
      await recorder.page.keyboard.type("still possible");
      await recorder.page.keyboard.press("Control+Enter");
      await untilShown(recorder.screen, "saved");
      const kinds = kindsOf(await recorder.lines());
      // The end of a request of the app itself can come after the page has left.
      const since = kinds.slice(kinds.indexOf("left")).filter((kind) => kind !== "request-failed");
      assert.deepEqual(since, ["left", "mark", "described", "evidence"]);
      const left = (await recorder.disk()).filter(
        ({ name, bytes }) => name.startsWith("recordings") && bytes.includes("ELSEWHERE"),
      );
      assert.deepEqual(left, []);
    } finally {
      other.close();
    }
  }),
);

void test(
  "never lets the app see what happens in it, and gives the focus back",
  record(MADE_UP, async (recorder) => {
    const { page, screen, lines } = recorder;
    await page.evaluate(() => {
      document.querySelector("dialog")?.showModal();
    });
    await page.locator("#inside").focus();
    // Once the popup is gone, the focus and the mouse are really in the app again, and it may know that.
    const isBack = "/^(selectionchange|(pointer|mouse)(over|enter)) /.test(name)";
    const seen = (): Promise<unknown> => page.evaluate(`seen.filter((name) => !${isBack}).join()`);
    const seenBefore = await seen();
    const openAndType = async (): Promise<void> => {
      await page.keyboard.press("F9");
      await page.keyboard.type("early");
      await untilShown(screen, "What went wrong?");
      await page.keyboard.type("Words, 1 2 3");
      await page.mouse.click(5, 5);
      await page.mouse.wheel(0, 300);
      await page.keyboard.press("Tab");
      await page.keyboard.press("Shift+Tab");
    };
    // Escape stays down and repeats after the popup is gone. The app's own dialog must not close from it.
    const leaveWithEscape = async (): Promise<void> => {
      await page.keyboard.down("Escape");
      await untilShown(screen, "In the dialog");
      await page.keyboard.down("Escape");
      await page.keyboard.up("Escape");
    };
    await openAndType();
    await leaveWithEscape();
    await openAndType();
    await page.keyboard.press("Control+Enter");
    await untilShown(screen, "saved");
    await leaveWithEscape();
    // Now it has the list of earlier events too.
    await openAndType();
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("ArrowDown");
    await clickInPopup(recorder, "option: No");
    await leaveWithEscape();
    assert.equal(await seen(), seenBefore);
    assert.equal(await page.evaluate("document.activeElement.id"), "inside");
    assert.equal(await page.evaluate("scrollY"), 0, "the wheel scrolled the app behind the popup");
    assert.equal(await page.evaluate("document.querySelector('dialog').open"), true);
    assert.equal(typedText(await lines()), "", "the popup itself is not recorded as input");
    await page.keyboard.press("x");
    assert.notEqual(await seen(), seenBefore, "the app gets keys again");
  }),
);

void test(
  "works with the keyboard alone, a screen reader and at 400% zoom",
  record(MADE_UP, async (recorder) => {
    const { page, screen, devtools } = recorder;
    // 1280 by 1024 pixels at 400%.
    await page.setViewportSize({ width: 320, height: 256 });
    await page.keyboard.press("F9");
    const shown = await untilShown(screen, "What went wrong?");
    for (const line of [
      "dialog: Event 1",
      "textbox: What went wrong?",
      "button: Cancel Esc",
      "button: Save Ctrl Enter",
    ]) {
      assert.ok(shown.includes(line), `${line} is missing in ${shown.join("\n")}`);
    }
    // Only the keyboard: an empty text is refused in words, then it is saved with the button.
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");
    await untilShown(screen, "Write what went wrong first");
    await page.keyboard.type("Broken");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    const showsWhole = async (roles: readonly string[]): Promise<void> => {
      const { nodes } = await devtools.send("Accessibility.getFullAXTree");
      const parts = nodes.filter(
        (node) => !node.ignored && roles.includes(String(node.role?.value)),
      );
      assert.deepEqual(
        parts.map((node) => String(node.role?.value)),
        roles,
      );
      await inOrder(parts, async ({ backendDOMNodeId }) => {
        assert.ok(backendDOMNodeId !== undefined);
        await devtools.send("DOM.scrollIntoViewIfNeeded", { backendNodeId: backendDOMNodeId });
        const { model } = await devtools.send("DOM.getBoxModel", {
          backendNodeId: backendDOMNodeId,
        });
        const [left = -1, top = -1, right = Infinity, , , bottom = Infinity] = model.border;
        assert.ok(
          left >= 0 && right <= 320 && top >= 0 && bottom <= 256,
          `cut off: ${model.border.join(" ")}`,
        );
      });
    };
    await showsWhole(["textbox", "button", "button"]);
    await page.keyboard.press("Enter");
    await untilShown(screen, "saved");
    await page.keyboard.press("Enter");
    await untilShown(screen, "Orders");
    await inOrder(["Second", "Third", "Fourth"], (text) => mark(recorder, text));
    await page.keyboard.press("F9");
    await untilShown(screen, "Add to an earlier event?");
    await showsWhole(["listbox", "textbox", "button", "button"]);
  }),
);

void test(
  "numbers every event and every mark, and keeps the call stack across await",
  record(MADE_UP, async (recorder) => {
    await recorder.page.locator("#fail").click();
    await mark(recorder, "First");
    await mark(recorder, "Second");
    const lines = await recorder.lines();
    const ids = lines.map((line) => Number(/^\{"id":(?<id>\d+),/u.exec(line)?.groups?.["id"]));
    assert.deepEqual(
      ids,
      lines.map((_, index) => index + 1),
    );
    const find = (text: string): string => lines.find((line) => line.includes(text)) ?? "";
    assert.match(find('"text":"First"'), /"kind":"described","mark":1/u);
    assert.match(find('"text":"Second"'), /"kind":"described","mark":2/u);
    const error = find('"kind":"error"');
    assert.match(error, /"function":"save".*"through":"await".*"function":"pressed"/u);
    for (const number of [1, 2]) {
      const evidence = find(`"kind":"evidence","mark":${number}`);
      assert.equal(evidence.match(/"is":"recorded"/gu)?.length, 4, evidence);
    }
    const problems = lines.filter((line) => line.includes('"kind":"problem"'));
    assert.deepEqual(problems, []);
  }),
);

void test(
  "adds to an earlier event only if one is picked, and typing at once makes a new one",
  record(MADE_UP, async (recorder) => {
    const { page, screen, lines } = recorder;
    await mark(recorder, "First");
    await mark(recorder, "Second");
    const addTo = async (event: number, pick: () => Promise<void>, text: string): Promise<void> => {
      await page.keyboard.press("F9");
      const shown = await untilShown(screen, "dialog: Add to an earlier event?");
      const events = shown.filter((line) => line.startsWith("option: "));
      assert.equal(events[0], "option: No, a new event");
      assert.match(events[1] ?? "", /^option: Event 2, .*\d:\d\d.*: Second$/u);
      assert.match(events[2] ?? "", /^option: Event 1, .*\d:\d\d.*: First$/u);
      assert.equal(events.length, 3, "what was added to an event is not one of its own");
      await pick();
      await page.keyboard.type(text);
      await page.keyboard.press("Control+Enter");
      await untilShown(screen, `Added to event ${event}`);
      await page.keyboard.press("Escape");
    };
    const pickWithKeys = (): Promise<void> =>
      inOrder(["Shift+Tab", "ArrowDown", "ArrowDown", "Enter"], (key) => page.keyboard.press(key));
    await addTo(1, pickWithKeys, "Third");
    await addTo(2, () => clickInPopup(recorder, "option: Event 2"), "Fourth");
    const recording = await lines();
    const described = recording.flatMap(
      (line) => line.match(/(?<="described",).*(?=\}\}$)/u) ?? [],
    );
    assert.deepEqual(described, [
      '"mark":1,"text":"First"',
      '"mark":2,"text":"Second"',
      '"mark":3,"about":1,"text":"Third"',
      '"mark":4,"about":2,"text":"Fourth"',
    ]);
    const evidence = recording.filter((line) => line.includes('"kind":"evidence"'));
    const parts = evidence.map((line) => line.match(/"is":"recorded"/gu)?.length);
    assert.deepEqual(parts, [4, 4, 4, 4], "each has a screenshot, page and trace of its own");
  }),
);

void test("keeps a saved description when the program is killed", async () => {
  const app = await startApp();
  const recorder = await startRecorder(app.url, MADE_UP);
  await recorder.page.keyboard.press("F9");
  await untilShown(recorder.screen, "What went wrong?");
  await recorder.page.keyboard.type("Survives");
  await recorder.page.keyboard.press("Control+Enter");
  await untilShown(recorder.screen, "saved");
  const gone = new Promise((done) => {
    recorder.process.once("exit", done);
  });
  recorder.process.kill("SIGKILL");
  await gone;
  const lines = await recorder.lines();
  assert.ok(lines.some((line) => line.includes("Survives")));
  assert.ok(lines.every((line) => line.endsWith("}")));
  app.close();
});

void test(
  "never leaves the app blocked",
  record(MADE_UP, async ({ page, screen }, app) => {
    const appHears = async (name: string): Promise<void> => {
      await until(`the app to get ${name}`, async () =>
        (await page.evaluate(`seen.includes(${JSON.stringify(name)})`)) === true ? true : undefined,
      );
    };
    // Back to a page that Chromium could have kept.
    await page.goto(`${app.url}/quiet`);
    await page.goto(`${app.url}/next`);
    await page.goBack();
    await page.keyboard.press("F9");
    await untilShown(screen, "What went wrong?");
    // The app removes what it doesn't know.
    await page.evaluate(() => {
      document.documentElement.lastElementChild?.remove();
    });
    await page.keyboard.press("Escape");
    await page.keyboard.press("a");
    await appHears("keydown a");
    // F9 in the middle of a drag: the app hears that it ended.
    await page.mouse.move(300, 300);
    await page.mouse.down();
    await page.keyboard.down("b");
    await page.keyboard.press("F9");
    await untilShown(screen, "What went wrong?");
    await page.evaluate("seen.length = 0");
    await page.mouse.up();
    await page.keyboard.up("b");
    await appHears("pointerup ");
    await appHears("mouseup ");
    await appHears("keyup b");
  }),
);
