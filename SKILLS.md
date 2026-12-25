# Skills

## Added for this project
Read whole before adding. Copied unchanged into `.claude/skills/` from [mattpocock/skills](https://github.com/mattpocock/skills/tree/688f28b1fffc493a91d0d92f4a41ec1a8a853194), MIT licence, without their settings for other AI tools.

| Skill | Use it for | Why |
| :--- | :--- | :--- |
| `wayfinder` | The decision map in the issues | You asked for it. Its question phase is skipped, as you said |
| `research` | Tickets that need facts | `wayfinder` calls it |
| `prototype` | Tickets that need a try | `wayfinder` calls it |
| `diagnosing-bugs` | The worker of step 3 | It refuses to guess before one command shows the bug, which is what a replay gives |

`wayfinder` also calls `grilling` and `domain-modeling` for its questions. Those are not added.

## Taken over
Installed in the cloud environment, not stored here. On another computer, install them first.

| Skill | Use it for | Used in |
| :--- | :--- | :--- |
| `poteto-mode`, the `principle-*` skills | How all work is done | Both |
| `ponytail`, level ultra | The smallest complete change | Both |
| `architect` | Types before code | Both |
| `rust-skills` | Any `.rs` file or `Cargo.toml` | Backend |
| `principle-boundary-discipline` | Everything that comes from the browser | Backend |
| `principle-make-operations-idempotent` | Sending a report twice | Backend |
| `typescript-best-practices` | The page script | Frontend |
| `design:accessibility-review`, `design:ux-copy` | The popup | Frontend |
| `benchmark-checklist` | Before reporting a measurement | Both |
| `create-verification-skill` | The script that drives the real program | Both |
| `correct` | Turning a repeated mistake into a rule | Both |
| `tdd`, `interrogate`, `blast-radius`, `no-comments` | Bugs and reviews | Both |

**Not taken:** `review-effect` and `debug-optimize-lcp` (no React, no pages of our own), the `verify-*` skills (each checks one part of MSAI), `git-review-gate` (the frontend's handover says not to install it).
