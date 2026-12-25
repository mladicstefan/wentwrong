#!/usr/bin/env python3
"""Proves that every lint rule really fires, and checks the rules no linter has (OWN below).

Each case is code that breaks one rule, checked with this repo's own settings. A rule without a case fails too.
"""

import json
import pathlib
import re
import shutil
import subprocess
import sys
import tomllib
from concurrent.futures import ThreadPoolExecutor

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "target" / "rules"
MOST_LINES = 500
LONG = "\n".join(f"export const f{i} = {i};" for i in range(MOST_LINES + 1))

# lint -> code it must report
RUST = {
    "unsafe_code": "pub fn f(p: *const u8) -> u8 { unsafe { *p } }",
    "dead_code": "fn unused() {}",
    "unused_imports": "use std::fmt;",
    "unused_must_use": "pub fn f(r: Result<u8, u8>) { r; }",
    "redundant_imports": "use std::option::Option; pub fn f() -> Option<u8> { None }",
    "unreachable_pub": "mod inner { pub fn f() {} } pub fn g() { inner::f(); }",
    "unused_lifetimes": "pub fn f<'a>() {}",
    "unused_macro_rules": "macro_rules! m { (a) => {}; (b) => {}; } pub fn f() { m!(a); }",
    "unused_qualifications": "use std::fmt; pub fn f(_: &dyn std::fmt::Debug, _: &dyn fmt::Debug) {}",
    "unused_results": "pub fn f(v: &mut Vec<u8>) { v.pop(); }",
    "clippy::needless_return": "pub fn f() -> u8 { return 1; }",
    "clippy::needless_pass_by_value": "pub fn f(s: String) -> usize { s.len() }",
    "clippy::arithmetic_side_effects": "pub fn f(n: u32) -> u32 { n + 1 }",
    "clippy::exit": "pub fn f() { std::process::exit(1) }",
    "clippy::expect_used": "pub fn f(o: Option<u8>) -> u8 { o.expect(\"some\") }",
    "clippy::indexing_slicing": "pub fn f(v: &[u8]) -> u8 { v[0] }",
    "clippy::panic": "pub fn f() { panic!(\"no\") }",
    "clippy::panic_in_result_fn": "pub fn f(b: bool) -> Result<(), u8> { assert!(b); Err(1) }",
    "clippy::string_slice": "pub fn f(s: &str) -> &str { &s[1..] }",
    "clippy::todo": "pub fn f() { todo!() }",
    "clippy::unimplemented": "pub fn f() { unimplemented!() }",
    "clippy::unreachable": "pub fn f() { unreachable!() }",
    "clippy::unwrap_used": "pub fn f(o: Option<u8>) -> u8 { o.unwrap() }",
    "clippy::large_stack_frames": "pub fn f() -> u8 { let a = [1_u8; 600_000]; a.iter().copied().fold(0, u8::max) }",
    "clippy::as_conversions": "pub fn f(n: u64) -> u8 { n as u8 }",
    "clippy::assertions_on_result_states": "pub fn f(r: Result<u8, u8>) { assert!(r.is_ok()); }",
    "clippy::let_underscore_must_use": "pub fn f(r: Result<u8, u8>) { let _ = r; }",
    "clippy::map_err_ignore": "pub fn f(r: Result<u8, u8>) -> Result<u8, u16> { r.map_err(|_| 1) }",
    "clippy::unused_result_ok": "pub fn f(r: Result<u8, u8>) { r.ok(); }",
    "clippy::wildcard_enum_match_arm":
        "pub enum E { A, B, C } pub fn f(e: &E) -> u8 { match e { E::A => 1, _ => 2 } }",
    "clippy::mem_forget": "pub fn f(b: Box<u8>) { std::mem::forget(b); }",
    "clippy::significant_drop_in_scrutinee":
        "pub fn f<'a>(lock: impl Fn() -> std::sync::MutexGuard<'a, Vec<u8>>) { match lock().pop() "
        "{ Some(_) => lock().clear(), None => {} } }",
    "clippy::cfg_not_test": "#[cfg(not(test))] pub fn f() {}",
    "clippy::collection_is_never_read": "pub fn f() { let mut v = Vec::new(); v.push(1_u8); }",
    "clippy::debug_assert_with_mut_call": "pub fn f(v: &mut Vec<u8>) { debug_assert!(v.pop().is_some()); }",
    "clippy::path_buf_push_overwrite": "pub fn f(p: &mut std::path::PathBuf) { p.push(\"/etc\"); }",
    "clippy::read_zero_byte_vec":
        "pub fn f(r: &mut dyn std::io::Read) -> std::io::Result<usize> { let mut v = Vec::with_capacity(9); r.read(&mut v) }",
    "clippy::needless_collect": "pub fn f(v: &[u8]) -> usize { v.iter().map(|n| n / 2).collect::<Vec<_>>().len() }",
    "clippy::redundant_clone": "pub fn f() -> String { let s = String::from(\"a\"); s.clone() }",
    "clippy::dbg_macro": "pub fn f() { dbg!(1); }",
    "clippy::print_stderr": "pub fn f() { eprintln!(\"a\"); }",
    "clippy::print_stdout": "pub fn f() { println!(\"a\"); }",
    "clippy::allow_attributes": "#[allow(clippy::panic, reason = \"no\")] pub fn f() { panic!(\"a\") }",
    "clippy::allow_attributes_without_reason": "#[expect(clippy::panic)] pub fn f() { panic!(\"a\") }",
    "clippy::disallowed_methods":
        "pub fn stop(n: u8) { drop(std::thread::spawn(|| {})); drop(std::thread::Builder::new().spawn(|| {}));"
        "if n == 1 { std::process::abort() } if n == 2 { std::panic::panic_any(1) } std::panic::resume_unwind(Box::new(1)) }"
        "type R = Result<u8, u8>; pub fn lost(r: R) -> (Option<u8>, R, u8, u8, u8, bool, bool, bool) { (r.ok(), r.or(Ok(1)), "
        "r.unwrap_or(1), r.unwrap_or_default(), r.map_or(1, |n| n), r.is_ok(), r.is_ok_and(|n| n == 1), r.is_err()) }"
        "pub fn crash(v: &mut Vec<u8>, s: &mut [u8], t: &str, c: &std::cell::RefCell<u8>) { drop(v.remove(0)); "
        "drop(v.swap_remove(0)); v.insert(0, 1); drop(s.split_at(1)); s.copy_from_slice(&[1]); drop(t.split_at(1)); "
        "drop(c.borrow()); drop(c.borrow_mut()); }",
    "clippy::disallowed_types":
        "pub fn f() -> (std::process::Command, serde_json::Value) "
        "{ (std::process::Command::new(\"a\"), serde_json::Value::Null) }",
}

