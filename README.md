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
| F9 | Marks the bug as event 1, 2, 3 and asks what went wrong. To add to an earlier event instead, pick it in the list first |
| Ctrl Enter | Saves it |
| Esc | Cancels |

To see what happened in the 10 seconds before event 1, run `msai-bug-recorder show 1`. An AI can do the same, see [Reading it](RECORDING.md#reading-it).

## Settings
Typed text, page text, screenshots, what the app sends and what the server answers are left out unless `recorder.toml` in the app's folder says that all data is made up. Password, one-time code and card fields, logins and cookies are never recorded.

```toml
data = "made-up"                  # only if the app shows no real customers
name-attribute = "data-feature"   # the attribute with your own names for controls, if there is one
```

## Read
- [RECORDING.md](RECORDING.md): what is in a recording, and its limits
- [ROADMAP.md](ROADMAP.md): what gets built, in which order, and why
- [LINTS.md](LINTS.md): the lint rules
- [SKILLS.md](SKILLS.md): which skills are used, and where each came from
