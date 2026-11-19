#!/usr/bin/env bash
# The trial loop: ideas from anywhere (Logos, the daily review, players through Logos, Ossi on the
# dashboard) wait in <world>/trials/queue/*.md. One at a time, Opus builds the idea in its own
# worktree (logos/TRIAL.md), the change is played from w1's last snapshots against what w1 really
# did (scripts/shadow.sh), Opus judges the shadows' stories beside the live ones
# (logos/TRIAL_JUDGE.md), and a change that works goes live on its own (the user, Nov 15 2026:
# "saa viedä"; try boldly, mend what goes wrong). A trial live 5 sessions whose guardrails
# clearly fall is reverted here; Logos may revert any by reading trials/live.jsonl.
# Usage: scripts/trial.sh <world dir>   (the hollowmark-trials user service). Stop: touch <world>/trials/STOP
set -uo pipefail
world=$(realpath "$1")
repo=$(realpath "$(dirname "$0")/..")
main=$(dirname "$(realpath "$(git -C "$repo" rev-parse --git-common-dir)")")
tree=$(dirname "$main")/hollowmark-trial
T=$world/trials
export PATH=$HOME/.cargo/bin:$HOME/.local/bin:$PATH
mkdir -p "$T/queue" "$T/runs"
git -C "$main" fetch -q origin
[ -d "$tree" ] || git -C "$main" worktree add -q --detach "$tree" origin/main
cd "$tree"
fresh() { git rebase --abort 2>/dev/null; git fetch -q origin && git reset -q --hard origin/main && git clean -qfd; }
leashed() { git diff --name-only "$1" HEAD | grep -qE '^(scripts|logos|worker|\.github)/|^Cargo\.(toml|lock)$|(^|/)build\.rs$'; }
say() { echo "[$(date '+%F %H:%M')] $*"; }
session() { tail -1 "$world/sessions.jsonl" | jq .session; }
# Settings for an Opus run: Logos's sandbox, the world read only. The main checkout is kept from its
# edits but not from the sandbox's writes: the trial tree's git lives in its .git (the first trial,
# Nov 15 2026, built its change and could not commit it).
settings() { jq --arg w "$world" --arg m "$main" '.sandbox.filesystem.denyWrite += [$w] | .permissions.deny += ["Edit(/" + $w + "/**)", "Edit(/" + $m + "/src/**)", "Edit(/" + $m + "/content/**)", "Edit(/" + $m + "/scripts/**)"]' logos/sandbox.json; }
opus() { # <prompt file> <out dir> <tools> [extra dirs...]
  local p=$1 o=$2 tools=$3; shift 3
  local dirs=(); for d in "$@"; do dirs+=(--add-dir "$d"); done
  settings > "$o.settings.json"
  timeout 2h claude -p --model claude-opus-5-5 --add-dir "$world" --add-dir "$o" "${dirs[@]}" \
    --settings "$o.settings.json" --permission-mode dontAsk --disallowedTools "WebFetch WebSearch" \
    --allowedTools "$tools" < "$p" > "$o/opus.log" 2>&1
  rm -f "$o.settings.json"
}
record() { jq -nc --arg id "$1" --arg st "$2" --arg why "$3" --arg c "${4:-}" --argjson s "$(session)" --argjson t "$(date +%s)" \
  '{id: $id, status: $st, why: $why, commit: $c, session: $s, at: $t}' >> "$T/log.jsonl"; }

