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
# Code variants: each feature view::trying names is shown by a running variant, and each running
# variant's show has its code; an ended arm's code goes (won: shown to all, else taken out).
tried=$(grep -rhoE 'trying\([^"]*"[a-z0-9_]+"\)' src | grep -oE '"[a-z0-9_]+"\)$' | tr -d '")' | sort -u)
shown=$(jq -r '.[] | select((.ended // "") == "") | .show[]?' content/variants.json | sort -u)
if [ "$tried" != "$shown" ]; then
  echo "error: code variants out of step: view::trying names [$(echo $tried)], running variants show [$(echo $shown)]; an ended arm's code goes (won: shown to all, else taken out), a new one's is written beside it"
  exit 1
fi
"$bin" new "$tmp/new" > /dev/null
# A scripted run takes about a second; one that does not end has hung (Nov 17 2026: a skill fade that
# never ended stood w1 still for 12 hours, and this gate with it).
hung() { echo "error: the world hung: $1 did not end in 300 s (an endless loop in the engine; run it under gdb and interrupt)"; exit 1; }
timeout 300 "$bin" run "$tmp/new" --brain scripted --ticks 48 > /dev/null 2> "$tmp/new.err" || { [ $? -eq 124 ] && hung "a fresh world's 48 ticks"; cat "$tmp/new.err"; exit 1; }
mkdir "$tmp/live"
cp "$live/state.json" "$tmp/live/"
# Two quiet night ticks may emit no events; the live world already has an archive.
touch "$tmp/live/events.jsonl"
timeout 300 "$bin" run "$tmp/live" --brain scripted --ticks 2 > /dev/null 2> "$tmp/live.err" || { [ $? -eq 124 ] && hung "the live world's 2 ticks"; cat "$tmp/live.err"; exit 1; }
# The day view grows as content does (item uses, recipes, creeds leak into it): it went from
# 10k to 20k characters in sessions 150-466. A warning, not a stop: cut it in the engine.
sizes=$(for id in $(jq -r '.characters[] | select(.alive) | .id' "$tmp/live/state.json"); do "$bin" prompt "$tmp/live" "$id" | wc -c; done | sort -n)
median=$(echo "$sizes" | awk '{a[NR]=$1} END {print a[int((NR+1)/2)]}')
if [ "${median:-0}" -gt 15000 ]; then
  echo "WARNING: the day prompt's median is $median characters (over 15000). Show less by relevance in src/view.rs and the options in src/actions.rs (trade, skills, the night's plan) before adding more."
fi
echo "gate passed"