CLEAN_RUST = """
/// # Errors
/// If `text` is not a number.
pub fn f(text: &str) -> Result<u32, std::num::ParseIntError> {
    Ok(text.parse::<u32>()?.saturating_add(1))
}
#[cfg(test)]
mod tests {
    #[test]
    fn may_crash() { assert_eq!(\"1\".parse::<u32>().unwrap(), [1][0]); }
}
"""

# rule, or error number of the compiler -> code it must report
TYPESCRIPT = {
    "typescript/no-explicit-any": "export const f = (x: any): string => String(x);",
    "typescript/no-non-null-assertion": "export const f = (x: string | null): string => x!;",
    "typescript/consistent-type-assertions": "export const f = (x: unknown): string => x as string;",
    "typescript/ban-ts-comment": "// @ts-ignore\nexport const f = 1;",
    "typescript/switch-exhaustiveness-check": "export const f = (x: 'a' | 'b'): number => { switch (x) { case 'a': { return 1; } } return 2; };",
    "typescript/no-floating-promises": "const g = async (): Promise<void> => { await Promise.resolve(); };\nexport const f = (): void => { g(); };",
    "typescript/no-misused-promises": "const g = async (): Promise<boolean> => { await Promise.resolve(); return true; };\nexport const f = (): number => { if (g()) { return 1; } return 2; };",
    "typescript/no-unsafe-assignment": "export const f = (s: string): string => { const x: string = JSON.parse(s); return x; };",
    "typescript/no-unsafe-return": "export const f = (s: string): string => JSON.parse(s);",
    "typescript/no-unsafe-member-access": "export const f = (s: string): void => { if (JSON.parse(s).a === 1) { throw new Error('a'); } };",
    "typescript/no-unsafe-call": "export const f = (s: string): void => { JSON.parse(s)(); };",
    "typescript/no-unsafe-argument": "export const f = (s: string): number => Number.parseInt(JSON.parse(s), 10);",
    "typescript/use-unknown-in-catch-callback-variable": "export const f = async (p: Promise<void>): Promise<void> => { await p.catch((error: Error) => { throw error; }); };",
    "typescript/only-throw-error": "export const f = (): void => { throw 'no'; };",
    "eslint/eqeqeq": "export const f = (x: number): boolean => x == 1;",
    "eslint/no-eval": "export const f = (): void => { eval('1'); };",
    "eslint/no-console": "export const f = (): void => { console.log('x'); };",
    "eslint/no-empty": "export const f = (g: () => void): void => { try { g(); } catch {} };",
    "eslint/no-var": "export var f = 1;",
    "eslint/no-param-reassign": "export const f = (x: number): number => { x = 2; return x; };",
    "eslint/no-warning-comments": "// TODO later\nexport const f = 1;",
    "import/no-default-export": "export default 1;",
    "eslint/no-restricted-globals": "export const f = async (): Promise<unknown> => { await fetch('/'); return [new XMLHttpRequest(), new WebSocket('/'), localStorage, sessionStorage]; };",
    "eslint/no-restricted-properties": "export const f = (e: Element, s: string): void => { e.innerHTML = s; e.outerHTML = s; e.insertAdjacentHTML('beforeend', s); };",
    "eslint/max-lines": LONG,
    "TS2532": "export const f = (x: string[]): number => x[0].length;",
    "TS6133": "export const f = (x: number): number => 1;",
    "Unused oxlint-disable directive": "// oxlint-disable-next-line no-eval\nexport const f = 1;",
    "import/no-cycle": "import { other } from './other.ts';\nexport const f = (): number => other();",
}

