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
[ ! -e "$world/MODEL_PAUSED" ] || { cat "$world/MODEL_PAUSED"; echo "model access paused; remove MODEL_PAUSED after restoring access"; exit 1; }

git -C "$repo" fetch -q origin
[ -d "$tree" ] || git -C "$repo" worktree add -q --detach "$tree" origin/main
cd "$tree"

# A rebase left half-done by a conflict would block every later pull.
fresh() { git rebase --abort 2>/dev/null; git fetch -q origin && git reset -q --hard origin/main && git clean -qfd; }
# Logos reads the world and writes only to $out; the loop applies what it hands back.
out=$tree.out
leash() {
  jq --arg w "$world" '.sandbox.filesystem.denyWrite += [$w] | .permissions.deny += ["Edit(/" + $w + "/**)"]' logos/sandbox.json
}
# A line in the world's log, shown on the site: logos_wake lights "Logos coding".
note() {
  jq -nc --argjson t "$(jq .tick "$world/state.json")" --arg k "$1" --arg x "$2" '{tick: $t, kind: $k, text: $x}' >> "$world/events.jsonl"
  ./target/release/hollowmark site push "$world" > /dev/null 2>&1 || echo "mirror push failed"
}

while [ ! -e "$world/STOP" ]; do
  fresh || { echo "cannot reset to origin/main; stopping"; exit 1; }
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
    rm -rf "$out"; mkdir -p "$out"
    leash > "$out.settings.json"
    sed "s|{WORLD}|$world|g; s|{OUT}|$out|g; s|{N}|$n|g; s|{START}|$start|g" logos/PROMPT.md |
      claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$out" \
        --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
        --allowedTools "Read Edit Write Glob Grep Bash(cargo:*) Bash(git status:*) Bash(git diff:*) Bash(git log:*) Bash(git show:*) Bash(git add:*) Bash(git commit:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*) Bash(./target/release/hollowmark event:*) Bash(./target/release/hollowmark region:*) Bash(scripts/gate.sh:*)" \
        > "$world/logos-$n.log" 2>&1
    if [ -s "$out/report.md" ]; then cp "$out/report.md" "$report"; else printf '# Logos after session %s\n\nNo report written.\n' "$n" > "$report"; fi
    # Only what Logos committed counts; anything it left uncommitted is dropped before the gate runs.
    git reset -q --hard HEAD && git clean -qfd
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
    fresh || { echo "cannot reset to origin/main; stopping"; exit 1; }
    scripts/gate.sh "$world" || { echo "origin/main fails the gate; stopping"; exit 1; }
    # The event and regions Logos handed back, applied with the code now live.
    if [ -s "$out/event.json" ]; then
      if r=$(./target/release/hollowmark event "$world" "$(cat "$out/event.json")" 2>&1); then printf '\n**Event set off:** %s\n' "$r" >> "$report"
      else printf '\n**Event failed:** %s\n' "$r" >> "$report"; fi
    fi
    for f in "$out"/region-*.json; do
      [ -e "$f" ] || continue
      code=$(basename "$f" .json); code=${code#region-}
      if r=$(./target/release/hollowmark region "$world" "$code" "$(cat "$f")" 2>&1); then printf '\n**Region built:** %s\n' "$r" >> "$report"
      else printf '\n**Region %s failed:** %s\n' "$code" "$r" >> "$report"; fi
    done
    note logos "$done_note"
  fi
  [ -e "$world/STOP" ] && break

  echo "[$(date +%H:%M)] session $((n + 1))"
  # The world as it was before each session, the last 20 kept: a change that spoils
  # the state (history cannot rebuild it) can be rolled back by copying one in.
  mkdir -p "$world/backups" && cp "$world/state.json" "$world/backups/state-$((n + 1)).json"
  ls -t "$world/backups"/state-*.json | tail -n +21 | xargs -r rm --
  # Model access failures pause play until access is restored. Other crashes
  # are retried after Logos has had a chance to look at them.
  if ! ./target/release/hollowmark run "$world" --ticks "$ticks" --publish; then
    if [ -e "$world/MODEL_PAUSED" ]; then
      echo "[$(date +%H:%M)] model access failed; world paused at its last saved tick (see MODEL_PAUSED)"
      exit 1
    fi
    echo "[$(date +%H:%M)] session failed; trying again in 15 min"
    sleep 900
    continue
  fi
  # The chronicler (a slow model) writes the player groups' chapters beside the next round; it never holds play up.
  ( ./target/release/hollowmark chronicle "$world" --publish >> "$world/chronicle.log" 2>&1 & )
done
rm -f "$world/STOP"
