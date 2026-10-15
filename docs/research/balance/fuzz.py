"""Long single-invocation runs looking for panics: python3 fuzz.py <variant> <runs> <ticks> [needs=0|1]"""
import json, subprocess, sys, os, shutil
from multiprocessing import Pool
ROOT = "/tmp/claude-1000/balance"
variant, runs, ticks = sys.argv[1], int(sys.argv[2]), sys.argv[3]
needs = len(sys.argv) > 4 and sys.argv[4] == "needs=1"
B = f"{ROOT}/bin/{variant}"
C = f"{ROOT}/src/head/content"

def one(i):
    d = f"{ROOT}/worlds/fuzz-{variant}-{int(needs)}/{i}"
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.dirname(d), exist_ok=True)
    subprocess.run([B, "--content", C, "new", d], capture_output=True, check=True)
    if not needs:
        s = json.load(open(f"{d}/state.json"))
        s["species_needs"] = {k: False for k in s["species_needs"]}
        json.dump(s, open(f"{d}/state.json", "w"))
    r = subprocess.run([B, "--content", C, "run", d, "--brain", "scripted", "--ticks", ticks], capture_output=True, text=True)
    h = subprocess.run([B, "--content", C, "health", d], capture_output=True, text=True)
    return (i, r.returncode, r.stderr[-800:] if r.returncode else "", h.returncode, h.stderr[-400:])

with Pool(18) as p:
    res = p.map(one, range(runs))
bad = [x for x in res if x[1] or x[3]]
print("runs", len(res), "failures", len(bad))
for x in bad[:5]:
    print(x)
