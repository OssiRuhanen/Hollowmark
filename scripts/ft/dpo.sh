#!/usr/bin/env bash
# DPO on a day-model adapter (scripts/ft/dpo.py) in the training container: stops vLLM, trains from
# <adapter> (also the reference), then serves <adapter> beside the new one.
# Usage: scripts/ft/dpo.sh <pairs.jsonl> <adapter name, e.g. ft1031b> <out name> [dpo.py args...]
#   scripts/ft/dpo.sh worlds/lab/ft/dpo-pairs-1031b.jsonl ft1031b ft1031b-dpo2 --lr 2e-5 --alpha 1.0
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd); root=$(cd "$here/../.." && pwd)
data=$(realpath "$1"); base=$2; name=$3; shift 3
out=$root/worlds/lab/ft/$name; mkdir -p "$out"
docker stop hollowmark-day >/dev/null 2>&1
sync; sudo -n sh -c 'echo 3 > /proc/sys/vm/drop_caches' 2>/dev/null || true
docker run --rm --name hollowmark-ft --gpus all --ipc=host --ulimit memlock=-1 --ulimit stack=67108864 \
  -v "$HOME/.cache/huggingface:/root/.cache/huggingface" -e HF_HOME=/root/.cache/huggingface -e HF_HUB_OFFLINE=1 \
  -v "$here:/ft:ro" -v "$data:/data.jsonl:ro" -v "$root/worlds/lab/ft/$base/final:/adapter:ro" -v "$out:/out" \
  hollowmark-ft python /ft/dpo.py /data.jsonl /adapter /out "$@"
status=$?
"$here/serve.sh" "$base=$base/final" "$name=$name/final"
exit $status
