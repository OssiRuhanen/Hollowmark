#!/usr/bin/env bash
# Run N sessions back to back on one world, keeping a log per session.
# Usage: scripts/sessions.sh worlds/valley 5 [ticks]
set -euo pipefail
world=$1; n=${2:-1}; ticks=${3:-30}
bin=./target/release/hollowmark
mkdir -p "$world/logs"
for i in $(seq 1 "$n"); do
  stamp=$(date +%Y%m%dT%H%M%S)
  echo "[$stamp] session $i/$n on $world"
  "$bin" run "$world" --ticks "$ticks" > "$world/logs/$stamp.report.md" 2> "$world/logs/$stamp.log"
done
