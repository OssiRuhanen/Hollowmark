#!/usr/bin/env python3
"""A shadow trial against the live world: each shadow session beside the live session it
replays, and the differences against how much w1's sessions differ anyway (the last 40).
Usage: shadow_compare.py <trial dir> <live world>  (markdown to stdout, compare.json beside)"""
import json, math, statistics, sys
from pathlib import Path

trial, live = Path(sys.argv[1]), Path(sys.argv[2])

def report(d, k):
    try: return json.loads((d / f"reports/session-{k}.json").read_text())
    except (OSError, ValueError): return None

def metrics(r):
    # Reports before Nov 20 2026 counted kept deeds ("then") as decisions, all productive, none failed.
    then = 0 if "kept" in r else r.get("by_verb", {}).get("then", 0)
    d = (r.get("decisions") or 0) - then or 1
    ev, it = r.get("events", {}), r.get("interest", {})
    m = {"failed %": 100 * r.get("failed", 0) / d, "productive %": 100 * (r.get("productive", 0) - then) / d,
         "world-changing %": 100 * r.get("world_changing", 0) / d, "bounces": r.get("bounces", 0),
         "across peoples": it.get("coop_across", 0), "new between peoples": it.get("new", 0),
         "politics": it.get("politics", 0), "deceit": it.get("deceit", 0), "schemes": it.get("schemes", 0),
         "betrayals": it.get("betrayals", 0)}
    for k in ["death", "combat", "raid", "steal", "theft", "built", "deal", "market", "meeting", "council", "band", "wed", "persuade", "pass", "commission"]:
        m[k] = ev.get(k, 0)
    return m

runs = [l.split() for l in (trial / "runs").read_text().splitlines() if l.strip()]
pairs = []
for k, *_ in runs:
    real, shadow = report(live, k), report(trial / f"s-{k}", k)
    if real and shadow: pairs.append((k, metrics(real), metrics(shadow), shadow))
newest = max(int(p.stem.split("-")[1]) for p in (live / "reports").glob("session-*.json") if p.stem.split("-")[1].isdigit())
past = [metrics(r) for r in (report(live, j) for j in range(newest - 39, newest + 1)) if r]

print(f"# Shadow trial {trial.name}\n")
print((trial / "about.txt").read_text().strip().replace("\n", "  \n"), "\n")
if not pairs:
    print("No shadow finished a session."); sys.exit()
n = len(pairs)
print(f"{n} sessions. Each row: live mean, shadow mean, difference, and that difference in units of chance "
      f"(w1's session-to-session spread over its last {len(past)} sessions, × √(2/{n})); |z| ≥ 2 is marked.\n")
print("With some 20 rows, one or two are marked by chance alone: a shadow with no change at all (calib-1, sessions "
      "1605-1606, Nov 15 2026) marked 1 of 21, and its 'only in the shadows' list ran to 38 signatures.\n")
print("| | live | shadow | diff | z |\n|---|---:|---:|---:|---:|")
out = {}
for key in pairs[0][1]:
    a = statistics.mean(p[1][key] for p in pairs); b = statistics.mean(p[2][key] for p in pairs)
    sd = statistics.pstdev([m[key] for m in past]) if len(past) > 2 else 0
    if a == b == 0: continue
    # Where w1's sessions never varied there is no unit of chance: 0 deaths live and 3 in the shadow read
    # z = +0.0, unmarked, to the judge (Dec 2 2026). No z then, and any difference is marked.
    z = (b - a) / (sd * math.sqrt(2 / n)) if sd > 0 else None
    out[key] = {"live": a, "shadow": b, "z": z}
    if z is None:
        why = f"no spread: w1's last {len(past)} all {past[0][key]:g}" if len(past) > 2 else "no w1 history to measure chance by"
        print(f"| {key} | {a:.1f} | {b:.1f} | {b - a:+.1f} | – ({why}){' **' if a != b else ''} |")
    else:
        print(f"| {key} | {a:.1f} | {b:.1f} | {b - a:+.1f} | {z:+.1f}{' **' if abs(z) >= 2 else ''} |")
print("\n## Per session\n")
for k, r, s, _ in pairs:
    print(f"- {k}: failed {r['failed %']:.1f}% → {s['failed %']:.1f}%, across peoples {r['across peoples']} → {s['across peoples']}, deaths {r['death']} → {s['death']}, built {r['built']} → {s['built']}")
print("\n## Only in the shadows (between peoples)\n")
real_sig = set().union(*(set((report(live, k) or {}).get("interest", {}).get("signatures", [])) for k, *_ in pairs))
only = sorted(set().union(*(set(p[3].get("interest", {}).get("signatures", [])) for p in pairs)) - real_sig)
print(", ".join(only) or "nothing")
(trial / "compare.json").write_text(json.dumps({"sessions": [p[0] for p in pairs], "metrics": out, "only_shadow": only}, indent=1))
