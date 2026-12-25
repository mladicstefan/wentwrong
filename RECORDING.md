# A recording

One folder for each start of the program, in `~/.local/state/msai-bug-recorder/recordings/`. Its name is the start time in milliseconds since 1970. Only you can read it, and after 14 days the next start deletes it.

```
recording.jsonl        everything that happened, one event per line
event-1/               what was saved when F9 was pressed for the first time
  screenshot.webp      before the popup opened
  page.html            the page, with what the fields held
  accessibility.json   the page as a screen reader gets it
  trace.json.gz        tasks, layout, painting and call stacks of the last seconds. Opens in Chromium's Performance panel
```

**Why a file and not a database:** lines are only ever added, so a crash costs at most the last one. It needs no library, and `grep` or an AI can read it as it is.

## A line
```json
{"id":160,"at":1798213148108,"event":{"kind":"mark","mark":1,"place":"recorded"}}
```
- `id` counts from 1 in the order the events arrived. It never changes, so "event 160 of this recording" always means the same one, also in a replay.
- `at` is when it happened, in milliseconds since 1970. An answer or a mouse move can arrive a little after something that happened later.

| `kind` | Holds |
| :--- | :--- |
| `started` | Address, browser and whether the data is made up. `format` is 1 |
| `address`, `left` | The page went to another address of the app, or left the app. Outside it nothing is recorded |
| `input` | `pointer-move`, `pointer-down`, `pointer-up`, `pointer-cancel`, `wheel`, `scroll`, `key-down`, `key-up`, `paste` or `size`, with the control's id, role, name and place |
| `console`, `error` | With the call stack. `started_by` leads across `await`, timers and events to what began it |
| `request`, `answer`, `answer-body`, `request-failed`, `server-message` | What the app asked and what the server said. All name the `id` of the request |
| `mark` | F9 was pressed. The first one is event 1 |
| `described` | What you wrote about this mark |
| `evidence` | Each part of the mark: `recorded`, `left-out` or `failed`, with the reason |
| `mark-dropped` | You cancelled, or the page was gone. Its files are deleted |
| `problem` | Something the recorder could not do, so something may be missing here |

`src/log.rs` and `src/page_messages.rs` define all of it.

## Replay without the server
A replay needs the same answers as in the recording. The app's own files (HTML, scripts, styles) come from the app as it is now, because that is what gets fixed. The data comes from the recording: `answer-body` for requests by the app's code (up to 5 MB each), and `server-message` for streams that stay open. Building the replay is step 2.

## Limits
- With `data = "made-up"`, what the app itself writes into its console, its addresses or its server's answers is saved as it is. If the app puts a password there, it is in the recording.
- Without that setting there are no answers, so there is no replay without the server.
- A field for a card or a code is recognised by its type, its `autocomplete`, its name or its id. One that says nothing about itself is recorded like any other.
- A password field is missed if it sits in a closed shadow tree inside a plain element that takes the focus itself.
- `accessibility.json` shows a password as dots, one for each character.
- Frames, further tabs, workers and WebSockets are not recorded yet, and F9 does nothing inside a frame. While a frame is on the screen, there is no screenshot and no `accessibility.json`. The trace can name the addresses of frames and further tabs.
- An app that replaces its whole page with `document.open()` also removes the recorder, until the page is loaded again.
