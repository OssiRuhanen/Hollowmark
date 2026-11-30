#!/usr/bin/env python3
"""Blind comparison of day decisions: w1's real prompts, the decision Luna made then, and the one
another model makes now, judged unseen (in random order) by a third model.
Usage: scripts/blind.py <out.jsonl> [--model local:qwen36-35b-a3b] [--only gpt-6-luna] [--picked 1735,1788] [--reasoning low] [--judge gpt-6.1-sol] [--n 240] [--world worlds/w1] [--sessions 12]
HOLLOWMARK_LOCAL_PARAMS='{"temperature": 0.7}' tries other sampling on a local model.
Answers and verdicts are kept in out.jsonl, so a run resumes where it stopped. The summary at the
end counts the verdicts; read out.jsonl for the reasons."""
import argparse, glob, json, os, random, re, subprocess, sys, tempfile, time
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

BIN = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "target", "release", "hollowmark")
JUDGE = """You judge decisions in a persistent fantasy world played by language models. Each inhabitant sees a long view of their situation and picks one numbered option, with arguments and a short reason. You see one view and two decisions made from it, A and B, by different players. Judge which decision a good player of this character would rather have made.

Weigh, in this order:
1. Workable here and now: the option fits the situation; its arguments name real goods, people and places from the view, in amounts that are possible. A decision that would surely fail is worse than a modest one that works.
2. True to the character: their persona, creed, goals, today's plan, needs (hunger, thirst, wounds, tiredness) and what they must react to.
3. Makes the world more alive: building, crafting, trading, cooperating, specialising, keeping or breaking promises, lying, stealing, scheming toward an aim. Walking, waiting, resting or reflecting without need is weak play; rest when exhausted or hurt is right.
Do not prefer the longer reason for its length.

Reply with only JSON: {"better": "A" | "B" | "tie", "workable": {"A": 1-5, "B": 1-5}, "in_character": {"A": 1-5, "B": 1-5}, "lively": {"A": 1-5, "B": 1-5}, "why": "<one or two sentences>"}"""


def ask(model, prompt, system="day", reasoning="low"):
    r = subprocess.run([BIN, "ask", model, "--system", system, "--reasoning", reasoning], input=prompt, capture_output=True, text=True, timeout=900)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip()[-300:])
    return json.loads(r.stdout)


def option(prompt, n):
    m = re.search(rf"^{n}\. (.*)$", prompt, re.M)
    return m.group(1) if m else f"(no option {n})"


def shown(prompt, d):
    if not isinstance(d, dict) or "choice" not in d:
        return f"(no usable reply: {json.dumps(d)[:200]})"
    return f"option {d['choice']}: {option(prompt, d['choice'])}\nargs: {json.dumps(d.get('args', {}))}\nwhy: {d.get('why', '')}"


def sample(world, sessions, n, only=None, picked_sessions=None):
    files = sorted(glob.glob(f"{world}/decisions-*.jsonl"), key=lambda p: int(re.findall(r"(\d+)\.jsonl", p)[0]))[-sessions:]
    if picked_sessions:
        files = [f"{world}/decisions-{s}.jsonl" for s in picked_sessions.split(",")]
    by = defaultdict(list)
    for f in files:
        for l in open(f):
            r = json.loads(l)
            if "prompt" in r and "who" in r and "night" not in r and "fight" not in r and r.get("reply") and (not only or r.get("model") == only):
                by[r["who"]].append(r)
    rng = random.Random(7)
    # As many from each character as the others, so the busiest do not make the whole sample.
    picked, who = [], list(by)
    while len(picked) < n and any(by.values()):
        for w in who:
            if by[w] and len(picked) < n:
                picked.append(by[w].pop(rng.randrange(len(by[w]))))
    return picked


