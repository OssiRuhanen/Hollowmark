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

# A rebase left half-done by a conflict would block every later pull.
fresh() { git rebase --abort 2>/dev/null; git fetch -q origin && git reset -q --hard origin/main && git clean -qfd; }
# A line in the world's log, shown on the site: logos_wake lights "Logos coding".
note() {
  jq -nc --argjson t "$(jq .tick "$world/state.json")" --arg k "$1" --arg x "$2" '{tick: $t, kind: $k, text: $x}' >> "$world/events.jsonl"
  ./target/release/hollowmark site push "$world" > /dev/null 2>&1 || echo "mirror push failed"
}

while [ ! -e "$world/STOP" ]; do
  fresh
  scripts/gate.sh "$world" || { echo "origin/main fails the gate; stopping"; exit 1; }

  n=$(tail -1 "$world/sessions.jsonl" | jq .session)
  start=$(tail -1 "$world/sessions.jsonl" | jq .start_tick)
  report=$world/reports/logos-$n.md
  # The sandbox needs bubblewrap and socat; without it Logos does not wake.
  if [ ! -e "$report" ] && ! command -v socat > /dev/null; then
    printf '# Logos after session %s\n\nLogos slept: its sandbox needs socat (sudo apt-get install socat).\n' "$n" > "$report"
  fi
  if [ ! -e "$report" ]; then
    before=$(git rev-parse HEAD)
    echo "[$(date +%H:%M)] Logos after session $n"
    note logos_wake "Logos wakes to look at session $n."
    sed "s|{WORLD}|$world|g; s|{N}|$n|g; s|{START}|$start|g" logos/PROMPT.md |
      claude -p --model claude-opus-5-5 --add-dir "$world" \
        --settings logos/sandbox.json --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
        --allowedTools "Read Edit Write Glob Grep Bash(cargo:*) Bash(git status:*) Bash(git diff:*) Bash(git log:*) Bash(git show:*) Bash(git add:*) Bash(git commit:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*) Bash(./target/release/hollowmark event:*) Bash(./target/release/hollowmark region:*) Bash(./target/release/hollowmark health:*) Bash(scripts/gate.sh:*)" \
        > "$world/logos-$n.log" 2>&1
    [ -s "$report" ] || printf '# Logos after session %s\n\nNo report written.\n' "$n" > "$report"
    done_note="Logos looked at session $n and left the world as it was."
    # Logos may not touch its own leash: the loop, its prompt and sandbox, the mirror.
    if git diff --name-only "$before" HEAD | grep -qE '^(scripts|logos|worker|\.github)/'; then
      printf '\n**Not applied:** the change touched scripts/, logos/, worker/ or .github/.\n' >> "$report"
      git reset -q --hard "$before"
    fi
    if [ "$(git rev-parse HEAD)" != "$before" ]; then
      # main may have moved while Logos worked: rebase onto it once.
      if git pull -q --rebase origin main && scripts/gate.sh "$world" && git push -q origin HEAD:main; then
        printf '\n**Live:** %s\n' "$(git log --oneline -1)" >> "$report"
        done_note="Logos changed the world: $(git log -1 --format=%s | sed 's/^Logos: //')"
      else
        printf '\n**Not applied:** the change failed the gate or could not be pushed.\n' >> "$report"
      fi
    fi
    note logos "$done_note"
    fresh
    scripts/gate.sh "$world" || { echo "origin/main fails the gate; stopping"; exit 1; }
  fi
  [ -e "$world/STOP" ] && break

  echo "[$(date +%H:%M)] session $((n + 1))"
  ./target/release/hollowmark run "$world" --ticks "$ticks" --tier priority --publish || { echo "session failed; stopping"; exit 1; }
  # The chronicler (a slow model) writes the player groups' chapters beside the next round; it never holds play up.
  ( ./target/release/hollowmark chronicle "$world" --publish >> "$world/chronicle.log" 2>&1 & )
done
rm -f "$world/STOP"
