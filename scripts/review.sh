#!/usr/bin/env bash
# The weekly review: an Opus run reads the week (health, Logos's reports, commits, players'
# feedback) and writes Ossi a short review with the decisions that are his (logos/REVIEW.md).
# It only reads; the review goes to <world>/reviews/review-<date>.md, not reports/ (those
# are pushed to the public site).
# Usage: scripts/review.sh <world dir>   (weekly by scripts/hollowmark-review.timer)
set -uo pipefail
world=$(realpath "$1")
repo=$(realpath "$(dirname "$0")/..")
export PATH=$HOME/.cargo/bin:$HOME/.local/bin:$PATH
cd "$repo"
out=$(mktemp -d /tmp/hollowmark-review.XXXXXX); mkdir -p "$world/reviews"
trap 'rm -rf "$out" "$out.settings.json"' EXIT

# This week's sessions, by the time their report was written.
week=$(find "$world/reports" -name 'session-*.json' -mtime -7 | sed -E 's/.*session-([0-9]+)\.json/\1/' | sort -n)
from=$(head -1 <<< "$week"); to=$(tail -1 <<< "$week")
[ -n "$to" ] || { echo "no sessions this week"; exit 0; }
# Metrics by day, over that day's sessions.
{
  echo "Sessions $from-$to. Per day (sums over the day's sessions):"
  for n in $week; do
    f=$world/reports/session-$n.json
    jq -c --arg d "$(date -r "$f" +%m-%d)" --arg m "$(grep -m1 -oE 'median [0-9]+' "$world/reports/session-$n.md" | grep -oE '[0-9]+')" \
      '{d: $d, n: .decisions, f: .failed, p: .productive, m: ($m | tonumber? // 0)} + (.interest | del(.signatures))' "$f"
  done | jq -rs 'group_by(.d)[] | (map(.n) | add) as $n | . as $g
    | "\(.[0].d): \(length) sessions, \($n) decisions, failed \(100 * (map(.f) | add) / ([$n, 1] | max) | floor)%, productive \(100 * (map(.p) | add) / ([$n, 1] | max) | floor)%, prompt median \(map(.m) | sort | .[length / 2 | floor]), "
      + ([.[0] | keys[] | select(IN("d", "n", "f", "p", "m") | not)] | map(. as $k | "\($k) \($g | map(.[$k] // 0) | add)") | join(", "))'
} > "$out/trend.txt"
./target/release/hollowmark site feedback 2>/dev/null | tail -60 > "$out/feedback.txt" || true
cp "$(ls -t "$world"/reviews/review-*.md 2>/dev/null | head -1)" "$out/last.md" 2>/dev/null || : > "$out/last.md"

# Logos's sandbox; nothing written but the work folder.
jq --arg w "$world" --arg r "$repo" --arg o "$out" '
  .sandbox.filesystem.denyWrite += [$w, $r]
  | .sandbox.filesystem.denyRead += [$w + "/backups"]
  | .permissions.deny += ["Edit(/" + $w + "/**)", "Edit(/" + $r + "/**)"]' logos/sandbox.json > "$out.settings.json"
tools="Read Glob Grep Edit(/$out/**) Bash(git log:*) Bash(git show:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*)"
sed "s|{WORLD}|$world|g; s|{OUT}|$out|g; s|{FROM}|$from|g; s|{TO}|$to|g" logos/REVIEW.md |
  claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$out" \
    --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
    --allowedTools "$tools" > "$world/reviews/review.log" 2>&1
if [ -s "$out/review.md" ]; then
  cp "$out/review.md" "$world/reviews/review-$(date +%F).md"
  echo "review written: $world/reviews/review-$(date +%F).md"
else
  echo "no review written; see $world/reviews/review.log"; exit 1
fi
