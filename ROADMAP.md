# Roadmap

**Goal:** press F9 in any web app, say what went wrong, and an AI worker gets everything it needs to reproduce and fix it.

MSAI comes first: steps 1 to 3 are tried on `msai-frontend`. Steps 4 and 5 are for other apps. Nothing in any step may depend on a framework, so the later steps widen the tool and don't rebuild it.

## Shape
| Part | Language | Does |
| :--- | :--- | :--- |
| Program | Rust | Opens Chromium, records, writes reports, replays, starts the worker |
| Page script | TypeScript | Notes input and draws the popup. A browser page runs only JavaScript, so Rust can't do this part without extra weight |

The program opens its own Chromium window with its own profile and talks to it over a private pipe (`--remote-debugging-pipe`). No other program can connect, as it could with a debugging port. It isn't an extension, because an extension can't start Claude Code without a second program installed beside it.

**Tried on 25 December 2026** with throwaway code:

| Question | Result |
| :--- | :--- |
| Can Rust do it? | Yes. Window, recording, F9, screenshot, popup and report on disk, in a visible Chromium 159 with real key presses. 0.7 MB, no `unsafe` of our own |
| Without help from the app? | Yes, on a plain page with no ids and the strictest content policy (`default-src 'none'`) |
| Can a recording be replayed? | 18 presses and keys on MSAI gave the same address, focus and text in 5 of 5 runs. Wheel, page scrolling and dragging the canvas of the job builder: also 5 of 5 each |
| Does the popup disturb the app? | No. Letters typed in it pressed none of MSAI's letter keys, also above an open dialog |
| Are elements told apart without ids? | Role and visible name were unique for all 99 controls on three MSAI screens |

## What a report holds
Measured on MSAI in Chromium without a visible window, on a busy cloud machine. "Work" is the page's main thread for the same short script, median of 3 runs. Without recording it took 256 ms, and runs differed by up to 41 ms, so smaller differences mean nothing.

| Part | Work | Size, compressed |
| :--- | :--- | :--- |
| Every mouse move, press, scroll, key and window size, with its element | 261 ms | About 7 bytes per event |
| Console messages and errors | 237 ms | 0.7 KB |
| Requests: address, status, time, and the code that sent it. Measured without headers and bodies | 235 ms | 3.5 KB |
| **Call stack** of each error, also across `await`, timers and events (32 calls deep) | 257 ms | 0.3 KB more per error |
| **Trace:** tasks, layout, painting, loading | 313 ms, about 20% more | 25 KB per second |
| Call stacks over time inside the trace | Not measured together. Alone 278 ms | 44 KB per second with the trace |
| Screenshot before the popup | 130 to 200 ms, once | 60 KB |
| Page structure (DOM) | 13 to 19 ms, once | 38 to 47 KB |
| Accessibility tree | 26 to 46 ms, once | 7 to 17 KB |
| Your text, versions of app and browser, window size | None | Under 1 KB |

