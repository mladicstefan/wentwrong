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
import type { Frame, Page } from "playwright-core";
import assert from "node:assert/strict";
import { once } from "node:events";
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
      (await lines()).filter((line) => line.includes('"input":"size"')).length === 2
        ? true
        : undefined,
    );
    // Chromium throws keys away until it has drawn a new page.
    await page.evaluate(
      "new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))",
    );
    await mark(recorder, "MY-DESCRIPTION");
    assert.ok(!kindsOf(await lines()).includes("crashed"), "a worker that ends has not crashed");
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

void test(
  "never saves a login that was typed in another frame or on an earlier page",
  record(MADE_UP, async (recorder, { url }) => {
    const { page, lines } = recorder;
    await addFrame(page, `${url.replace("127.0.0.1", "localhost")}/ELSEWHERE`);
    const strange = page.locator("iframe").contentFrame();
    await strange.locator("#password").pressSequentially("strange-Secret");
    await page.locator("#code").pressSequentially("replaced-Secret");
    await page.locator("#code").fill("code-Secret");
    await page.locator("#hidden-field").focus();
    await page.keyboard.press("Tab");
    await page.keyboard.type("unseen-Secret!");
    await page.keyboard.press("Backspace");
    await page.goto(`${url}/next`);
    const secrets = ["strange", "replaced", "code", "unseen"].map((name) => `${name}-Secret`);
    await page.evaluate(`{
      const secrets = ${JSON.stringify(secrets)};
      for (const body of [...secrets, "SENT-TEXT"])
        fetch("/data?" + encodeURIComponent(body), { method: "POST", body, referrer: "/" + body });
      console.log(secrets.join());
      history.pushState(null, "", "/" + secrets[0]);
    }`);
    const since = await until("all that was sent", async () => {
      const all = await lines();
      return all.filter((line) => line.includes('"answer-body"')).length === 5 ? all : undefined;
    });
    assert.deepEqual(await findOnDisk(recorder, secrets), []);
    const bodies = since.filter((line) => line.includes('"request-body"'));
    assert.equal(bodies.filter((line) => line.includes("holds-secret")).length, 4);
    assert.equal(bodies.filter((line) => line.includes("SENT-TEXT")).length, 1);
  }),
);

void test(
  "never saves a login from fields that handle keys themselves, or that share one code",
  record(MADE_UP, async (recorder) => {
    const { page, lines } = recorder;
    await page.evaluate(`{
      globalThis.kept = { own: "", dots: "" };
      const add = (id, more = {}) => {
        const field = Object.assign(document.createElement("input"), { id, ...more });
        document.body.prepend(field);
        return field;
      };
      add("own", { type: "password" }).onkeydown = (event) => {
        event.preventDefault();
        if (event.key.length === 1) kept.own += event.key;
      };
      add("dots", { name: "passphrase" }).oninput = (event) => {
        kept.dots += event.data;
        event.target.value = "*".repeat(kept.dots.length);
      };
      for (const id of ["card-1", "card-2", "card-3", "card-4"]) add(id, { autocomplete: "cc-number" });
      for (const id of ["userOtp", "pin", "cardNo", "mfaCode"]) add(id);
    }`);
    const type = (id: string, text: string): Promise<void> =>
      page.locator(`#${id}`).pressSequentially(text);
    await type("own", "Own-secret");
    await type("dots", "Dots-secret");
    const parts = ["5311", "2723", "8456", "9012"];
    await inOrder([...parts.entries()], ([index, part]) => type(`card-${index + 1}`, part));
    await inOrder(["userOtp", "pin", "cardNo", "mfaCode"], (id) => type(id, `${id}-secret`));
    await page.evaluate(`{
      const post = (body) => fetch("/data", { method: "POST", body });
      post(kept.own);
      post(kept.dots);
      post(${JSON.stringify(parts.join(""))});
      post("SENT-TEXT");
    }`);
    const all = await until("all that was sent", async () => {
      const now = await lines();
      return now.filter((line) => line.includes('"request-body"')).length === 4 ? now : undefined;
    });
    assert.equal(typedText(all), "");
    assert.equal(all.filter((line) => line.includes("holds-secret")).length, 3);
    const names = ["userOtp", "pin", "cardNo", "mfaCode"].map((id) => `${id}-secret`);
    const secrets = ["Own-secret", "Dots-secret", parts.join(""), ...names];
    assert.deepEqual(await findOnDisk(recorder, secrets), []);
  }),
);

