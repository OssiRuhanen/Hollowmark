#!/usr/bin/env bash
# What a change must pass before it goes live: it builds, the viewer parses, its tests pass, a fresh world plays,
# and the live world still loads and plays two ticks (on a copy).
# Usage: scripts/gate.sh <live world dir>
set -euo pipefail
live=$1
export PATH=$HOME/.cargo/bin:$PATH
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cargo build --release -q
# The viewer goes live on GitHub Pages with every push; a syntax error blanks the site.
if command -v node > /dev/null; then for f in viewer/*.js; do node --check "$f" || exit 1; done; fi
# A runaway test once took 119 GB and the machine down: tests are built first, then run with a
# memory and time cap (the cap is not for the compiler).
cargo test --release -q --no-run > "$tmp/test.out" 2>&1 || { tail -30 "$tmp/test.out"; exit 1; }
( ulimit -v 16000000; timeout 600 cargo test --release -q ) > "$tmp/test.out" 2>&1 || { tail -30 "$tmp/test.out"; exit 1; }
bin=./target/release/hollowmark
"$bin" new "$tmp/new" > /dev/null
"$bin" run "$tmp/new" --brain scripted --ticks 48 > /dev/null 2> "$tmp/new.err" || { cat "$tmp/new.err"; exit 1; }
mkdir "$tmp/live"
cp "$live/state.json" "$tmp/live/"
# Two quiet night ticks may emit no events; the live world already has an archive.
touch "$tmp/live/events.jsonl"
"$bin" run "$tmp/live" --brain scripted --ticks 2 > /dev/null 2> "$tmp/live.err" || { cat "$tmp/live.err"; exit 1; }
echo "gate passed"