# A guardrail clearly fallen in the 5 sessions since a trial went live, against the 20 before:
# failed or productive past 3 spreads of chance; then the trial is reverted.
fallen() { python3 - "$world" "$1" <<'EOF'
import json, statistics, sys
w, s = sys.argv[1], int(sys.argv[2])
def m(k):
    try: r = json.load(open(f"{w}/reports/session-{k}.json"))
    except Exception: return None
    d = r.get("decisions") or 1
    return {"failed": 100 * r["failed"] / d, "productive": 100 * r["productive"] / d}
before = [x for x in map(m, range(s - 20, s)) if x]; after = [x for x in map(m, range(s, s + 5)) if x]
if len(after) < 5 or len(before) < 10: sys.exit(1)
out, seen = [], []
for k, bad in (("failed", 1), ("productive", -1)):
    b = [x[k] for x in before]; a = statistics.mean(x[k] for x in after)
    sd = statistics.pstdev(b) / 5 ** .5 or 1
    line = f"{k} {statistics.mean(b):.1f}% -> {a:.1f}%"; seen.append(line)
    if bad * (a - statistics.mean(b)) / sd > 3: out.append(line)
print("; ".join(out or seen)); sys.exit(0 if out else 2)
EOF
}
# Changes made by hand in sessions with Ossi (not trials, not Logos) are watched the same way, so
# the daily review can tell how each went (the user, Nov 15 2026: he kept asking how yesterday's
# changes went). One that falls is not reverted here: the daily review names it, Logos may revert.
enlist() {
  git -C "$main" fetch -q origin
  local head; head=$(git -C "$main" rev-parse origin/main)
  [ -e "$T/seen" ] || { echo "$head" > "$T/seen"; return 0; }
  git -C "$main" log --reverse --no-merges --format='%h%x09%s' "$(cat "$T/seen")..$head" -- src content |
    grep -vP '\t(Trial: |Revert trial |Logos)' | while IFS=$'\t' read -r c s; do
      jq -nc --arg id "hand-$c" --arg c "$c" --arg title "${s:0:200}" --argjson s "$(( $(session) + 1 ))" \
        '{id: $id, commit: $c, title: $title, session: $s, hand: true}' >> "$T/live.jsonl"
    done
  echo "$head" > "$T/seen"
}
watch_live() {
  [ -e "$T/live.jsonl" ] || return 0
  local now; now=$(session)
  jq -c 'select(.settled | not)' "$T/live.jsonl" | while read -r l; do
    local id c s why
    id=$(jq -r .id <<< "$l"); c=$(jq -r .commit <<< "$l"); s=$(jq .session <<< "$l")
    [ $((now - s)) -ge 5 ] || continue
    if [ "$(jq .hand <<< "$l")" = true ]; then
      if why=$(fallen "$s"); then record "$id" fell "$why" "$c"; say "hand change $c fell: $why"
      elif [ $? -eq 2 ]; then record "$id" held "$why" "$c"; fi
    elif why=$(fallen "$s"); then
      fresh
      if git revert --no-edit "$c" && git commit --amend -q -m "Revert trial $id: $why in the 5 sessions after it went live

$(git log -1 --format=%b)" && scripts/gate.sh "$world" > /dev/null && git push -q origin HEAD:main; then
        git -C "$(dirname "$main")/hollowmark-host" checkout -q --detach origin/main
        say "reverted $id: $why"; record "$id" reverted "$why" "$(git rev-parse HEAD)"
      else
        # Later changes built on it (crime-alert, Nov 2026: Logos's wakes had touched the same lines):
        # Logos is shown it every wake (logos/PROMPT.md) until a report says kept or reverted.
        say "could not revert $id ($why); left to Logos"; record "$id" revert-failed "$why" "$c"
        jq -c --arg id "$id" --arg why "$why" 'if .id == $id then .revert_failed = $why else . end' "$T/live.jsonl" > "$T/live.tmp" && mv "$T/live.tmp" "$T/live.jsonl"
      fi
      fresh
    fi
    # Settled either way: kept or reverted, it is looked at once.
    jq -c --arg id "$id" 'if .id == $id then .settled = true else . end' "$T/live.jsonl" > "$T/live.tmp" && mv "$T/live.tmp" "$T/live.jsonl"
  done
}

# With the queue empty, Opus thinks up a trial itself from the world, the past trials and players'
# feedback (logos/TRIAL_IDEAS.md), at most once in TRIAL_THINK_MIN minutes (the user, Nov 16
# 2026: the loop as free as it can be; ideas self-*). Off while <world>/trials/NOTHINK exists.
think() {
  [ -e "$T/NOTHINK" ] && return
  [ -n "$(find "$T/thought" -mmin -"${TRIAL_THINK_MIN:-120}" 2>/dev/null)" ] && return
  touch "$T/thought"; fresh
  local o=$tree.think bin=$main/target/release/hollowmark; rm -rf "$o"; mkdir -p "$o"
  "$bin" site feedback 2>/dev/null | tail -60 > "$o/feedback.txt" || true
  sed "s|{WORLD}|$world|g; s|{OUT}|$o|g" logos/TRIAL_IDEAS.md > "$o/prompt.md"
  opus "$o/prompt.md" "$o" "Read Glob Grep Edit(/$o/**) Write(/$o/**) Bash(git log:*) Bash(git show:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*)"
  for f in "$o"/trial-*.md; do [ -e "$f" ] && cp "$f" "$T/queue/self-$(basename "$f")" && say "thought up $(basename "$f")"; done
  [ -e "$o/nothing.md" ] && say "thought of nothing: $(head -c 200 "$o/nothing.md")"
}

