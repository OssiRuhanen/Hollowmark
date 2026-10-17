#!/usr/bin/env bash
# A lab run: copy a world as it is now, optionally change it with a jq filter,
# and play it in the background with this checkout's code, unpublished. Run it
# from any worktree; labs live in the main checkout's worlds/lab/<name>.
# Running it again on an existing lab plays it further with the code here now.
# Usage: scripts/lab.sh <name> [ticks=48] [from world=worlds/w1] [jq filter file]
#   scripts/lab.sh intrigue 48 worlds/w1 secrets.jq
# Then: tail -f worlds/lab/<name>/run.err; hollowmark health worlds/lab/<name>
set -euo pipefail
name=$1; ticks=${2:-48}
main=$(dirname "$(realpath "$(git rev-parse --git-common-dir)")")
lab=$main/worlds/lab/$name
export PATH=$HOME/.cargo/bin:$PATH
cargo build --release -q
if [ -e "$lab/state.json" ]; then
  what="continues at tick $(jq .tick "$lab/state.json")"
else
  from=$(realpath "${3:-$main/worlds/w1}")
  mkdir -p "$lab"
  cp "$from/state.json" "$from/sessions.jsonl" "$lab/"
  if [ -n "${4:-}" ]; then
    jq -f "$4" "$lab/state.json" > "$lab/state.tmp" && mv "$lab/state.tmp" "$lab/state.json"
  fi
  what="copied from $(basename "$from") at tick $(jq .tick "$lab/state.json")"
fi
code="$(git log -1 --format='%h %s' | cut -c1-70)$(git diff --quiet HEAD || echo ' + uncommitted changes')"
echo "[$(date +%H:%M)] $ticks ticks, $what, code: $code" >> "$lab/lab.log"
# A failed run (the model service rate-limited, as it is beside the live loops) is waited out
# and the rest of the ticks played, up to six tries.
target=$(( $(jq .tick "$lab/state.json") + ticks ))
setsid nohup bash -c 'for try in 1 2 3 4 5 6; do
  t=$(jq .tick "$0/state.json"); [ "$t" -ge "$1" ] && break
  "$2" run "$0" --ticks $(( $1 - t )) --tier priority >> "$0/run.out" 2>> "$0/run.err" && break
  echo "[lab] run failed; trying again in 10 min" >> "$0/run.err"; sleep 600
done' "$lab" "$target" "$(realpath ./target/release/hollowmark)" > /dev/null 2>&1 < /dev/null &
echo "lab $name: $ticks ticks, $what (pid $!)"
echo "code: $code"
