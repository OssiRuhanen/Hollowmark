#!/usr/bin/env bash
# (Re)create the local model server: vLLM on the GX10 with Qwen3.6-35B-A3B NVFP4, as measured
# for play (MTP 3 and CUDA graphs: 3 s a decision against 7; prefix caching off, it crashed once
# and hit 0.5% on this hybrid model). Async scheduling off (MTP turns it on unasked): the engine
# froze 2-6 times a day since November, running requests and no token, as vLLM #40350 with this
# model, MTP and async (Dec 7 2026, a trial; about 18% slower in a burst test, 16.5 s vs 14.0).
# Day adapters from worlds/lab/ft are served by name:
#   scripts/ft/serve.sh a3000=a3000/final      -> model "local:a3000" in play and in labs
# With no adapters the base model alone is served, as "local:qwen36-35b-a3b".
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
lora=()
if [ $# -gt 0 ]; then
  mods=(); for a in "$@"; do mods+=("${a%%=*}=/adapters/${a#*=}"); done
  # Characters' own talk adapters beside the day model's (persona_night.sh): 4 share a batch, the rest
  # wait in memory. 12 on the GPU took the machine's last memory as vLLM loaded (Dec 8 2026).
  lora=(--enable-lora --max-lora-rank 32 --max-loras $(( $# < 4 ? ($# > 2 ? $# : 2) : 4 )) --max-cpu-loras $(( $# > 4 ? $# : 4 )) --lora-modules "${mods[@]}")
fi
# A stuck server is restarted by the watcher (one at a time, it outlives this script).
setsid "$root/scripts/ft/watch.sh" > /dev/null 2>&1 < /dev/null &
docker rm -f hollowmark-day >/dev/null 2>&1 || true
docker run -d --restart unless-stopped --name hollowmark-day --gpus all --ipc=host --shm-size=32g \
  --ulimit memlock=-1 --ulimit stack=67108864 -p 127.0.0.1:8001:8001 \
  -v "$HOME/.cache/huggingface:/root/.cache/huggingface" -v "$root/worlds/lab/ft:/adapters:ro" -e HF_HOME=/root/.cache/huggingface \
  vllm-moet-gx10:sm121-v024-stream \
  /root/.cache/huggingface/hub/models--nvidia--Qwen3.6-35B-A3B-NVFP4/snapshots/1355db6a052410cfd62085d94b58866fd0f2c3c5 \
  --served-model-name qwen36-35b-a3b --host 0.0.0.0 --port 8001 --trust-remote-code --quantization modelopt \
  --kv-cache-dtype fp8 --attention-backend flashinfer --gpu-memory-utilization 0.55 --max-model-len 32768 \
  --max-num-seqs 64 --max-num-batched-tokens 16384 --enable-chunked-prefill --no-async-scheduling \
  --no-enable-prefix-caching --load-format fastsafetensors --reasoning-parser qwen3 \
  --speculative-config '{"method":"mtp","num_speculative_tokens":3}' "${lora[@]}" >/dev/null
for _ in $(seq 1 120); do
  curl -sf 127.0.0.1:8001/v1/models >/dev/null && { curl -s 127.0.0.1:8001/v1/models | python3 -c "import json,sys; print('serving', [m['id'] for m in json.load(sys.stdin)['data']])"; exit 0; }
  sleep 5
done
echo "server did not come up; docker logs hollowmark-day" >&2; exit 1
