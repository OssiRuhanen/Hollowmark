#!/usr/bin/env python3
"""Preference pairs for a character's own talk adapter (Ossi, Dec 8 2026). From the character's
talk turns in w1's sessions since the last mining, the character's current model (its adapter, or
the day model) speaks 4 times again; a judge (DeepSeek, licence MIT: nothing of Sol, Luna or Claude
goes into weights) picks the reply most true to this character and the least. Both are the local
model's own words: the judge only ranks them. Pairs go to <world>/persona/<who>/pairs.jsonl.
Usage: persona_pairs.py <world> <who> <model> [--max 60] [--n 4]"""
import argparse, glob, json, os, random, re, time, urllib.request
from concurrent.futures import ThreadPoolExecutor

KEY = open(os.path.expanduser("~/.config/hollowmark/openrouter-key")).read().strip()
JUDGE = """You read one turn of a conversation in a fantasy world whose inhabitants are played by language models. You see what the speaker sees (who they are, their persona, nature, flaw, secret, goals, the talk so far) and several replies they could give. Pick the reply most true to THIS character, and the one least true.
Most true: it sounds like this person and no other (their temper, manners, values, way of speaking, their flaw and secret at work), and it still works here (no goods or deals they could not have, no made-up names).
Least true: generic (anyone could have said it), out of character, polite filler, or unworkable.
Do not prefer the helpful, honest or long reply: a liar lies, a brute is blunt, a schemer hides their aim.
If all are equally generic, say so with "same".
Reply with only JSON: {"best": <number>, "worst": <number>, "why": "<one sentence>"} or {"same": true}"""


def post(url, body, key=None, timeout=600):
    h = {"Content-Type": "application/json"}
    if key:
        h["Authorization"] = f"Bearer {key}"
    return json.load(urllib.request.urlopen(urllib.request.Request(url, json.dumps(body).encode(), h), timeout=timeout))


def judge(prompt, replies):
    body = {"model": "deepseek/deepseek-v4-pro", "max_tokens": 6000, "reasoning": {"effort": "low"},
            "provider": {"order": ["deepinfra", "digitalocean", "crusoe", "gmicloud"], "allow_fallbacks": False},
            "messages": [{"role": "system", "content": JUDGE},
                         {"role": "user", "content": f"What the speaker sees:\n{prompt}\n\nReplies:\n" + "\n".join(f"{i + 1}: {r}" for i, r in enumerate(replies))}]}
    for wait in (5, 20, 60, 0):
        try:
            text = post("https://openrouter.ai/api/v1/chat/completions", body, KEY)["choices"][0]["message"].get("content") or ""
            return json.JSONDecoder().raw_decode(text[text.index("{"):])[0]
        except Exception:
            if not wait:
                raise
            time.sleep(wait)


def say(model, system, prompt, n):
    body = {"model": model.removeprefix("local:"), "n": n, "temperature": 1.0, "max_tokens": 600,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
            "chat_template_kwargs": {"enable_thinking": False}}
    # vLLM fell over with several adapters at once (illegal memory access, Dec 8 2026) and Docker
    # brought it back in ~3 min: its asks wait for it rather than lose the pair.
    for wait in (30, 30, 60, 60, 120, 0):
        try:
            return [c["message"]["content"] or "" for c in post("http://127.0.0.1:8001/v1/chat/completions", body)["choices"]]
        except Exception:
            if not wait:
                raise
            time.sleep(wait)


def usable(text):
    try:
        v = json.JSONDecoder().raw_decode(text[text.index("{"):])[0]
        return isinstance(v, dict) and bool(str(v.get("say", "")).strip())
    except Exception:
        return False


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("world")
    ap.add_argument("who")
    ap.add_argument("model")
    ap.add_argument("--max", type=int, default=60)
    ap.add_argument("--n", type=int, default=4)
    ap.add_argument("--round", default=time.strftime("%Y-%m-%d"), help="tags the pairs: the round that trains on them")
    a = ap.parse_args()
    home = f"{a.world}/persona/{a.who}"
    os.makedirs(home, exist_ok=True)
    cursor, back = f"{home}/mined", f"{home}/back"
    since = int(open(cursor).read()) if os.path.exists(cursor) else 0
    files = sorted(((int(re.findall(r"decisions-(\d+)\.jsonl$", f)[0]), f) for f in glob.glob(f"{a.world}/decisions-*.jsonl")))
    # A first mining reads the last 10 sessions.
    fresh = [(n, f) for n, f in files if n > since][-10 if not since else None:]
    oldest = int(open(back).read()) if os.path.exists(back) else (fresh[0][0] if fresh else since + 1)

    def own(f):
        out = []
        for l in open(f):
            r = json.loads(l)
            out += [t["prompt"] for t in r.get("turns") or [] if t.get("who") == a.who and t.get("prompt")]
        return out

    turns = [t for _, f in fresh for t in own(f)]
    # Too few since the last mining (the world paused, Dec 8 2026): older sessions, going back.
    for n, f in reversed([(n, f) for n, f in files if n < oldest]):
        if len(turns) >= a.max:
            break
        turns += own(f)
        oldest = n
    random.Random(len(turns)).shuffle(turns)
    turns = turns[:a.max]
    system = TALK_SYSTEM()

    def pair(prompt):
        try:
            replies = [r for r in say(a.model, system, prompt, a.n) if usable(r)]
            if len(set(replies)) < 2:
                return None
            v = judge(prompt, replies)
            b, w = v.get("best"), v.get("worst")
            if v.get("same") or not isinstance(b, int) or not isinstance(w, int) or b == w or not (1 <= b <= len(replies) and 1 <= w <= len(replies)):
                return None
            return {"system": system, "prompt": prompt, "chosen": replies[b - 1], "rejected": replies[w - 1], "chosen_think": "", "rejected_think": "",
                    "why": v.get("why", ""), "model": a.model, "night": a.round}
        except Exception as e:
            print(f"{a.who}: {e}", flush=True)
            return None

    # Eight miners at once: 6 each met 429s from OpenRouter (Dec 8 2026).
    with ThreadPoolExecutor(3) as ex:
        pairs = [p for p in ex.map(pair, turns) if p]
    with open(f"{home}/pairs.jsonl", "a") as f:
        for p in pairs:
            f.write(json.dumps(p) + "\n")
    if fresh:
        open(cursor, "w").write(str(fresh[-1][0]))
    open(back, "w").write(str(oldest))
    print(f"{a.who}: {len(turns)} turns (new since session {since}, back to {oldest}), {len(pairs)} pairs", flush=True)


def TALK_SYSTEM():
    """The talk system text as the engine has it."""
    src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "src", "sim.rs")).read()
    return json.loads(re.search(r'pub const TALK_SYSTEM: &str = (".*?");\n', src).group(1))


if __name__ == "__main__":
    main()
