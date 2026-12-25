#!/usr/bin/env bash
cd "$(dirname "$0")/.."
npm ci --ignore-scripts >/dev/null; cargo build --locked 2>&1 | tail -1
for i in 1 2 3 4 5 6 7 8; do for f in old new; do echo "== $f"; timeout 60 node --test --test-force-exit --test-name-pattern='page crashes' tests/$f.test.ts 2>&1 | grep -vE "^ℹ|^    at" | cut -c1-200 | head -30; done; done
exit 1
