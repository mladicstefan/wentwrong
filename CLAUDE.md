# MSAI bug recorder

Read `ROADMAP.md` before starting, and `LINTS.md` before writing code. Build only the current step.

- Start each task with `poteto-mode` and `ponytail` at level ultra. `SKILLS.md` says which skill fits what.
- Code is correct first, then readable, then short. The invariants in `ROADMAP.md` come before features.
- Make each invariant hold with the strongest tool that fits: a type, then a lint, then a test. Break the code once to see the test fail.
- Parse, don't validate: data from outside becomes a type that can't hold a wrong value, once, at the edge.
- `scripts/check.sh` runs every check. It needs Node (`.node-version`), Rust and Chromium (`CHROMIUM` names it, if it is not `chromium`). The first run builds its tools, about 9 minutes.
- Commit messages carry no `Co-Authored-By` line and no session link.
- Never change a lint rule to make code pass. Ask the owner.
- No real customer names, passwords or recordings in code, tests or issues.
- Issues are the decision map (label `wayfinder:map`). Use `gh api`, because `gh issue` can be refused in cloud sessions.
