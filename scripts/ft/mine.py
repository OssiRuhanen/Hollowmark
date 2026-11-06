#!/usr/bin/env python3
"""DPO pairs from the training pool (worlds/lab/ft/research/pool/s<N>/h<H>: w1 backups after the
held-out ones, frozen as eval.py's are). The student answers each prompt --samples times as play
asks it; the engine judges every sample on the world it was asked in. A refused sample (or a wait at
full health with --waits) is rejected; chosen is the student's own sample the engine took (--chosen
self), else the teacher's (DeepSeek V4 Flash told why it failed, its brief thought), which the engine
must take too. dpo_data.py took labs' failures and never checked the teacher's reply.
Usage: mine.py <student> <out.jsonl> [--sessions 6] [--samples 4] [--chosen self|teacher|both]
  [--waits] [--no-talk] [--max-pairs 400] [--same-verb no|prefer|only] [--parallel 24]
Self-chosen pairs paired a refused trade with whatever the student did instead, mostly a gather:
r05-r07 learned to gather (gather 15 -> 24-33% of replies, exchange 12.6 -> 7%, Nov 6 2026), so
--same-verb. --sessions 0 or --max-pairs 0 mines nothing (for runs on extra pairs only)."""
import argparse, glob, json, os, random, re, subprocess, sys, time, urllib.request
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RES = f"{ROOT}/worlds/lab/ft/research"
a = argparse.ArgumentParser()
a.add_argument("student")
a.add_argument("out")
a.add_argument("--sessions", type=int, default=6, help="newest pool sessions to draw from")
a.add_argument("--samples", type=int, default=4)
a.add_argument("--chosen", default="both", choices=["self", "teacher", "both"])
a.add_argument("--waits", action="store_true")
a.add_argument("--no-talk", action="store_true")
a.add_argument("--max-pairs", type=int, default=400)
a.add_argument("--same-verb", default="no", choices=["no", "prefer", "only"],
               help="chosen own sample: prefer (or only take) one with the rejected one's verb, a trade done right over a gather")
a.add_argument("--parallel", type=int, default=24)
a.add_argument("--seed", type=int, default=0)
o = a.parse_args()
SYSTEM = json.loads('"' + re.search(r'const DAY_SYSTEM: &str = "(.*?)";\n', open(f"{ROOT}/src/view.rs").read(), re.S).group(1) + '"')
KEY = open(os.path.expanduser("~/.config/hollowmark/openrouter-key")).read().strip()
TALK = re.compile(r"^You talked (lately|with)")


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
HINT = "\n\n== NOTE ==\nThe move {move} was already tried in exactly this situation and the world refused it: \"{why}\". Choose the move you would make knowing that (another move, or the same verb with args that will work)."
WAIT = "\n\n== NOTE ==\nYou are about to wait ({move}), which does no work. Look again at your plan, goals, needs and options and choose the move that does the most good this hour. Wait only if nothing useful can be done here meanwhile."
BRIEF = """Below is a player's long private reasoning before a move in a game, and the move it reached. Rewrite the reasoning as the player's own brief inner thought, at most 80 words, first person, keeping only what decides the move: the facts from their view it rests on (needs, goods, people, places, the plan) and why this move over the others. No new facts. Never mention an earlier attempt, a refusal, a note or a failure: the player simply sees from their view what will work. Reply with the thought only."""


def post(url, body, key=None, timeout=900):
    h = {"Content-Type": "application/json"}
    if key:
        h["Authorization"] = f"Bearer {key}"
    for wait in (5, 10, 20, 40, 80, 160, 0):
        try:
            return json.load(urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode(), h), timeout=timeout))
        except Exception:
            if not wait:
                raise
            time.sleep(wait)


def flash(messages, reasoning):
    body = {"model": "deepseek/deepseek-v4-flash", "messages": messages, "max_tokens": 12000 if reasoning else 400,
            "reasoning": {"effort": reasoning} if reasoning else {"enabled": False},
            "provider": {"order": ["deepinfra", "digitalocean", "crusoe", "gmicloud"], "allow_fallbacks": False}}
    m = post("https://openrouter.ai/api/v1/chat/completions", body, KEY)["choices"][0]["message"]
    return m.get("content") or "", m.get("reasoning") or ""


def judge(d, rows):
    """rows: [(who, reply)] judged on the frozen world d -> [{verb, wait, failed}]"""
    inp = "".join(json.dumps({"who": w, "reply": r}) + "\n" for w, r in rows)
    out = subprocess.run([f"{ROOT}/target/release/hollowmark", "judge", d], input=inp, capture_output=True, text=True, check=True).stdout
    return [json.loads(l) for l in out.splitlines()]


def bad(j):
    if j["failed"]:
        return not (o.no_talk and TALK.match(j["failed"]))
    return o.waits and j["wait"]


