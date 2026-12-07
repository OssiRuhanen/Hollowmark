#!/usr/bin/env python3
"""Can a blind judge tell who is speaking? The measure for character adapters (phase 0, Dec 8 2026).
Each character of a cohort meets the same talk situations (scripts/ft/persona.json: an opening
"about", or a line said to them by --other), as the engine renders a talk turn for them on <world>.
A judge sees the cohort's sheets (persona, nature, belief) and their shuffled replies to one
situation, and matches replies to speakers. Chance is 1/len(cohort).
Usage: scripts/ft/persona.py <out.jsonl> [--world worlds/w1] [--who a,b,c,d,e,f] [--other id]
  [--model local:r19-keep-sv118-lr10] [--map who=local:who-v1,...] [--voice 0] [--samples 2]
  [--judge claude-opus-5-5] [--lines worlds/w1]
Run it on a frozen copy (worlds/lab/persona/<name>/state.json) so runs compare.
--voice N puts N of the character's own recent talk lines in their prompt: the cheap rival an
adapter must beat. --map gives some characters their own adapter. Replies and verdicts are kept in
out.jsonl, so a run resumes where it stopped."""
import argparse, glob, json, os, random, re, subprocess
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.join(HERE, "..", "..", "target", "release", "hollowmark")
JUDGE = """Inhabitants of a fantasy world, each played by a language model, were put in the same situation one at a time. You see who they are and what each said, shuffled. Match each reply to its speaker by voice, manner, values and temper: who would say this, and say it this way? Each speaker said exactly one reply.
Reply with only JSON: {"match": {"R1": "<speaker id>", ...}, "why": "<one sentence>"}"""


def run(args, stdin):
    r = subprocess.run(args, input=stdin, capture_output=True, text=True, timeout=900)
    if r.returncode != 0:
        raise RuntimeError(r.stderr.strip()[-300:])
    return r.stdout


def ask(model, prompt, system, reasoning="low"):
    return json.loads(run([BIN, "ask", model, "--system", system, "--reasoning", reasoning], prompt))


