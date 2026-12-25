// What the app does outside its first page: frames, tabs, workers and everything it sends.
import {
  MADE_UP,
  findOnDisk,
  inOrder,
  kindsOf,
  mark,
  readScreen,
  record,
  typedText,
  until,
  untilShown,
} from "./recorder.ts";
import type { Page } from "playwright-core";
import assert from "node:assert/strict";
import { setTimeout as sleep } from "node:timers/promises";
import { startApp } from "./app.ts";
import { test } from "node:test";

void test(
  "never saves a login that the app sends, however it sends it",
  record(MADE_UP, async (recorder) => {
    const { page, lines } = recorder;
    await page.locator("#password").pressSequentially("Secret &1");
    await page.locator("#code").pressSequentially("Code-9x");
    await page.locator("#login").click();
    await page.locator("#ask").click();
    await page.locator("form [name=user]").pressSequentially("me");
    await page.locator("form [name=password]").pressSequentially("Secret-form");
    await page.locator("#submit").click();
    await until("the new page", async () =>
      (await lines()).some((line) => line.includes('/form","of":"Document"')) ? true : undefined,
    );
    await mark(recorder, "MY-DESCRIPTION");
    const secret = "Secret &1";
    const spelled = [secret, encodeURIComponent(secret), "Secret+%261", btoa(secret), "Code-9x"];
    assert.deepEqual(await findOnDisk(recorder, [...spelled, "Secret-form", "GONE-"]), []);
    const bodies = (await lines()).filter((line) => /"request-body"|"from":"app"/u.test(line));
    const count = (text: string): number => bodies.filter((line) => line.includes(text)).length;
    // Nothing disappears silently: 7 by "Log in", 1 worker, 1 beacon, 1 socket, 1 form, and 3 by "Ask the server".
    assert.equal(bodies.length, 13, bodies.join("\n"));
    assert.equal(count("SENT-TEXT") + count("SOCKET-TEXT") + count("WORKER-TEXT"), 3);
    assert.equal(count("[left out]"), 1);
    assert.equal(count('"is":"left-out"'), 9);
  }),
);

/** Puts another page inside this one, away from its corner. */
const addFrame = (page: Page, address: string): Promise<void> =>
  page.evaluate(async (src) => {
    const frame = document.createElement("iframe");
    frame.src = src;
    frame.style = "border: 7px solid; padding: 5px; width: 700px; height: 400px; margin-left: 40px";
    document.body.prepend(frame);
    await new Promise((done) => {
      frame.addEventListener("load", done);
    });
  }, address);

void test(
  "records the app's own frames as part of the page, and F9 works in them",
  record(MADE_UP, async (recorder) => {
    const { page, lines, screen } = recorder;
    await addFrame(page, "/frame");
    const button = page.frameLocator("iframe").locator("#fail");
    const box = await button.boundingBox();
    assert.ok(box);
    await button.click();
    const line = await until("the click", async () =>
      (await lines()).find((one) => one.includes('"pointer-up"')),
    );
    assert.match(line, /"path":"html > body > iframe >>> html > body > button/u);
    const { x, y } = /"pointer-up","x":(?<x>[\d.]+),"y":(?<y>[\d.]+)/u.exec(line)?.groups ?? {};
    assert.ok(Math.abs(Number(x) - box.x - box.width / 2) <= 1, `${x} is not in ${box.x}`);
    assert.ok(Math.abs(Number(y) - box.y - box.height / 2) <= 1, `${y} is not in ${box.y}`);
    const bounds = [box.x, box.y, box.width, box.height].map((length) => Math.round(length));
    assert.deepEqual(boundsIn(line), bounds);

    const frame = page.frames()[1];
    assert.ok(frame);
    await frame.locator("#note").focus();
    const seen = (): Promise<unknown> =>
      frame.evaluate(
        "seen.filter((name) => /^(key|input|beforeinput|blur|focus)/.test(name)).join()",
      );
    const seenBefore = await seen();
    await page.keyboard.press("F9");
    await page.keyboard.type("early");
    await untilShown(screen, "What went wrong?");
    await page.keyboard.type("In a frame");
    await page.keyboard.press("Control+Enter");
    await untilShown(screen, "saved");
    // Escape repeats while the focus is already back in the frame.
    await page.keyboard.down("Escape");
    await untilShown(screen, "Orders");
    await sleep(100);
    await page.keyboard.down("Escape");
    await page.keyboard.up("Escape");
    assert.equal(await seen(), seenBefore);
    await page.keyboard.type("back");
    assert.equal(await frame.locator("#note").inputValue(), "back");
    const files = await recorder.disk();
    const saved = files.find(({ name }) => name.endsWith("page.html"))?.bytes.toString() ?? "";
    assert.match(saved, /srcdoc="[^"]*PAGE-TEXT/u);
    assert.ok(saved.includes(`data-recorder-bounds=&quot;${bounds.join(" ")}&quot;`), "no bounds");
    assert.match((await lines()).join("\n"), /"screenshot":\{"is":"recorded"/u);

    await frame.locator("#code").pressSequentially("123456");
    await mark(recorder, "With a code in the frame");
    assert.match((await lines()).join("\n"), /"because":"password-on-screen"/u);
  }),
);

/** The place and size of the element in a line of the recording. */
const boundsIn = (line: string): number[] => {
  const bounds = /"bounds":\{(?<bounds>[^}]*)\}/u.exec(line)?.groups?.["bounds"] ?? "";
  return [...bounds.matchAll(/:(?<length>[\d.]+)/gu)].map(([, length]) =>
    Math.round(Number(length)),
  );
};

