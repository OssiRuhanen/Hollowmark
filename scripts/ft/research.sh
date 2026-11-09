#!/usr/bin/env bash
# The day model's research loop (autoresearch-style), forever until research/STOP exists:
#  - freezes each finished w1 session after the held-out ones into the training pool (pool/s<N>);
#  - when the queue is empty, wakes the researcher (claude -p with scripts/ft/research/program.md),
#    who reads results.tsv and notes.md and queues 1-3 experiments (queue/<n>-<name>.json);
#  - runs the oldest experiment: mine pairs from the pool (mine.py), DPO from its parent (dpo.sh),
#    evaluate on the held-out set (eval.py, 3 samples), judge against the champion (verdict.py),
#    and crowns the challenger if it wins. One line per experiment in results.tsv.
# Run from the pinned worktree ../hollowmark-research (its worlds/ is the main checkout's), so the
# judge's engine changes only when the worktree is moved on (champion evals are keyed by commit).
# The loop owns the GPU: no labs or other vLLM use beside it. w1 is never touched.
# Usage: scripts/ft/research.sh   (log: worlds/lab/ft/research/loop.log)
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd); cd "$root"
res=$root/worlds/lab/ft/research; w1=$root/worlds/w1
mkdir -p "$res"/{queue,done,runs,pool,evals}
[ -e "$res/champion" ] || { echo "no $res/champion (an adapter under worlds/lab/ft)" >&2; exit 1; }
# Evals are keyed by the engine that judged them (src/ and content/), not by the scripts' commit.
tag=e$(git rev-parse HEAD:src HEAD:content | sha1sum | cut -c1-7)
anchor=ft1031b
log() { echo "[$(date +%F' '%H:%M)] $*" | tee -a "$res/loop.log"; }
export PATH=$HOME/.cargo/bin:$PATH
cargo build --release -q || exit 1

