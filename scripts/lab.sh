#!/usr/bin/env bash
# A lab run: copy a world as it is now, optionally change it with a jq filter,
# and play it in the background with this checkout's code, unpublished. Run it
# from any worktree; labs live in the main checkout's worlds/lab/<name>.
# Running it again on an existing lab plays it further with the code here now.
# Usage: scripts/lab.sh <name> [ticks=48] [from world=worlds/w1] [jq filter file]
#   scripts/lab.sh intrigue 48 worlds/w1 secrets.jq
# LAB_ARGS goes to `hollowmark run`, e.g. LAB_ARGS="--day-model local:qwen36-35b-a3b --parallel 32"
# Then: tail -f worlds/lab/<name>/run.err; hollowmark health worlds/lab/<name>
set -euo pipefail
name=$1; ticks=${2:-48}
main=$(dirname "$(realpath "$(git rev-parse --git-common-dir)")")
lab=$main/worlds/lab/$name
# Five runs at once (w1 and four labs) drew HTTP 429 from Codex (Oct 22): at most LAB_MAX labs
# (default 2, one old/new pair) play at a time, and never the same lab twice.
running=$(ps -eo args | grep "[f]or try in 1 2 3 4 5 6" | grep -o "$main/worlds/lab/[^ ]*" | sort -u || true)
if grep -qx "$lab" <<< "$running"; then echo "lab $name is already playing" >&2; exit 1; fi
if [ "$(grep -c . <<< "$running")" -ge "${LAB_MAX:-2}" ]; then
  printf 'already %s labs playing (raise LAB_MAX to start more):\n%s\n' "${LAB_MAX:-2}" "$running" >&2; exit 1
fi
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
export LAB_ARGS=${LAB_ARGS:-}
echo "[$(date +%H:%M)] $ticks ticks, $what, code: $code${LAB_ARGS:+, args: $LAB_ARGS}" >> "$lab/lab.log"
# Failed runs, including model access failures, are retried up to six times.
target=$(( $(jq .tick "$lab/state.json") + ticks ))
setsid nohup bash -c 'for try in 1 2 3 4 5 6; do
  t=$(jq .tick "$0/state.json"); [ "$t" -ge "$1" ] && break
  "$2" run "$0" --ticks $(( $1 - t )) $LAB_ARGS >> "$0/run.out" 2>> "$0/run.err" && break
  echo "[lab] run failed; trying again in 10 min" >> "$0/run.err"; sleep 600
done' "$lab" "$target" "$(realpath ./target/release/hollowmark)" > /dev/null 2>&1 < /dev/null &
echo "lab $name: $ticks ticks, $what (pid $!)"
echo "code: $code"
