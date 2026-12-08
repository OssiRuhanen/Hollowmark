#!/usr/bin/env bash
# A night of learning for characters' own talk adapters (Ossi, Dec 8 2026: "memories are what a
# character lived through, adapters what it became"). cycle.sh runs it between 02 and 08 while
# the world waits, for the characters in <world>/persona/cohort (one id a line; no file, no night).
#  1. pairs: each speaks again to its own talk turns since the last night, 4 times, on its current
#     model; DeepSeek ranks them by how true they are to it (persona_pairs.py)
#  2. training: one load of the base, a DPO step for each with 8+ new pairs, from its current
#     adapter (the day model's at first), on the new pairs and as many old ones (dpo.py --jobs)
#  3. eval: the cohort meets the same situations on current and new adapters; a blind judge tells
#     speakers apart by voice alone (persona.py --mask)
#  4. a new adapter told apart at least as well as its current (with the cohort as a whole no worse)
#     and with no more broken replies goes into <world>/adapters.json (not with <world>/persona/dry);
#     every version is kept. A 15-point allowance would have let weaker adapters in (Dec 8 2026)
# Log: <world>/persona/night.log. Usage: scripts/ft/persona_night.sh <world>
# While the world is stopped it can run round after round: while [ -e w1/STOP ]; do persona_night.sh w1; done
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
world=$(realpath "$1"); p=$world/persona; ft=$root/worlds/lab/ft; today=$(date +%F); round=$(date +%F-%H%M)
mapfile -t cohort < <(grep -v '^#' "$p/cohort" | grep .)
[ ${#cohort[@]} -gt 0 ] || exit 0
exec >> "$p/night.log" 2>&1
echo "[$(date +%F' '%H:%M)] night for ${cohort[*]}"
cd "$root"
reg=$world/adapters.json; [ -e "$reg" ] || echo '{}' > "$reg"
day=$(grep -o 'local:[^ ]*' "$world/run-args" | head -1); day=${day#local:}
[ -n "$day" ] || { echo "no local day model in run-args"; exit 1; }
cur() { jq -r --arg w "$1" '.[$w] // empty' "$reg" | sed 's/^local://'; }
serve() {
  local mods=("$day=$day/final") w c
  for w in "${cohort[@]}"; do c=$(cur "$w"); [ -n "$c" ] && mods+=("$c=persona/$c/final"); done
  "$here/serve.sh" "${mods[@]}" "$@"
}
map() { local w c out=(); for w in "${cohort[@]}"; do c=$(cur "$w"); [ -n "$c" ] && out+=("$w=local:$c"); done; (IFS=,; echo "${out[*]}"); }

# 1. Pairs, all at once, each on its current adapter (served, if the server lacks one).
have=$(curl -s 127.0.0.1:8001/v1/models | jq -r '.data[].id' 2> /dev/null)
for w in "${cohort[@]}"; do c=$(cur "$w"); [ -z "$c" ] || grep -qx "$c" <<< "$have" || { serve > /dev/null || exit 1; break; }; done
for w in "${cohort[@]}"; do
  c=$(cur "$w"); scripts/ft/persona_pairs.py "$world" "$w" "local:${c:-$day}" --round "$round" &
done
wait

# 2. Training.
jobs=$p/jobs-$round.jsonl; : > "$jobs"; declare -A cand
for w in "${cohort[@]}"; do
  pairs=$p/$w/pairs.jsonl; [ -e "$pairs" ] || continue
  new=$(jq -c --arg d "$round" 'select(.night == $d)' "$pairs"); n=$(grep -c . <<< "$new")
  [ "$n" -ge 8 ] || { echo "$w: $n new pairs, no training"; continue; }
  data=$p/$w/train-$round.jsonl
  { echo "$new"; jq -c --arg d "$round" 'select(.night != $d)' "$pairs" | shuf -n "$n"; } > "$data"
  v=1; while [ -e "$ft/persona/$w-v$v" ]; do v=$((v + 1)); done
  c=$(cur "$w"); from=${c:+persona/$c/final}; from=${from:-$day/final}
  cand[$w]=$w-v$v; mkdir -p "$ft/persona/$w-v$v"
  jq -nc --arg d "/persona/$w/train-$round.jsonl" --arg a "/adapters/$from" --arg o "/adapters/persona/$w-v$v" '{data: $d, adapter: $a, out: $o}' >> "$jobs"
done
if [ -s "$jobs" ]; then
  docker stop hollowmark-day > /dev/null
  sync; sudo -n sh -c 'echo 3 > /proc/sys/vm/drop_caches' 2> /dev/null || true
  # Back before 08: training past 07:30 is cut short and nothing new is served (run by hand by day, the next 07:30).
  left=$(( $(date -d "$today 07:30" +%s) - $(date +%s) )); [ $left -gt 0 ] || left=$((left + 86400))
  timeout $left docker run --rm --name hollowmark-ft --gpus all --ipc=host --ulimit memlock=-1 --ulimit stack=67108864 \
    -v "$HOME/.cache/huggingface:/root/.cache/huggingface" -e HF_HOME=/root/.cache/huggingface -e HF_HUB_OFFLINE=1 \
    -v "$here:/ft:ro" -v "$p:/persona:ro" -v "$ft:/adapters" \
    hollowmark-ft python /ft/dpo.py --jobs "/persona/jobs-$round.jsonl" --epochs 2 || { docker rm -f hollowmark-ft > /dev/null 2>&1; echo "training failed or ran out of night"; }
fi

# 3. Eval: what is new and trained, beside what is current.
done_=(); for w in "${!cand[@]}"; do [ -e "$ft/persona/${cand[$w]}/final/adapter_model.safetensors" ] && done_+=("$w"); done
if [ ${#done_[@]} -eq 0 ]; then serve > /dev/null; echo "nothing new"; exit 0; fi
extra=(); newmap=$(map); for w in "${done_[@]}"; do extra+=("${cand[$w]}=persona/${cand[$w]}/final"); newmap=$(sed -E "s/(^|,)$w=[^,]*//" <<< "$newmap"),$w=local:${cand[$w]}; done
serve "${extra[@]}" > /dev/null || exit 1
ev=$p/eval/$round; mkdir -p "$ev"; cp "$world/state.json" "$ev/"
who=$(IFS=,; echo "${cohort[*]}")
args=(--world "$ev" --lines "$world" --who "$who" --model "local:$day" --samples 3 --mask --json)
old=$(scripts/ft/persona.py "$ev/current.jsonl" "${args[@]}" --map "$(map)" | tail -1)
new=$(scripts/ft/persona.py "$ev/new.jsonl" "${args[@]}" --map "${newmap#,}" | tail -1)
echo "current $old"; echo "new $new"

# 4. Promotion.
for w in "${done_[@]}"; do
  ok=$(jq -n --argjson o "$old" --argjson n "$new" --arg w "$w" '($n.per[$w] // 0) >= ($o.per[$w] // 0) and $n.told >= $o.told and ($n.broken[$w] // 0) <= ($o.broken[$w] // 0)')
  if [ "$ok" = true ] && [ ! -e "$p/dry" ]; then
    jq --arg w "$w" --arg m "local:${cand[$w]}" '.[$w] = $m' "$reg" > "$reg.tmp" && mv "$reg.tmp" "$reg"
    echo "$w: ${cand[$w]} goes live"
  else
    echo "$w: ${cand[$w]} kept back (passes: $ok)"
  fi
done
serve > /dev/null
echo "[$(date +%F' '%H:%M)] night done"