while [ ! -e "$T/STOP" ]; do
  enlist; watch_live
  idea=$(ls "$T"/queue/*.md 2>/dev/null | head -1)
  [ -n "$idea" ] || { think; idea=$(ls "$T"/queue/*.md 2>/dev/null | head -1); }
  [ -n "$idea" ] || { sleep 600; continue; }
  id=$(date +%m%d-%H%M)-$(basename "$idea" .md | tr -c 'a-z0-9-\n' '-' | cut -c1-40)
  run=$T/runs/$id; mkdir -p "$run"; mv "$idea" "$run/idea.md"
  # Opus writes only in its work folder (the world is read only to it); the loop copies it back.
  o=$tree.out; rm -rf "$o"; mkdir -p "$o"; cp "$run/idea.md" "$o/"
  say "trial $id"
  fresh; before=$(git rev-parse HEAD)

  # 1. Build.
  sed "s|{WORLD}|$world|g; s|{OUT}|$o|g; s|{TREE}|$tree|g" logos/TRIAL.md | cat - "$run/idea.md" > "$run/prompt.md"
  opus "$run/prompt.md" "$o" "Read Edit Write Glob Grep Bash(cargo:*) Bash(git status:*) Bash(git diff:*) Bash(git log:*) Bash(git show:*) Bash(git add:*) Bash(git commit:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*) Bash(scripts/gate.sh:*)"
  git reset -q --hard HEAD && git clean -qfd
  cp "$o"/*.md "$o/opus.log" "$run/" 2>/dev/null; mv "$run/opus.log" "$run/build.log" 2>/dev/null
  if [ "$(git rev-parse HEAD)" = "$before" ]; then
    record "$id" "not built" "$(head -c 400 "$o/declined.md" 2>/dev/null || echo 'no commit')"; continue
  fi
  if leashed "$before"; then record "$id" "not built" "touched scripts/, logos/, worker/ or Cargo"; continue; fi
  if ! scripts/gate.sh "$world" > "$run/gate.txt" 2>&1; then record "$id" "not built" "failed the gate"; continue; fi
  git log --format='%h %s%n%n%b' "$before"..HEAD > "$run/commits.txt"; git diff "$before" HEAD > "$run/change.diff"

  # 2. Shadows: the last 3 sessions, played with the change.
  SHADOW_WAIT=1 scripts/shadow.sh "trial-$id" "${TRIAL_SESSIONS:-3}" HEAD > "$run/shadow.txt" 2>&1
  sh=$main/worlds/lab/shadow/trial-$id
  cp "$sh/compare.md" "$run/" 2>/dev/null || { record "$id" "not judged" "no shadow finished"; continue; }
  # The live sessions' events beside the shadows' own, for the judge.
  cp "$run/compare.md" "$run/change.diff" "$run/commits.txt" "$o/"
  while read -r k ticks _; do
    s0=$(jq -r "select(.session == $k) | .start_tick" "$world/sessions.jsonl")
    jq -c "select(.tick > $s0 and .tick <= $((s0 + ticks)))" "$world/events.jsonl" > "$o/live-$k.jsonl"
    cp "$sh/s-$k/events.jsonl" "$o/shadow-$k.jsonl" 2>/dev/null
  done < "$sh/runs"

  # 3. Judge.
  sed "s|{OUT}|$o|g" logos/TRIAL_JUDGE.md > "$run/judge.md"
  opus "$run/judge.md" "$o" "Read Glob Grep Edit(/$o/verdict.json) Write(/$o/verdict.json) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(wc:*)"
  cp "$o/opus.log" "$run/judge.log" 2>/dev/null
  # A verdict that is not one JSON object is asked for again, not read as a no (the judge closed
  # the object before "watch" and proven-thief-claim, judged live, was logged rejected, Nov 17 2026).
  if [ -e "$o/verdict.json" ] && ! jq -e 'type == "object" and has("live")' "$o/verdict.json" > /dev/null 2>&1; then
    printf 'Your verdict in %s/verdict.json is not valid JSON. Read it and write it again with the same judgement, as one object: {"live": true or false, "why": "...", "watch": "..."}. Change nothing else.\n' "$o" > "$o.fix.md"
    opus "$o.fix.md" "$o" "Read Edit(/$o/verdict.json)"; rm -f "$o.fix.md"
  fi
  cp "$o/verdict.json" "$run/" 2>/dev/null
  verdict=$(jq -r '.live // false' "$run/verdict.json" 2>/dev/null || echo false)
  why=$(jq -r '.why // "no verdict"' "$run/verdict.json" 2>/dev/null || echo "no verdict")
  if [ "$verdict" != true ]; then record "$id" rejected "$why"; continue; fi

  # 4. Live: onto today's main, through the gate.
  if git pull -q --rebase origin main && scripts/gate.sh "$world" > "$run/gate2.txt" 2>&1 && git push -q origin HEAD:main; then
    git -C "$(dirname "$main")/hollowmark-host" checkout -q --detach origin/main
    c=$(git rev-parse --short HEAD)
    jq -nc --arg id "$id" --arg c "$c" --arg why "$why" --arg title "$(git log -1 --format=%s | cut -c1-200)" --argjson s "$(( $(session) + 1 ))" \
      '{id: $id, commit: $c, title: $title, why: $why, session: $s}' >> "$T/live.jsonl"
    record "$id" live "$why" "$c"; say "live $id $c"
  else
    record "$id" "not applied" "would not rebase or pass the gate on today's main"
  fi
done
