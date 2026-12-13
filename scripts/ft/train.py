#!/usr/bin/env python3
"""LoRA on the bf16 Qwen3.6-35B-A3B for day decisions, without thinking or with a brief thought: attention projections
only (vLLM serves those on the NVFP4 base), loss on the reply alone, prompts as play sends them.
Runs in the training container (scripts/ft/train.sh), never beside vLLM: the two do not fit the
unified memory together, and running it out hangs the machine.
Usage: train.py <data.jsonl> <out dir> [--steps N] [--rank 32] [--lr 2e-4] [--accum 16]"""
import argparse, json, math, os, random, time
from qwen_lora import BASE, free_gib, load_lora, prepare_training

a = argparse.ArgumentParser()
a.add_argument("data")
a.add_argument("out")
a.add_argument("--base", default=BASE)
a.add_argument("--rank", type=int, default=32)
a.add_argument("--lr", type=float, default=2e-4)
a.add_argument("--accum", type=int, default=16)
a.add_argument("--epochs", type=float, default=1.0)
a.add_argument("--max-tokens", type=int, default=8192)
a.add_argument("--min-free-gib", type=float, default=12)
a.add_argument("--save-every", type=int, default=20, help="optimizer steps")
o = a.parse_args()

prepare_training(o.min_free_gib)
import unsloth  # noqa: E402,F401  (before torch and transformers)
import torch  # noqa: E402

model, tok = load_lora(o)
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
