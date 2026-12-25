// Runs the real program with a real Chromium. The test drives the window as a user would.
import { type App, startApp } from "./app.ts";
import assert from "node:assert/strict";
import { type Browser, type CDPSession, type Page, chromium } from "playwright-core";
import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { mkdtemp, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { gunzipSync } from "node:zlib";
import { once } from "node:events";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { tmpdir } from "node:os";

const PROGRAM = path.resolve(import.meta.dirname, "../target/debug/wentwrong");
const CHROMIUM = process.env["CHROMIUM"] ?? "chromium";

/** 30 seconds. On GitHub a crashing page took 8 to end, because the system writes down its memory. */
const TRIES = 600;

/** Asks again until there is an answer. */
export const until = async <Found>(
  what: string,
  look: () => Promise<Found | undefined>,
  tries = TRIES,
): Promise<Found> => {
  const found = await look();
  if (found !== undefined) {
    return found;
  }
  if (tries === 0) {
    throw new Error(`waited in vain for ${what}`);
  }
  await sleep(50);
  return until(what, look, tries - 1);
};

/** One after the other, as a user does things. */
export const inOrder = async <Item>(
  items: readonly Item[],
  use: (item: Item) => Promise<void>,
): Promise<void> => {
  const [first, ...rest] = items;
  if (first !== undefined) {
    await use(first);
    await inOrder(rest, use);
  }
};

export type Recorder = {
  page: Page;
  /** Every line of the recording so far, as text. */
  lines: () => Promise<string[]>;
  /** Everything the program and its Chromium have left on the disk. */
  disk: () => Promise<{ name: string; bytes: Buffer }[]>;
  /** What a screen reader gets. While the popup is open, that is the popup alone. */
  screen: () => Promise<string[]>;
  /** What an AI is told about an event of the recording. */
  show: (event: number) => string;
  devtools: CDPSession;
  process: ChildProcess;
  stop: () => Promise<void>;
};

const readTree = async (folder: string): Promise<{ name: string; bytes: Buffer }[]> => {
  const entries = await readdir(folder, { recursive: true, withFileTypes: true });
  const files = entries.filter((entry) => entry.isFile());
  return Promise.all(
    files.map(async (entry) => {
      const name = path.join(entry.parentPath, entry.name);
      const bytes = await readFile(name);
      return {
        name: path.relative(folder, name),
        bytes: name.endsWith(".gz") ? gunzipSync(bytes) : bytes,
      };
    }),
  );
};

/** What a screen reader gets, one line per element. */
export const readScreen = async (devtools: CDPSession): Promise<string[]> => {
  const { nodes } = await devtools.send("Accessibility.getFullAXTree");
  return nodes
    .filter((node) => !node.ignored)
    .map((node) => `${String(node.role?.value)}: ${String(node.name?.value)}`);
};

/** What an AI is told about an event. */
const showIn = (state: string, event: string): string => {
  const options = ["show", event, "--before", "9999s"];
  const env = { ...process.env, XDG_STATE_HOME: path.dirname(state) };
  return spawnSync(PROGRAM, options, { env, encoding: "utf8" }).stdout;
};

/** `show` must understand every line that the recorder writes. */
const checkReader = async (state: string): Promise<void> => {
  const recordings = path.join(state, "recordings");
  const [recording = ""] = await readdir(recordings);
  const saved = await readdir(path.join(recordings, recording));
  const mark = saved.find((name) => name.startsWith("event-"))?.slice("event-".length);
  if (mark !== undefined) {
    const told = showIn(state, mark);
    assert.match(told, /^event-/u);
    assert.doesNotMatch(told, /can't read/u);
  }
};

/** What the user starts the program with. */
export type Started = { file?: string; flags?: readonly string[] };

export const startRecorder = async (
  url: string,
  { file, flags = [] }: Started,
): Promise<Recorder> => {
  const folder = await mkdtemp(path.join(tmpdir(), "recorder-"));
  if (file !== undefined) {
    await writeFile(path.join(folder, "recorder.toml"), file);
  }
  // The program itself has no switch for tests. This stand-in adds a second way in for the test.
  const chrome = path.join(folder, "chromium.sh");
  const options = "--headless --no-sandbox --window-size=1200,800 --remote-debugging-port=0";
  await writeFile(chrome, `#!/bin/sh\nexec "${CHROMIUM}" ${options} "$@"\n`, { mode: 0o755 });

  const state = path.join(folder, "wentwrong");
  const program = spawn(PROGRAM, [url, ...flags], {
    cwd: folder,
    // Chromium's own files belong to what a test finds on the disk.
    env: { ...process.env, CHROMIUM: chrome, XDG_STATE_HOME: folder, XDG_CONFIG_HOME: state },
    stdio: ["ignore", "ignore", "inherit"],
  });
  // After a failed test nobody else ends it, and the run would wait for it forever.
  process.once("exit", () => {
    program.kill();
  });
  const port = await until("Chromium", async () => {
    const files = await readdir(path.join(state, "chromium")).catch((): string[] => []);
    return files.includes("DevToolsActivePort")
      ? (await readFile(path.join(state, "chromium/DevToolsActivePort"), "utf8")).split("\n")[0]
      : undefined;
  });
  const browser: Browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
  const page = await until("the app", () =>
    Promise.resolve(
      browser
        .contexts()
        .flatMap((context) => context.pages())
        .find((one) => one.url().startsWith(url)),
    ),
  );
  await page.waitForLoadState("load");
  const devtools = await page.context().newCDPSession(page);

  const lines = async (): Promise<string[]> => {
    const files = await readTree(path.join(state, "recordings"));
    const log = files.find(({ name }) => name.endsWith("recording.jsonl"));
    return (log?.bytes.toString() ?? "").split("\n").filter((line) => line !== "");
  };
  await until("all that the app starts by itself", async () => {
    const all = (await lines()).join("\n");
    const own = ['"input":"size"', '"kind":"worker-started"', '"kind":"server-message"'];
    return own.every((one) => all.includes(one)) ? true : undefined;
  });
  return {
    page,
    devtools,
    process: program,
    lines,
    disk: () => readTree(state),
    show: (event) => showIn(state, String(event)),
    screen: () => readScreen(devtools),
    stop: async () => {
      if (program.exitCode === null) {
        const ended = once(program, "exit");
        await devtools.send("Browser.close");
        await ended;
      }
      assert.equal(program.exitCode, 0);
      await checkReader(state);
      await rm(folder, { recursive: true });
    },
  };
};

/** Presses F9, writes what went wrong and saves it. */
export const mark = async ({ page, screen }: Recorder, text: string): Promise<void> => {
  await page.keyboard.press("F9");
  await untilShown(screen, "What went wrong?");
  await page.keyboard.type(text);
  await page.keyboard.press("Control+Enter");
  await untilShown(screen, "saved");
  await page.keyboard.press("Escape");
};

export const untilShown = (screen: Recorder["screen"], text: string): Promise<string[]> =>
  until(text, async () => {
    const shown = await screen();
    return shown.some((line) => line.includes(text)) ? shown : undefined;
  });

export const MADE_UP: Started = { file: 'data = "made-up"\nname-attribute = "data-name"' };

/** Runs the test with an app and a recorder of its own. */
export const record =
  (started: Started, use: (recorder: Recorder, app: App) => Promise<void>) =>
  async (): Promise<void> => {
    const app = await startApp();
    const recorder = await startRecorder(`${app.url}/orders?ADDRESS-TEXT`, started);
    try {
      await use(recorder, app);
    } finally {
      await recorder.stop();
      app.close();
    }
  };

/** Where these texts are on the disk, in any file and in both encodings that Chromium uses. */
export const findOnDisk = async (
  { disk }: Recorder,
  texts: readonly string[],
): Promise<string[]> => {
  const files = await disk();
  return texts.flatMap((text) =>
    files
      .filter(({ bytes }) => bytes.includes(text) || bytes.includes(Buffer.from(text, "utf16le")))
      .map(({ name }) => `${text} in ${name.replace(/\d{13}/u, "*")}`),
  );
};

/** The characters that were recorded, one after the other. */
export const typedText = (lines: readonly string[]): string =>
  lines
    .map(
      (line) =>
        /"key-down","key":\{"is":"text","text":"(?<text>.)"/u.exec(line)?.groups?.["text"] ?? "",
    )
    .join("");

export const kindsOf = (lines: readonly string[]): (string | undefined)[] =>
  lines.map((line) => /"kind":"(?<kind>[\w-]+)"/u.exec(line)?.groups?.["kind"]);