CLEAN_TYPESCRIPT = """
type Shape = { kind: "dot" } | { kind: "box"; width: number };
export const widthOf = (shape: Shape): number => {
  switch (shape.kind) {
    case "dot": {
      return 0;
    }
    case "box": {
      return shape.width;
    }
  }
};
"""

# The only places where a Rust rule may be off, each with its reason beside it.
EXCEPTIONS = {"src/programs.rs": "clippy::disallowed_types"}

# The edge: the only files that read text from outside. Each turns it into a type that can't hold a wrong value.
EDGE = {"src/pipe.rs", "src/page_messages.rs", "src/settings.rs", "page/src/messages.ts"}

# file name, text -> what an own rule must say about it
OWN = {
    ("src/a.rs", "\n" * (MOST_LINES + 1)): "split it",
    ("src/a.rs", '#[expect(clippy::disallowed_types, reason = "no")]'): "fix the code",
    ("src/a.rs", '#![expect(\n    clippy::panic,\n    reason = "no"\n)]'): "fix the code",
    ("src/a.rs", '#[cfg_attr(test, expect(clippy::panic, reason = "no"))]'): "fix the code",
    ("src/programs.rs", '#[expect(clippy::panic, reason = "no")]'): "fix the code",
    ("src/programs.rs", '#[expect(clippy::disallowed_types, reason = "starts programs")]'): None,
    ("page/a.ts", "// oxlint-disable-next-line no-eval"): "fix the code",
    ("page/a.ts", "/* eslint-disable */"): "fix the code",
    ("page/a.ts", "// @ts-nocheck"): "fix the code",
    ("page/a.ts", "export const f = 1;"): None,
    ("src/a.rs", "serde_json::from_str::<u8>(text)"): "parse it at the edge",
    ("src/a.rs", "toml::from_str(text)"): "parse it at the edge",
    ("src/pipe.rs", "serde_json::from_slice(bytes)"): None,
    ("page/a.ts", "JSON.parse(text)"): "parse it at the edge",
    ("page/a.ts", "const isKey = (x: unknown): x is Key => true;"): "return the parsed value",
    ("page/a.ts", "function check(x: unknown): asserts x is Key {}"): "return the parsed value",
}