- The async part matters: without it a test error showed 2 steps, with it also the function that waited and the click that began it.
- `wentwrong show 1` tells an AI what happened before event 1 in short lines, not in raw JSON ([RECORDING.md](RECORDING.md#reading-it)).
- Everything goes into one log file per recording, each event with its own ID, and F9 adds event 1, 2, 3 to it ([RECORDING.md](RECORDING.md)). Only the trace stays in memory until F9: its last 64 MB, which held 19 seconds on MSAI. Collecting it runs while you type your text.
- **Left out:** video (the replay shows the same), memory snapshots (large, and they hold everything the page knows), cookies, storage.

## Privacy
Everything is saved unless you say that the data can be real. The first version did the opposite, and its reports had no evidence.

| | `--real-data`, or `data = "may-be-real"` in `recorder.toml` | Default |
| :--- | :--- | :--- |
| Typed characters | Saved as "a character" | Saved |
| Password fields, one-time codes, card fields | Never saved | Never saved |
| Screenshot, page text and names of controls | Left out | Saved |
| Addresses | Without what follows `?` or `#` | Whole |
| The server's answers, which a replay needs | Left out | Saved, up to 5 MB each |
| What the app sends, and WebSocket messages | Left out | Saved, up to 5 MB each, unless a typed password is in it |
| Headers | Names only | Values only of headers known to be harmless |
| Logins, tokens and cookies that the app sends | Never saved | Never saved |
| Trace, console and error text | Trace left out. Only the error type and call stack | Saved |
| Worker | Never starts by itself | Open until step 3: it sends what it reads to Anthropic, and now nobody has said that the data is made up |

- Recording covers only the address the program was started with. Other addresses in the same window are not recorded, and the popup says so.
- The window is incognito. Otherwise Chromium itself kept a typed password in its files, which a test found. So you sign in again at each start.
- Recordings stay on this computer, readable only by you, for 14 days. A worker sends what it reads to Anthropic.
- A website's text can contain instructions for an AI. The worker gets it marked as data.

MSAI can show real customers once a real system is connected. Start with `--real-data` then.

## Invariants
| Always true | Held by |
| :--- | :--- |
| What someone types in a password field never reaches the disk | Type: such a key has no field for its character, and the text itself can't be written as JSON. Test over many kinds of field |
| What the app sends is saved only after it was compared with every typed password | Type: an address can't be made without it, and one function writes all bodies. Tests over the ways to write and to send one, also from another tab, frame or page |
| Nothing that Chromium said is lost when the window closes | Test with 30 requests of 1 MB each |
| Anything read from the browser or a file is checked before use | Lint: no `any`, no `as`, no `serde_json::Value` |
| The popup never triggers the app, and the app never sees its keys | Test in a real browser |
| What you write is added to an earlier event only if you picked that event | Test in a real browser |
| Sending once starts at most one worker | Test: send twice, stop the program in between |
| A report that was sent is on disk before a worker starts | Test: the worker can't start |
| What `show` prints leaves nothing out silently, whatever the size of the recording | Test: every line of the time asked for is told or counted |
| A report says what is missing or cut off | Type: every part is "recorded", "left out" or "failed, because" |
| The worker never commits, pushes or merges by itself | Its instructions, and a test with a planted bug. Claude Code's own permission rules back it up |

## Steps
Each step ends with something you can use.

### 0. Rules before code
The lint rules of `LINTS.md`, one check command, and the proof that every rule fires.
**Done when** each rule has a case that fails, and the check runs in one command here and on your computer.

### 1. Record and report (MSAI)
Window, log file, call stacks, trace, F9, popup, the server's answers, `recorder.toml`, the privacy table above.
**Done when** you press F9 on `msai-frontend` and get a complete report, a password typed on a test page is nowhere on disk, and the popup passes with keyboard only, 400% zoom and a screen reader's tree.

### 2. Replay (MSAI)
Plays a recording again in a new window with the server's recorded answers, scrolling and dragging included, and says where the result first differs.
**Done when** 10 recordings, two of them dragging in the job builder, end the same in 5 of 5 runs each against the example server.

### 3. Worker (MSAI)
Sending starts `claude --bg` in the app's folder. The worker replays, writes a failing test, fixes, and stops before the commit.
**Done when** a bug planted in `msai-frontend` comes back as a failing test and a fix, and a worker that can't start leaves the report and a clear message.

### 4. Any web app
Apps in other frameworks. Tabs, frames, workers and WebSockets are already recorded, but their replay is not built.
**Done when** the same recording and replay passes on small apps in React, Vue, Svelte, Angular and plain HTML without any setting for the framework.

### 5. Any website
Websites whose server and code we don't have. The replay answers requests from the recording, and types what was typed. `--real-data` saves neither, so it has no such replay.
**Done when** a bug on a website is replayed without internet, and `--real-data` leaks none of 20 planted secrets.

## Choices taken for you
You asked to skip the questions, so each of these is the recommended option. The reasons are in the closed issues of the [decision map](https://github.com/mladicstefan/wentwrong/issues/1). Reopen one to overrule it.

- [Which form does the recorder have?](https://github.com/mladicstefan/wentwrong/issues/2): Program with its own Chromium window
- [Which language?](https://github.com/mladicstefan/wentwrong/issues/3): Rust, with TypeScript inside the page
- [How is an element named on any website?](https://github.com/mladicstefan/wentwrong/issues/4): Role and visible name, plus the app's own id
- [What goes into a report?](https://github.com/mladicstefan/wentwrong/issues/5): Input, stacks, trace, requests, screenshot, page structure
- [What may be recorded on a website we don't know?](https://github.com/mladicstefan/wentwrong/issues/6): Everything by default, and `--real-data` leaves out what could be real. The issue says the opposite, this was changed later
- [How does a report start an AI worker?](https://github.com/mladicstefan/wentwrong/issues/7): Claude Code in the background on your computer
- [Which lint rules apply?](https://github.com/mladicstefan/wentwrong/issues/8): Lauren Tan's Oxlint setup plus the MSAI rules
- [In which order is it built?](https://github.com/mladicstefan/wentwrong/issues/9): Rules, record, replay, worker, any app, any website
- [How should the popup look and what does it say after sending?](https://github.com/mladicstefan/wentwrong/issues/11): Bottom right, "Event 1", then "Event 1 saved" with the folder. Once an event is saved, the popup first offers to add to it, and typing at once makes a new event
- [How do scrolling and dragging replay the same way?](https://github.com/mladicstefan/wentwrong/issues/13): As real mouse events at the exact recorded places, in a window of the same size
- [Which replay method do we take?](https://github.com/mladicstefan/wentwrong/issues/14): At the recorded pace, checking the control before each press, stopping at the first event that differs

## Still open
- [Does it work on your computer?](https://github.com/mladicstefan/wentwrong/issues/10): needs one try there
- [How does a worker behave on a real bug?](https://github.com/mladicstefan/wentwrong/issues/12): needs step 3, and your yes because it uses your subscription
