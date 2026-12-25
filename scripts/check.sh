#!/usr/bin/env bash
# Every check, the same here and in CI.
set -euo pipefail
cd "$(dirname "$0")/.."
# Temporary: why does Chromium not start here?
cat /proc/sys/kernel/core_pattern /proc/sys/kernel/yama/ptrace_scope; env | grep -iE "chrom|xdg|home|breakpad"; ls -la /usr/bin/chromium
try() { local name=$1; shift; local p; p=$(mktemp -d); echo "== $name"; "$@" timeout 8 chromium --headless --no-sandbox --user-data-dir="$p" --remote-debugging-port=0 about:blank 2>&1 | head -12 || true; }
mkdir -p /tmp/a /tmp/b /tmp/c; touch /tmp/a/new /tmp/b/pending
try plain env
try new env BREAKPAD_DUMP_LOCATION=/tmp/a
try pending env BREAKPAD_DUMP_LOCATION=/tmp/b
try folder env BREAKPAD_DUMP_LOCATION=/tmp/c
try xdg env XDG_CONFIG_HOME=/tmp/c
try both env XDG_CONFIG_HOME=/tmp/c BREAKPAD_DUMP_LOCATION=/tmp/a
exit 1

# Pinned tools, built once into target/tools.
export PATH="$PWD/target/tools/bin:$PATH"
for tool in cargo-deny@0.22.3 cargo-nextest@0.9.154 cargo-shear@1.14.1; do
    grep -qs "\"${tool/@/ } " target/tools/.crates.toml ||
        cargo install --locked --root target/tools --target-dir target/tools/build "$tool"
done
rm -rf target/tools/build

set -x
[[ $(rustc --version) == "rustc $(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml) "* ]]
[[ $(node --version) == "v$(cat .node-version)" ]]
npm ci --ignore-scripts
npm audit
npx prettier --check .
npx tsc --noEmit
npx tsc --noEmit -p tests
npx oxlint page/src tests
# The page script inside the program is the one that these sources make.
npm run --silent page
git diff --exit-code page/recorder.js
cargo fmt --check
cargo clippy --locked --all-targets
python3 scripts/rules.py
cargo nextest run --locked
cargo build --locked
# Needs Chromium. CHROMIUM names it, if it isn't `chromium`.
node --test --test-force-exit --test-timeout=60000 "tests/*.test.ts"
cargo shear --deny-warnings
cargo deny --locked check
