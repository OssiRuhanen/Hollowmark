"""Settlement attacks by number of defenders home, and ambushes by band size."""
import json, sys, collections

ROOT = "/tmp/claude-1000/balance"
for label in sys.argv[1:]:
    r = json.load(open(f"{ROOT}/results/{label}.json"))
    by = collections.defaultdict(lambda: [0, 0])
    hour = collections.Counter()
    amb = collections.defaultdict(lambda: [0, 0])
    amb_kind = collections.defaultdict(lambda: [0, 0])
    for x in r["runs"]:
        for e in x["events"]:
            t = e.get("text", "")
            if e["kind"] == "combat" and "Beasts from the wilds" in t:
                n = len(e.get("actors") or [])
                by[(e["place"], n)][0 if " fall on " in t else 1] += 1
                hour[e["tick"] % 24] += 1
            elif e["kind"] == "combat" and (" falls on " in t or " wounds " in t):
                n = len(e.get("actors") or [])
                lost = " wounds " in t
                amb[n][lost] += 1
                kind = t.split("A ", 1)[1].split(" falls on")[0].split(" wounds")[0]
                amb_kind[kind][lost] += 1
    print(label)
    print("  settlement attacks (place, defenders home): [won, lost]")
    for k in sorted(by):
        print("   ", k, by[k])
    print("  arrival hour", sorted(hour.items()))
    print("  ambush by band size [won, lost]", dict(sorted(amb.items())))
    print("  ambush by beast [won, lost]", dict(amb_kind))
