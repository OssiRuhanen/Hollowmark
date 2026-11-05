#!/usr/bin/env python3
"""The day model's fast evaluation: every held-out prompt asked as play asks it (local vLLM, thinking
on), each reply judged by the engine on the world it was asked in (`hollowmark judge`), as play would
act on it. Minutes and no cloud calls, against hours for a pair of 96-tick labs.
Held-out: worlds/lab/ft/research/heldout/s<N>/h<H>/ = w1 backups 1136-1154 played on through their
sessions' recorded replies and frozen 0-15 hours later (6 hours each); never train on those sessions.
Reported, per 100 decisions: failed (refused, or no parseable reply), wait (a "wait" at full health),
idle (wait + rest + sleep), talk, trade (verbs below) and score = 100 - failed - wait.
Usage: eval.py <model> [--samples 1] [--parallel 48] [--tag x]   (model as served, e.g. ft1031b-dpo3)
Rows: worlds/lab/ft/research/evals/<model>[-tag].jsonl (resumes); summary line appended to evals.tsv."""
import argparse, glob, json, os, re, subprocess, sys, time, urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RES = f"{ROOT}/worlds/lab/ft/research"
TRADE = {"stall", "hawk", "sell", "buy", "deposit", "order", "offer", "perform", "preach", "give"}
a = argparse.ArgumentParser()
a.add_argument("model")
a.add_argument("--samples", type=int, default=1)
a.add_argument("--parallel", type=int, default=48)
a.add_argument("--tag", default="")
a.add_argument("--url", default="http://127.0.0.1:8001/v1/chat/completions")
o = a.parse_args()
SYSTEM = json.loads('"' + re.search(r'const DAY_SYSTEM: &str = "(.*?)";\n', open(f"{ROOT}/src/view.rs").read(), re.S).group(1) + '"')


def rendered(rows):
    """{dir: [who]} -> {(dir, who): prompt} rendered now by the engine that judges: prompts.jsonl was
    written by the engine of its day, and a later engine may number the menu otherwise (Nov 5 2026:
    19 of 36 menus had moved after a week of Logos's changes, and refusals read 16% instead of 10%)."""
    out = {}
    for d, whos in rows.items():
        inp = "".join(json.dumps({"who": w}) + "\n" for w in whos)
        res = subprocess.run([f"{ROOT}/target/release/hollowmark", "judge", d, "--render"], input=inp, capture_output=True, text=True, check=True).stdout
        for l in res.splitlines():
            r = json.loads(l)
            out[(d, r["who"])] = r["prompt"]
    return out

asks = []
for f in sorted(glob.glob(f"{RES}/heldout/s*/prompts.jsonl")):
    for line in open(f):
        r = json.loads(line)
        for k in range(o.samples):
            asks.append({"key": f"{os.path.basename(os.path.dirname(f))}/{r['at']}/{r['who']}/{k}", "dir": f"{os.path.dirname(f)}/{r['at']}", "who": r["who"], "prompt": r["prompt"]})
whos = defaultdict(set)
for x in asks:
    whos[x["dir"]].add(x["who"])
fresh = rendered({d: sorted(w) for d, w in whos.items()})
for x in asks:
    x["prompt"] = fresh[(x["dir"], x["who"])]
os.makedirs(f"{RES}/evals", exist_ok=True)
out_path = f"{RES}/evals/{o.model}{'-' + o.tag if o.tag else ''}.jsonl"
done = {}
if os.path.exists(out_path):
    for line in open(out_path):
        r = json.loads(line)
        done[r["key"]] = r
todo = [x for x in asks if x["key"] not in done]


def ask(x):
    body = {"model": o.model, "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": x["prompt"]}],
            "max_tokens": 12000, "chat_template_kwargs": {"enable_thinking": True}}
    for wait in (5, 10, 20, 40, 80, 160, 0):
        try:
            req = urllib.request.Request(o.url, json.dumps(body).encode(), {"Content-Type": "application/json"})
            v = json.load(urllib.request.urlopen(req, timeout=900))
            return x, v["choices"][0]["message"].get("content") or "", v["usage"]["completion_tokens"]
        except Exception as e:
            if not wait:
                raise RuntimeError(f"model server: {e}")
            time.sleep(wait)


t0 = time.time()
print(f"{o.model}: {len(asks)} asks, {len(todo)} to do", file=sys.stderr, flush=True)
replies = []
with ThreadPoolExecutor(o.parallel) as ex:
    for i, r in enumerate(ex.map(ask, todo), 1):
        replies.append(r)
        if i % 200 == 0:
            print(f"  {i}/{len(todo)} {time.time() - t0:.0f}s", file=sys.stderr, flush=True)
by_dir = defaultdict(list)
for x, reply, toks in replies:
    by_dir[x["dir"]].append((x, reply, toks))
with open(out_path, "a") as out:
    for d, rows in by_dir.items():
        inp = "".join(json.dumps({"who": x["who"], "reply": reply}) + "\n" for x, reply, _ in rows)
        judged = subprocess.run([f"{ROOT}/target/release/hollowmark", "judge", d], input=inp, capture_output=True, text=True, check=True).stdout.splitlines()
        for (x, reply, toks), j in zip(rows, judged):
            j = json.loads(j)
            r = {"key": x["key"], "who": x["who"], "verb": j["verb"], "wait": j["wait"], "failed": j["failed"], "tokens": toks, "reply": reply}
            done[r["key"]] = r
            out.write(json.dumps(r, ensure_ascii=False) + "\n")

rows = [done[x["key"]] for x in asks]
n = len(rows)
pc = lambda k: round(100 * k / n, 2)
m = {"model": o.model + (f"-{o.tag}" if o.tag else ""), "n": n,
     "failed": pc(sum(bool(r["failed"]) for r in rows)), "wait": pc(sum(r["wait"] for r in rows)),
     "idle": pc(sum(r["wait"] or r["verb"] in ("rest", "sleep") for r in rows)),
     "talk": pc(sum(r["verb"] == "talk" for r in rows)), "trade": pc(sum(r["verb"] in TRADE for r in rows)),
     "tokens": round(sum(r["tokens"] for r in rows) / n), "secs": round(time.time() - t0)}
m["score"] = round(100 - m["failed"] - m["wait"], 2)
print(json.dumps(m))
new = not os.path.exists(f"{RES}/evals.tsv")
with open(f"{RES}/evals.tsv", "a") as f:
    if new:
        f.write("\t".join(["date", *m.keys()]) + "\n")
    f.write("\t".join([time.strftime("%F %H:%M"), *map(str, m.values())]) + "\n")
