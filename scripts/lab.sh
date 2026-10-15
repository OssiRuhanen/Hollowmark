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
setsid nohup ./target/release/hollowmark run "$lab" --ticks "$ticks" --tier priority >> "$lab/run.out" 2>> "$lab/run.err" < /dev/null &
echo "lab $name: $ticks ticks, $what (pid $!)"
echo "code: $code"
