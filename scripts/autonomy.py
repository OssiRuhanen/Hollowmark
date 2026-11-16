#!/usr/bin/env python3
"""How much of the game's development runs without Ossi: by day, the changes to the game (src/,
content/, viewer/) by who made them (Logos, the trial loop, or a session with Ossi), and the
trial loop's ideas by where they came from and what became of them (the user, Nov 16 2026: "I
want to measure whether we can really automate development too; now it goes through me").
Usage: scripts/autonomy.py <world dir> [days=7]"""
import collections, datetime, json, subprocess, sys

world, days = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 7
since = datetime.date.today() - datetime.timedelta(days=days - 1)
day = lambda t: datetime.date.fromtimestamp(int(t)).isoformat()

commits = collections.defaultdict(collections.Counter)
lines = collections.defaultdict(collections.Counter)  # lines changed, as commits differ in size
log = subprocess.run(["git", "log", f"--since={since}", "--no-merges", "--numstat", "--format=@%at\t%s", "--", "src", "content", "viewer"],
                     capture_output=True, text=True, cwd=sys.path[0] + "/..").stdout
for line in log.splitlines():
    if line.startswith("@"):
        t, s = line[1:].split("\t", 1)
        who = "logos" if s.startswith("Logos") else "trial" if s.startswith("Trial: ") else "revert" if s.startswith("Revert trial") else "ossi"
        commits[day(t)][who] += 1
    elif line.strip():
        a, b, _ = line.split("\t", 2)
        if a != "-": lines[day(t)][who] += int(a) + int(b)

# Where an idea came from, by its id's prefix (scripts/cycle.sh, daily.sh, dash.py, trial.sh).
def origin(i):
    name = i.split("-", 2)[-1] if i[:4].isdigit() else i
    for k in ("self", "logos", "daily", "ossi", "claude"):
        if name.startswith(k) or f"-{k}-" in i: return k
    return "other"
trials = collections.defaultdict(collections.Counter)
try:
    for line in open(f"{world}/trials/log.jsonl"):
        r = json.loads(line)
        if r["id"].startswith("hand-") or day(r["at"]) < since.isoformat(): continue
        trials[day(r["at"])][(origin(r["id"]), r["status"])] += 1
except FileNotFoundError: pass

print("day         logos trial revert ossi  autonomous (commits/lines)   trials (origin: outcome)")
tot, totl = collections.Counter(), collections.Counter()
share = lambda c: 100 * (c["logos"] + c["trial"]) // (sum(c.values()) or 1)
for d in sorted(set(commits) | set(trials)):
    c = commits[d]; tot.update(c); totl.update(lines[d])
    t = ", ".join(f"{o}:{s} {k}" for (o, s), k in sorted(trials[d].items()))
    print(f"{d}  {c['logos']:5} {c['trial']:5} {c['revert']:6} {c['ossi']:4}  {share(c):9}% / {share(lines[d]):3}%   {t}")
print(f"all         {tot['logos']:5} {tot['trial']:5} {tot['revert']:6} {tot['ossi']:4}  {share(tot):9}% / {share(totl):3}%")
