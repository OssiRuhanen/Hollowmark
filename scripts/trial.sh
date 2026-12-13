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
    # Reports before Nov 20 2026 counted kept deeds ("then") as decisions, all productive, none failed.
    then = 0 if "kept" in r else r.get("by_verb", {}).get("then", 0)
    d = r["decisions"] - then or 1
    return {"failed": 100 * r["failed"] / d, "productive": 100 * (r["productive"] - then) / d}
# The first 5 reports from s on: a session that broke off has none (1678 in trial 1118's window).
before = [x for x in map(m, range(s - 20, s)) if x]; after = [x for x in map(m, range(s, s + 10)) if x][:5]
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
    # Too few reports yet (exit 1): looked at again next time, not settled unseen, for 15 sessions.
    why=$(fallen "$s"); st=$?
    [ $st -eq 1 ] && [ $((now - s)) -lt 15 ] && continue
    if [ "$(jq .hand <<< "$l")" = true ]; then
      if [ $st -eq 0 ]; then record "$id" fell "$why" "$c"; say "hand change $c fell: $why"
      elif [ $st -eq 2 ]; then record "$id" held "$why" "$c"; fi
    elif [ $st -eq 0 ]; then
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

# A trial live a while is looked at again in the live world (the user, Nov 19 2026: see how it
# really went, and mend from live data what still does not work): 8 sessions after it went live
# (20 if its plan says Pace: slow), Opus reads its plan's signs against the live events since
# (logos/TRIAL_FOLLOWUP.md). Not used or partly: its mend goes to the queue as a new trial, twice
# at most for one root; then it is Ossi's (the daily review's Katso tätä). Harmful: shown to Logos
# as a revert to make or keep. All that are due, before the next trial (each some minutes).
followup() {
  [ -e "$T/live.jsonl" ] || return 1
  local now l id s due root runs o mends st why; now=$(session)
  l=$(jq -c 'select((.hand | not) and (.followed | not))' "$T/live.jsonl" | while read -r e; do
    i=$(jq -r .id <<< "$e"); p=$(grep -qx 'Pace: slow' "$T/runs/$i/plan.md" 2>/dev/null && echo 20 || echo 8)
    [ "$now" -ge "$(jq --argjson p "$p" '.due // (.session + $p)' <<< "$e")" ] && { echo "$e"; break; }
  done)
  [ -n "$l" ] || return 1
  id=$(jq -r .id <<< "$l"); s=$(jq .session <<< "$l"); root=$(jq -r '.root // .id' <<< "$l"); runs=$T/runs/$id
  mark() { jq -c --arg id "$id" "if .id == \$id then $1 else . end" "$T/live.jsonl" > "$T/live.tmp" && mv "$T/live.tmp" "$T/live.jsonl"; }
  if [ -n "$(git -C "$main" log origin/main -1 --format=%h --grep="^Revert trial $id")" ] || grep -q "\"id\": *\"$id\", *\"status\": *\"reverted\"" "$T/log.jsonl"; then
    mark '.followed = true'; return 0
  fi
  fresh; o=$tree.follow; rm -rf "$o"; mkdir -p "$o"
  cp "$runs"/{idea,plan,commits}.md "$runs"/commits.txt "$runs"/verdict.json "$o/" 2>/dev/null
  # The live sessions since it went live: their events (the tail of the archive holds them).
  # (at most the last 20: an old trial is judged by how it does now)
  local from=$(( s > now - 20 ? s : now - 20 )) t0; t0=$(jq -r "select(.session == $from) | .start_tick" "$world/sessions.jsonl")
  tail -c 150000000 "$world/events.jsonl" | tail -n +2 | jq -c "select(.tick > ${t0:-0})" > "$o/live-events.jsonl"
  for k in $(seq "$from" "$now"); do cp "$world/reports/session-$k.md" "$o/" 2>/dev/null; done
  sed "s|{WORLD}|$world|g; s|{OUT}|$o|g; s|{ID}|$id|g; s|{SINCE}|$s|g; s|{NOW}|$now|g" logos/TRIAL_FOLLOWUP.md > "$o/prompt.md"
  opus "$o/prompt.md" "$o" "Read Glob Grep Edit(/$o/followup.json) Write(/$o/followup.json) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(wc:*) Bash(git log:*) Bash(git show:*) Bash(./target/release/hollowmark prompt:*)"
  mkdir -p "$runs"; cp "$o/followup.json" "$runs/" 2>/dev/null; cp "$o/opus.log" "$runs/followup.log" 2>/dev/null
  st=$(jq -r '.status // empty' "$runs/followup.json" 2>/dev/null)
  why=$(jq -r '.why // empty' "$runs/followup.json" 2>/dev/null)
  # Not yet (a slow change still filling): looked at again in 10 sessions, twice; then as unused.
  if [ "$st" = later ]; then
    if [ "$(jq '.laters // 0' <<< "$l")" -ge 2 ]; then st=unused
    else record "$id" follow-later "$why"; mark ".due = $((now + 10)) | .laters = ((.laters // 0) + 1)"; return 0; fi
  fi
  case "$st" in
    works) record "$id" follow-works "$why"; mark '.followed = true' ;;
    harms) record "$id" follow-harms "$why"; mark ".followed = true | .revert_failed = \"live review: $(tr -d '"\\' <<< "${why:0:300}")\"" ;;
    partly|unused)
      mark '.followed = true'
      mends=$(jq -r --arg r "$root" 'select(.status == "mend-queued" and .commit == $r) | .id' "$T/log.jsonl" | wc -l)
      if [ "$mends" -ge 2 ] || ! jq -e '.mend | length > 40' "$runs/followup.json" > /dev/null 2>&1; then
        record "$id" to-ossi "$why"; say "follow-up $id: $st, to Ossi"
      else
        { echo "Mend of trial $root (try $((mends + 1)) of 2; this one: $id, live since session $s)."
          echo "Its run, with the live review: $runs (followup.json, plan.md, commits.txt)."; echo
          jq -r .mend "$runs/followup.json"; } > "$T/queue/mend-$(date +%m%d%H%M)-$((mends + 1)).md"
        record "$id" "follow-$st" "$why"; record "mend-$id" mend-queued "try $((mends + 1))" "$root"
        say "follow-up $id: $st, mend queued"
      fi ;;
    # No review (Opus down): tried again next session, three times.
    *) record "$id" "not followed" "no review written"
       mark ".due = $((now + 1)) | .fails = ((.fails // 0) + 1) | if .fails >= 3 then .followed = true else . end" ;;
  esac
}

