#!/usr/bin/env bash
# Players speak with their own characters on the site (or with the speak tool); each character answers
# as themselves, through the night model, from the world as it stands (read only: the talk reaches
# them through the mailbox while the world plays). The binary and content are the loop's worktree's,
# reset to origin/main each round.
# Usage: setsid nohup scripts/voice.sh <world dir> >> <world dir>/voice.log 2>&1 < /dev/null &
# Stop: touch <world>/voice.STOP
set -uo pipefail
world=$(realpath "$1")
repo=$(realpath "$(dirname "$0")/..")
tree=${LOGOS_TREE:-$(dirname "$repo")/hollowmark-logos}
model=${VOICE_MODEL:-gpt-6.1-sol}
rm -f "$world/voice.STOP"
while [ ! -e "$world/voice.STOP" ]; do
  "$tree/target/release/hollowmark" --content "$tree/content" site voice "$world" --model "$model" || echo "[$(date +%H:%M)] voice pass failed"
  sleep 5
done
