#!/usr/bin/env bash
# The wild loop: a test world beside w1, with a Logos that may change anything
# on the `wild` branch, in epochs (build, watch 3 sessions, report). Nothing is
# pushed or published. The first run copies w1 and branches from origin/main.
# Usage: scripts/wild.sh [ticks=96]. Stop after the current step: touch worlds/wild/STOP
# A new season: remove worlds/wild and the wild branch and worktree, run again.
set -uo pipefail
ticks=${1:-96}
repo=$(realpath "$(dirname "$0")/..")
world=$repo/worlds/wild
tree=$(dirname "$repo")/hollowmark-wild
export PATH=$HOME/.cargo/bin:$PATH

if [ ! -d "$tree" ]; then
  git -C "$repo" fetch -q origin
  git -C "$repo" worktree add -q -b wild "$tree" origin/main
fi
if [ ! -e "$world/state.json" ]; then
  mkdir -p "$world/reports" "$world/epochs" "$world/ideas"
  cp "$repo/worlds/w1/state.json" "$repo/worlds/w1/sessions.jsonl" "$world/"
  cp "$repo"/docs/ideas.md "$repo"/docs/roadmap.md "$world/ideas/" 2>/dev/null
  printf '# Journal\n\nCopied from w1 at tick %s. No epoch yet.\n' "$(jq .tick "$world/state.json")" > "$world/journal.md"
fi
cd "$tree"
cargo build --release -q || { echo "wild does not build; stopping"; exit 1; }

fails=0
while [ ! -e "$world/STOP" ]; do
  n=$(tail -1 "$world/sessions.jsonl" | jq .session)
  start=$(tail -1 "$world/sessions.jsonl" | jq .start_tick)
  report=$world/reports/logos-$n.md
  if [ ! -e "$report" ]; then
    before=$(git rev-parse HEAD)
    echo "[$(date +%H:%M)] Logos after session $n"
    sed "s|{WORLD}|$world|g; s|{N}|$n|g; s|{START}|$start|g" "$repo/logos/WILD.md" |
      claude -p --model claude-opus-5-5 --add-dir "$world" \
        --settings "$repo/logos/sandbox.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
        --allowedTools "Read Edit Write Glob Grep Bash" \
        > "$world/logos-$n.log" 2>&1
    [ -s "$report" ] || printf '# Logos after session %s\n\nNo report written.\n' "$n" > "$report"
    # Uncommitted leftovers are not part of the change.
    git reset -q --hard HEAD; git clean -qfd
    if [ "$(git rev-parse HEAD)" != "$before" ] && ! "$repo/scripts/gate.sh" "$world" > "$world/gate.log" 2>&1; then
      printf '\n**Thrown away:** the change failed the gate (see gate.log).\n' >> "$report"
      git reset -q --hard "$before"
    fi
    cargo build --release -q || { echo "wild does not build; stopping"; exit 1; }
  fi
  [ -e "$world/STOP" ] && break

  echo "[$(date +%H:%M)] session $((n + 1))"
  # The world as it was before each session, the last 20 kept: a change that spoils
  # the state (history cannot rebuild it) can be rolled back by copying one in.
  mkdir -p "$world/backups" && cp "$world/state.json" "$world/backups/state-$((n + 1)).json"
  ls -t "$world/backups"/state-*.json | tail -n +21 | xargs -r rm --
  if ./target/release/hollowmark run "$world" --ticks "$ticks" --tier priority >> "$world/run.out" 2> "$world/run.err"; then
    fails=0
  else
    # Logos sees run.err on its next wake and may fix it; twice in a row stops the loop.
    fails=$((fails + 1)); echo "session failed ($fails)"
    [ "$fails" -ge 2 ] && { echo "two failed sessions; stopping"; exit 1; }
    # A crash before the session is recorded: wake Logos again on the same session.
    [ "$(tail -1 "$world/sessions.jsonl" | jq .session)" = "$n" ] && mv "$report" "${report%.md}.crashed.md"
  fi
done
rm -f "$world/STOP"
