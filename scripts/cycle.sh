#!/usr/bin/env bash
# The play loop: Logos looks at the last session and makes at most one change,
# the change is pushed, the world plays the next session, repeat. Runs from its
# own worktree, reset to origin/main each round.
# Usage: scripts/cycle.sh <world dir> [ticks]. Stop after the current step: touch <world>/STOP
set -uo pipefail
world=$(realpath "$1"); ticks=${2:-96}
repo=$(realpath "$(dirname "$0")/..")
tree=${LOGOS_TREE:-$(dirname "$repo")/hollowmark-logos}
export PATH=$HOME/.cargo/bin:$PATH

git -C "$repo" fetch -q origin
[ -d "$tree" ] || git -C "$repo" worktree add -q --detach "$tree" origin/main
cd "$tree"

fresh() { git fetch -q origin && git reset -q --hard origin/main && git clean -qfd; }

while [ ! -e "$world/STOP" ]; do
  fresh
  scripts/gate.sh "$world" || { echo "origin/main fails the gate; stopping"; exit 1; }

  n=$(tail -1 "$world/sessions.jsonl" | jq .session)
  start=$(tail -1 "$world/sessions.jsonl" | jq .start_tick)
  report=$world/reports/logos-$n.md
  if [ ! -e "$report" ]; then
    before=$(git rev-parse HEAD)
    echo "[$(date +%H:%M)] Logos after session $n"
    sed "s|{WORLD}|$world|g; s|{N}|$n|g; s|{START}|$start|g" logos/PROMPT.md |
      claude -p --model claude-opus-5-5 --add-dir "$world" \
        --allowedTools "Read Edit Write Glob Grep Bash(cargo:*) Bash(git:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark:*) Bash(scripts/gate.sh:*)" \
        > "$world/logos-$n.log" 2>&1
    [ -s "$report" ] || printf '# Logos after session %s\n\nNo report written.\n' "$n" > "$report"
    if [ "$(git rev-parse HEAD)" != "$before" ]; then
      if scripts/gate.sh "$world" && git push -q origin HEAD:main; then
        printf '\n**Live:** %s\n' "$(git log --oneline -1)" >> "$report"
      else
        printf '\n**Not applied:** the change failed the gate or could not be pushed.\n' >> "$report"
      fi
    fi
    # Sessions push reports only at their end; show this one on the site now.
    ./target/release/hollowmark site sync "$world" > /dev/null 2>&1 || echo "mirror sync failed"
    fresh
    scripts/gate.sh "$world" || { echo "origin/main fails the gate; stopping"; exit 1; }
  fi
  [ -e "$world/STOP" ] && break

  echo "[$(date +%H:%M)] session $((n + 1))"
  ./target/release/hollowmark run "$world" --ticks "$ticks" --publish || { echo "session failed; stopping"; exit 1; }
done
rm -f "$world/STOP"