void test(
  "lets the user type on where the popup was opened, and frees the pages around a removed frame",
  record(MADE_UP, async ({ page, screen }) => {
    const openAndLeave = async (meanwhile?: () => Promise<unknown>): Promise<void> => {
      await page.keyboard.press("F9");
      await untilShown(screen, "What went wrong?");
      await meanwhile?.();
      await page.keyboard.press("Escape");
      await untilShown(screen, "Orders");
      await sleep(300);
    };
    await page.evaluate(`{
      const text = document.createElement("div");
      document.body.prepend(text, Object.assign(document.createElement("input"), { id: "line" }));
      text.id = "rich";
      text.contentEditable = "true";
    }`);
    await inOrder(["note", "line", "rich"], async (id) => {
      const field = page.locator(`#${id}`);
      await field.click();
      await page.keyboard.type("helo");
      await page.keyboard.press("ArrowLeft");
      await openAndLeave();
      await page.keyboard.type("l");
      const text = `document.getElementById("${id}")`;
      assert.equal(await page.evaluate(`${text}.value ?? ${text}.textContent`), "hello", id);
    });

    await addFrame(page, "/outer");
    const [, outer] = page.frames();
    assert.ok(outer);
    await addFrame(outer, "/inner");
    await outer.frameLocator("iframe").locator("#note").click();
    await openAndLeave(() => outer.evaluate("document.querySelector('iframe').remove()"));
    await outer.locator("#note").click();
    await page.keyboard.type("free");
    assert.equal(await outer.locator("#note").inputValue(), "free");
  }),
);

void test(
  "keeps the report when a frame with another address crashes",
  record(MADE_UP, async ({ page, lines, screen }, { url }) => {
    await addFrame(page, `${url.replace("127.0.0.1", "localhost")}/ELSEWHERE`);
    const [, frame] = page.frames();
    assert.ok(frame);
    await page.keyboard.press("F9");
    await untilShown(screen, "What went wrong?");
    await page.keyboard.type("Survives");
    const devtools = await page.context().newCDPSession(frame);
    console.log("url", second.url()); void devtools.send("Page.crash").catch((e) => { console.log("crash said", String(e)); }); setTimeout(() => { void lines().then((all) => { console.log("after 9 s", all.map((l) => l.slice(0, 160)).slice(-12).join("\n")); }); }, 9000).unref();
    await sleep(500);
    await page.keyboard.press("Control+Enter");
    await untilShown(screen, "saved");
    const kinds = kindsOf(await lines());
    assert.ok(kinds.includes("evidence") && !kinds.includes("crashed"));
  }),
);

/** Puts another page inside this one, away from its corner. */
const addFrame = (page: Page | Frame, address: string): Promise<void> =>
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

