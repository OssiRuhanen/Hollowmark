#!/usr/bin/env python3
"""DPO on a day-model LoRA (from dpo_data.py pairs): starts from an adapter (ft1031b), which is also the
reference; reference log-probs are taken in a first pass before any update. Sequence log-prob comes
from the fused loss (-mean CE x tokens), so logits are never held. Loss = DPO + alpha x NLL on chosen.
Runs in the hollowmark-ft container, never beside vLLM.
Usage: dpo.py <pairs.jsonl> <adapter dir> <out dir> [--beta 0.1] [--lr 2e-5] [--accum 8] [--alpha 0.2] [--epochs 1]
   or: dpo.py --jobs jobs.jsonl  (lines {"data", "adapter", "out"}: one load of the base, an adapter each)"""
import argparse, json, math, os, random, sys, threading, time

a = argparse.ArgumentParser()
a.add_argument("data", nargs="?")
a.add_argument("adapter", nargs="?")
a.add_argument("out", nargs="?")
a.add_argument("--jobs")
a.add_argument("--epochs", type=int, default=1)
a.add_argument("--base", default="/root/.cache/huggingface/hub/models--Qwen--Qwen3.6-35B-A3B/snapshots/995ad96eacd98c81ed38be0c5b274b04031597b0")
a.add_argument("--rank", type=int, default=32)
a.add_argument("--beta", type=float, default=0.1)
a.add_argument("--alpha", type=float, default=0.2)
a.add_argument("--lr", type=float, default=2e-5)
a.add_argument("--accum", type=int, default=8)
a.add_argument("--max-tokens", type=int, default=7500)
a.add_argument("--limit", type=int, default=0)
a.add_argument("--min-free-gib", type=float, default=12)
a.add_argument("--save-every", type=int, default=20)
o = a.parse_args()


def free_gib():
    for l in open("/proc/meminfo"):
        if l.startswith("MemAvailable:"):
            return int(l.split()[1]) / 2**20
    return 0


def watch():
    while True:
        if free_gib() < o.min_free_gib:
            print(f"[watchdog] only {free_gib():.1f} GiB free; stopping", file=sys.stderr, flush=True)
            os._exit(3)
        time.sleep(2)


threading.Thread(target=watch, daemon=True).start()
for v in ("WORLD_SIZE", "RANK", "LOCAL_RANK", "MASTER_ADDR", "MASTER_PORT"):
    os.environ.pop(v, None)
from unsloth import FastLanguageModel  # noqa: E402
import torch  # noqa: E402
import torch.nn.functional as F  # noqa: E402
import unsloth_zoo.tokenizer_utils  # noqa: E402
import transformers.modeling_utils  # noqa: E402
from safetensors import safe_open  # noqa: E402
from safetensors.torch import load_file  # noqa: E402
from peft import set_peft_model_state_dict  # noqa: E402

unsloth_zoo.tokenizer_utils.fix_untrained_tokens = lambda *a, **k: None


class EagerShard:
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
    target_modules=["q_proj", "k_proj", "v_proj", "o_proj"], target_parameters=[],
    use_gradient_checkpointing="unsloth", random_state=3407)