def talk_lines(world, sessions):
    """Each character's own recent talk lines, newest last."""
    files = sorted(glob.glob(f"{world}/decisions-*.jsonl"), key=lambda p: int(re.findall(r"(\d+)\.jsonl", p)[0]))[-sessions:]
    by = defaultdict(list)
    for f in files:
        for l in open(f):
            r = json.loads(l)
            for t in r.get("turns") or []:
                say = (t.get("reply") or {}).get("say") if isinstance(t.get("reply"), dict) else None
                if say:
                    by[t["who"]].append(say)
    return by


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--world", default="worlds/w1")
    ap.add_argument("--who", default="")
    ap.add_argument("--other", default="")
    ap.add_argument("--model", default="local:r19-keep-sv118-lr10")
    ap.add_argument("--map", default="")
    ap.add_argument("--voice", type=int, default=0)
    ap.add_argument("--samples", type=int, default=2)
    ap.add_argument("--judge", default="claude-opus-5-5")
    ap.add_argument("--sessions", type=int, default=20)
    ap.add_argument("--mask", action="store_true", help="hide names of people, places, peoples and goods from the judge, and show it only persona and nature: voice, not facts")
    ap.add_argument("--json", action="store_true", help="the summary as one JSON line (persona_night.sh)")
    ap.add_argument("--lines", default="worlds/w1", help="the world whose recorded talk gives --voice lines and the default cohort")
    a = ap.parse_args()
    state = json.load(open(f"{a.world}/state.json"))
    chars = state["characters"]
    lines = talk_lines(a.lines, a.sessions)
    who = [w for w in a.who.split(",") if w] or [w for w, _ in Counter({w: len(l) for w, l in lines.items() if w in chars}).most_common(6)]
    other = a.other or next(w for w, _ in Counter({w: len(l) for w, l in lines.items() if w in chars}).most_common() if w not in who)
    models = dict(m.split("=", 1) for m in a.map.split(",") if m)
    situations = json.load(open(os.path.join(HERE, "persona.json")))
    oname = chars[other]["name"]

    done = {}
    if os.path.exists(a.out):
        for l in open(a.out):
            r = json.loads(l)
            done[r["key"]] = r
    out = open(a.out, "a")

    def keep(r):
        done[r["key"]] = r
        out.write(json.dumps(r) + "\n")
        out.flush()

    # The replies.
    jobs = []
    for si, s in enumerate(situations):
        for k in range(a.samples):
            for w in who:
                key = f"say/{si}/{k}/{w}"
                if key not in done:
                    jobs.append((key, w, s))
    reqs = "".join(json.dumps({"who": w, "other": other, "about": s.get("about", ""), "transcript": [f"{oname}: {s['line']}"] if "line" in s else []}) + "\n" for _, w, s in jobs)
    prompts = [json.loads(l)["prompt"] for l in run([BIN, "judge", a.world, "--render"], reqs).splitlines()] if jobs else []

    def say(job, prompt):
        key, w, _ = job
        if a.voice and lines.get(w):
            own = "; ".join(f'"{l}"' for l in lines[w][-a.voice:])
            prompt = f"How you have spoken lately, in your own words: {own}\n" + prompt
        model = models.get(w, a.model)
        try:
            v = ask(model, prompt, "talk")
            text = v.get("say", "") if isinstance(v, dict) else ""
        except Exception as e:
            v, text = {"error": str(e)}, ""
        return {"key": key, "who": w, "model": model, "reply": v, "say": text}

    with ThreadPoolExecutor(8) as ex:
        for r in ex.map(lambda jp: say(*jp), zip(jobs, prompts)):
            keep(r)

    # The verdicts: one per situation and sample.
    names = set()
    for c in chars.values():
        names |= {w for w in re.findall(r"[A-Za-z][\w'-]+", c.get("name", "")) if len(w) > 2}
    for g in ("places", "factions"):
        for k, v in state.get(g, {}).items():
            names |= {k} | ({w for w in re.findall(r"[A-Za-z][\w'-]+", v.get("name", "")) if len(w) > 3} if isinstance(v, dict) else set())
    items = json.load(open("content/items.json"))
    names |= {k.replace("_", " ") for k in items} | {v.get("name", "") for v in items.values() if isinstance(v, dict)}
    names = sorted((n for n in names if n), key=len, reverse=True)
    hide = re.compile(r"\b(" + "|".join(map(re.escape, names)) + r")s?\b", re.I)
    shown = (lambda t: hide.sub("_", t)) if a.mask else (lambda t: t)
    tag = "/mask" if a.mask else ""
    sheet = "\n".join(f"- {w}: {chars[w]['name']}. {chars[w].get('persona', '')[:500]} Nature: {chars[w].get('nature', '')}. Believes: {' '.join(chars[w].get('mind', {}).get('belief', []))[:300]}" if not a.mask else f"- {w}: {chars[w].get('persona', '')[:500]} Nature: {chars[w].get('nature', '')}." for w in who)

    def verdict(si, k):
        key = f"judge{tag}/{si}/{k}"
        if key in done:
            return None
        rs = [done[f"say/{si}/{k}/{w}"] for w in who]
        rng = random.Random(key)
        rng.shuffle(rs)
        s = situations[si]
        what = f"{oname} said to them: \"{s['line']}\"" if "line" in s else f"They opened a talk with {oname} about: {s['about']}"
        what = shown(what)
        body = f"Speakers:\n{sheet}\n\nSituation: {what}\n\nReplies:\n" + "\n".join(f"R{i + 1}: {shown(r['say']) or '(silent)'}" for i, r in enumerate(rs))
        try:
            v = ask(a.judge, body, os.path.join(os.path.dirname(os.path.abspath(a.out)), "persona-judge.txt"), "medium")
            m = v.get("match", {})
            right = sum(m.get(f"R{i + 1}") == r["who"] for i, r in enumerate(rs))
            per = {r["who"]: m.get(f"R{i + 1}") == r["who"] for i, r in enumerate(rs)}
        except Exception as e:
            v, right, per = {"error": str(e)}, None, {}
        return {"key": key, "verdict": v, "right": right, "per": per}

    with open(os.path.join(os.path.dirname(os.path.abspath(a.out)), "persona-judge.txt"), "w") as f:
        f.write(JUDGE)
    with ThreadPoolExecutor(4) as ex:
        for r in ex.map(lambda p: verdict(*p), [(si, k) for si in range(len(situations)) for k in range(a.samples)]):
            if r:
                keep(r)

    # The summary.
    vs = [r for k, r in done.items() if k.startswith("judge/") and k.startswith("judge/mask/") == a.mask and r["right"] is not None]
    says = [r for k, r in done.items() if k.startswith("say/")]
    per = defaultdict(list)
    for r in vs:
        for w, ok in r["per"].items():
            per[w].append(ok)
    acc = sum(r["right"] for r in vs) / max(1, len(vs) * len(who))
    words = [s["say"].lower().split() for s in says if s["say"]]
    grams = [tuple(w[i:i + 2]) for w in words for i in range(len(w) - 1)]
    if a.json:
        print(json.dumps({"told": acc, "verdicts": len(vs), "per": {w: sum(v) / len(v) for w, v in per.items()},
                          "broken": {w: sum(not s["say"] for s in says if s["who"] == w) for w in who}}))
        return
    print(f"cohort {', '.join(who)}; other {other}; model {a.model}{' map ' + a.map if a.map else ''}; voice {a.voice}{'; masked' if a.mask else ''}")
    print(f"told apart {acc:.0%} (chance {1 / len(who):.0%}) over {len(vs)} verdicts")
    print("per speaker: " + ", ".join(f"{w} {sum(v) / len(v):.0%}" for w, v in sorted(per.items())))
    print(f"silent or broken {sum(not s['say'] for s in says)}/{len(says)}; words per line {sum(map(len, words)) / max(1, len(words)):.0f}; distinct pairs {len(set(grams)) / max(1, len(grams)):.0%}")


if __name__ == "__main__":
    main()