def own_rules(name: str, text: str) -> list[str]:
    """What no linter can check: long Rust files, switching a rule off, and "parse, don't validate"."""
    problems = []
    if name not in EDGE and not name.startswith("tests/") and re.search(r"\bfrom_(str|slice|reader)\b|JSON\.parse", text):
        problems.append(f"{name} reads text from outside: parse it at the edge ({', '.join(sorted(EDGE))})")
    if name.endswith(".rs"):
        if text.count("\n") > MOST_LINES:
            problems.append(f"{name} has over {MOST_LINES} lines: split it")
        for lints in re.findall(r"\bexpect\(\s*((?:\w+::)+\w+(?:,\s*(?:\w+::)+\w+)*)", text):
            if lints != EXCEPTIONS.get(name):
                problems.append(f"{name} switches off {lints}: fix the code, or ask the owner")
        return problems
    if re.search(r"\)\s*:\s*(asserts\s+)?\w+\s+is\s", text):
        problems.append(f"{name} has a type predicate, which nobody checks: return the parsed value or undefined")
    if found := re.search(r"oxlint-disable|eslint-disable|@ts-\w+", text):
        problems.append(f"{name} has {found[0]}: fix the code, or ask the owner")
    return problems


def check_own() -> list[str]:
    problems = []
    for (name, text), expected in OWN.items():
        said = " ".join(own_rules(name, text))
        if (expected or "") not in said or (said and not expected):
            problems.append(f"own rule on {text.strip()[:60]!r} in {name}: expected {expected}, got {said!r}")
    listed = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "*.rs", "*.ts"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    for name in listed.stdout.splitlines():
        problems += own_rules(name, (ROOT / name).read_text())
    return problems


def check_rust() -> list[str]:
    manifest = (ROOT / "Cargo.toml").read_text()
    settings = tomllib.loads(manifest)["lints"]
    clippy = tomllib.loads((ROOT / "clippy.toml").read_text())
    lints = manifest[manifest.index("[lints.rust]"):manifest.index("[profile.release]")]

    folder = WORK / "rust"
    shutil.rmtree(folder / "crates", ignore_errors=True)
    for name, code in {**{f"case{i}": code for i, code in enumerate(RUST.values())}, "clean": CLEAN_RUST}.items():
        source = folder / "crates" / name / "src"
        source.mkdir(parents=True)
        (source / "lib.rs").write_text(code + "\n")
        (source.parent / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n'
            "[dependencies]\nserde_json.workspace = true\n[lints]\nworkspace = true\n"
        )
    (folder / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n[workspace.dependencies]\nserde_json = "1"\n'
        + lints.replace("[lints.", "[workspace.lints.")
    )
    shutil.copy(ROOT / "clippy.toml", folder)

    run = subprocess.run(
        ["cargo", "clippy", "--workspace", "--all-targets", "--keep-going", "--message-format=json"],
        cwd=folder, capture_output=True, text=True, check=False,
    )
    seen: dict[str, dict[str, list[str]]] = {}
    for line in run.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-message" and message["message"]["code"]:
            crate = pathlib.Path(message["manifest_path"]).parent.name
            detail = message["message"]
            seen.setdefault(crate, {}).setdefault(detail["code"]["code"], []).append(detail["rendered"])
    if not seen:
        return [run.stderr]

    problems = [f"clean Rust is refused: {text}" for texts in seen.get("clean", {}).values() for text in texts]
    for index, lint in enumerate(RUST):
        reports = seen.get(f"case{index}", {})
        if not any(text.startswith("error") for text in reports.get(lint, [])):
            problems.append(f"{lint} does not fire, only: {sorted(reports)}")

    named = {
        prefix + lint
        for prefix, table in (("", settings["rust"]), ("clippy::", settings["clippy"]))
        for lint, level in table.items()
        if not isinstance(level, dict)  # groups are written as tables
    }
    problems += [f"{lint} has no case in scripts/rules.py" for lint in sorted(named - RUST.keys())]
    text = "".join(text for reports in seen.values() for texts in reports.values() for text in texts)
    for table in ("disallowed-methods", "disallowed-types"):
        problems += [f"clippy.toml: {e['path']} is never reported" for e in clippy[table] if f"`{e['path']}`" not in text]
    return problems


