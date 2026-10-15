"""Balance harness: play scratch worlds with the scripted brain, one day per
invocation, and collect per-day snapshots plus the event log.

usage: python3 harness.py <variant> <label> <runs> <days> [needs=0|1] [content=<dir>]
writes /tmp/claude-1000/balance/results/<label>.json
"""
import json, subprocess, sys, os, collections, shutil
from multiprocessing import Pool

ROOT = "/tmp/claude-1000/balance"
DANGEROUS = {"wolf", "bear", "bandit", "drowned", "wight"}


def run_one(args):
    variant, label, i, days, needs, content, mod = args
    b = f"{ROOT}/bin/{variant}"
    d = f"{ROOT}/worlds/{label}/{i}"
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.dirname(d), exist_ok=True)
    cflag = ["--content", content]
    subprocess.run([b, *cflag, "new", d], capture_output=True, check=True)
    if not needs:
        s = json.load(open(f"{d}/state.json"))
        s["species_needs"] = {k: False for k in s["species_needs"]}
        json.dump(s, open(f"{d}/state.json", "w"))
    if mod:
        s = json.load(open(f"{d}/state.json"))
        ns = {}
        exec(open(mod).read(), ns)
        ns["mod"](s)
        json.dump(s, open(f"{d}/state.json", "w"))
    snaps = []
    err = None
    for day in range(days):
        r = subprocess.run([b, *cflag, "run", d, "--brain", "scripted", "--ticks", "24"], capture_output=True, text=True)
        if r.returncode != 0:
            err = r.stderr[-2000:]
            break
        s = json.load(open(f"{d}/state.json"))
        wild = [(m["kind"], m["place"], m.get("heading")) for m in s["creatures"] if m.get("faction") is None]
        snaps.append({
            "tick": s["tick"],
            "wild": wild,
            "alive": sum(c["alive"] for c in s["characters"].values()),
            "hp": {k: c["health"] for k, c in s["characters"].items() if c["alive"]},
            "hunger": {k: c["hunger"] for k, c in s["characters"].items() if c["alive"]},
            "buildings": {p: len(v["buildings"]) for p, v in s["places"].items()},
            "sites": {p: [(x["kind"], x["work_done"], x["work_needed"]) for x in v["sites"]] for p, v in s["places"].items() if v["sites"]},
            "food": {f: {k: n for k, n in v["stockpile"].items()} for f, v in s["factions"].items()},
            "places": {k: c["place"] for k, c in s["characters"].items() if c["alive"]},
        })
    events = [json.loads(l) for l in open(f"{d}/events.jsonl")]
    keep = [e for e in events if e["kind"] in ("combat", "beasts", "death", "built", "build_start", "raid", "failed", "arrive", "depart", "dawn")]
    counts = collections.Counter(e["kind"] for e in events)
    return {"i": i, "err": err, "snaps": snaps, "events": keep, "counts": counts}


if __name__ == "__main__":
    variant, label, runs, days = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4])
    opts = dict(a.split("=", 1) for a in sys.argv[5:])
    needs = opts.get("needs", "0") == "1"
    content = opts.get("content", f"{ROOT}/src/{variant}/content")
    with Pool(18) as p:
        res = p.map(run_one, [(variant, label, i, days, needs, content, opts.get("mod")) for i in range(runs)])
    os.makedirs(f"{ROOT}/results", exist_ok=True)
    json.dump({"variant": variant, "needs": needs, "days": days, "content": content, "runs": res}, open(f"{ROOT}/results/{label}.json", "w"))
    errs = [r for r in res if r["err"]]
    print(label, "runs", len(res), "errors", len(errs))
    for r in errs[:3]:
        print(r["err"])