def main():
    a = argparse.ArgumentParser()
    a.add_argument("out")
    a.add_argument("--model", default="local:qwen36-35b-a3b")
    a.add_argument("--judge", default="gpt-6.1-sol")
    a.add_argument("--n", type=int, default=240)
    a.add_argument("--world", default="worlds/w1")
    a.add_argument("--sessions", type=int, default=12)
    a.add_argument("--parallel", type=int, default=4)
    a.add_argument("--reasoning", default="low", help="the model's effort: low is play's day")
    a.add_argument("--only", help="judge against the decisions this model made (w1 days are shared by Luna and the local model)")
    a.add_argument("--picked", help="comma-separated session numbers to sample from instead of the last --sessions")
    a.add_argument("--like", help="judge the very decisions of an earlier out.jsonl (w1 moves on between runs)")
    o = a.parse_args()
    done = {}
    if os.path.exists(o.out):
        for l in open(o.out):
            r = json.loads(l)
            done[r["key"]] = r
    if o.like:
        keys = [json.loads(l)["key"] for l in open(o.like)][:o.n]
        want, rows = set(keys), {}
        for f in glob.glob(f"{o.world}/decisions-*.jsonl"):
            for l in open(f):
                r = json.loads(l)
                if f"{r.get('tick')}:{r.get('who')}" in want and "prompt" in r and "night" not in r and "fight" not in r:
                    rows[f"{r['tick']}:{r['who']}"] = r
        rows = [rows[k] for k in keys if k in rows]
    else:
        rows = sample(o.world, o.sessions, o.n, o.only, o.picked)
    judge_file = tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False)
    judge_file.write(JUDGE)
    judge_file.close()
    out = open(o.out, "a")

    def one(i_r):
        i, r = i_r
        key = f"{r['tick']}:{r['who']}"
        if key in done:
            return done[key]
        prompt = r["prompt"]
        try:
            luna = json.loads(r["reply"][r["reply"].find("{"):r["reply"].rfind("}") + 1])
        except ValueError:
            luna = {"raw": r["reply"][:200]}
        t0 = time.time()
        try:
            other = ask(o.model, prompt, reasoning=o.reasoning)
        except Exception as e:
            other = {"error": str(e)}
        secs = time.time() - t0
        flip = random.Random(key).random() < 0.5
        A, B = (other, luna) if flip else (luna, other)
        view = f"== THE VIEW ==\n{prompt}\n\n== DECISION A ==\n{shown(prompt, A)}\n\n== DECISION B ==\n{shown(prompt, B)}"
        try:
            v = ask(o.judge, view, judge_file.name, "medium")
        except Exception as e:
            v = {"error": str(e)}
        side = {"A": "model" if flip else "luna", "B": "luna" if flip else "model"}
        res = {"key": key, "who": r["who"], "luna": luna, "model": other, "luna_failed": r.get("failed"), "verdict": v,
               "secs": secs, "winner": side.get(v.get("better"), "tie" if v.get("better") == "tie" else "?"),
               "scores": {k: {side[s]: n for s, n in (v.get(k) or {}).items() if s in side} for k in ("workable", "in_character", "lively")}}
        out.write(json.dumps(res) + "\n")
        out.flush()
        print(f"{i + 1}/{len(rows)} {key} -> {res['winner']}", file=sys.stderr)
        return res

    with ThreadPoolExecutor(o.parallel) as ex:
        res = list(ex.map(one, enumerate(rows)))
    w = Counter(r["winner"] for r in res)
    print(f"{o.model} against Luna, {len(res)} decisions judged by {o.judge}:")
    print(f"  {o.model} better {w['model']}, Luna better {w['luna']}, tie {w['tie']}, unjudged {w['?']}")
    for k in ("workable", "in_character", "lively"):
        for who in ("model", "luna"):
            s = [r["scores"][k][who] for r in res if isinstance(r["scores"].get(k, {}).get(who), (int, float))]
            print(f"  {k:13} {who:6} {sum(s) / max(1, len(s)):.2f}")
    print(f"  {o.model} seconds a decision (median, alone and beside the judge's calls): {sorted(r.get('secs', 0) for r in res)[len(res) // 2]:.1f}")
    print(f"  no usable reply: {o.model} {sum('choice' not in r['model'] for r in res)}, Luna {sum('choice' not in r['luna'] for r in res)}")


main()