def check_typescript() -> list[str]:
    folder = WORK / "typescript"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    names = {rule: f"case{index}.ts" for index, rule in enumerate(TYPESCRIPT)}
    for rule, code in TYPESCRIPT.items():
        (folder / names[rule]).write_text(code + "\n")
    (folder / "other.ts").write_text(
        f'import {{ f }} from "./{names["import/no-cycle"]}";\nexport const other = (): number => f();\n'
    )
    (folder / "clean.ts").write_text(CLEAN_TYPESCRIPT)
    (folder / "tsconfig.json").write_text('{ "extends": "../../../tsconfig.json", "include": ["."] }')
    shutil.copy(ROOT / ".oxlintrc.json", folder)

    run = subprocess.run(
        [ROOT / "node_modules/.bin/oxlint", "--format=json", "--no-ignore", "."],
        cwd=folder, capture_output=True, text=True, check=False,
    )
    try:
        diagnostics = json.loads(run.stdout)["diagnostics"]
    except (json.JSONDecodeError, KeyError):
        return [run.stdout + run.stderr]
    seen: dict[str, list[str]] = {}
    for found in diagnostics:
        said = f"{found['severity']} {found.get('code', '')} {found['message']}"
        seen.setdefault(pathlib.Path(found["filename"]).name, []).append(said)

    problems = [f"clean TypeScript is refused: {said}" for said in seen.get("clean.ts", [])]
    for rule, name in names.items():
        plugin, _, short = rule.rpartition("/")
        code = f"{plugin}({short})" if plugin else short
        if not any(said.startswith("error") and code in said for said in seen.get(name, [])):
            problems.append(f"{rule} does not fire, only: {seen.get(name)}")

    rules = json.loads((ROOT / ".oxlintrc.json").read_text())["rules"]
    problems += [
        f"{rule} has no case in scripts/rules.py" for rule, level in rules.items() if level != "off" and rule not in TYPESCRIPT
    ]
    text = "".join(said for reports in seen.values() for said in reports)
    for banned in rules["eslint/no-restricted-globals"][1:]:
        problems += [] if f"'{banned}'" in text else [f"{banned} is never reported"]
    for banned in rules["eslint/no-restricted-properties"][1:]:
        problems += [] if f"'{banned['property']}'" in text else [f"{banned['property']} is never reported"]
    return problems


def main() -> int:
    with ThreadPoolExecutor() as pool:
        problems = [text for found in pool.map(lambda check: check(), (check_own, check_rust, check_typescript)) for text in found]
    print("\n".join(problems) or f"{len(RUST) + len(TYPESCRIPT)} rules and {len(OWN)} own cases hold, clean code passes")
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
