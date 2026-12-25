# A recording

One folder for each start of the program, in `~/.local/state/msai-bug-recorder/recordings/`. Its name is the start time in milliseconds since 1970. Only you can read it, and after 14 days the next start deletes it.

```
recording.jsonl        everything that happened, one event per line
event-1/               what was saved when F9 was pressed for the first time
  screenshot.webp      before the popup opened
  page.html            the page and the app's own frames in it, with what the fields held.
                       data-recorder-bounds says where each element was: left, top, width, height
  accessibility.json   the page as a screen reader gets it
  trace.json.gz        tasks, layout, painting and call stacks of the last seconds. Opens in Chromium's Performance panel
```

**Why a file and not a database:** lines are only ever added, so a crash costs at most the last one. It needs no library, and `grep` or an AI can read it as it is.

## A line
```json
{"id":160,"at":1798213148108,"tab":1,"event":{"kind":"mark","mark":1,"place":"recorded"}}
```
- `id` counts from 1 in the order the events arrived. It never changes, so "event 160 of this recording" always means the same one, also in a replay.
- `at` is when it happened, in milliseconds since 1970. An answer or a mouse move can arrive a little after something that happened later.

- `tab` counts from 1 in the order the tabs were opened. `worker` is there too if a worker did it. Shared and service workers belong to no tab.

| `kind` | Holds |
| :--- | :--- |
| `started` | Address, browser and whether the data is made up. `format` is 2 |
| `tab-opened`, `tab-closed`, `worker-started`, `worker-ended` | A worker with its kind and address |
| `address`, `left` | The page went to another address of the app, or left the app. Outside it nothing is recorded |
| `input` | `pointer-move`, `pointer-down`, `pointer-up`, `pointer-cancel`, `wheel`, `scroll`, `key-down`, `key-up`, `paste` or `size`, with the control's id, role, name, `path` and `bounds` |
| `console`, `error` | With the call stack. `started_by` leads across `await`, timers and events to what began it |
| `request`, `request-body`, `answer`, `answer-body`, `request-failed`, `server-message` | What the app asked and sent, and what the server said, with headers. All name the `id` of the request |
| `socket-message`, `socket-closed` | A WebSocket. It begins with a `request` of the kind `WebSocket`. `from` is `app` or `server` |
| `mark` | F9 was pressed. The first one is event 1 |
| `described` | What you wrote about this mark |
| `evidence` | Each part of the mark: `recorded`, `left-out` or `failed`, with the reason |
| `mark-dropped` | You cancelled, or the page was gone. Its files are deleted |
| `problem` | Something the recorder could not do, so something may be missing here |

`src/log.rs` and `src/page_messages.rs` define all of it.

## Places
`x`, `y` and `bounds` count in CSS pixels from the top left corner of the tab, also inside a frame. In a `path`, ` >>> ` goes into a frame or a component. The page's scroll position is in the last `scroll` line of `html`.

## Logins
A login is never saved, also not with `data = "made-up"`:
- **Headers:** only those known to be harmless keep their value, such as `content-type`. Of all others, such as `authorization` and `cookie`, only the name is saved.
- **By value:** before a request body or a WebSocket message is saved, every open page of the app is asked whether it holds something typed in a password, code or card field. If it does, or if a page can't answer, the whole body is left out and the line says why. The password itself never leaves the page.
- **By name:** in JSON, forms and addresses, the value of every name such as `password`, `token` or `secret` becomes `[left out]`.

## Replay without the server
A replay needs the same answers as in the recording. The app's own files (HTML, scripts, styles) come from the app as it is now, because that is what gets fixed. The data comes from the recording: `answer-body` for requests by the app's code (up to 5 MB each), and `server-message` for streams that stay open. Building the replay is step 2.

## Limits
- With `data = "made-up"`, what the app itself writes into its console and what its server answers is saved as it is. If a password or token is in there, it is in the recording. The trace holds whole addresses.
- What the app sends is left out if it is a file, not text, or longer than 5 MB. A password that the app changes before sending, for example by hashing it, is not recognised.
- `cookie` is missing among the headers of a normal request, because Chromium adds it later.
- After something was typed in a field that no script can see (a closed component), nothing that the app sends is saved until that page is loaded again.
- Without that setting there are no answers, so there is no replay without the server.
- A field for a card or a code is recognised by its type, its `autocomplete`, its name or its id. One that says nothing about itself is recorded like any other.
- A password field is missed if it sits in a closed shadow tree inside a plain element that takes the focus itself.
- `accessibility.json` shows a password as dots, one for each character.
- Frames and tabs with another address are not recorded. While such a frame is on the screen, there is no screenshot and no `accessibility.json`. The trace covers all of Chromium, so it can name their addresses.
- Positions are wrong inside a frame that the app rotates or scales.
- A new tab can miss "Show password" if the app switches the field while the page is still loading and the field says nothing about itself.
- WebRTC and WebTransport are not recorded.
- An app that replaces its whole page with `document.open()` also removes the recorder, until the page is loaded again.
