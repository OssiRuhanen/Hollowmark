#!/usr/bin/env bash
# Train a day-model LoRA: stops the local model server (the two do not fit the memory together),
# builds the training image once, runs scripts/ft/train.py, and starts the server again.
# Usage: scripts/ft/train.sh <data.jsonl> <out dir> [train.py args...]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
data=$(realpath "$1"); out=$(realpath -m "$2"); shift 2
mkdir -p "$out"
docker image inspect hollowmark-ft >/dev/null 2>&1 || docker build -t hollowmark-ft "$here"
running=$(docker ps -q -f name=^hollowmark-day$)
[ -n "$running" ] && docker stop hollowmark-day >/dev/null
# A full page cache made accelerate offload weights to the CPU (15x slower, nonsense out).
sync; sudo -n sh -c 'echo 3 > /proc/sys/vm/drop_caches' 2>/dev/null || true
status=0
docker run --rm --name hollowmark-ft --gpus all --ipc=host --ulimit memlock=-1 --ulimit stack=67108864 \
  -v "$HOME/.cache/huggingface:/root/.cache/huggingface" -e HF_HOME=/root/.cache/huggingface -e HF_HUB_OFFLINE=1 \
  -v "$root/scripts/ft:/ft:ro" -v "$data:/data.jsonl:ro" -v "$out:/out" \
  hollowmark-ft python /ft/train.py /data.jsonl /out "$@" || status=$?
[ -n "$running" ] && docker start hollowmark-day >/dev/null
exit $status