freeze_pool() {
  # Session N's trace is whole once session N+1 has begun. Held out: up to 1154 (heldout/).
  local last; last=$(tail -1 "$w1/sessions.jsonl" | jq .session)
  for f in "$w1"/backups/state-*.json; do
    local n; n=$(basename "$f" .json); n=${n#state-}
    [[ $n =~ ^[0-9]+$ ]] && [ "$n" -gt 1154 ] && [ "$n" -lt "$last" ] && [ ! -e "$res/pool/s$n/prompts.jsonl" ] && [ -e "$w1/decisions-$n.jsonl" ] || continue
    mkdir -p "$res/pool/s$n" && cp "$f" "$res/pool/s$n/state.json"
    ./target/release/hollowmark judge "$res/pool/s$n" --prompts --trace "$w1/decisions-$n.jsonl" --hours 0,3,6,9,12,15 > /dev/null 2>> "$res/loop.log" \
      && log "pool: s$n frozen ($(wc -l < "$res/pool/s$n/prompts.jsonl") prompts)" || { log "pool: s$n failed"; rm -rf "$res/pool/s$n"; }
  done
}

serving() { curl -s 127.0.0.1:8001/v1/models | jq -r '.data[].id' 2>/dev/null; }
serve() {  # serve these adapters (names under worlds/lab/ft) unless already served
  local need=0; for m in "$@"; do serving | grep -qx "$m" || need=1; done
  [ $need = 0 ] || scripts/ft/serve.sh $(for m in "$@"; do echo "$m=$m/final"; done) >> "$res/loop.log" 2>&1
}
# Rollouts play 24 hours (rollout.py's default; starving takes a day to show): names end in -h24.
rollout() { [ -e "$res/rollouts/$1-$tag-h24/per-start.json" ] && [ "$(jq '[.[] | select(.failed)] | length' "$res/rollouts/$1-$tag-h24/per-start.json")" -ge 17 ] || python3 scripts/ft/rollout.py "$1" --tag "$tag" >> "$res/loop.log" 2>&1; }
evaluate() { [ -e "$res/evals/$1-$tag.jsonl" ] && [ "$(wc -l < "$res/evals/$1-$tag.jsonl")" -ge 2967 ] || python3 scripts/ft/eval.py "$1" --samples 3 --tag "$tag" >> "$res/loop.log" 2>&1; }

# vLLM froze on Nov 5 at 11:48 (40 requests running, no token for 9 hours, the API still up, so
# Docker never restarted it): r01's rollouts timed out and r02 mined nothing. A server with
# requests running and no new generated token for 3 minutes is restarted; one stopped (training)
# or up for under 10 minutes is left alone.
watchdog() {
  local last="" same=0
  while sleep 60; do
    [ "$(docker inspect -f '{{.State.Running}}' hollowmark-day 2>/dev/null)" = true ] || { same=0; continue; }
    local up; up=$(( $(date +%s) - $(date -d "$(docker inspect -f '{{.State.StartedAt}}' hollowmark-day)" +%s) ))
    [ "$up" -gt 600 ] || { same=0; continue; }
    local m; m=$(curl -s -m 20 127.0.0.1:8001/metrics)
    local run tok; run=$(awk '/^vllm:num_requests_running/ {s+=$2} END {print s+0}' <<< "$m"); tok=$(awk '/^vllm:generation_tokens_total/ {s+=$2} END {print s+0}' <<< "$m")
    if [ "${run%.*}" -gt 0 ] && [ "$tok" = "$last" ]; then same=$((same + 1)); else same=0; fi
    last=$tok
    if [ $same -ge 3 ]; then log "watchdog: vLLM stuck ($run running, no token for 3 min); restarting it"; docker restart hollowmark-day > /dev/null; same=0; fi
  done
}

research() {
  # The researcher works in research/ inside Logos's sandbox (no keys, no network); it may read the
  # scripts, never change them: anything it left in tracked files is reset, as with Logos.
  log "researcher wakes"
  sed "s|{RES}|$res|g; s|{CHAMPION}|$(cat "$res/champion")|g; s|{TAG}|$tag|g" scripts/ft/research/program.md |
    (cd "$res" && timeout 1800 claude -p --model claude-opus-5-5 --settings "$root/logos/sandbox.json" --permission-mode dontAsk \
      --disallowedTools "WebFetch WebSearch" --add-dir "$root/scripts" \
      --allowedTools "Read Write Edit Glob Grep Bash(jq:*) Bash(cat:*) Bash(head:*) Bash(tail:*) Bash(ls:*) Bash(wc:*) Bash(grep:*) Bash(sort:*) Bash(uniq:*) Bash(python3 $root/scripts/ft/verdict.py:*)" \
      >> "$res/researcher.log" 2>&1)
  git reset -q --hard HEAD
  log "researcher sleeps; queue: $(ls "$res/queue" | tr '\n' ' ')"
}

run() {  # one experiment spec
  local spec=$1 name from pairs dir
  name=$(jq -r .name "$spec"); from=$(jq -r '.from // "champion"' "$spec")
  [ "$from" = champion ] && from=$(cat "$res/champion")
  dir=$res/runs/$name
  # A run cut short after training (the loop stopped) resumes at its eval.
  local resume=0; [ -e "worlds/lab/ft/$name/final" ] && [ -e "$dir/pairs.jsonl" ] && [ ! -e "$dir/verdict.json" ] && cmp -s "$spec" "$dir/spec.json" && resume=1
  [[ $name =~ ^[a-z0-9-]{1,40}$ ]] && { [ $resume = 1 ] || [ ! -e "worlds/lab/ft/$name" ]; } && [ -e "worlds/lab/ft/$from/final" ] || { log "$name: bad spec (name taken or unsafe, or no parent $from)"; return; }
  mkdir -p "$dir"; cp "$spec" "$dir/spec.json"
  if [ $resume = 1 ]; then log "$name: resumes at its eval"; pairs=$(wc -l < "$dir/pairs.jsonl"); else
  log "$name: from $from — $(jq -r '.why // ""' "$spec" | cut -c1-200)"
  serve "$from"
  timeout 5h python3 scripts/ft/mine.py "$from" "$dir/pairs.jsonl" $(jq -r '.data // {} |
      [ "--sessions", (.sessions // 6), "--samples", (.samples // 4), "--chosen", (.chosen // "both"), "--max-pairs", (.max_pairs // 400) ]
      + (if .waits then ["--waits"] else [] end) + (if .no_talk then ["--no-talk"] else [] end)
      + (if .same_verb then ["--same-verb", (if .same_verb == true then "prefer" else .same_verb end)] else [] end) | map(tostring) | join(" ")' "$spec") \
    2> "$dir/mine.log"
  for extra in $(jq -r '.data.extra_pairs // [] | .[]' "$spec"); do [[ $extra =~ ^[A-Za-z0-9._/-]+$ ]] && cat "worlds/lab/ft/$extra" >> "$dir/pairs.jsonl"; done
  pairs=$(wc -l < "$dir/pairs.jsonl" 2>/dev/null || echo 0)
  if [ "$pairs" -lt 40 ]; then log "$name: only $pairs pairs; not trained"; printf '%s\t%s\t%s\t%s\t\t\t\t\tno: too few pairs\n' "$(date +%F' '%H:%M)" "$name" "$from" "$pairs" >> "$res/results.tsv"; return; fi
  log "$name: $pairs pairs ($(tail -1 "$dir/mine.log" | cut -c1-200)); training"
  scripts/ft/dpo.sh "$dir/pairs.jsonl" "$from" "$name" $(jq -r '.train // {} | [ "--lr", (.lr // 2e-5), "--alpha", (.alpha // 1.0), "--beta", (.beta // 0.1), "--accum", (.accum // 8) ] | map(tostring) | join(" ")' "$spec") \
    > "$dir/train.log" 2>&1 || { log "$name: training failed (tail $dir/train.log)"; return; }
  fi
  local champ; champ=$(cat "$res/champion")
  # The anchor (ft1031b, the base before the loop): a challenger's verb mix stays near its.
  serve "$champ" "$name" "$anchor"; evaluate "$anchor"; evaluate "$champ"; evaluate "$name"
  local v; v=$(python3 scripts/ft/verdict.py "$champ-$tag" "$name-$tag" --anchor "$anchor-$tag")
  echo "$v" > "$dir/verdict.json"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date +%F' '%H:%M)" "$name" "$from" "$pairs" "$champ" \
    "$(jq -c .bad <<< "$v")" "$(jq -c '[.gain, .ci95]' <<< "$v")" "$(jq -c '{mix_from_anchor, talk, exchange, gather, wait}' <<< "$v")" "$(jq -r 'if .wins then "WINS" else "no" end' <<< "$v")" >> "$res/results.tsv"
  if jq -e .wins <<< "$v" > /dev/null; then
    # Single asks carry Luna's history; a winner must also hold up playing the worlds itself.
    # rollout.py resumes the worlds it finished; a verdict on too few of them is no verdict.
    local r
    for _ in 1 2 3; do
      rollout "$champ"; rollout "$name"
      r=$(python3 scripts/ft/verdict.py --rollout "$champ-$tag-h24" "$name-$tag-h24"); [ "$(jq .starts <<< "$r")" -ge 17 ] && break
      log "$name: rollouts finished only $(jq .starts <<< "$r") worlds; again"
      rm -f "$res/rollouts/$champ-$tag-h24/per-start.json" "$res/rollouts/$name-$tag-h24/per-start.json"
    done
    echo "$r" > "$dir/rollout.json"
    if jq -e .passes <<< "$r" > /dev/null; then echo "$name" > "$res/champion"; log "$name: WINS over $champ ($v; rollouts $r); new champion"
    else log "$name: won single asks but not in play (rollouts $r)"; sed -i '$ s/WINS$/no: worse in rollouts/' "$res/results.tsv"; fi
  else log "$name: does not beat $champ ($v)"; fi
}

[ -e "$res/results.tsv" ] || printf 'date\tname\tfrom\tpairs\tchampion\trefused [champ, chal]\tgain [ci95]\tbehaviour [champ, chal, anchor]\tverdict\n' > "$res/results.tsv"
log "loop starts at $tag, champion $(cat "$res/champion")"
watchdog & trap 'kill $! 2>/dev/null' EXIT
while [ ! -e "$res/STOP" ]; do
  freeze_pool
  next=$(ls "$res"/queue/*.json 2>/dev/null | sort -V | head -1)
  if [ -z "$next" ]; then
    research
    next=$(ls "$res"/queue/*.json 2>/dev/null | sort -V | head -1)
    [ -n "$next" ] || { log "nothing queued; sleeping an hour"; sleep 3600; continue; }
  fi
  run "$next"
  mv "$next" "$res/done/"
done
rm -f "$res/STOP"; log "stopped"