# With the queue empty, Opus thinks up a trial itself from the world, the past trials and players'
# feedback (logos/TRIAL_IDEAS.md), at most once in TRIAL_THINK_MIN minutes (12 h; 4 h until Nov 29, 2 h until Nov 22 2026; the user short of tokens Nov 29) (the user, Nov 16
# 2026: the loop as free as it can be; ideas self-*). Off while <world>/trials/NOTHINK exists.
think() {
  [ -e "$T/NOTHINK" ] && return
  [ -n "$(find "$T/thought" -mmin -"${TRIAL_THINK_MIN:-720}" 2>/dev/null)" ] && return
  touch "$T/thought"; fresh
  local o=$tree.think bin=$main/target/release/hollowmark; rm -rf "$o"; mkdir -p "$o"
  "$bin" site feedback 2>/dev/null | tail -60 > "$o/feedback.txt" || true
  sed "s|{WORLD}|$world|g; s|{OUT}|$o|g" logos/TRIAL_IDEAS.md > "$o/prompt.md"
  opus "$o/prompt.md" "$o" "Read Glob Grep Edit(/$o/**) Write(/$o/**) Bash(git log:*) Bash(git show:*) Bash(jq:*) Bash(grep:*) Bash(head:*) Bash(tail:*) Bash(cat:*) Bash(ls:*) Bash(wc:*) Bash(./target/release/hollowmark prompt:*)"
  for f in "$o"/trial-*.md; do [ -e "$f" ] && cp "$f" "$T/queue/self-$(basename "$f")" && say "thought up $(basename "$f")"; done
  [ -e "$o/nothing.md" ] && say "thought of nothing: $(head -c 200 "$o/nothing.md")"
}

while [ ! -e "$T/STOP" ]; do
  enlist; watch_live; while [ ! -e "$T/STOP" ] && followup; do :; done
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
  # watch_live reverts one commit. Give the gate, shadows and publication the same whole trial.
  if [ "$(git rev-parse HEAD^)" != "$before" ]; then
    if ! (git log --reverse --format=%B "$before"..HEAD > "$run/message" &&
          git reset -q --soft "$before" && git commit -q -F "$run/message"); then
      record "$id" "not built" "could not combine the trial into one commit"; continue
    fi
  fi
  if ! scripts/gate.sh "$world" > "$run/gate.txt" 2>&1; then record "$id" "not built" "failed the gate"; continue; fi
  git log --format='%h %s%n%n%b' "$before"..HEAD > "$run/commits.txt"; git diff "$before" HEAD > "$run/change.diff"

  # 2. Shadows: the last session, played with the change (2 until Nov 29 2026, 3 until Nov 22: the shadows took most of the Codex week,
  # and verdicts turned on uptake, which one session shows; the user short of tokens Nov 29).
  # A quick change's signs (plan.md) must show in the first shadow, or the rest are not played.
  probe=$(grep -qx 'Pace: quick' "$run/plan.md" 2>/dev/null && sed -n 's/^Signs: *//p' "$run/plan.md" | head -1 | tr -d '`')
  SHADOW_PROBE=$probe SHADOW_WAIT=1 scripts/shadow.sh "trial-$id" "${TRIAL_SESSIONS:-1}" HEAD > "$run/shadow.txt" 2>&1
  sh=$main/worlds/lab/shadow/trial-$id
  if [ -e "$sh/stopped" ]; then record "$id" rejected "Ei käytetty ensimmäisessä varjossa: $(cat "$sh/stopped")"; continue; fi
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
    root=$(sed -n 's/^Mend of trial \([^ ]*\).*/\1/p' "$run/idea.md" | head -1)
    jq -nc --arg id "$id" --arg c "$c" --arg why "$why" --arg title "$(git log -1 --format=%s | cut -c1-200)" --argjson s "$(( $(session) + 1 ))" --arg root "${root:-$id}" \
      '{id: $id, commit: $c, title: $title, why: $why, session: $s, root: $root}' >> "$T/live.jsonl"
    record "$id" live "$why" "$c"; say "live $id $c"
  else
    record "$id" "not applied" "would not rebase or pass the gate on today's main"
  fi
done
