#!/usr/bin/env bash
# Restarts the local model server when it is stuck. vLLM froze on Nov 5, 9 and 10 2026: requests
# running, no new token for hours, the API still up and the GPU busy, so Docker never restarted it
# (w1 lost its local model each time, and stood still on Nov 10). A server with requests running
# and no generated token for 3 minutes is restarted; one stopped (training) or up for under 10
# minutes is left alone. One watcher at a time; serve.sh, research.sh and cycle.sh start it.
# Log: worlds/lab/ft/watch.log
root=$(cd "$(dirname "$0")/../.." && pwd)
exec 9> /tmp/hollowmark-watch.lock; flock -n 9 || exit 0
last="" same=0
while sleep 60; do
  [ "$(docker inspect -f '{{.State.Running}}' hollowmark-day 2>/dev/null)" = true ] || { same=0; continue; }
  up=$(( $(date +%s) - $(date -d "$(docker inspect -f '{{.State.StartedAt}}' hollowmark-day)" +%s) ))
  [ "$up" -gt 600 ] || { same=0; continue; }
  m=$(curl -s -m 20 127.0.0.1:8001/metrics)
  run=$(awk '/^vllm:num_requests_running/ {s+=$2} END {print s+0}' <<< "$m"); tok=$(awk '/^vllm:generation_tokens_total/ {s+=$2} END {print s+0}' <<< "$m")
  if [ "${run%.*}" -gt 0 ] && [ "$tok" = "$last" ]; then same=$((same + 1)); else same=0; fi
  last=$tok
  # Nov 25-30 2026 it hung another way: nothing running, the GPU at 96%, every request timed out
  # before reaching the engine, so w1's days went to Luna for five days. An idle server must answer.
  if [ "${run%.*}" -eq 0 ] && ! curl -sf -m 60 127.0.0.1:8001/v1/completions -H 'content-type: application/json' \
       -d '{"model":"qwen36-35b-a3b","prompt":"Hi","max_tokens":1}' > /dev/null; then
    same=3; run="0 (no answer to a probe)"
  fi
  if [ $same -ge 3 ]; then
    echo "[$(date +%F' '%H:%M)] vLLM stuck ($run running, no token for 3 min); restarting it" >> "$root/worlds/lab/ft/watch.log"
    docker restart hollowmark-day > /dev/null; same=0
  fi
done
