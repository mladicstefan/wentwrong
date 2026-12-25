# MSAI bug recorder

Records what happens in a web app. When something goes wrong, press F9 and say what. Later an AI worker replays the recording and fixes the bug ([ROADMAP.md](ROADMAP.md)).

## Use
You need Rust and Chromium, on Linux.

```sh
cargo install --path .                      # once, in this folder
cd ../msai-frontend                         # the folder of your app
msai-bug-recorder http://localhost:3100
```

A Chromium window opens and records only this address, in every tab, frame and worker. Close it to stop. If Chromium has another name than `chromium`, set `CHROMIUM` to its path.

| Key | Does |
| :--- | :--- |
| F9 | Marks the bug as event 1, 2, 3 and asks what went wrong |
| Ctrl Enter | Saves it |
| Esc | Cancels |

To see what happened in the 10 seconds before event 1, run `msai-bug-recorder show 1`. An AI can do the same, see [Reading it](RECORDING.md#reading-it).

## What is saved
Everything, so that a report shows what was wrong: screenshots, the page, what you type, what the app sends and what the server answers. It stays on this computer, readable only by you, for 14 days. What you type into password, one-time code and card fields, and logins in headers, is left out. But if the page or the server shows a password again in plain text, or an answer holds a token, that is saved.

**If the app can show real customers**, start it with `--real-data`. Then screenshots, page text, typed text and what is sent and answered are left out. Addresses, without what follows `?` or `#`, and your own names for controls are still saved. A warning at each start reminds you:

```sh
msai-bug-recorder http://localhost:3100 --real-data
```

A `recorder.toml` in the folder where you start it does the same for good, and names another attribute for controls. Nothing in it is needed:

```toml
data = "may-be-real"              # the same as --real-data
name-attribute = "data-testid"    # the attribute with your own names for controls. Without it: data-feature
```

## Read
- [RECORDING.md](RECORDING.md): what is in a recording, and its limits
- [ROADMAP.md](ROADMAP.md): what gets built, in which order, and why
- [LINTS.md](LINTS.md): the lint rules
- [SKILLS.md](SKILLS.md): which skills are used, and where each came from
