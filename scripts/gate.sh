#!/usr/bin/env bash
# What a change must pass before it goes live: it builds, its tests pass, a fresh world plays,
# and the live world still loads and plays two ticks (on a copy).
# Usage: scripts/gate.sh <live world dir>
set -euo pipefail
live=$1
export PATH=$HOME/.cargo/bin:$PATH
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cargo build --release -q
cargo test --release -q 2>&1 | tail -3 | grep -q 'test result: ok' || { cargo test --release -q 2>&1 | tail -30; exit 1; }
bin=./target/release/hollowmark
"$bin" new "$tmp/new" > /dev/null
"$bin" run "$tmp/new" --brain scripted --ticks 48 > /dev/null 2> "$tmp/new.err" || { cat "$tmp/new.err"; exit 1; }
mkdir "$tmp/live"
cp "$live/state.json" "$tmp/live/"
"$bin" run "$tmp/live" --brain scripted --ticks 2 > /dev/null 2> "$tmp/live.err" || { cat "$tmp/live.err"; exit 1; }
echo "gate passed"
