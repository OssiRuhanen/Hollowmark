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

# One loop per world: systemd starts it at boot and after a failure, and one started by hand
# beside it would play the same world twice.
exec 9> "$world/.cycle.lock"
flock -n 9 || { echo "[$(date +%H:%M)] another loop plays $world"; exit 1; }

git -C "$repo" fetch -q origin
[ -d "$tree" ] || git -C "$repo" worktree add -q --detach "$tree" origin/main
cd "$tree"

# A rebase left half-done by a conflict would block every later pull.
fresh() { git rebase --abort 2>/dev/null; git fetch -q origin && git reset -q --hard origin/main && git clean -qfd; }
# A network blip (github.com not resolving, Nov 7: the world stood 15 hours) waits, it does not stop the loop.
reset_main() { until fresh; do echo "[$(date +%H:%M)] cannot reset to origin/main; trying again in 5 min"; sleep 300; done; }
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
tools="Read Edit Write Glob Grep Bash(cargo:*) Bash(git status:*) Bash(git diff:*) Bash(git log:*) Bash(git show:*) Bash(git add:*) Bash(git commit:*) Bash(git revert:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*) Bash(./target/release/hollowmark event:*) Bash(./target/release/hollowmark region:*) Bash(scripts/gate.sh:*)"
# What Logos may not touch: the loop, its prompts and sandbox, the mirror; nor what cargo runs
# outside the sandbox at build time (a crate, a build script).
leashed() { git diff --name-only "$1" HEAD | grep -qE '^(scripts|logos|worker|\.github)/|^Cargo\.(toml|lock)$|(^|/)build\.rs$'; }

# The world stopped (Nov 6, 2026: a content fold left a good no content knows, every session
# panicked, and the loop stood 5 hours until someone looked): Logos wakes to mend it, once for
# each failure on each commit. It mends the code and, on a copy, the state; the loop pushes the
# code and puts the copy in place (backed up) only when the gate passes on both.
repair() {
  # Its own folder: mending once wiped what the last wake had handed back and not yet applied.
  local failure=$1 sig before ts=$(date +%Y%m%d-%H%M) rep out=$tree.mend
  sig="$(git rev-parse HEAD) $({ grep -m1 'panicked at' "$failure" || grep -m1 -E '^error|FAILED|failed' "$failure"; })"
  [ "$sig" = "$(cat "$tree.repaired" 2>/dev/null)" ] && return 1
  echo "$sig" > "$tree.repaired"
  rep=$world/reports/repair-$ts.md
  echo "[$(date +%H:%M)] Logos mends the world"
  note logos_wake "Logos wakes: the world has stopped, and it looks for why."
  before=$(git rev-parse HEAD)
  rm -rf "$out"; mkdir -p "$out"
  cp "$world/state.json" "$out/"; tail -c 20000 "$failure" > "$out/failure.txt"
  mkdir "$out/try"; cp "$world/state.json" "$out/try/"; touch "$out/try/events.jsonl"
  leash > "$out.settings.json"
  sed "s|{WORLD}|$world|g; s|{OUT}|$out|g" logos/REPAIR.md |
    timeout 2h claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$out" \
      --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
      --allowedTools "$tools Bash(./target/release/hollowmark run $out/try:*) Bash(timeout 60 ./target/release/hollowmark run $out/try:*)" > "$world/repair-$ts.log" 2>&1
  if [ -s "$out/report.md" ]; then cp "$out/report.md" "$rep"; else printf '# Logos mending\n\nNo report written.\n' > "$rep"; fi
  git reset -q --hard HEAD && git clean -qfd
  if leashed "$before"; then
    printf '\n**Not applied:** the change touched what Logos may not.\n' >> "$rep"
    git reset -q --hard "$before"
  fi
  rm -rf "$out/try"
  if ! scripts/gate.sh "$out"; then
    printf '\n**Not applied:** the gate still fails.\n' >> "$rep"; note logos "Logos could not mend the world; it rests until someone does."; return 1
  fi
  if [ "$(git rev-parse HEAD)" != "$before" ] && ! { git pull -q --rebase origin main && scripts/gate.sh "$out" && git push -q origin HEAD:main; }; then
    printf '\n**Not applied:** the change could not be pushed.\n' >> "$rep"; return 1
  fi
  if ! cmp -s "$out/state.json" "$world/state.json"; then
    cp "$world/state.json" "$world/backups/state-before-repair-$ts.json"
    cp "$out/state.json" "$world/state.json"
    printf '\n**State mended;** the old one is backups/state-before-repair-%s.json.\n' "$ts" >> "$rep"
  fi
  printf '\n**Live:** %s\n' "$(git log --oneline -1)" >> "$rep"
  note logos "Logos mended the world: $(git log -1 --format=%s)"
}

