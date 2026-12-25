# wentwrong

wentwrong is a local session recorder for debugging web apps with AI agents. It captures input events, network traffic, console output, DOM snapshots and performance traces over the Chrome DevTools Protocol.

Press F9 when something breaks and type what went wrong. This puts a marker in the recording. An agent such as Claude Code then queries the events before the marker from the command line.

![An orders page with the F9 popup, which asks "What went wrong?"](popup.png)

It opens its own Chromium window, so your app needs no extension, SDK or code change. Recordings are files on your computer, and wentwrong uploads nothing. It is written in Rust and TypeScript.

## Example
A page has a button that ships an order. The order still says "Waiting" after the click, so you press F9. `wentwrong show 1` prints this, shortened here:

```
event-1 "Order 1043 still says Waiting after I shipped it."
-0.6s #12 click 157,93 button "Ship order 1043"
-0.6s #14 POST /api/orders/1043/ship (Fetch) 500, answer #15 after 2 ms, in ship /orders.js:2:24
-0.6s #16 ERROR TypeError "Cannot read properties of undefined (reading 'label')", in ship /orders.js:4:59
```

The server answered 500, and line 4 of `orders.js` did not expect that.

## Install
You need Linux, Chromium and Rust 1.91 or newer, stable or nightly. It was tested with Chromium 159.

```sh
cargo install --git https://github.com/mladicstefan/wentwrong
```

If Chromium has another name than `chromium`, set `CHROMIUM` to its path.

## Record
Start your app, then run this with its address:

```sh
wentwrong http://localhost:3000
```

A Chromium window opens. wentwrong records only this address, in every tab, frame and worker. The window is incognito, so you sign in to your app again at each start. Close the window to stop.

| Key | Does |
| :--- | :--- |
| F9 | Marks the bug as event 1, 2, 3 and asks what went wrong |
| Tab, then ↓ | Adds it to an earlier event of this recording, with its own screenshot, page and trace |
| Ctrl Enter | Saves it |
| Esc | Cancels |

## Read a recording
```sh
wentwrong show 1                 # the 10 seconds before event 1
wentwrong show 1 --before 60s    # the minute before it
wentwrong line 16                # everything recorded about #16
```

On a one-minute recording of a real app, the 10 seconds before a marker took about 600 tokens with `show`. The raw events took about 30,000.

To let an agent use it, copy the note from [RECORDING.md](RECORDING.md#reading-it) into your app's `CLAUDE.md`. Then you can ask it to "fix event 1". The agent's provider gets what the agent reads.

## What is saved
A recording holds input, requests, responses, WebSocket messages, console output and errors with their async call stacks. Each marker adds a screenshot, a DOM snapshot, the accessibility tree and a performance trace.

**If your app can show real customers, start it with `--real-data`.** Then text, screenshots, request bodies, responses and the trace are left out. Addresses are still saved, without what follows `?` or `#`, and so are your own names for controls.

```sh
wentwrong http://localhost:3000 --real-data
```

What you type in a field that wentwrong recognises as a password, a one-time code or a card number is left out in both modes. So are cookies and `authorization` headers. But if the page or the server repeats a password or a token in plain text, the default mode saves it. Read the [limits](RECORDING.md#limits) before you share a recording.

Only your user account can read the files. After 14 days, the next start deletes them.

A `recorder.toml` in the folder where you start wentwrong is optional:

```toml
data = "may-be-real"             # the same as --real-data
name-attribute = "data-testid"   # the attribute with your own names for controls, otherwise data-feature
```

## Not built yet
- **Replay.** Playing a recording again without the server.
- **Agent.** Starting an agent on the bug from the popup.

[ROADMAP.md](ROADMAP.md) has the order and the reasons.

## Develop
`scripts/check.sh` runs every check. It needs the Node version in `.node-version`, and the first run takes about 9 minutes. [LINTS.md](LINTS.md) explains the lint rules.

## Licence
[MIT](LICENSE)
