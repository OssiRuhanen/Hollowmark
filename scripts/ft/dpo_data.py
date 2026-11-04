#!/usr/bin/env python3
"""DPO pairs for the day model from engine-checked failures in labs played by local models.
rejected: the student (ft1031b) asked the failed prompt anew, a sample that repeats the failed move
  (its own brief thought kept), so the pair is on-policy.
chosen: DeepSeek V4 Flash told the move failed and why, its reply (a different move) and a brief
  thought that does not mention the failure.
Waits (--waits): a "wait" at full health (rest that mends nothing) is taken as a failure too; the
  teacher may still wait when nothing better can be done, and then the pair is dropped. dpo3 waited
  more than ft1031b (rest 18/12/35 -> 27/22/35 in three paired labs, Nov 3 2026).
--no-talk leaves out talk-timing refusals: 44 of 193 such pairs made dpo2 talk less overall.
Usage: dpo_data.py <out.jsonl> [--labs a,b,...] [--student ft1031b] [--waits] [--no-talk] [--parallel 24] [--samples 4]  (resumes)"""
import argparse, glob, json, os, re, sys, time, urllib.request
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
a = argparse.ArgumentParser()
a.add_argument("out")
a.add_argument("--labs", default="r1054-ft1031b,f3-ft1031,f2-ft1031,base2-ft5000c,f3-ft5000c,fresh-ft5000c,f2-ft5000c,base2-ft5000,base-f5000-a,local-qwen-async,base-qwen-a,local-qwen,local-qwen-mtp,phases")
a.add_argument("--student", default="ft1031b")
a.add_argument("--waits", action="store_true")
a.add_argument("--no-talk", action="store_true")
a.add_argument("--samples", type=int, default=4)
a.add_argument("--parallel", type=int, default=24)
a.add_argument("--max-chars", type=int, default=24000)
o = a.parse_args()
KEY = open(os.path.expanduser("~/.config/hollowmark/openrouter-key")).read().strip()


def const(path, name):
    return json.loads('"' + re.search(rf'const {name}: &str = "(.*?)";\n', open(path).read(), re.S).group(1) + '"')


SYSTEM = const(f"{ROOT}/src/view.rs", "DAY_SYSTEM")
HINT = "\n\n== NOTE ==\nThe move {move} was already tried in exactly this situation and the world refused it: \"{why}\". Choose the move you would make knowing that (another move, or the same verb with args that will work)."
WAIT = "\n\n== NOTE ==\nYou are about to wait ({move}), which does no work. Look again at your plan, goals, needs and options and choose the move that does the most good this hour. Wait only if nothing useful can be done here meanwhile."
TALK = re.compile(r"^You talked (lately|with)")
BRIEF = """Below is a player's long private reasoning before a move in a game, and the move it reached. Rewrite the reasoning as the player's own brief inner thought, at most 80 words, first person, keeping only what decides the move: the facts from their view it rests on (needs, goods, people, places, the plan) and why this move over the others. No new facts. Never mention an earlier attempt, a refusal, a note or a failure: the player simply sees from their view what will work. Reply with the thought only."""


def post(url, body, key=None, timeout=600):
    h = {"Content-Type": "application/json"}
    if key:
        h["Authorization"] = f"Bearer {key}"
    return json.load(urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode(), h), timeout=timeout))


def flash(messages, reasoning):
    body = {"model": "deepseek/deepseek-v4-flash", "messages": messages, "max_tokens": 12000 if reasoning else 400,
            "reasoning": {"effort": reasoning} if reasoning else {"enabled": False},
            "provider": {"order": ["deepinfra", "digitalocean", "crusoe", "gmicloud"], "allow_fallbacks": False}}
    for wait in (5, 10, 20, 40, 0):
        try:
            m = post("https://openrouter.ai/api/v1/chat/completions", body, KEY)["choices"][0]["message"]
            return m.get("content") or "", m.get("reasoning") or ""
        except Exception:
            if not wait:
                raise
            time.sleep(wait)


def parse(text):
    try:
        return json.JSONDecoder().raw_decode(text[text.index("{"):])[0]
    except Exception:
        return None


def norm(v):
    # Amounts and free text aside: {"honey": 2} fails as {"honey": 3} does; names and targets kept.
    if isinstance(v, dict):
        return {k: norm(x) for k, x in v.items() if k not in ("about", "say", "why", "plan", "text", "note")}
    if isinstance(v, (int, float)) and not isinstance(v, bool):
        return 0
    if isinstance(v, str) and len(v) > 40:
        return ""
    return v


