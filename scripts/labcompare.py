#!/usr/bin/env python3
"""Compare lab runs side by side: what characters tried, what failed and why, what came of it.
Usage: scripts/labcompare.py worlds/lab/a worlds/lab/b ...
Reads each lab's newest decisions-*.jsonl, its events.jsonl and run.err; all counts are for
the lab's last run (from the tick its decisions start)."""
import glob, json, os, re, sys
from collections import Counter

FAIL = [  # first match wins
    ("reply", r"no JSON|choice \d+ out of range|not a number|expected"),
    ("made-up name", r"not a known|is not a place|no recipe|no such|keeps no stall|has only|not here|nobody (living )?called|is not someone|unknown|is not an enemy"),
    ("lacks", r"missing|you lack|you don't have|you do not carry|you carry no|takes .*; you|needs \d|not enough|cannot afford|you have only|holds no|holds none|costs \d+ coins and you have|carries only"),
    ("full", r"full|room for only"),
    ("again", r"already|within the last|again|talked with"),
    ("needs a place", r"needs a .* here|there is none|only at|go there"),
    ("bad args", r"amount of 0|name whose|names 1-|up to \d+ items|too little time"),
    ("rule", r"forbids|cannot beat|bare plea|an offer asks|never leave"),
]
GROUPS = {
    "idle": {"move", "rest", "sleep", "wait", "?"},
    "work": {"craft", "gather", "build", "repair", "mend", "tend", "explore", "invent", "coat"},
    "trade": {"buy", "sell", "hawk", "stall", "order", "unorder", "deliver", "give", "offer", "post", "stash", "withdraw", "deposit", "pickup"},
    "social": {"talk", "teach", "perform", "send", "rumor", "propose", "command", "free"},
    "scheme": {"steal", "backstab", "poison", "rob", "raid", "pry", "disguise", "investigate", "attack", "burn", "fetter", "forge"},
}
OUTCOMES = ["crafted", "gathered", "market", "deliver", "give", "offer", "decline", "teach", "talk", "steal", "theft", "raid", "combat", "death", "letter", "rumor", "built", "repair"]


def lab(d):
    f = max(glob.glob(f"{d}/decisions-*.jsonl"), key=lambda p: int(re.findall(r"(\d+)\.jsonl", p)[0]))
    rows = [json.loads(l) for l in open(f)]
    days = [r for r in rows if "prompt" in r and "who" in r and "night" not in r and "fight" not in r]
    t0 = min(r["tick"] for r in rows)
    ev = [e for e in map(json.loads, open(f"{d}/events.jsonl")) if e["tick"] >= t0]
    ticks = [float(x) for x in re.findall(r"tick done in ([\d.]+)s", open(f"{d}/run.err").read())][-(max(r["tick"] for r in rows) - t0 + 1):]
    m = {"ticks": len(ticks), "minutes": sum(ticks) / 60, "decisions": len(days), "dreams": sum("night" in r and "reply" in r for r in rows)}
    failed = [r for r in days if r.get("failed")]
    m["failed %"] = 100 * len(failed) / len(days)
    kinds = Counter(next((k for k, p in FAIL if re.search(p, r["failed"])), "other") for r in failed)
    for k, _ in FAIL + [("other", "")]:
        m[f"  fail: {k} %"] = 100 * kinds[k] / len(days)
    verbs = Counter(r["verb"] for r in days if not r.get("failed"))
    for g, vs in GROUPS.items():
        m[f"done: {g} %"] = 100 * sum(n for v, n in verbs.items() if v in vs) / len(days)
    m["distinct verbs"] = len(verbs)
    per = 100 / max(1, len(ticks))
    ek = Counter(e["kind"] for e in ev)
    for k in OUTCOMES:
        m[f"/100 ticks: {k}"] = ek[k] * per
    talks = [e for e in ev if e["kind"] == "say"]
    m["/100 ticks: said lines"] = len(talks) * per
    # Oaths sworn (and secret weddings), from the engine's events: matching "swear|oath" in any text
    # counted "I will never swear that oath." as one (Dec 2 2026); a wedding refused is no oath.
    m["/100 ticks: oaths"] = sum(e["kind"] == "oath" and "would wed, but" not in e["text"] for e in ev) * per
    why = [len(r.get("why") or "") for r in days]
    m["why chars"] = sum(why) / len(why)
    return m


def main():
    labs = sys.argv[1:]
    res = [lab(d) for d in labs]
    names = [os.path.basename(d.rstrip("/")) for d in labs]
    w = max(map(len, names)) + 2
    print(" " * 26 + "".join(n.rjust(w) for n in names))
    for k in res[0]:
        vals = [r[k] for r in res]
        fmt = (lambda v: f"{v:.0f}") if all(float(v).is_integer() for v in vals) else (lambda v: f"{v:.1f}")
        print(k.ljust(26) + "".join(fmt(v).rjust(w) for v in vals))


main()
