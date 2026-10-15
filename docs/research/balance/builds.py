"""Building throughput: python3 builds.py <label>..."""
import json, sys, re, collections, statistics as st

ROOT = "/tmp/claude-1000/balance"
for label in sys.argv[1:]:
    r = json.load(open(f"{ROOT}/results/{label}.json"))
    span = collections.defaultdict(list)
    started = finished = 0
    unfinished = collections.Counter()
    totals = []
    maxplace = []
    for x in r["runs"]:
        open_sites = collections.defaultdict(list)
        for e in x["events"]:
            if e["kind"] == "build_start" and "lays the foundations" in e["text"]:
                m = re.search(r"foundations of an? (.+) at ", e["text"])
                open_sites[(e["place"], m.group(1))].append(e["tick"])
                started += 1
            elif e["kind"] == "built" and "is finished" in e["text"]:
                m = re.search(r"The (.+) at .+ is finished", e["text"])
                k = (e["place"], m.group(1))
                if open_sites[k]:
                    t0 = open_sites[k].pop(0)
                    span[m.group(1)].append((e["tick"] - t0) / 24)
                    finished += 1
        for k, v in open_sites.items():
            unfinished[k[1]] += len(v)
        last = x["snaps"][-1]
        totals.append(sum(last["buildings"].values()))
        maxplace.append(max(last["buildings"].values()))
    print(label, "started", started, "finished", finished, "buildings at end mean", st.mean(totals), "max at one place mean", st.mean(maxplace), "max", max(maxplace))
    for k, v in sorted(span.items(), key=lambda kv: -len(kv[1])):
        print(f"  {k:12s} n={len(v):4d} median days {st.median(v):.2f}  p90 {sorted(v)[int(len(v)*0.9)]:.2f}  unfinished at end {unfinished[k]}")
