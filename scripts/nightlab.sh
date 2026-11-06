#!/usr/bin/env bash
# The night lab: Logos proposes one experiment a round (logos/NIGHTLAB.md), two copies of w1 play
# 96 ticks from the start of its newest session, one with origin/main (control) and one with the
# experiment, and Logos judges them blind (logos/NIGHTJUDGE.md). Nothing goes live: each experiment
# stays on a branch lab/night-<date>-<round>, and worlds/lab/night/notes.md and findings.md say
# what was tried and what looked worth it, for the user in the morning.
# Usage: scripts/nightlab.sh [until hh:mm=07:30]. Stop after the current round: touch worlds/lab/night/STOP
set -uo pipefail
until=${1:-07:30}
repo=$(realpath "$(dirname "$0")/..")
main=$(dirname "$(realpath "$(git -C "$repo" rev-parse --git-common-dir)")")
w1=$main/worlds/w1
night=$main/worlds/lab/night
A=$(dirname "$main")/hollowmark-nightA
B=$(dirname "$main")/hollowmark-nightB
# Outside worlds/lab: Logos may write here, not to the labs.
out=$(dirname "$main")/hollowmark-night.out
ticks=96
export PATH=$HOME/.cargo/bin:$PATH
mkdir -p "$night"; touch "$night/notes.md" "$night/findings.md"
for t in "$A" "$B"; do [ -d "$t" ] || git -C "$main" worktree add -q --detach "$t" origin/main; done
tools="Read Edit Write Glob Grep Bash(cargo:*) Bash(git status:*) Bash(git diff:*) Bash(git log:*) Bash(git show:*) Bash(git add:*) Bash(git commit:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*) Bash(scripts/gate.sh:*)"
leash() {
  jq --arg w "$w1" --arg l "$main/worlds/lab" '.sandbox.filesystem.denyWrite += [$w, $l] | .permissions.deny += ["Edit(/" + $w + "/**)", "Edit(/" + $l + "/**)"]' "$repo/logos/sandbox.json"
}
logos() { # prompt file, log file
  sed "s|{WORLD}|$w1|g; s|{NIGHT}|$night|g; s|{OUT}|$out|g; s|{X}|$X|g; s|{Y}|$Y|g" "$1" |
    timeout 50m claude -p --model claude-opus-5-5 --add-dir "$w1" --add-dir "$night" --add-dir "$main/worlds/lab" --add-dir "$out" \
      --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
      --allowedTools "$tools" > "$2" 2>&1
}
playing() { ps -eo args | grep "[f]or try in 1 2 3 4 5 6" | grep -q "$1"; }
past() { [ "$(date +%H%M)" -ge "${until/:/}" ] && [ "$(date +%H%M)" -lt 1200 ]; }

