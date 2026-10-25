#!/usr/bin/env python3
"""Training data for a local day model: w1's day prompts and the decisions Luna made from them,
those that worked, spread evenly over characters and with idle deeds held to a share, and as many
talk turns again as --talk asks (logged since Oct 25; an adapter trained without them answered
talk with bare words, and 58 of 59 conversations in a lab failed).
Usage: scripts/ft/make_data.py <out.jsonl> [--from 470] [--to 510] [--n 3000] [--idle 0.2] [--talk 0.3]
Keep --to below the sessions scripts/blind.py judges, so no test is trained on; talk turns are
taken from every session logged with them (its judge sees decisions only).
Each line: {"system", "prompt", "reply", "key"}; the reply is Luna's JSON, compacted."""
import argparse, glob, json, random, re, sys
from collections import Counter, defaultdict

IDLE = {"move", "rest", "sleep", "wait"}

a = argparse.ArgumentParser()
a.add_argument("out")
a.add_argument("--world", default="worlds/w1")
a.add_argument("--from", dest="lo", type=int, default=470)
a.add_argument("--to", dest="hi", type=int, default=510)
a.add_argument("--n", type=int, default=3000)
a.add_argument("--idle", type=float, default=0.2)
a.add_argument("--talk", type=float, default=0.3, help="talk turns as a share of --n")
a.add_argument("--max-chars", type=int, default=24000)
o = a.parse_args()

src = open("src/view.rs").read()
system = json.loads('"' + re.search(r'pub const DAY_SYSTEM: &str = "(.*?)";\n', src, re.S).group(1) + '"')
talk_system = json.loads('"' + re.search(r'const TALK_SYSTEM: &str = "(.*?)";\n', open("src/sim.rs").read(), re.S).group(1) + '"')

by, talk = defaultdict(list), []
last = max(int(f.split("-")[-1].split(".")[0]) for f in glob.glob(f"{o.world}/decisions-*.jsonl"))
for s in range(o.lo, last + 1):
    try:
        f = open(f"{o.world}/decisions-{s}.jsonl")
    except FileNotFoundError:
        continue
    for l in f:
        r = json.loads(l)
        for t in r.get("turns", []):
            talk.append({"system": talk_system, "prompt": t["prompt"], "reply": json.dumps(t["reply"], ensure_ascii=False), "key": f"{r['tick']}:{t['who']}:talk", "verb": "say"})
        if s > o.hi or "prompt" not in r or "who" not in r or "night" in r or "fight" in r or r.get("failed") or len(r["prompt"]) > o.max_chars:
            continue
        raw = r.get("reply") or ""
        try:
            d = json.loads(raw[raw.find("{"):raw.rfind("}") + 1])
        except ValueError:
            continue
        if not isinstance(d.get("choice"), int):
            continue
        by[r["who"]].append({"system": system, "prompt": r["prompt"], "reply": json.dumps(d, ensure_ascii=False), "key": f"{r['tick']}:{r['who']}", "verb": r.get("verb")})

rng = random.Random(11)
for v in by.values():
    rng.shuffle(v)
picked, idle = [], 0
while len(picked) < o.n and any(by.values()):
    for who in list(by):
        while by[who] and len(picked) < o.n:
            r = by[who].pop()
            if r["verb"] in IDLE:
                if idle >= o.idle * o.n:
                    continue
                idle += 1
            picked.append(r)
            break
rng.shuffle(talk)
picked += talk[:int(o.talk * o.n)]
rng.shuffle(picked)
with open(o.out, "w") as f:
    for r in picked:
        f.write(json.dumps(r, ensure_ascii=False) + "\n")
print(f"{len(picked)} examples from {len(by)} characters, sessions {o.lo}-{o.hi}, {min(len(talk), int(o.talk * o.n))} of them talk turns (of {len(talk)})", file=sys.stderr)
print("verbs:", Counter(r["verb"] for r in picked).most_common(15), file=sys.stderr)
print("characters:", Counter(r["key"].split(":")[1] for r in picked).most_common(5), "...", file=sys.stderr)
