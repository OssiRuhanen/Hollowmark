#!/usr/bin/env bash
# Teacher data from w1's newest day prompts, gathered for good: every few finished sessions the
# teacher (scripts/ft/teach.py --think) answers ROWS of them into worlds/lab/ft/pool/s<from>-<to>.jsonl.
# The pool is never pruned: a new base model is taught from it again, and the loop trains on its
# newest rows, since the game's verbs and texts change by the day. Runs until pool/STOP exists.
# Usage: scripts/ft/collect.sh [first session]   (ROWS=600 EVERY=4 sessions)
set -uo pipefail
cd "$(dirname "$0")/../.."
pool=worlds/lab/ft/pool; mkdir -p $pool
rows=${ROWS:-600}; every=${EVERY:-4}
last() { ls worlds/w1/decisions-*.jsonl | grep -o '[0-9]*\.jsonl' | sort -n | tail -1 | cut -d. -f1; }
done_to=$(ls $pool/s*-*.jsonl 2>/dev/null | grep -o -- '-[0-9]*\.jsonl' | tr -d -- '-' | cut -d. -f1 | sort -n | tail -1)
done_to=${done_to:-$(( ${1:-$(last)} - 1 ))}
while [ ! -e $pool/STOP ]; do
  to=$(( $(last) - 1 ))  # the newest session may still be playing
  if [ $(( to - done_to )) -ge "$every" ]; then
    out=$pool/s$((done_to + 1))-$to.jsonl
    echo "[$(date +%F' '%H:%M)] sessions $((done_to + 1))-$to, $rows rows" >> $pool/collect.log
    python3 -I scripts/ft/teach.py $out --from $((done_to + 1)) --to $to --n $rows --think --parallel 32 2> ${out%.jsonl}.err
    got=$(wc -l < $out 2>/dev/null || echo 0)
    echo "[$(date +%F' '%H:%M)] $got rows; $(tail -1 ${out%.jsonl}.err)" >> $pool/collect.log
    done_to=$to
    # Hardly any rows means the teacher is out of reach or out of budget: wait before asking again.
    [ "$got" -lt $((rows / 10)) ] && sleep 3600
  fi
  sleep 600
done