void test(
  "records nothing of a frame with another address, but F9 works in it",
  record(MADE_UP, async (recorder) => {
    const other = await startApp();
    try {
      // Once as a neighbour in the same process, once in a process of its own.
      await inOrder([other.url, other.url.replace("127.0.0.1", "localhost")], async (address) => {
        const already = (await recorder.lines()).length;
        await addFrame(recorder.page, `${address}/ELSEWHERE`);
        const frame = recorder.page.locator("iframe").first().contentFrame();
        const note = frame.locator("#note");
        await note.pressSequentially("elsewhere");
        await frame.locator("#ask").press("Enter");
        await frame.locator("#fail").press("Enter");
        await mark(recorder, "In a strange frame");
        await note.pressSequentially("!");
        assert.equal(await note.inputValue(), "elsewhere!", "the frame gets its keys back");
        const since = (await recorder.lines()).slice(already);
        const kinds = kindsOf(since);
        assert.deepEqual(kinds, ["mark", "described", "evidence"], since.join("\n"));
        assert.match(
          since.join("\n"),
          /"screenshot":\{"is":"left-out","because":"frame-on-screen"/u,
        );
      });
      assert.deepEqual(
        (await findOnDisk(recorder, ["elsewhere"])).filter((where) => !where.includes("trace")),
        [],
      );
    } finally {
      other.close();
    }
  }),
);

void test(
  "records every tab of the app from its first moment, and no other tab",
  record(MADE_UP, async (recorder) => {
    const { page, lines } = recorder;
    const other = await startApp();
    try {
      const open = async (address: string): Promise<Page> => {
        const opened = page.context().waitForEvent("page");
        await page.evaluate((url) => {
          window.open(url);
        }, address);
        const tab = await opened;
        await tab.waitForLoadState("load");
        return tab;
      };
      const strange = await open(`${other.url}/ELSEWHERE`);
      await strange.locator("#note").pressSequentially("elsewhere");
      await strange.close();
      const second = await open("/second");
      // "Show password", on a field that says nothing about itself.
      await second.evaluate(() => {
        for (const type of ["password", "text"]) {
          document.querySelector("#early")?.setAttribute("type", type);
        }
      });
      await second.locator("#early").pressSequentially("Secret-early");
      await second.locator("#note").pressSequentially("second");
      const devtools = await second.context().newCDPSession(second);
      const screen = (): Promise<string[]> => readScreen(devtools);
      await second.keyboard.press("F9");
      await untilShown(screen, "What went wrong?");
      // F9 in the first tab must not throw away what is being written in the second.
      await second.keyboard.type("In the ");
      await page.bringToFront();
      await page.keyboard.press("F9");
      await page.keyboard.press("F8");
      await until("the app to get its keys back", async () => {
        await page.keyboard.press("k");
        return (await page.evaluate("seen.includes('keydown k')")) === true ? true : undefined;
      });
      await second.keyboard.type("second tab");
      await second.keyboard.press("Control+Enter");
      await untilShown(screen, "saved");
      await second.close();
      const all = await until("the end of the tab", async () => {
        const now = await lines();
        return now.some((line) => line.includes('"tab":3,"event":{"kind":"tab-closed"'))
          ? now
          : undefined;
      });
      const of = (tab: number): string[] => all.filter((line) => line.includes(`"tab":${tab},`));
      // Before its address opens, a new tab is an empty page of the app.
      const kinds = kindsOf(of(2).filter((line) => !line.includes('"input":"size"')));
      assert.deepEqual(kinds, ["tab-opened", "tab-closed"]);
      const inSecond = of(3).join("\n");
      assert.match(inSecond, /"address":"[^"]*\/second","of":"Document"/u);
      assert.match(inSecond, /"kind":"described","mark":1,"text":"In the second tab"/u);
      assert.match(
        inSecond,
        /"evidence".*"password-on-screen".*"file":"page.html".*"file":"trace.json.gz"/u,
      );
      assert.equal(typedText(of(3)), "second");
      assert.equal(
        of(3).filter((line) => line.includes('"key-down"')).length,
        7,
        "a key twice or not at all",
      );
      assert.deepEqual(
        all.filter((line) => line.includes('"kind":"problem"')),
        [],
      );
    } finally {
      other.close();
    }
  }),
);
