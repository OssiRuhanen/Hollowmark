#!/usr/bin/env bash
# The daily review: an Opus run reads the last day (sessions, Logos's reports, commits, players'
# feedback) and writes Ossi a short review for his dashboard (logos/DAILY.md, scripts/dash.py).
# It only reads; the review goes to <world>/reviews/daily-<date>.md, not reports/ (those are
# pushed to the public site).
# Usage: scripts/daily.sh <world dir>   (each morning by scripts/dash.py)
set -uo pipefail
world=$(realpath "$1")
repo=$(realpath "$(dirname "$0")/..")
export PATH=$HOME/.cargo/bin:$HOME/.local/bin:$PATH
cd "$repo"
# The dashboard runs from the host worktree, which has no build: Logos's always does.
bin=$repo/target/release/hollowmark
[ -x "$bin" ] || bin=$(realpath "$repo/../hollowmark-logos/target/release/hollowmark")
out=$(mktemp -d /tmp/hollowmark-daily.XXXXXX); mkdir -p "$world/reviews"
trap 'rm -rf "$out" "$out.settings.json"' EXIT

# The last day's sessions (26 hours, so a slow morning misses none), one line each.
day=$(find "$world/reports" -name 'session-*.json' -mmin -1560 | sed -E 's/.*session-([0-9]+)\.json/\1/' | sort -n)
from=$(head -1 <<< "$day"); to=$(tail -1 <<< "$day")
[ -n "$to" ] || { echo "no sessions in the last day"; exit 0; }
start=$(jq -r --argjson n "$from" 'select(.session == $n) | .start_tick' "$world/sessions.jsonl" | head -1)
for n in $day; do
  jq -rc --arg n "$n" --arg m "$(grep -m1 -oE 'median [0-9]+' "$world/reports/session-$n.md" | grep -oE '[0-9]+')" \
    '"session \($n): \(.decisions) decisions, failed \(100 * .failed / ([.decisions, 1] | max) | floor)%, productive \(100 * .productive / ([.decisions, 1] | max) | floor)%, prompt median \($m), deaths \(.events.death // 0), raids \(.events.raid // 0), "
      + (.interest | del(.signatures) | to_entries | map("\(.key) \(.value)") | join(", "))' "$world/reports/session-$n.json"
done > "$out/trend.txt"
"$bin" site feedback 2>/dev/null | tail -40 > "$out/feedback.txt" || true
scripts/autonomy.py "$world" 14 > "$out/autonomy.txt" 2>&1 || true
# The live site as Ossi and the players see it: desktop, half screen, phone (scripts/look.mjs).
mkdir -p "$out/look"; timeout 600 node scripts/look.mjs "$out/look" > "$out/look/errors.txt" 2>&1 || true
cp "$(ls -t "$world"/reviews/daily-*.md 2>/dev/null | head -1)" "$out/last.md" 2>/dev/null || : > "$out/last.md"

# Logos's sandbox; nothing written but the work folder.
jq --arg w "$world" --arg r "$repo" '
  .sandbox.filesystem.denyWrite += [$w, $r]
  | .sandbox.filesystem.denyRead += [$w + "/backups"]
  | .permissions.deny += ["Edit(/" + $w + "/**)", "Edit(/" + $r + "/**)"]' logos/sandbox.json > "$out.settings.json"
tools="Read Glob Grep Edit(/$out/**) Write(/$out/**) Bash(git log:*) Bash(git show:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*)"
sed "s|{WORLD}|$world|g; s|{OUT}|$out|g; s|{FROM}|$from|g; s|{TO}|$to|g; s|{START}|$start|g" logos/DAILY.md |
  claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$out" \
    --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
    --allowedTools "$tools" > "$world/reviews/daily.log" 2>&1
if [ -s "$out/daily.md" ]; then
  cp "$out/daily.md" "$world/reviews/daily-$(date +%F).md"
  echo "daily review written: $world/reviews/daily-$(date +%F).md"
  # Its ideas for the trial loop (scripts/trial.sh).
  mkdir -p "$world/trials/queue"; for f in "$out"/trial-*.md; do [ -e "$f" ] && cp "$f" "$world/trials/queue/daily-$(basename "$f")"; done
else
  echo "no daily review written; see $world/reviews/daily.log"; exit 1
fi