void test(
  "keeps F9 from every page around a frame, and gives the frame its keys back",
  record(MADE_UP, async ({ page, lines, screen }, { url }) => {
    await addFrame(page, "/outer");
    const [, outer] = page.frames();
    assert.ok(outer);
    await addFrame(outer, "/inner");
    const inner = page.frames()[2];
    assert.ok(inner);
    const field = inner.locator("#note");
    await field.click();
    const box = await field.boundingBox();
    assert.ok(box);
    await page.mouse.move(box.x + 30, box.y + 10);
    const isThere = (line: string): boolean => {
      const { x, y } = /"pointer-move","x":(?<x>[\d.]+),"y":(?<y>[\d.]+)/u.exec(line)?.groups ?? {};
      return Math.abs(Number(x) - box.x - 30) <= 1 && Math.abs(Number(y) - box.y - 10) <= 1;
    };
    await until("the move at its place in the tab", async () =>
      (await lines()).some((line) => isThere(line)) ? true : undefined,
    );

    const seen = (): Promise<unknown[]> =>
      Promise.all(
        [page, outer, inner].map((frame) =>
          frame.evaluate("seen.filter((name) => /^(key|blur|focus)/.test(name)).join()"),
        ),
      );
    const seenBefore = await seen();
    await page.keyboard.press("F9");
    await untilShown(screen, "What went wrong?");
    await page.keyboard.press("Escape");
    await untilShown(screen, "Orders");
    await sleep(200);
    assert.deepEqual(await seen(), seenBefore);
    await page.keyboard.type("back");
    assert.equal(await field.inputValue(), "back");

    // Nobody can see what a page with another address shows, however deep it is.
    await addFrame(outer, `${url.replace("127.0.0.1", "localhost")}/ELSEWHERE`);
    await page.keyboard.press("F9");
    await untilShown(screen, "What went wrong?");
    await page.keyboard.type("x");
    await page.keyboard.press("Control+Enter");
    await untilShown(screen, "saved");
    assert.match((await lines()).join("\n"), /"screenshot":\{"is":"left-out","because":"frame-on/u);
  }),
);

void test(
  "goes on after the app has replaced its whole page",
  record(MADE_UP, async (recorder) => {
    const { page, lines } = recorder;
    await page.evaluate(`{
      document.open();
      document.write("<title>Orders</title><input id=note><input id=password type=password>");
      document.close();
    }`);
    await until("the new page to be heard", async () => {
      await page.locator("#note").press("a");
      return typedText(await lines()) === "" ? undefined : true;
    });
    const already = typedText(await lines()).length;
    await page.locator("#note").pressSequentially("once");
    await page.locator("#password").pressSequentially("Secret-new");
    await page.evaluate('fetch("/data", { method: "POST", body: "Secret-new" }).then(String)');
    await mark(recorder, "MY-DESCRIPTION");
    assert.equal(typedText(await lines()).slice(already), "once");
    assert.deepEqual(await findOnDisk(recorder, ["Secret-new"]), []);
  }),
);

void test(
  "says what it lost when a page crashes, and loses nothing when the window is closed",
  record(MADE_UP, async ({ page, lines, disk, process }) => {
    const opened = page.context().waitForEvent("page");
    await page.evaluate(() => {
      // In a process of its own.
      window.open("/second", "", "noopener");
    });
    const second = await opened;
    // Its first, empty page has loaded before, in a process that then ends.
    await second.waitForLoadState("load");
    const devtools = await page.context().newCDPSession(second);
    console.log("url", second.url()); void devtools.send("Page.crash").catch((e) => { console.log("crash said", String(e)); }); setTimeout(() => { void lines().then((all) => { console.log("after 9 s", all.map((l) => l.slice(0, 160)).slice(-12).join("\n")); }); }, 9000).unref();
    const crashed = await until("the crash", async () => {
      const all = await lines();
      return all.some((line) => line.includes('"kind":"crashed"')) ? all : undefined;
    });
    assert.match(crashed.join("\n"), /"tab":2,"event":\{"kind":"request-failed",[^}]*crashed/u);
    // The report is written before the page ends.
    const files = (await disk()).map(({ name }) => name);
    const reports = files.filter((name) => name.endsWith(".dmp"));
    assert.deepEqual(reports, [], "a crash report holds pieces of the page's memory");
    await second.close();
    const ended = once(process, "exit");
    await page.evaluate(
      'for (let i = 0; i < 30; i += 1) fetch("/data", { method: "POST", body: "x".repeat(1e6) })',
    );
    await page.close();
    await ended;
    const all = await lines();
    const saved = all.filter((line) => line.includes('"request-body"') && line.includes("xxx"));
    assert.equal(saved.length, 30);
    // Each request has an end, or the reason why it has none.
    const requests = all.filter((line) => line.includes('"kind":"request","method":"POST"'));
    for (const request of requests) {
      const id = /^\{"id":(?<id>\d+)/u.exec(request)?.groups?.["id"];
      const end = new RegExp(`"kind":"(?:answer-body|request-failed)","request":${id},`, "u");
      assert.ok(
        all.some((line) => end.test(line)),
        request,
      );
    }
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
        // The app's own worker can still get an answer. One of the frame would come with a request.
        const kinds = kindsOf(since).filter((kind) => kind !== "answer");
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