def move(d):
    return (d.get("choice"), json.dumps(norm(d.get("args") or {}), sort_keys=True))


def is_wait(prompt, d):
    m = re.search(rf"^{d.get('choice')}\. (.*)$", prompt, re.M)
    return bool(m) and m.group(1).startswith("wait:")


rows = []
for lab in o.labs.split(","):
    for f in glob.glob(f"{ROOT}/worlds/lab/{lab}/decisions-*.jsonl"):
        for l in open(f):
            r = json.loads(l)
            if r.get("prompt") and "night" not in r and "fight" not in r and len(r["prompt"]) <= o.max_chars:
                d = parse(r.get("reply") or "")
                if not d or not isinstance(d.get("choice"), int):
                    continue
                if r.get("failed") and not (o.no_talk and TALK.match(r["failed"])):
                    rows.append({"key": f"{lab}:{r['tick']}:{r['who']}", "prompt": r["prompt"], "failed": r["failed"], "bad": d})
                elif o.waits and not r.get("failed") and is_wait(r["prompt"], d):
                    rows.append({"key": f"{lab}:{r['tick']}:{r['who']}", "prompt": r["prompt"], "failed": "WAIT", "bad": d})
done = set()
if os.path.exists(o.out):
    done = {json.loads(l)["key"] for l in open(o.out)}
todo = [r for r in rows if r["key"] not in done]
print(f"{len(rows)} failures, {len(todo)} to do", file=sys.stderr, flush=True)


def one(r):
    msgs = [{"role": "system", "content": SYSTEM}, {"role": "user", "content": r["prompt"]}]
    try:
        v = post("http://127.0.0.1:8001/v1/chat/completions", {"model": o.student, "messages": msgs, "max_tokens": 12000, "n": o.samples,
                                                                "chat_template_kwargs": {"enable_thinking": True}})
    except Exception as e:
        return r, None, f"student: {e}"[:200]
    bad, rej = move(r["bad"]), None
    for c in v["choices"]:
        m = c["message"]
        d = parse(m.get("content") or "")
        think = (m.get("reasoning_content") or m.get("reasoning") or "").strip()
        if not d or not think:
            continue
        if move(d) == bad:
            rej = rej or (think, d)
    if not rej:
        return r, None, "student did not repeat it"
    try:
        bad_json = json.dumps(r["bad"], ensure_ascii=False)[:600]
        note = WAIT.format(move=bad_json) if r["failed"] == "WAIT" else HINT.format(move=bad_json, why=r["failed"][:600])
        text, trace = flash([{"role": "system", "content": SYSTEM}, {"role": "user", "content": r["prompt"] + note}], "medium")
        d = parse(text)
        if not d or not isinstance(d.get("choice"), int) or not re.search(rf"^{d['choice']}\. ", r["prompt"], re.M):
            return r, None, "teacher unusable"
        if move(d) in (bad, move(rej[1])) or (r["failed"] == "WAIT" and is_wait(r["prompt"], d)):
            return r, None, "teacher repeated it"
        think = flash([{"role": "user", "content": BRIEF + f"\n\n== REASONING ==\n{trace}\n\n== MOVE ==\n{json.dumps(d, ensure_ascii=False)}"}], None)[0].strip()
    except Exception as e:
        return r, None, f"teacher: {e}"[:200]
    if not think or re.search(r"\b(fail|refus|tried|earlier attempt|note|about to wait)", think, re.I):
        return r, None, "thought mentions the failure"
    return r, {"key": r["key"], "system": SYSTEM, "prompt": r["prompt"], "failed": r["failed"],
               "chosen_think": think, "chosen": json.dumps(d, ensure_ascii=False),
               "rejected_think": rej[0], "rejected": json.dumps(rej[1], ensure_ascii=False)}, None


out, why = open(o.out, "a"), Counter()
with ThreadPoolExecutor(o.parallel) as ex:
    for i, (r, row, err) in enumerate(ex.map(one, todo), 1):
        if row:
            out.write(json.dumps(row, ensure_ascii=False) + "\n")
            out.flush()
            why["kept"] += 1
        else:
            why[err.split(":")[0]] += 1
        if i % 50 == 0:
            print(f"{i}/{len(todo)} {dict(why)}", file=sys.stderr, flush=True)
print(f"done {dict(why)}", file=sys.stderr, flush=True)
