#!/usr/bin/env python3
"""The research loop's judge between two eval.py runs on the same held-out asks (paired by prompt and
sample). bad = refused: the one plain error. The challenger wins when the bootstrap 95% interval of
(champion bad% - challenger bad%) lies above 0 and its behaviour has not moved: the total variation
distance of its verb mix from the anchor's (ft1031b, the base before the loop) stays within
MIX_MAX. No verb is held better than another (the user, Nov 6 2026: what a character should do is
not known; a wait may be needed). Why a guard at all: r04-r07 failed less by drifting to gathers
(distance 15-35; noise between two 989-ask samples of one model is 7-9, ~5 at 3 samples).
Noise, Nov 4 2026: dpo3 against itself at 1 sample differed on 19% of asks, interval +-2.7 points;
hence 3 samples.
Usage: verdict.py <champion eval> <challenger eval> --anchor <eval>  (names under research/evals/)
       verdict.py --rollout <champion> <challenger>  (names under research/rollouts/): the challenger
       passes when, playing the 19 held-out worlds itself (rollout.py), it is not clearly worse: the
       95% interval of its refusal gain, bootstrapped over the starting worlds, reaches above -1, and
       it keeps its folk fed as well: the interval of its gain in starving decisions (hunger or thirst
       85+) reaches 0 or above (the user, Nov 9 2026: how a model fares in the world is the measure; r19
       starved three of w1's folk in a day).
Prints one JSON line; exit 0 if the challenger wins (passes)."""
import json, os, random, sys
from collections import Counter

RES = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "worlds/lab/ft/research")
if sys.argv[1] == "--rollout":
    per = lambda n: {p["start"]: p for p in json.load(open(f"{RES}/rollouts/{n}/per-start.json"))}
    A, B = per(sys.argv[2]), per(sys.argv[3])
    ks = sorted(A.keys() & B.keys())
    gain = lambda ix, f="failed": 100 * (sum(A[k][f] for k in ix) / sum(A[k]["n"] for k in ix) - sum(B[k][f] for k in ix) / sum(B[k]["n"] for k in ix))
    rnd = random.Random(0)
    draws = [[rnd.choice(ks) for _ in ks] for _ in range(2000)]
    ci = lambda f: (lambda b: [round(b[50], 2), round(b[1950], 2)])(sorted(gain(ix, f) for ix in draws))
    v = {"champion": sys.argv[2], "challenger": sys.argv[3], "starts": len(ks), "gain": round(gain(ks), 2), "ci95": ci("failed")}
    fed = all("starving" in A[k] and "starving" in B[k] for k in ks)
    if fed:
        v["starving_gain"], v["starving_ci95"] = round(gain(ks, "starving"), 2), ci("starving")
        v["starved"] = [sum(A[k].get("starved", 0) for k in ks), sum(B[k].get("starved", 0) for k in ks)]
    # r01 was once refused on 1 world of 19 (vLLM had frozen)
    v["passes"] = len(ks) >= 17 and v["ci95"][1] > -1 and fed and v["starving_ci95"][1] >= 0
    print(json.dumps(v))
    sys.exit(0 if v["passes"] else 1)
RES += "/evals"
TRADE = {"stall", "hawk", "sell", "buy", "deposit", "order", "offer", "perform", "preach", "give"}
# Reported, not judged: shares a drift shows in first (r04-r07: exchange 19 -> 13-7%, gather up).
EXCHANGE = {"stall", "hawk", "sell", "buy", "deposit", "order", "offer", "give"}
MAKE = {"craft", "build", "work", "repair", "mend", "upgrade"}
MIX_MAX = 10.0
load = lambda n: {json.loads(l)["key"]: json.loads(l) for l in open(f"{RES}/{n}.jsonl")}
A, B = load(sys.argv[1]), load(sys.argv[2])
Z = load(sys.argv[sys.argv.index("--anchor") + 1])
keys = sorted(A.keys() & B.keys())
bad = lambda r: bool(r["failed"])
d = [bad(A[k]) - bad(B[k]) for k in keys]
rnd = random.Random(0)
boot = sorted(sum(rnd.choice(d) for _ in d) / len(d) * 100 for _ in range(2000))


def mix(X):
    c = Counter(r["verb"] for r in X.values())
    return {k: v / len(X) for k, v in c.items()}


def dist(X, Y):
    a, b = mix(X), mix(Y)
    return round(50 * sum(abs(a.get(k, 0) - b.get(k, 0)) for k in a.keys() | b.keys()), 2)


share = lambda X, f: round(100 * sum(f(r) for r in X.values()) / len(X), 2)
v = {"champion": sys.argv[1], "challenger": sys.argv[2], "asks": len(keys),
     "bad": [round(100 * sum(bad(A[k]) for k in keys) / len(keys), 2), round(100 * sum(bad(B[k]) for k in keys) / len(keys), 2)],
     "gain": round(sum(d) / len(d) * 100, 2), "ci95": [round(boot[50], 2), round(boot[1950], 2)],
     "mix_from_anchor": [dist(A, Z), dist(B, Z)]}
for k, f in {"talk": lambda r: r["verb"] == "talk", "exchange": lambda r: r["verb"] in EXCHANGE, "make": lambda r: r["verb"] in MAKE,
             "gather": lambda r: r["verb"] == "gather", "wait": lambda r: r["wait"]}.items():
    v[k] = [share(A, f), share(B, f), share(Z, f)]
v["wins"] = v["ci95"][0] > 0 and v["mix_from_anchor"][1] <= MIX_MAX
print(json.dumps(v))
sys.exit(0 if v["wins"] else 1)
