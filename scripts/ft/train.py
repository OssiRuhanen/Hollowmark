#!/usr/bin/env python3
"""LoRA on the bf16 Qwen3.6-35B-A3B for day decisions, without thinking or with a brief thought: attention projections
only (vLLM serves those on the NVFP4 base), loss on the reply alone, prompts as play sends them.
Runs in the training container (scripts/ft/train.sh), never beside vLLM: the two do not fit the
unified memory together, and running it out hangs the machine.
Usage: train.py <data.jsonl> <out dir> [--steps N] [--rank 32] [--lr 2e-4] [--accum 16]"""
import argparse, json, math, os, random, sys, threading, time

a = argparse.ArgumentParser()
a.add_argument("data")
a.add_argument("out")
a.add_argument("--base", default="/root/.cache/huggingface/hub/models--Qwen--Qwen3.6-35B-A3B/snapshots/995ad96eacd98c81ed38be0c5b274b04031597b0")
a.add_argument("--rank", type=int, default=32)
a.add_argument("--lr", type=float, default=2e-4)
a.add_argument("--accum", type=int, default=16)
a.add_argument("--epochs", type=float, default=1.0)
a.add_argument("--max-tokens", type=int, default=8192)
a.add_argument("--min-free-gib", type=float, default=12)
a.add_argument("--save-every", type=int, default=20, help="optimizer steps")
o = a.parse_args()


def free_gib():
    for l in open("/proc/meminfo"):
        if l.startswith("MemAvailable:"):
            return int(l.split()[1]) / 2**20
    return 0


def watch():
    # Running the unified memory out hangs the box with no log: stop well before that.
    while True:
        if free_gib() < o.min_free_gib:
            print(f"[watchdog] only {free_gib():.1f} GiB free; stopping", file=sys.stderr, flush=True)
            os._exit(3)
        time.sleep(2)


threading.Thread(target=watch, daemon=True).start()

for v in ("WORLD_SIZE", "RANK", "LOCAL_RANK", "MASTER_ADDR", "MASTER_PORT"):
    os.environ.pop(v, None)
from unsloth import FastLanguageModel  # noqa: E402  (before transformers, as unsloth asks)
import torch  # noqa: E402
import unsloth_zoo.tokenizer_utils  # noqa: E402
import transformers.modeling_utils  # noqa: E402
from safetensors import safe_open  # noqa: E402

# It scans embeddings still on the meta device and crashes; Qwen's vocabulary has no untrained rows.
unsloth_zoo.tokenizer_utils.fix_untrained_tokens = lambda *a, **k: None


class EagerShard:
    """Each shard read whole straight to the GPU and dropped from the page cache: lazily mapped,
    the shards' pages and the GPU copies held the weights twice over in the unified memory
    (loading stopped by the watchdog at 16%; github.com/kreuzhofer/dgx-spark-unsloth-qwen3.5-training)."""

    def __init__(self, filename, framework="pt", device="cpu", **_):
        with safe_open(filename, framework=framework, device="cuda:0" if device == "cpu" else device) as f:
            self.t = {k: f.get_tensor(k) for k in f.keys()}
        fd = os.open(str(filename), os.O_RDONLY)
        os.posix_fadvise(fd, 0, os.fstat(fd).st_size, os.POSIX_FADV_DONTNEED)
        os.close(fd)

    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False

    def keys(self):
        return list(self.t)

    def get_slice(self, k):
        return self.t[k]

    def get_tensor(self, k):
        return self.t[k]


transformers.modeling_utils.safe_open = EagerShard

model, tok = FastLanguageModel.from_pretrained(o.base, max_seq_length=o.max_tokens, load_in_4bit=False, load_in_16bit=True, dtype=torch.bfloat16,
                                               device_map={"": 0}, attn_implementation="sdpa")
tok = getattr(tok, "tokenizer", tok)
model = FastLanguageModel.get_peft_model(
    model, r=o.rank, lora_alpha=2 * o.rank, lora_dropout=0.0, bias="none",
    target_modules=["q_proj", "k_proj", "v_proj", "o_proj"],
    target_parameters=[],  # without it Unsloth adds LoRA to all experts as well
    use_gradient_checkpointing="unsloth", random_state=3407)
model.print_trainable_parameters()

rows = [json.loads(l) for l in open(o.data)]
examples = []
for r in rows:
    # A brief thought (scripts/ft/teach.py --think) is taught inside the template's open <think>.
    head = tok.apply_chat_template([{"role": "system", "content": r["system"]}, {"role": "user", "content": r["prompt"]}],
                                   tokenize=False, add_generation_prompt=True, enable_thinking="think" in r)
    p = tok(head, add_special_tokens=False)["input_ids"]
    c = tok((f"{r['think']}\n</think>\n\n" if "think" in r else "") + r["reply"] + "<|im_end|>\n", add_special_tokens=False)["input_ids"]
    if len(p) + len(c) <= o.max_tokens:
        examples.append((p, c))
print(f"{len(examples)} of {len(rows)} examples fit {o.max_tokens} tokens; mean {sum(len(p) + len(c) for p, c in examples) / len(examples):.0f} tokens", flush=True)

params = [p for p in model.parameters() if p.requires_grad]
opt = torch.optim.AdamW(params, lr=o.lr, weight_decay=0.0)
total = math.ceil(len(examples) * o.epochs / o.accum)
warm = max(1, total // 30)
sched = torch.optim.lr_scheduler.LambdaLR(opt, lambda s: (s + 1) / warm if s < warm else 0.5 * (1 + math.cos(math.pi * (s - warm) / max(1, total - warm))))
order = [i for _ in range(math.ceil(o.epochs)) for i in random.Random(5).sample(range(len(examples)), len(examples))][:total * o.accum]

model.train()
os.makedirs(o.out, exist_ok=True)
log = open(os.path.join(o.out, "train.log"), "a")
t0, seen, run_loss = time.time(), 0, 0.0
for step in range(total):
    for i in order[step * o.accum:(step + 1) * o.accum]:
        p, c = examples[i]
        ids = torch.tensor([p + c], device="cuda")
        labels = torch.tensor([[-100] * len(p) + c], device="cuda")
        loss = model(input_ids=ids, labels=labels).loss / o.accum
        loss.backward()
        run_loss += loss.item()
        seen += len(p) + len(c)
    torch.nn.utils.clip_grad_norm_(params, 1.0)
    opt.step()
    sched.step()
    opt.zero_grad(set_to_none=True)
    line = f"step {step + 1}/{total} loss {run_loss:.4f} lr {sched.get_last_lr()[0]:.2e} tok/s {seen / (time.time() - t0):.0f} free {free_gib():.0f}GiB elapsed {(time.time() - t0) / 60:.1f}m"
    print(line, flush=True)
    log.write(line + "\n")
    log.flush()
    run_loss = 0.0
    if (step + 1) % o.save_every == 0 or step + 1 == total:
        model.save_pretrained(os.path.join(o.out, f"step-{step + 1}"))
model.save_pretrained(os.path.join(o.out, "final"))
print("done", flush=True)