# The gate on origin/main, else one mending and the gate again.
sound() {
  local log=$tree.gate.out
  scripts/gate.sh "$world" > "$log" 2>&1 && { cat "$log"; return 0; }
  cat "$log"
  repair "$log" && fresh && scripts/gate.sh "$world"
}
# Unsound: the world rests and the loop looks again later (a fix pushed by hand is picked up).
rest() {
  echo "[$(date +%H:%M)] origin/main fails the gate; resting 30 min"
  [ "$(tail -1 "$world/events.jsonl" | jq -r .kind)" = world_rest ] || note world_rest "The world rests while Logos mends it."
  sleep 1800
}

while [ ! -e "$world/STOP" ]; do
  reset_main
  sound || { rest; continue; }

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
      timeout 2h claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$out" \
        --settings "$out.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
        --allowedTools "$tools" \
        > "$world/logos-$n.log" 2>&1
    # Ideas Logos hands to the trial loop (scripts/trial.sh).
    mkdir -p "$world/trials/queue"; for f in "$out"/trial-*.md; do [ -e "$f" ] && cp "$f" "$world/trials/queue/logos-$n-$(basename "$f")"; done
    # The game master's notebook of story arcs, read back at its next wake (logos/PROMPT.md).
    if [ -s "$out/arcs.md" ]; then mkdir -p "$world/gm"; cp "$out/arcs.md" "$world/gm/arcs.md"; cp "$out/arcs.md" "$world/gm/arcs-$n.md"; fi
    if [ -s "$out/report.md" ]; then cp "$out/report.md" "$report"; else printf '# Logos after session %s\n\nNo report written.\n' "$n" > "$report"; fi
    # Only what Logos committed counts; anything it left uncommitted is dropped before the gate runs.
    git reset -q --hard HEAD && git clean -qfd
    done_note="Logos looked at session $n and left the world as it was."
    if leashed "$before"; then
      printf '\n**Not applied:** the change touched scripts/, logos/, worker/, .github/, Cargo.toml, Cargo.lock or a build.rs.\n' >> "$report"
      git reset -q --hard "$before"
    fi
    if [ "$(git rev-parse HEAD)" != "$before" ]; then
      # main may have moved while Logos worked: rebase onto it once.
      if git pull -q --rebase origin main && scripts/gate.sh "$world" && git push -q origin HEAD:main; then
        printf '\n**Live:** %s\n' "$(git log --oneline -1)" >> "$report"
        # The characters' ideas this change made real, for their cards: [{"who": id, "text": what, "made": [content ids]}].
        jq -c --slurpfile s "$world/state.json" --argjson t "$(jq .tick "$world/state.json")" '.[]? | select(.who as $w | $s[0].characters | has($w))
          | {tick: $t, kind: "idea_built", actors: [.who], text: .text} + if .made then {data: {made: .made}} else {} end' "$out/ideas.json" 2>/dev/null >> "$world/events.jsonl"
        done_note="Logos changed the world: $(git log -1 --format=%s | sed -E 's/^Logos: //; s/[.;] *[^.;]*wiki[^.;]*says? so[^.;]*\.?$//I')"
      else
        printf '\n**Not applied:** the change failed the gate or could not be pushed.\n' >> "$report"
      fi
    fi
    # What Logos handed back waits in $out/applying until the code now live is sound (a hung run, at
    # most 2h, lit "Logos coding" for good; a gate failing here once lost the event and the closing note).
    printf '%s\n%s\n' "$report" "$done_note" > "$out/applying"
    reset_main
    sound || { rest; continue; }
  fi
  if [ -e "$out/applying" ]; then
    report=$(sed -n 1p "$out/applying"); done_note=$(sed -n 2p "$out/applying")
    for f in "$out"/event.json "$out"/event-2.json "$out"/event-3.json; do
      [ -s "$f" ] || continue
      if r=$(./target/release/hollowmark event "$world" "$(cat "$f")" 2>&1); then printf '\n**Event set off:** %s\n' "$r" >> "$report"
      else printf '\n**Event failed:** %s\n' "$r" >> "$report"; fi
    done
    for f in "$out"/region-*.json; do
      [ -e "$f" ] || continue
      code=$(basename "$f" .json); code=${code#region-}
      if r=$(./target/release/hollowmark region "$world" "$code" "$(cat "$f")" 2>&1); then printf '\n**Region built:** %s\n' "$r" >> "$report"
      # The report is public: the invite code stays out of it.
      else printf '\n**A region request failed:** %s\n' "${r//$code/<code>}" >> "$report"; fi
    done
    note logos "$done_note"
    rm -f "$out/applying"
  fi
  [ -e "$world/STOP" ] && break
  # Characters' own talk adapters learn between 02 and 08, once a night, while the world waits
  # (scripts/ft/persona_night.sh; only with a cohort in <world>/persona/cohort).
  if [ -s "$world/persona/cohort" ] && [ "$(date +%-H)" -ge 2 ] && [ "$(date +%-H)" -lt 8 ] && [ ! -e "$world/persona/night-$(date +%F)" ]; then
    touch "$world/persona/night-$(date +%F)"
    echo "[$(date +%H:%M)] characters learn by night"
    scripts/ft/persona_night.sh "$world" || echo "[$(date +%H:%M)] the night's learning failed: $world/persona/night.log"
  fi

  echo "[$(date +%H:%M)] session $((n + 1))"
  # The world as it was before each session, the last 20 kept: a change that spoils
  # the state (history cannot rebuild it) can be rolled back by copying one in.
  mkdir -p "$world/backups" && cp "$world/state.json" "$world/backups/state-$((n + 1)).json"
  ls -t "$world/backups"/state-*.json | tail -n +21 | xargs -r rm --
  # Startup checks model access before changing the world. Failed runs keep the
  # last saved tick and are retried automatically, including after quota resets.
  # Extra run flags from the world, read each session (e.g. a second day model for some
  # characters: --day-model-b api:claude-haiku-5-5 --b-share 0.08).
  extra=$(cat "$world/run-args" 2>/dev/null || true)
  # Kept per session, so a shadow replays a session with its own models (scripts/shadow.sh).
  jq -nc --argjson s $((n + 1)) --arg a "$extra" '{session: $s, args: $a}' >> "$world/run-args.jsonl"
  case "$extra" in *local:*) setsid scripts/ft/watch.sh > /dev/null 2>&1 < /dev/null & ;; esac
  # shellcheck disable=SC2086
  ./target/release/hollowmark run "$world" --ticks "$ticks" --publish $extra 2> >(tee "$tree.run.err" >&2) &
  pid=$!
  # A hang is aborted and mended like a panic (Nov 17 2026: a skill fade that never ended held w1
  # still for 12 hours and nothing woke). Waiting on the models costs the engine no CPU and a tick's
  # own work milliseconds, so 10 minutes in a row on a whole core is an endless loop; and 2 hours
  # with no line at all is stuck past every model timeout.
  ( busy=0; hz=$(getconf CLK_TCK); cpu() { awk '{print $14 + $15}' "/proc/$pid/stat" 2> /dev/null || echo 0; }; last=$(cpu)
    while sleep 60 && kill -0 $pid 2> /dev/null; do
      now=$(cpu); if [ $((now - last)) -ge $((hz * 50)) ]; then busy=$((busy + 1)); else busy=0; fi; last=$now
      if [ $busy -ge 10 ]; then why="10 min on a whole core"
      elif [ -n "$(find "$tree.run.err" -mmin +120)" ]; then why="2 h without a line"
      else continue; fi
      echo "error: the world hung ($why) after: $(grep 'tick done' "$tree.run.err" | tail -1)" >> "$tree.run.err"
      kill -ABRT $pid; break
    done ) &
  wait $pid
  rc=$?
  if [ $rc -ne 0 ]; then
    # A panic (101, or an abort past 128) is a bug: Logos mends it; else the models are out of reach.
    why="The world rests: the minds of its folk are out of reach. It plays on when they return."
    if [ $rc -eq 101 ] || [ $rc -gt 128 ]; then
      repair "$tree.run.err" && continue
      # Mending already tried on this commit: said as the models being away, it hid a fault for hours.
      why="The world rests on a fault Logos could not mend; it plays on when someone does."
    fi
    echo "[$(date +%H:%M)] session failed; trying again in 15 min"
    # Once, not every 15 min: the site shows the world resting until play goes on.
    [ "$(tail -1 "$world/events.jsonl" | jq -r .kind)" = world_rest ] || note world_rest "$why"
    sleep 900
    continue
  fi
done
rm -f "$world/STOP"