k=0; day=$(date +%Y%m%d)
while [ ! -e "$night/STOP" ] && ! past; do
  k=$((k + 1)); name=night-$day-$k
  echo "[$(date +%H:%M)] round $k"
  git -C "$A" fetch -q origin && git -C "$A" reset -q --hard origin/main && git -C "$A" clean -qfd
  git -C "$B" reset -q --hard && git -C "$B" clean -qfd && git -C "$B" checkout -q --detach origin/main
  rm -rf "$out"; mkdir -p "$out"; leash > "$out.settings.json"
  X=; Y=
  ( cd "$B" && logos "$repo/logos/NIGHTLAB.md" "$night/$name-propose.log" )
  git -C "$B" reset -q --hard HEAD && git -C "$B" clean -qfd
  # A branch by ref alone: Logos's sandbox holds .git/config read-only while it works, so a
  # checkout -B that sets an upstream fails (Nov 6, 2026).
  git -C "$B" branch -f "lab/$name" HEAD
  if [ ! -s "$out/experiment.json" ] || ! jq -e .name "$out/experiment.json" > /dev/null; then
    echo "[$(date +%H:%M)] round $k: no experiment"; printf '\n## %s: no experiment proposed\n' "$name" >> "$night/notes.md"; continue
  fi
  if git -C "$B" diff --name-only origin/main HEAD | grep -qE '^(scripts|logos|worker|\.github)/|^Cargo\.(toml|lock)$|(^|/)build\.rs$'; then
    git -C "$B" reset -q --hard origin/main
    printf '\n## %s: dropped, it touched what Logos may not\n' "$name" >> "$night/notes.md"; continue
  fi
  if ! ( cd "$B" && scripts/gate.sh "$w1" > "$out/gate.txt" 2>&1 ); then
    printf '\n## %s: dropped, the gate failed\n\n```\n%s\n```\n' "$name" "$(tail -8 "$out/gate.txt")" >> "$night/notes.md"; continue
  fi
  # Both start where the newest live session started, with the reports before it (for "new").
  n=$(ls "$w1/backups" | grep -E '^state-[0-9]+\.json$' | sed 's/[^0-9]//g' | sort -n | tail -1)
  src=$out/from; mkdir -p "$src"; cp "$w1/backups/state-$n.json" "$src/state.json"; cp "$w1/sessions.jsonl" "$src/"
  filter=; [ "$(jq -r .filter "$out/experiment.json")" = true ] && [ -s "$out/filter.jq" ] && filter=$out/filter.jq
  ( cd "$A" && scripts/lab.sh "$name-a" "$ticks" "$src" ) > /dev/null
  ( cd "$B" && scripts/lab.sh "$name-b" "$ticks" "$src" $filter ) > /dev/null
  for l in a b; do mkdir -p "$main/worlds/lab/$name-$l/reports"; ls "$w1/reports"/session-*.json | sort -V | tail -20 | xargs -I{} cp {} "$main/worlds/lab/$name-$l/reports/"; done
  sleep 60
  while playing "$name-a" || playing "$name-b"; do sleep 60; done
  ( cd "$A" && ./target/release/hollowmark health "$main/worlds/lab/$name-a" > /dev/null 2>&1 )
  ( cd "$B" && ./target/release/hollowmark health "$main/worlds/lab/$name-b" > /dev/null 2>&1 )
  # Blind: X is the experiment or the control by a coin.
  if [ $((RANDOM % 2)) -eq 0 ]; then X=$main/worlds/lab/$name-a; Y=$main/worlds/lab/$name-b; exp=Y; else X=$main/worlds/lab/$name-b; Y=$main/worlds/lab/$name-a; exp=X; fi
  ( cd "$A" && logos "$repo/logos/NIGHTJUDGE.md" "$night/$name-judge.log" )
  v=$out/verdict.json
  pick=$(jq -r '.more_interesting // "none"' "$v" 2>/dev/null || echo none)
  case $pick in "$exp") result=experiment ;; same|none) result=$pick ;; *) result=control ;; esac
  counts() { jq -c '.interest | del(.signatures)' "$(ls "$1"/reports/session-*.json | sort -V | tail -1)" 2>/dev/null; }
  failed() { jq -r '"\(.failed)/\(.decisions)"' "$(ls "$1"/reports/session-*.json | sort -V | tail -1)" 2>/dev/null; }
  la=$main/worlds/lab/$name-a; lb=$main/worlds/lab/$name-b
  {
    printf '\n## %s (branch lab/%s%s)\n\n' "$(jq -r .name "$out/experiment.json")" "$name" "${filter:+, with a world filter}"
    jq -r '"- Hypothesis: \(.hypothesis)\n- Change: \(.change)\n- Look for: \(.look_for)"' "$out/experiment.json"
    printf -- '- Judged: %s (%s). %s\n' "$result" "$(jq -r .confidence "$v" 2>/dev/null)" "$(jq -r .why "$v" 2>/dev/null)"
    printf -- '- Best moments: %s\n' "$(jq -r '.best | join(" | ")' "$v" 2>/dev/null)"
    printf -- '- Broken: %s\n' "$(jq -r .broken "$v" 2>/dev/null)"
    printf -- '- Interest, control: %s; failed %s\n- Interest, experiment: %s; failed %s\n' "$(counts "$la")" "$(failed "$la")" "$(counts "$lb")" "$(failed "$lb")"
    [ -n "$filter" ] && printf -- '- Filter:\n```jq\n%s\n```\n' "$(cat "$filter")"
  } >> "$night/notes.md"
  if [ "$result" = experiment ] && [ "$(jq -r .confidence "$v")" != low ]; then
    printf -- '- **%s** (branch lab/%s): %s\n' "$(jq -r .name "$out/experiment.json")" "$name" "$(jq -r .why "$v")" >> "$night/findings.md"
  fi
  [ -n "$filter" ] && cp "$filter" "$night/$name.jq"
  echo "[$(date +%H:%M)] round $k: $result"
done
rm -f "$night/STOP"
echo "[$(date +%H:%M)] night lab done"
