#!/usr/bin/env bash
# A shadow trial: a change played against the live world's own future. For each of the last
# N sessions w1 has finished, its snapshot (backups/state-K.json, taken before session K) is
# played again with the code that was live then plus the change, hearing the players' mail
# w1 heard at the same hours; the live session K is the control, and each shadow is
# compared with it (scripts/shadow_compare.py) and with how much sessions differ anyway.
# Usage: scripts/shadow.sh <name> [sessions=3] [change=HEAD]
#   change: a commit or branch; its diff from where it left origin/main is the change.
#   "none" plays the snapshots with the code that was live then, for how far a shadow
#   strays from w1 by chance alone.
# Results: worlds/lab/shadow/<name>/compare.md (the dashboard lists them).
# SHADOW_MAX (default 2) shadows play at once beside w1 (one alongside w1 left vLLM 32% idle, Nov 15 2026).
set -euo pipefail
main=$(dirname "$(realpath "$(git rev-parse --git-common-dir)")")
w1=$main/worlds/w1
here=$(dirname "$(realpath "$0")")
if [ "${1:-}" = --play ]; then   # one shadow: <out> <session> <ticks> <tree>
  s=$2/s-$3; end=$(( $(jq -r "select(.session == $3) | .start_tick" "$w1/sessions.jsonl") + $4 ))
  cd "$5"
  for try in 1 2 3; do
    t=$(jq .tick "$s/state.json"); [ "$t" -ge "$end" ] && exit 0
    # shellcheck disable=SC2046
    "$s/hollowmark" run "$s" --ticks $(( end - t )) $(cat "$w1/run-args" 2>/dev/null) >> "$s/run.out" 2>> "$s/run.err" && exit 0
    echo "[shadow] run failed; trying again in 5 min" >> "$s/run.err"; sleep 300
  done
  exit 1
fi
if [ "${1:-}" = --all ]; then    # all of a trial's shadows, then the comparison
  out=$2
  # SHADOW_PROBE (event kinds): the newest session plays first, alone; if none of the kinds
  # happens in it, the rest are not played (8 of 18 trials turned down Nov 17-19 2026 were
  # simply not used, which one session shows). The wall time is the same when it passes.
  rest=$out/runs
  if [ -n "${SHADOW_PROBE:-}" ]; then
    tail -1 "$out/runs" | xargs -L 1 "$here/shadow.sh" --play "$out" || true
    k=$(tail -1 "$out/runs" | cut -d' ' -f1)
    used=$(jq -c --arg ks "$SHADOW_PROBE" 'select(.kind as $k | $ks | split(" ") | index($k))' "$out/s-$k/events.jsonl" 2>/dev/null | wc -l)
    if [ "$used" -eq 0 ]; then
      echo "no $SHADOW_PROBE in the first shadow (session $k)" > "$out/stopped"
      while read -r _ _ tree; do git -C "$main" worktree remove --force "$tree"; done < "$out/runs"
      rm -f "$out"/s-*/hollowmark; exit 0
    fi
    rest=$out/runs.rest; head -n -1 "$out/runs" > "$rest"
  fi
  xargs -P "${SHADOW_MAX:-2}" -L 1 "$here/shadow.sh" --play "$out" < "$rest" || true
  python3 "$here/shadow_compare.py" "$out" "$w1" > "$out/compare.md"
  while read -r _ _ tree; do git -C "$main" worktree remove --force "$tree"; done < "$out/runs"
  rm -f "$out"/s-*/hollowmark
  exit 0
fi
name=$1; n=${2:-3}; change=${3:-HEAD}
out=$main/worlds/lab/shadow/$name
code=$(dirname "$main")/hollowmark-shadow
[ -e "$out" ] && { echo "shadow $name exists: $out" >&2; exit 1; }
mkdir -p "$out" "$code"
export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR=$code/target
git -C "$main" fetch -q origin
if [ "$change" = none ]; then : > "$out/change.diff"; what="none (the code live then)"
else
  rev=$(git rev-parse "$change")
  git diff "$(git merge-base origin/main "$change")" "$change" > "$out/change.diff"
  what="$(git log -1 --format='%h %s' "$change" | cut -c1-100)"
fi
echo "change: $what" > "$out/about.txt"

