#!/usr/bin/env bash
# The day model's training loop: a challenger LoRA trained from base on the pool's newest rows
# (scripts/ft/collect.sh), cleaned by clean.py, plays a lab beside the champion from one fresh w1
# snapshot with main's code of the hour (worktree ../hollowmark-ft), and takes the champion's place
# if compare.py says so. The loop never touches w1's own day model. Runs until loop/STOP exists.
# Log: worlds/lab/ft/loop/loop.log. Usage: scripts/ft/loop.sh   (TRAIN_ROWS=2500 TICKS=96 FRESH=4 sessions)
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd); cd "$root"
ft=worlds/lab/ft; dir=$ft/loop; wt=$root/../hollowmark-ft
rows=${TRAIN_ROWS:-2500}; ticks=${TICKS:-96}; fresh=${FRESH:-4}
mkdir -p $dir
[ -e $dir/champion ] || echo "ft5000c=ft5000c/final" > $dir/champion
[ -d "$wt" ] || git worktree add --detach "$wt" main
log() { echo "[$(date +%F' '%H:%M)] $*" | tee -a $dir/loop.log; }
newest() { cat $ft/pool/s*-*.jsonl 2>/dev/null | jq -s 'map(.session) | max // 0'; }

while [ ! -e $dir/STOP ]; do
  used=$(cat $dir/used 2>/dev/null || echo 0)
  if [ $(( $(newest) - used )) -lt "$fresh" ]; then sleep 1800; continue; fi
  r=r$(( $(ls -d $dir/r[0-9]* 2>/dev/null | wc -l) + 1 ))
  cat $ft/pool/s*-*.jsonl | jq -c -s "sort_by(-.session) | .[:$rows][]" > $dir/$r-raw.jsonl
  python3 -I scripts/ft/clean.py $dir/$r-raw.jsonl $dir/$r.jsonl 2>> $dir/loop.log
  top=$(jq -s 'map(.session) | max' $dir/$r.jsonl); low=$(jq -s 'map(.session) | min' $dir/$r.jsonl)
  log "$r: training on $(wc -l < $dir/$r.jsonl) rows from sessions $low-$top"
  if ! scripts/ft/train.sh $dir/$r.jsonl $dir/$r --save-every 50 > $dir/$r.log 2>&1; then
    log "$r: training failed (tail $dir/$r.log)"; scripts/ft/serve.sh "$(cat $dir/champion)"; sleep 1800; continue
  fi
  echo "$top" > $dir/used
  champ=$(cat $dir/champion); chal="$r=loop/$r/final"
  scripts/ft/serve.sh "$champ" "$chal" >> $dir/loop.log 2>&1 || { log "$r: server did not come up"; sleep 1800; continue; }
  git -C "$wt" checkout -q --detach main
  base=$root/worlds/lab/loop-$r-base; mkdir -p "$base"
  cp worlds/w1/state.json worlds/w1/sessions.jsonl "$base/"
  target=$(( $(jq .tick "$base/state.json") + ticks ))
  for side in "champ ${champ%%=*}" "chal $r"; do set -- $side
    (cd "$wt" && LAB_MAX=9 LAB_ARGS="--day-model local:$2 --day-reasoning medium --parallel 48" scripts/lab.sh loop-$r-$1 $ticks "$base") >> $dir/loop.log 2>&1
  done
  log "$r: ${champ%%=*} against $r, $ticks ticks from tick $(jq .tick "$base/state.json"), code $(git -C "$wt" log -1 --format=%h)"
  for _ in $(seq 1 72); do
    t1=$(jq .tick worlds/lab/loop-$r-champ/state.json); t2=$(jq .tick worlds/lab/loop-$r-chal/state.json)
    [ "$t1" -ge "$target" ] && [ "$t2" -ge "$target" ] && break
    sleep 300
  done
  verdict=$(cd "$wt" && python3 -I "$root/scripts/ft/compare.py" "$root/worlds/lab/loop-$r-champ" "$root/worlds/lab/loop-$r-chal"); won=$?
  # Exit 1 is a loss; anything else (a lab that could not be read) is no verdict, not a loss.
  case $won in
    0) echo "$chal" > $dir/champion; log "$r: new champion" ;;
    1) log "$r: ${champ%%=*} stays" ;;
    *) log "$r: no verdict (compare.py exit $won); ${champ%%=*} stays, $r not judged" ;;
  esac
  echo "$verdict" | tee -a $dir/loop.log
done
log "stopped (loop/STOP)"
