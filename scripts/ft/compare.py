#!/usr/bin/env python3
"""Two labs played from one snapshot with one code, side by side from `hollowmark health`, and which
day model did better: score = useful deeds % - idle (rest, sleep) % - failed %, and the challenger
wins only by --margin points (96 ticks are noisy). ft5000 against ft5000c: useful 51 -> 64, idle
29 -> 19 (Luna 65, 16), where blind judging by Sol had them even.
Usage: scripts/ft/compare.py <champion lab> <challenger lab> [--margin 3]
(prints; exit 0 if the challenger wins, 1 if not, 2 if a lab could not be read: no verdict)"""
import argparse, json, subprocess, sys

a = argparse.ArgumentParser()
a.add_argument("champion")
a.add_argument("challenger")
a.add_argument("--margin", type=float, default=3)
o = a.parse_args()
BIN = "target/release/hollowmark"


def stats(lab):
    # From the session's numbers, not the report's wording: "10 decisions, 1 failed" became
    # "10 decisions asked, 1 failed" and the regex found nothing (Dec 2 2026).
    subprocess.run([BIN, "health", lab], capture_output=True, check=True)
    session = json.load(open(f"{lab}/state.json"))["session"]
    r = json.load(open(f"{lab}/reports/session-{session}.json"))
    n, verbs = r["decisions"], r["by_verb"]
    if not n:
        raise ValueError(f"{lab}: no decisions in session {session}")
    trade = sum(verbs.get(k, 0) for k in ("stall", "hawk", "sell", "buy", "deposit", "order", "offer", "perform", "preach"))
    s = {"decisions": n, "failed%": 100 * r["failed"] / n, "useful%": 100 * r["productive"] / n, "work%": 100 * r["world_changing"] / n,
         "idle%": 100 * (verbs.get("rest", 0) + verbs.get("sleep", 0)) / n, "talk": verbs.get("talk", 0), "trade": trade}
    s["score"] = s["useful%"] - s["idle%"] - s["failed%"]
    return s


try:
    c, x = stats(o.champion), stats(o.challenger)
except Exception as e:
    print(f"no verdict: {e}")
    sys.exit(2)
print(f"{'':10} {'champion':>9} {'challenger':>10}")
for k in c:
    print(f"{k:10} {c[k]:9.1f} {x[k]:10.1f}")
win = x["score"] >= c["score"] + o.margin
print(f"challenger {'wins' if win else 'does not win'} ({x['score'] - c['score']:+.1f}, margin {o.margin})")
sys.exit(0 if win else 1)
