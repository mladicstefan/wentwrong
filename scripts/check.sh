#!/usr/bin/env bash
# Every check, the same here and in CI.
set -euo pipefail
cd "$(dirname "$0")/.."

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
