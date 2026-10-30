#!/usr/bin/env python3
"""Training data for a local day model from a teacher whose licence allows it (DeepSeek V4, MIT,
on OpenRouter pinned to DeepInfra): w1's recorded day prompts and talk turns, answered anew by the
teacher. Luna's own replies are never used. Prompts are spread evenly over characters, idle deeds
held to a share; a reply is kept only if it names an option the view offers (decisions) or says
something (talk). With --think the teacher's own reasoning, rewritten by it as a brief thought, is
kept as "think" for a student that thinks briefly: answers alone, made with thinking, taught a
student that does not think nothing (54-153 against Luna, the same as the untaught model).
Usage: scripts/ft/teach.py <out.jsonl> [--model deepseek/deepseek-v4-flash] [--n 5000] [--talk 0.3]
  [--from 525] [--idle 0.2] [--parallel 32] [--think]
Keep --from after the sessions scripts/blind.py judges (513-523). The out file resumes. Each row keeps
its session and, with --think, the teacher's whole reasoning (trace), so a new student can be taught
anew from it without asking the teacher again."""
import argparse, glob, json, os, random, re, sys, time, urllib.request
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

IDLE = {"move", "rest", "sleep", "wait"}
BRIEF = """Below is a player's long private reasoning before a move in a game, and the move it reached. Rewrite the reasoning as the player's own brief inner thought, at most {words} words, first person, keeping only what decides the move: the facts from their view it rests on (needs, goods, people, places, the plan) and why this move over the others. No new facts. Reply with the thought only."""

a = argparse.ArgumentParser()
a.add_argument("out")
a.add_argument("--model", default="deepseek/deepseek-v4-flash")
a.add_argument("--reasoning", default="medium")
a.add_argument("--world", default="worlds/w1")
a.add_argument("--from", dest="lo", type=int, default=525)
a.add_argument("--to", dest="hi", type=int, default=10**9)
a.add_argument("--n", type=int, default=5000)
a.add_argument("--talk", type=float, default=0.3, help="talk turns as a share of --n")
a.add_argument("--idle", type=float, default=0.2)
a.add_argument("--max-chars", type=int, default=24000)
a.add_argument("--parallel", type=int, default=32)
a.add_argument("--think", action="store_true")
o = a.parse_args()
KEY = os.environ.get("OPENROUTER_API_KEY") or open(os.path.expanduser("~/.config/hollowmark/openrouter-key")).read().strip()


def chat(messages, reasoning):
    body = {"model": o.model, "messages": messages, "max_tokens": 12000 if reasoning else 400,
            "reasoning": {"effort": reasoning} if reasoning else {"enabled": False},
            "provider": {"order": ["deepinfra", "digitalocean", "crusoe", "gmicloud"], "allow_fallbacks": False}}
    req = urllib.request.Request("https://openrouter.ai/api/v1/chat/completions", json.dumps(body).encode(),
                                 {"Authorization": f"Bearer {KEY}", "Content-Type": "application/json"})
    for wait in (5, 10, 20, 40, 80, 0):
        try:
            m = json.load(urllib.request.urlopen(req, timeout=600))["choices"][0]["message"]
            return m.get("content") or "", m.get("reasoning") or ""
        except Exception:
            if not wait:
                raise
            time.sleep(wait)


def const(path, name):
    return json.loads('"' + re.search(rf'const {name}: &str = "(.*?)";\n', open(path).read(), re.S).group(1) + '"')


systems = {"day": const("src/view.rs", "DAY_SYSTEM"), "talk": const("src/sim.rs", "TALK_SYSTEM")}

by, talk = defaultdict(list), []
for f in sorted(glob.glob(f"{o.world}/decisions-*.jsonl")):
    session = int(re.findall(r"(\d+)\.jsonl", f)[0])
    if not o.lo <= session <= o.hi:
        continue
    for l in open(f):
        r = json.loads(l)
        for t in r.get("turns", []):
            talk.append({"kind": "talk", "prompt": t["prompt"], "key": f"{r['tick']}:{t['who']}:talk:{len(talk)}", "verb": "say", "session": session})
        if "prompt" in r and "who" in r and "night" not in r and "fight" not in r and len(r["prompt"]) <= o.max_chars:
            by[r["who"]].append({"kind": "day", "prompt": r["prompt"], "key": f"{r['tick']}:{r['who']}", "verb": r.get("verb"), "session": session})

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
    try:
        text, trace = chat([{"role": "system", "content": systems[r["kind"]]}, {"role": "user", "content": r["prompt"]}], o.reasoning)
        d = json.JSONDecoder().raw_decode(text[text.index("{"):])[0]
    except Exception as e:
        return r, None, None, None, f"Error: {e}"[:200]
    if r["kind"] == "day":
        ok = isinstance(d.get("choice"), int) and re.search(rf"^{d['choice']}\. ", r["prompt"], re.M)
    else:
        ok = isinstance(d.get("say"), str) and d["say"].strip()
    if not ok:
        return r, None, None, None, "unusable: " + json.dumps(d)[:200]
    think = None
    if o.think:
        if not trace:
            return r, None, None, None, "no reasoning"
        try:
            think = chat([{"role": "user", "content": BRIEF.format(words=80 if r["kind"] == "day" else 40) + f"\n\n== REASONING ==\n{trace}\n\n== MOVE ==\n{json.dumps(d, ensure_ascii=False)}"}], None)[0].strip()
        except Exception as e:
            return r, None, None, None, f"Error: {e}"[:200]
    return r, d, think, trace, None


out, why = open(o.out, "a"), Counter()
with ThreadPoolExecutor(o.parallel) as ex:
    for i, (r, d, think, trace, err) in enumerate(ex.map(one, todo), 1):
        if d is None:
            why[err.split(":")[0]] += 1
            continue
        row = {"system": systems[r["kind"]], "prompt": r["prompt"], "reply": json.dumps(d, ensure_ascii=False), "key": r["key"], "session": r["session"]}
        if think:
            row["think"], row["trace"] = think, trace
        out.write(json.dumps(row, ensure_ascii=False) + "\n")
        out.flush()
        if i % 100 == 0:
            print(f"{i}/{len(todo)} dropped {dict(why)}", file=sys.stderr, flush=True)
print(f"done; dropped {dict(why)}", file=sys.stderr)
