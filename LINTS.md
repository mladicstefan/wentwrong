# Lint rules

Fixed before any code. A warning counts as an error, and no comment can switch a rule off.

## Where the rules come from
**Lauren Tan (poteto).** Her published examples are two files in her own repository `noodle`, and the TypeScript skill in pstack, which names her as its author:
- [N] [`ui/.oxlintrc.json`](https://github.com/poteto/noodle/blob/82d2921c52370f23f29086de81ccfb600939c037/ui/.oxlintrc.json): Oxlint with whole categories set to error, and each exception with its reason
- [A] [`scripts/lint-arch.sh`](https://github.com/poteto/noodle/blob/82d2921c52370f23f29086de81ccfb600939c037/scripts/lint-arch.sh): own rules whose message says how to fix it
- [P] [`typescript-best-practices`](https://github.com/cursor/plugins/blob/3f7f415a493a0d5d42c8a178469f0146e8e7f6a1/pstack/skills/typescript-best-practices/SKILL.md): how to write types

Her talk "All Code Is Slop (Except Mine)" could not be opened here. Summaries say her team also bans `useEffect` in product code and nearly all comments. We have no React, and comments are left to the `no-comments` skill, which is also hers.

**Others:** [M] `msai-frontend` and `msai-backend`, your own rules. [C] [`@cloudflare/oxlint-config`](https://github.com/cloudflare/oxlint-config/blob/7adb8e9/index.js). [O] ours, for this project.

## TypeScript
Oxlint 1.99.0 with `tsrs` 7.1.0, which gives it types. ESLint would do the same with more packages, and Lauren Tan's setup is already Oxlint. The compiler settings are those of `msai-frontend` [M], without the parts for Next.js.

| Rule | Stops | From |
| :--- | :--- | :--- |
| Categories correctness, suspicious, pedantic, perf | Hundreds of known mistakes | N |
| `no-explicit-any` | `any` | P, M |
| `no-unsafe-argument`, `-assignment`, `-call`, `-member-access`, `-return` | `any` that comes in unseen, such as from `JSON.parse` | C, M |
| `consistent-type-assertions: never` | Every `as` | P, M |
| `no-non-null-assertion` | `x!` | N |
| `switch-exhaustiveness-check` | A new case that nobody handles | P, M |
| `ban-ts-comment` | `@ts-ignore`, `@ts-expect-error` | M |
| `no-floating-promises`, `no-misused-promises` | A lost error | C, M |
| `use-unknown-in-catch-callback-variable`, `only-throw-error` | Errors of an unknown kind | C, M |
| `no-empty`, `no-param-reassign`, `no-var`, `eqeqeq` | Swallowed errors and hidden changes | N, C |
| `no-console` | Output that would end up in the recording itself | P |
| `no-cycle`, `no-default-export` | Tangled files, two names for one thing | N, there as a warning |
| `max-lines: 500` | Files nobody reads whole | A |
| `no-warning-comments` | "TODO" instead of an issue | N |
| `no-eval`, no `innerHTML`, `outerHTML`, `insertAdjacentHTML` | Code hidden in recorded text | C, M |
| No `fetch`, `XMLHttpRequest`, `WebSocket`, `localStorage`, `sessionStorage` | The page script sending or storing anything itself | O |

Two rules of the categories are off. `prefer-readonly-parameter-types` can't be met with the browser's own types. `consistent-return` refuses a complete `switch`, and the compiler's `noImplicitReturns` covers it.

**Proved on 25 December 2026:** 29 cases, one for each named rule or a compiler setting, were each reported, and a clean file passed. The HTML and network rules share one case per group.

**A gap:** an `oxlint-disable` comment does work, and Oxlint has no switch against it. So the check also searches for `oxlint-disable`, `eslint-disable` and `@ts-` and fails on any.

```json
{
  "plugins": ["eslint", "typescript", "unicorn", "oxc", "import", "promise"],
  "categories": { "correctness": "error", "suspicious": "error", "pedantic": "error", "perf": "error" },
  "options": { "typeAware": true, "typeCheck": true, "denyWarnings": true, "reportUnusedDisableDirectives": "error" },
  "env": { "browser": true },
  "rules": {
    "typescript/no-explicit-any": "error",
    "typescript/no-non-null-assertion": "error",
    "typescript/consistent-type-assertions": ["error", { "assertionStyle": "never" }],
    "typescript/ban-ts-comment": ["error", { "ts-expect-error": true }],
    "typescript/switch-exhaustiveness-check": ["error", { "requireDefaultForNonUnion": true }],
    "typescript/no-floating-promises": "error",
    "typescript/no-misused-promises": "error",
    "typescript/no-unsafe-argument": "error",
    "typescript/no-unsafe-assignment": "error",
    "typescript/no-unsafe-call": "error",
    "typescript/no-unsafe-member-access": "error",
    "typescript/no-unsafe-return": "error",
    "typescript/use-unknown-in-catch-callback-variable": "error",
    "typescript/only-throw-error": "error",
    "eslint/eqeqeq": "error",
    "eslint/no-eval": "error",
    "eslint/no-console": "error",
    "eslint/no-empty": "error",
    "eslint/no-var": "error",
    "eslint/no-param-reassign": "error",
    "eslint/no-warning-comments": "error",
    "import/no-cycle": "error",
    "import/no-default-export": "error",
    "eslint/max-lines": ["error", { "max": 500 }],
    "eslint/max-lines-per-function": "off",
    "eslint/no-inline-comments": "off",
    "typescript/consistent-return": "off",
    "typescript/prefer-readonly-parameter-types": "off",
    "eslint/no-restricted-globals": ["error", "fetch", "XMLHttpRequest", "WebSocket", "localStorage", "sessionStorage"],
    "eslint/no-restricted-properties": ["error", { "property": "innerHTML" }, { "property": "outerHTML" }, { "property": "insertAdjacentHTML" }]
  }
}
```

## Rust
The rules of [`msai-backend`](https://github.com/mladicstefan/msai-backend/blob/main/Cargo.toml) [M], word for word, with its `clippy.toml`, `deny.toml` and Rust 1.100.1. In short:

| Rules | Stop |
| :--- | :--- |
| `unsafe_code = "forbid"` | Memory mistakes |
| `clippy::all`, `clippy::pedantic` | Hundreds of known mistakes |
| `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `string_slice`, `arithmetic_side_effects`, `todo`, `unreachable` | Crashes, which would lose the recording |
| `as_conversions`, `map_err_ignore`, `let_underscore_must_use`, `unused_results`, `Result::ok` and similar | Lost errors |
| `wildcard_enum_match_arm` | A new case that nobody handles |
| `serde_json::Value` not allowed | The `any` of Rust |
| `allow_attributes` | Switching a rule off |
| `cargo deny`: no `anyhow`, no package twice, only free licences | Hidden errors, needless or risky packages |

Different here:

| Change | Why | From |
| :--- | :--- | :--- |
| `std::process::Command` is allowed in one file, which starts Chromium and Claude Code | The program exists for that. Everywhere else it stays forbidden | O |
| `std::thread::sleep` and the rules for tokio go | Two threads and a channel are enough, so there is no tokio | O |
| A file has at most 500 lines | As in TypeScript | A |
| Error messages say what happened ("session missing"), not what should be ("session must exist") | The reader learns the state. Read in review, because a search for words gives false alarms | A |

These rules are proved by `scripts/rules.py` in `msai-backend`. **Not yet proved here:** step 0 brings that script over and adds a case for each change.

## Adding a rule
A mistake that happens twice becomes a rule with a failing case, and its message says how to fix it ([`correct`](https://github.com/cursor/plugins/blob/3f7f415a493a0d5d42c8a178469f0146e8e7f6a1/pstack/skills/correct/SKILL.md), also Lauren Tan's). Only the owner removes or loosens one.
