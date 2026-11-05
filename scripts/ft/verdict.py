#!/usr/bin/env python3
"""The research loop's judge between two eval.py runs on the same held-out asks (paired by prompt and
sample). bad = refused or a wait at full health. The challenger wins when the bootstrap 95% interval
of (champion bad% - challenger bad%) lies above 0 and it gives up no more than a tenth of the
champion's talk and trade (rule 1: a model that fails less by doing less is no better).
Noise, Nov 4 2026: dpo3 against itself at 1 sample differed on 19% of asks, interval +-2.7 points;
hence 3 samples. Usage: verdict.py <champion eval> <challenger eval>  (names under research/evals/)
       verdict.py --rollout <champion> <challenger>  (names under research/rollouts/): the challenger
       passes when, playing the 19 held-out worlds itself (rollout.py), it is not clearly worse: the
       95% interval of its bad-rate gain, bootstrapped over the starting worlds, reaches above -1.
Prints one JSON line; exit 0 if the challenger wins (passes)."""
import json, os, random, sys

RES = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "worlds/lab/ft/research")
if sys.argv[1] == "--rollout":
    per = lambda n: {p["start"]: p for p in json.load(open(f"{RES}/rollouts/{n}/per-start.json"))}
    A, B = per(sys.argv[2]), per(sys.argv[3])
    ks = sorted(A.keys() & B.keys())
    gain = lambda ix: 100 * (sum(A[k]["bad"] for k in ix) / sum(A[k]["n"] for k in ix) - sum(B[k]["bad"] for k in ix) / sum(B[k]["n"] for k in ix))
    rnd = random.Random(0)
    boot = sorted(gain([rnd.choice(ks) for _ in ks]) for _ in range(2000))
    v = {"champion": sys.argv[2], "challenger": sys.argv[3], "starts": len(ks), "gain": round(gain(ks), 2), "ci95": [round(boot[50], 2), round(boot[1950], 2)]}
    v["passes"] = len(ks) >= 17 and v["ci95"][1] > -1  # r01 was once refused on 1 world of 19 (vLLM had frozen)
    print(json.dumps(v))
    sys.exit(0 if v["passes"] else 1)
RES += "/evals"
TRADE = {"stall", "hawk", "sell", "buy", "deposit", "order", "offer", "perform", "preach", "give"}
load = lambda n: {json.loads(l)["key"]: json.loads(l) for l in open(f"{RES}/{n}.jsonl")}
A, B = load(sys.argv[1]), load(sys.argv[2])
keys = sorted(A.keys() & B.keys())
bad = lambda r: bool(r["failed"]) or r["wait"]
d = [bad(A[k]) - bad(B[k]) for k in keys]
rnd = random.Random(0)
boot = sorted(sum(rnd.choice(d) for _ in d) / len(d) * 100 for _ in range(2000))
share = lambda X, f: 100 * sum(f(X[k]) for k in keys) / len(keys)
talk = lambda r: r["verb"] == "talk"
trade = lambda r: r["verb"] in TRADE
v = {"champion": sys.argv[1], "challenger": sys.argv[2], "asks": len(keys),
     "bad": [round(share(A, bad), 2), round(share(B, bad), 2)], "gain": round(sum(d) / len(d) * 100, 2),
     "ci95": [round(boot[50], 2), round(boot[1950], 2)],
     "talk": [round(share(A, talk), 2), round(share(B, talk), 2)], "trade": [round(share(A, trade), 2), round(share(B, trade), 2)]}
v["wins"] = v["ci95"][0] > 0 and v["talk"][1] >= 0.9 * v["talk"][0] and v["trade"][1] >= 0.9 * v["trade"][0]
print(json.dumps(v))
sys.exit(0 if v["wins"] else 1)
