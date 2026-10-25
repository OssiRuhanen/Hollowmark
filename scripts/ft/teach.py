#!/usr/bin/env python3
"""Training data for a local day model from a teacher whose licence allows it (DeepSeek V4, MIT,
on OpenRouter pinned to DeepInfra): w1's recorded day prompts and talk turns, answered anew by the
teacher. Luna's own replies are never used. Prompts are spread evenly over characters, idle deeds
held to a share; a reply is kept only if it names an option the view offers (decisions) or says
something (talk).
Usage: scripts/ft/teach.py <out.jsonl> [--model or:deepseek/deepseek-v4-flash] [--n 5000] [--talk 0.3]
  [--from 525] [--idle 0.2] [--parallel 32]
Keep --from after the sessions scripts/blind.py judges (513-523). The out file resumes."""
import argparse, glob, json, os, random, re, subprocess, sys, tempfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

IDLE = {"move", "rest", "sleep", "wait"}
BIN = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "target", "release", "hollowmark")

a = argparse.ArgumentParser()
a.add_argument("out")
a.add_argument("--model", default="or:deepseek/deepseek-v4-flash")
a.add_argument("--reasoning", default="medium")
a.add_argument("--world", default="worlds/w1")
a.add_argument("--from", dest="lo", type=int, default=525)
a.add_argument("--n", type=int, default=5000)
a.add_argument("--talk", type=float, default=0.3, help="talk turns as a share of --n")
a.add_argument("--idle", type=float, default=0.2)
a.add_argument("--max-chars", type=int, default=24000)
a.add_argument("--parallel", type=int, default=32)
o = a.parse_args()
os.environ.setdefault("HOLLOWMARK_LOCAL_PARAMS", '{"provider": {"order": ["deepinfra"], "allow_fallbacks": false}}')


def const(path, name):
    return json.loads('"' + re.search(rf'const {name}: &str = "(.*?)";\n', open(path).read(), re.S).group(1) + '"')


systems = {"day": const("src/view.rs", "DAY_SYSTEM"), "talk": const("src/sim.rs", "TALK_SYSTEM")}
talk_file = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
talk_file.write(systems["talk"])
talk_file.close()

by, talk = defaultdict(list), []
for f in sorted(glob.glob(f"{o.world}/decisions-*.jsonl")):
    if int(re.findall(r"(\d+)\.jsonl", f)[0]) < o.lo:
        continue
    for l in open(f):
        r = json.loads(l)
        for t in r.get("turns", []):
            talk.append({"kind": "talk", "prompt": t["prompt"], "key": f"{r['tick']}:{t['who']}:talk:{len(talk)}", "verb": "say"})
        if "prompt" in r and "who" in r and "night" not in r and "fight" not in r and len(r["prompt"]) <= o.max_chars:
            by[r["who"]].append({"kind": "day", "prompt": r["prompt"], "key": f"{r['tick']}:{r['who']}", "verb": r.get("verb")})

rng = random.Random(11)
for v in by.values():
    rng.shuffle(v)
days = int(o.n * (1 - o.talk))
picked, idle = [], 0
while len(picked) < days and any(by.values()):
    for who in list(by):
        while by[who] and len(picked) < days:
            r = by[who].pop()
            if r["verb"] in IDLE:
                if idle >= o.idle * days:
                    continue
                idle += 1
            picked.append(r)
            break
rng.shuffle(talk)
picked += talk[:o.n - len(picked)]
rng.shuffle(picked)

done = set()
if os.path.exists(o.out):
    done = {json.loads(l)["key"] for l in open(o.out)}
todo = [r for r in picked if r["key"] not in done]
print(f"{len(picked)} prompts ({sum(r['kind'] == 'talk' for r in picked)} talk), {len(todo)} to ask", file=sys.stderr, flush=True)


def one(r):
    system = "day" if r["kind"] == "day" else talk_file.name
    p = subprocess.run([BIN, "ask", o.model, "--system", system, "--reasoning", o.reasoning], input=r["prompt"], capture_output=True, text=True, timeout=900)
    if p.returncode != 0:
        return r, None, p.stderr.strip()[-200:]
    d = json.loads(p.stdout)
    if r["kind"] == "day":
        ok = isinstance(d.get("choice"), int) and re.search(rf"^{d['choice']}\. ", r["prompt"], re.M)
    else:
        ok = isinstance(d.get("say"), str) and d["say"].strip()
    return r, d if ok else None, None if ok else "unusable: " + json.dumps(d)[:200]


out, why = open(o.out, "a"), Counter()
with ThreadPoolExecutor(o.parallel) as ex:
    for i, (r, d, err) in enumerate(ex.map(one, todo), 1):
        if d is None:
            why[err.split(":")[0]] += 1
            continue
        out.write(json.dumps({"system": systems[r["kind"]], "prompt": r["prompt"], "reply": json.dumps(d, ensure_ascii=False), "key": r["key"]}, ensure_ascii=False) + "\n")
        out.flush()
        if i % 100 == 0:
            print(f"{i}/{len(todo)} dropped {dict(why)}", file=sys.stderr, flush=True)
print(f"done; dropped {dict(why)}", file=sys.stderr)
