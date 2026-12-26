# wentwrong

Read `ROADMAP.md` before starting, and `LINTS.md` before writing code. Build only the current step.

- Start each task with `poteto-mode` and `ponytail` at level ultra. `SKILLS.md` says which skill fits what.
- Code is correct first, then readable, then short. The invariants in `ROADMAP.md` come before features.
- Make each invariant hold with the strongest tool that fits: a type, then a lint, then a test. Break the code once to see the test fail.
- Parse, don't validate: data from outside becomes a type that can't hold a wrong value, once, at the edge.
- `scripts/check.sh` runs every check. It needs Node (`.node-version`), Rust and Chromium (`CHROMIUM` names it, if it is not `chromium`). The first run builds its tools, about 9 minutes.
- No Claude watermarks: no `Co-Authored-By`, `Claude-Session`, "Generated with Claude Code" or claude.ai link in any commit, pull request, issue or comment, and Claude is never the author of a commit.
- Branch names start with `feat/`, `fix/` or `docs/`, never `claude/`.
- Never change a lint rule to make code pass. Ask the owner.
- No real customer names, passwords or recordings in code, tests or issues.
- Issues are the decision map (label `wayfinder:map`). Use `gh api`, because `gh issue` can be refused in cloud sessions.
