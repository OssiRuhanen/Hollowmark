"""Shared Qwen LoRA setup for the training container's unified memory."""
import os, sys, threading, time

BASE = "/root/.cache/huggingface/hub/models--Qwen--Qwen3.6-35B-A3B/snapshots/995ad96eacd98c81ed38be0c5b274b04031597b0"


def free_gib():
    for l in open("/proc/meminfo"):
        if l.startswith("MemAvailable:"):
            return int(l.split()[1]) / 2**20
    return 0


def watch(min_free_gib):
    # Running the unified memory out hangs the box with no log: stop well before that.
    while True:
        if free_gib() < min_free_gib:
            print(f"[watchdog] only {free_gib():.1f} GiB free; stopping", file=sys.stderr, flush=True)
            os._exit(3)
        time.sleep(2)


def prepare_training(min_free_gib):
    threading.Thread(target=watch, args=(min_free_gib,), daemon=True).start()

    for v in ("WORLD_SIZE", "RANK", "LOCAL_RANK", "MASTER_ADDR", "MASTER_PORT"):
        os.environ.pop(v, None)


class EagerShard:
    """Each shard read whole straight to the GPU and dropped from the page cache: lazily mapped,
    the shards' pages and the GPU copies held the weights twice over in the unified memory
    (loading stopped by the watchdog at 16%; github.com/kreuzhofer/dgx-spark-unsloth-qwen3.5-training)."""

    def __init__(self, filename, framework="pt", device="cpu", **_):
        from safetensors import safe_open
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


def load_lora(o):
    from unsloth import FastLanguageModel
    import torch
    import unsloth_zoo.tokenizer_utils
    import transformers.modeling_utils

    # It scans embeddings still on the meta device and crashes; Qwen's vocabulary has no untrained rows.
    unsloth_zoo.tokenizer_utils.fix_untrained_tokens = lambda *a, **k: None
    transformers.modeling_utils.safe_open = EagerShard

    model, tok = FastLanguageModel.from_pretrained(o.base, max_seq_length=o.max_tokens, load_in_4bit=False, load_in_16bit=True, dtype=torch.bfloat16,
                                                   device_map={"": 0}, attn_implementation="sdpa")
    tok = getattr(tok, "tokenizer", tok)
    model = FastLanguageModel.get_peft_model(
        model, r=o.rank, lora_alpha=2 * o.rank, lora_dropout=0.0, bias="none",
        target_modules=["q_proj", "k_proj", "v_proj", "o_proj"],
        target_parameters=[],  # without it Unsloth adds LoRA to all experts as well
        use_gradient_checkpointing="unsloth", random_state=3407)
    return model, tok
