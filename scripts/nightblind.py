#!/usr/bin/env python3
"""Blind comparison of night plans: w1's real night prompts (plain variant), answered now by a
candidate model and by the night model, judged unseen (A/B in random order) by one or more judges.
Usage: scripts/nightblind.py <out.jsonl> [--model api:claude-opus-5-5] [--base gpt-6.1-sol]
       [--judges gpt-6.1-sol,api:claude-opus-5-5] [--n 24] [--sessions 2136-2140] [--world worlds/w1]
Answers and verdicts are kept in out.jsonl, so a run resumes where it stopped."""
import argparse, json, os, random, re, subprocess, tempfile
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
BIN = os.path.join(ROOT, "target", "release", "hollowmark")
HEAD_END = "\n== YOUR NIGHT ==\n"
JUDGE = """You judge night plans in a persistent fantasy world played by language models. Each night an inhabitant sees a long view of their life and situation and answers with JSON: goals, tomorrow's plan, memories, relations and the like. You see one view and two answers to it, A and B, by different players. Judge which answer a good player of this character would rather have given.

Weigh, in this order:
1. Grounded: the plan uses goods, people, places, recipes and amounts the view really shows; it does not plan around things that are not there, or re-plan what is already done or held.
2. True to the character: persona, creed, flaws, relations, what just happened to them and what they must react to.
3. Makes the world more alive: goals that build, craft, trade, cooperate, specialise, keep or break promises, lie, steal, scheme toward an aim. Paperwork (writing, signing, notarising, verifying), waiting and cautious re-checking are weak play.
Do not prefer the longer answer for its length.

Reply with only JSON: {"better": "A" | "B" | "tie", "grounded": {"A": 1-5, "B": 1-5}, "in_character": {"A": 1-5, "B": 1-5}, "lively": {"A": 1-5, "B": 1-5}, "why": "<one or two sentences>"}"""


def night_system():
    src = open(os.path.join(ROOT, "src", "view.rs")).read()
    return json.loads(re.search(r'pub const NIGHT_SYSTEM: &str = (".*?");\n', src, re.S).group(1))


def ask(model, system, prompt, reasoning="medium"):
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as f:
        f.write(system)
    try:
        r = subprocess.run([BIN, "ask", model, "--system", f.name, "--reasoning", reasoning], input=prompt, capture_output=True, text=True, timeout=1200)
    finally:
        os.unlink(f.name)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip()[-300:])
    return json.loads(r.stdout)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("out")
    p.add_argument("--model", default="api:claude-opus-5-5")
    p.add_argument("--base", default="gpt-6.1-sol")
    p.add_argument("--judges", default="gpt-6.1-sol,api:claude-opus-5-5")
    p.add_argument("--n", type=int, default=24)
    p.add_argument("--sessions", default="2136-2140")
    p.add_argument("--world", default=os.path.join(ROOT, "worlds", "w1"))
    a = p.parse_args()
    lo, hi = map(int, a.sessions.split("-"))
    nights = []
    for s in range(lo, hi + 1):
        for line in open(os.path.join(a.world, f"decisions-{s}.jsonl")):
            r = json.loads(line)
            if "night" in r and r.get("variant") is None and HEAD_END in r["prompt"]:
                nights.append(r)
    random.Random(7).shuffle(nights)
    nights = nights[: a.n]
    done = {}
    if os.path.exists(a.out):
        for line in open(a.out):
            r = json.loads(line)
            done[(r["night"], r["tick"])] = r
    system = night_system()

    def one(r):
        key = (r["night"], r["tick"])
        if key in done and all(j in done[key].get("verdicts", {}) for j in a.judges.split(",")):
            return done[key]
        row = done.get(key) or {"night": r["night"], "tick": r["tick"]}
        head, own = r["prompt"].split(HEAD_END, 1)
        sys_ = f"{system}\n\n{head}"
        for who, model in (("cand", a.model), ("base", a.base)):
            if who not in row:
                try:
                    row[who] = ask(model, sys_, own)
                except Exception as e:
                    row[who] = {"error": str(e)}
        row.setdefault("verdicts", {})
        for j in a.judges.split(","):
            if j in row["verdicts"]:
                continue
            flip = random.Random(f"{key}{j}").random() < 0.5
            A, B = (row["base"], row["cand"]) if flip else (row["cand"], row["base"])
            q = f"== THE VIEW ==\n{r['prompt']}\n\n== ANSWER A ==\n{json.dumps(A)}\n\n== ANSWER B ==\n{json.dumps(B)}"
            try:
                v = ask(j, JUDGE, q, "medium")
                b = v.get("better")
                v["winner"] = "tie" if b == "tie" else ("cand" if (b == "A") != flip else "base")
            except Exception as e:
                v = {"winner": "error", "why": str(e)}
            row["verdicts"][j] = v
        with open(a.out, "a") as f:
            f.write(json.dumps(row) + "\n")
        print(r["night"], {j: v["winner"] for j, v in row["verdicts"].items()}, flush=True)
        return row

    with ThreadPoolExecutor(6) as ex:
        rows = list(ex.map(one, nights))
    for j in a.judges.split(","):
        c = Counter(r["verdicts"][j]["winner"] for r in rows)
        s = defaultdict(lambda: [0, 0])
        for r in rows:
            v = r["verdicts"][j]
            if v["winner"] in ("cand", "base"):
                flip = random.Random(f"{(r['night'], r['tick'])}{j}").random() < 0.5
                for k in ("grounded", "in_character", "lively"):
                    sc = v.get(k, {})
                    cand, base = (sc.get("B"), sc.get("A")) if flip else (sc.get("A"), sc.get("B"))
                    if cand and base:
                        s[k][0] += cand; s[k][1] += base
        n = max(1, c["cand"] + c["base"])
        print(f"judge {j}: {a.model} {c['cand']} - {a.base} {c['base']}, ties {c['tie']}, errors {c['error']}; "
              + ", ".join(f"{k} {v[0]/n:.2f} vs {v[1]/n:.2f}" for k, v in s.items()))


if __name__ == "__main__":
    main()