def run(data, adapter, out):
    sd = load_file(os.path.join(adapter, "adapter_model.safetensors"))
    res = set_peft_model_state_dict(model, sd)
    lora_keys = [k for k, _ in model.named_parameters() if "lora_" in k]
    print(f"adapter: {len(sd)} tensors loaded into {len(lora_keys)} lora params; unexpected {len(res.unexpected_keys)}", flush=True)
    assert len(res.unexpected_keys) == 0 and len(sd) == len(lora_keys), res.unexpected_keys[:5]

    pairs = []
    for l in open(data):
        r = json.loads(l)
        head = tok.apply_chat_template([{"role": "system", "content": r["system"]}, {"role": "user", "content": r["prompt"]}],
                                       tokenize=False, add_generation_prompt=True, enable_thinking=True)
        p = tok(head, add_special_tokens=False)["input_ids"]
        c = tok(f"{r['chosen_think']}\n</think>\n\n{r['chosen']}<|im_end|>\n", add_special_tokens=False)["input_ids"]
        j = tok(f"{r['rejected_think']}\n</think>\n\n{r['rejected']}<|im_end|>\n", add_special_tokens=False)["input_ids"]
        if len(p) + max(len(c), len(j)) <= o.max_tokens:
            pairs.append((p, c, j))
    random.Random(5).shuffle(pairs)
    if o.limit:
        pairs = pairs[:o.limit]
    print(f"{len(pairs)} pairs fit {o.max_tokens} tokens; mean prompt {sum(len(p) for p, _, _ in pairs) / len(pairs):.0f}", flush=True)


    def logp(p, c):
        ids = torch.tensor([p + c], device="cuda")
        labels = torch.tensor([[-100] * len(p) + c], device="cuda")
        loss = model(input_ids=ids, labels=labels).loss
        return -loss * len(c), loss


    os.makedirs(out, exist_ok=True)
    log = open(os.path.join(out, "train.log"), "a")
    ref_path = os.path.join(out, "ref.json")
    t0 = time.time()
    if os.path.exists(ref_path):
        ref = json.load(open(ref_path))
    else:
        model.eval()
        ref = []
        with torch.no_grad():
            for i, (p, c, j) in enumerate(pairs):
                ref.append((logp(p, c)[0].item(), logp(p, j)[0].item()))
                if (i + 1) % 50 == 0:
                    print(f"ref {i + 1}/{len(pairs)} elapsed {(time.time() - t0) / 60:.1f}m", flush=True)
        json.dump(ref, open(ref_path, "w"))
    print(f"reference done in {(time.time() - t0) / 60:.1f}m", flush=True)

    params = [p for p in model.parameters() if p.requires_grad]
    opt = torch.optim.AdamW(params, lr=o.lr, weight_decay=0.0)
    pairs = pairs * o.epochs
    ref = ref * o.epochs
    total = max(1, len(pairs) // o.accum)
    warm = max(1, total // 10)
    sched = torch.optim.lr_scheduler.LambdaLR(opt, lambda s: (s + 1) / warm if s < warm else 0.5 * (1 + math.cos(math.pi * (s - warm) / max(1, total - warm))))
    model.train()
    t0, seen = time.time(), 0
    for step in range(total):
        acc = marg = tot = 0.0
        for k in range(step * o.accum, min(len(pairs), (step + 1) * o.accum)):
            p, c, j = pairs[k]
            pc, nll = logp(p, c)
            pj, _ = logp(p, j)
            z = o.beta * ((pc - ref[k][0]) - (pj - ref[k][1]))
            loss = (-F.logsigmoid(z) + o.alpha * nll) / o.accum
            loss.backward()
            tot += loss.item()
            acc += float(z.item() > 0) / o.accum
            marg += z.item() / o.beta / o.accum
            seen += 2 * len(p) + len(c) + len(j)
        torch.nn.utils.clip_grad_norm_(params, 1.0)
        opt.step()
        sched.step()
        opt.zero_grad(set_to_none=True)
        line = f"step {step + 1}/{total} loss {tot:.4f} acc {acc:.2f} margin {marg:.2f} lr {sched.get_last_lr()[0]:.2e} tok/s {seen / (time.time() - t0):.0f} free {free_gib():.0f}GiB elapsed {(time.time() - t0) / 60:.1f}m"
        print(line, flush=True)
        log.write(line + "\n")
        log.flush()
        if (step + 1) % o.save_every == 0 or step + 1 == total:
            model.save_pretrained(os.path.join(out, f"step-{step + 1}"))
    model.save_pretrained(os.path.join(out, "final"))
    print("done", flush=True)


jobs = [json.loads(l) for l in open(o.jobs)] if o.jobs else [{"data": o.data, "adapter": o.adapter, "out": o.out}]
for j in jobs:
    print(f"job {j['out']}", flush=True)
    run(j["data"], j["adapter"], j["out"])
