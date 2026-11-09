#!/usr/bin/env python3
"""The day model's rollout evaluation: from each held-out backup (research/heldout/s<N>/state.json)
the model plays the world itself for --ticks hours (all day decisions and talk its own; dreams on the
base model, so no cloud calls), and its decisions are counted as health counts them. Unlike eval.py's
single asks on Luna's history, a model here lives with its own plans and earlier failures: dpo3 failed
~20% less than ft1031b in labs, while single asks had them even (9.3 vs 9.8%, Nov 4 2026).
Reported per 100 decisions: failed (retries count, as in play), wait (at full health), talk, trade,
and starving: decisions taken at hunger or thirst 85+ (desperate), how the model keeps its folk alive.
Why starving: r19 on half of w1 starved Roadman George, Nick and Corvin Thorne to death in sessions
1310-1330 with food named in view (Nick rested 4 hours unfed, then fought beside free fish); its folk
were desperate in 1.06% of day decisions against Luna's 0.64% (sessions 1307-1345). Deaths by hunger
and thirst are counted too. 24 hours by default, a whole day and its night: starving takes a day to
show, 8 hours hid it.
Usage: rollout.py <model> [--ticks 24] [--tag x] [--jobs 19] [--parallel 6]
Worlds: research/rollouts/<model>[-tag]-h<ticks>/s<N>/; summary line appended to research/rollouts.tsv."""
import argparse, glob, json, os, re, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RES = f"{ROOT}/worlds/lab/ft/research"
DESPERATE = re.compile(r"Hunger (\d+)/100[^\n]*?thirst (\d+)/100")
TRADE = {"stall", "hawk", "sell", "buy", "deposit", "order", "offer", "perform", "preach", "give"}
a = argparse.ArgumentParser()
a.add_argument("model")
a.add_argument("--ticks", type=int, default=24)
a.add_argument("--tag", default="")
a.add_argument("--jobs", type=int, default=19)
a.add_argument("--parallel", type=int, default=6)
a.add_argument("--night", default="local:qwen36-35b-a3b")
o = a.parse_args()
name = o.model + (f"-{o.tag}" if o.tag else "") + f"-h{o.ticks}"
base = f"{RES}/rollouts/{name}"
starts = sorted(glob.glob(f"{RES}/heldout/s*/state.json"))


def play(state):
    s = os.path.basename(os.path.dirname(state))
    d = f"{base}/{s}"
    if os.path.exists(f"{d}/done"):
        return d
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    shutil.copy(state, f"{d}/state.json")
    n = int(s[1:])
    with open(f"{d}/sessions.jsonl", "w") as f:  # this session's number, so its trace is decisions-<n>.jsonl
        f.write(json.dumps({"session": n - 1, "start_tick": 0}) + "\n")
    for _ in range(5):  # a frozen server is restarted by research.sh's watchdog within ~15 min
        r = subprocess.run([f"{ROOT}/target/release/hollowmark", "run", d, "--ticks", str(o.ticks), "--day-model", f"local:{o.model}",
                            "--day-reasoning", "medium", "--night-model", o.night, "--parallel", str(o.parallel)],
                           capture_output=True, text=True, cwd=ROOT)
        if r.returncode == 0:
            open(f"{d}/done", "w").close()
            return d
        open(f"{d}/run.err", "a").write(r.stderr[-3000:])
        time.sleep(300)
    return None


t0 = time.time()
with ThreadPoolExecutor(o.jobs) as ex:
    dirs = list(ex.map(play, starts))
rows, per = [], []
for d in filter(None, dirs):
    rs = [json.loads(l) for f in glob.glob(f"{d}/decisions-*.jsonl") for l in open(f)]
    rs = [r for r in rs if r.get("prompt") and "night" not in r and "fight" not in r]
    for r in rs:
        m = re.search(r'"choice"\s*:\s*(\d+)', r.get("reply") or "")
        line = re.search(rf"^{m.group(1)}\. (.*)$", r["prompt"], re.M) if m else None
        r["wait"] = bool(line and line.group(1).startswith("wait:"))
        h = DESPERATE.search(r["prompt"])
        r["starving"] = bool(h and max(map(int, h.groups())) >= 85)
    rows += rs
    starved = sum('"kind":"death"' in l and "hunger and thirst" in l for l in open(f"{d}/events.jsonl")) if os.path.exists(f"{d}/events.jsonl") else 0
    per.append({"start": os.path.basename(d), "n": len(rs), "failed": sum(bool(r.get("failed")) for r in rs), "bad": sum(bool(r.get("failed")) or r["wait"] for r in rs),
                "starving": sum(r["starving"] for r in rs), "starved": starved})
n = len(rows)
pc = lambda k: round(100 * k / max(1, n), 2)
m = {"model": name, "starts": len(per), "decisions": n, "failed": pc(sum(bool(r.get("failed")) for r in rows)),
     "wait": pc(sum(r["wait"] for r in rows)), "talk": pc(sum(r.get("verb") == "talk" for r in rows)),
     "trade": pc(sum(r.get("verb") in TRADE for r in rows)), "starving": pc(sum(r["starving"] for r in rows)),
     "starved": sum(p["starved"] for p in per), "secs": round(time.time() - t0)}
m["bad"] = round(m["failed"] + m["wait"], 2)
json.dump(per, open(f"{base}/per-start.json", "w"))
print(json.dumps(m))
new = not os.path.exists(f"{RES}/rollouts.tsv")
with open(f"{RES}/rollouts.tsv", "a") as f:
    if new:
        f.write("\t".join(["date", *m.keys()]) + "\n")
    f.write("\t".join([time.strftime("%F %H:%M"), *map(str, m.values())]) + "\n")