# The last n sessions with both a snapshot and a finished report.
sessions=$(for f in "$w1"/backups/state-*.json; do k=${f##*state-}; k=${k%.json}
  if [ -e "$w1/reports/session-$k.json" ]; then echo "$k"; fi; done | sort -n | tail -n "$n")
[ -n "$sessions" ] || { echo "no snapshots with finished sessions" >&2; exit 1; }

# The mailbox as the host's D1 holds it, for sessions before mail-log.jsonl was kept.
d1() { (cd "$main/worker" && npx wrangler d1 execute hollowmark --local --persist-to ~/hollowmark-host/state --json --command "$1" 2>/dev/null) | jq -c '.[0].results[]'; }

for k in $sessions; do
  s=$out/s-$k; mkdir -p "$s/reports"
  snap=$w1/backups/state-$k.json
  t0=$(stat -c %Y "$snap"); t1=$(stat -c %Y "$w1/reports/session-$k.json")
  start=$(jq -r "select(.session == $k) | .start_tick" "$w1/sessions.jsonl")
  next=$(jq -r "select(.session == $((k + 1))) | .start_tick" "$w1/sessions.jsonl")
  ticks=$(( ${next:-$((start + 96))} - start ))
  cp "$snap" "$s/state.json"; : > "$s/events.jsonl"
  jq -c "select(.session < $k)" "$w1/sessions.jsonl" > "$s/sessions.jsonl"
  for j in $(seq $((k - 20)) $((k - 1))); do cp "$w1/reports/session-$j.json" "$s/reports/" 2>/dev/null || true; done
  cp "$w1/reports/content-seen.json" "$s/reports/" 2>/dev/null || true
  # The players' mail session k heard: logged with its hour since mail-log.jsonl, else from D1
  # by id (the snapshots' mailbox_seen), its hour by when it was sent within the session.
  seen=$(jq .mailbox_seen "$snap")
  upto=$(jq .mailbox_seen "$w1/backups/state-$((k + 1)).json" 2>/dev/null || echo 999999999)
  if [ -e "$w1/mail-log.jsonl" ] && [ "$(head -1 "$w1/mail-log.jsonl" | jq .tick)" -le "$start" ]; then
    jq -c "select(.tick > $start and .tick <= $((start + ticks)))" "$w1/mail-log.jsonl" > "$s/replay-mail.jsonl"
  else
    d1 "SELECT m.kind, m.target AS \"to\", m.text, m.created, g.body FROM messages m LEFT JOIN groups g ON g.code = m.code WHERE m.id > $seen AND m.id <= $upto ORDER BY m.id" |
      jq -c --argjson s "$start" --argjson n "$ticks" --argjson t0 "$t0" --argjson t1 "$t1" \
        '{tick: ([[($s + 1 + (((.created - $t0) * $n / ([$t1 - $t0, 1] | max)) | floor)), $s + 1] | max, $s + $n] | min),
          kind, to, text, group: ((.body // "{}") | fromjson | .name // "A player")}' > "$s/replay-mail.jsonl"
  fi
  # The code live when session k began, with the change laid on it.
  base=$(git -C "$main" rev-list -1 --before="@$t0" origin/main)
  tree=$code/$name-$k
  git -C "$main" worktree add -q --detach "$tree" "$base"
  if [ -s "$out/change.diff" ] && ! git -C "$tree" apply --3way "$out/change.diff" 2> "$s/apply.err"; then
    # The change does not lay on the code of then: played as the change itself (the main it was
    # made on, with it). Reset first: a failed --3way leaves an unmerged index checkout refuses
    # (every such trial went unjudged, Nov 16-17 2026).
    git -C "$tree" reset -q --hard && git -C "$tree" checkout -q --detach "$rev"
    base="$rev (the change would not lay on the code of then)"
  fi
  (cd "$tree" && cargo build --release -q) && cp "$CARGO_TARGET_DIR/release/hollowmark" "$s/hollowmark"
  echo "session $k: ticks $start+$ticks, $(wc -l < "$s/replay-mail.jsonl") mail, base $base" >> "$out/about.txt"
  echo "$k $ticks $tree" >> "$out/runs"
done
cat "$out/about.txt"

# Play them, SHADOW_MAX at a time, then compare and clear the trees away.
# SHADOW_WAIT=1 plays them here and returns when the comparison is written (scripts/trial.sh).
if [ -n "${SHADOW_WAIT:-}" ]; then "$here/shadow.sh" --all "$out" > "$out/driver.log" 2>&1; cat "$out/compare.md" "$out/stopped" 2>/dev/null; exit 0; fi
setsid nohup "$here/shadow.sh" --all "$out" > "$out/driver.log" 2>&1 < /dev/null &
echo "shadow $name playing (pid $!): tail $out/s-*/run.err; results in $out/compare.md"