def good(j):
    return not j["failed"] and not j["wait"]


if o.sessions <= 0 or o.max_pairs <= 0:
    print("done 0 pairs (mining off)", file=sys.stderr)
    sys.exit(0)
sessions = sorted(glob.glob(f"{RES}/pool/s*/prompts.jsonl"), key=lambda f: int(re.search(r"/s(\d+)/", f).group(1)))[-o.sessions:]
asks = [dict(json.loads(l), dir=f"{os.path.dirname(f)}/{json.loads(l)['at']}", key=f"{os.path.basename(os.path.dirname(f))}/{json.loads(l)['at']}/{json.loads(l)['who']}")
        for f in sessions for l in open(f)]
whos = defaultdict(set)
for x in asks:
    whos[x["dir"]].add(x["who"])
fresh = rendered({d: sorted(w) for d, w in whos.items()})
for x in asks:
    x["prompt"] = fresh[(x["dir"], x["who"])]
random.Random(o.seed).shuffle(asks)
print(f"{len(asks)} pool prompts from {[os.path.basename(os.path.dirname(f)) for f in sessions]}", file=sys.stderr, flush=True)


def sample(x):
    v = post("http://127.0.0.1:8001/v1/chat/completions", {"model": o.student, "n": o.samples, "max_tokens": 12000,
             "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": x["prompt"]}], "chat_template_kwargs": {"enable_thinking": True}})
    outs = [((c["message"].get("reasoning_content") or c["message"].get("reasoning") or "").strip(), c["message"].get("content") or "") for c in v["choices"]]
    js = judge(x["dir"], [(x["who"], r) for _, r in outs])
    return x, list(zip(outs, js))


def teach(x, think_bad, reply_bad, j):
    try:
        note = WAIT.format(move=reply_bad[:600]) if not j["failed"] else HINT.format(move=reply_bad[:600], why=j["failed"][:600])
        text, trace = flash([{"role": "system", "content": SYSTEM}, {"role": "user", "content": x["prompt"] + note}], "medium")
        jt = judge(x["dir"], [(x["who"], text)])[0]
        if not good(jt):
            return None, f"teacher refused: {(jt['failed'] or 'wait')[:40]}"
        think = flash([{"role": "user", "content": BRIEF + f"\n\n== REASONING ==\n{trace}\n\n== MOVE ==\n{text}"}], None)[0].strip()
        if not think or re.search(r"\b(fail|refus|tried|earlier attempt|note|about to wait)", think, re.I):
            return None, "thought mentions the failure"
        return (think, text), None
    except Exception as e:
        return None, f"teacher: {e}"[:60]


why, pairs = Counter(), 0
with open(o.out, "a") as out, ThreadPoolExecutor(o.parallel) as ex:
    def one(x):
        x, s = sample(x)
        bads = [(t, r, j) for (t, r), j in s if bad(j) and t]
        if not bads:
            return x, None, "no bad sample", s
        t_bad, r_bad, j_bad = bads[0]
        own = [(t, r, j["verb"]) for (t, r), j in s if good(j) and t]
        same = [x for x in own if x[2] == j_bad["verb"]]
        if o.same_verb == "only":
            own = same
        elif o.same_verb == "prefer":
            own = same + [x for x in own if x[2] != j_bad["verb"]]
        own = [(t, r) for t, r, _ in own]
        if own and o.chosen in ("self", "both"):
            chosen, err = own[0], None
        elif o.chosen in ("teacher", "both"):
            chosen, err = teach(x, t_bad, r_bad, j_bad)
        else:
            chosen, err = None, "no good own sample"
        if not chosen:
            return x, None, err, s
        return x, {"key": x["key"], "system": SYSTEM, "prompt": x["prompt"], "failed": j_bad["failed"] or "WAIT",
                   "chosen_think": chosen[0], "chosen": chosen[1], "rejected_think": t_bad, "rejected": r_bad,
                   "chosen_by": "self" if own and o.chosen in ("self", "both") else "teacher"}, None, s
    stats = Counter()
    for i, (x, row, err, s) in enumerate(ex.map(one, asks), 1):
        for _, j in s:
            stats["samples"] += 1
            stats["failed"] += bool(j["failed"])
            stats["wait"] += bool(j["wait"])
        if row:
            out.write(json.dumps(row, ensure_ascii=False) + "\n")
            out.flush()
            pairs += 1
            why["kept " + row["chosen_by"]] += 1
        else:
            why[err.split(":")[0]] += 1
        if i % 50 == 0:
            print(f"{i}/{len(asks)} {dict(why)} {dict(stats)}", file=sys.stderr, flush=True)
        if pairs >= o.max_pairs:
            ex.shutdown(wait=False, cancel_futures=True)
            break
print(f"done {pairs} pairs {dict(why)} {dict(stats)}", file=sys.stderr, flush=True)
