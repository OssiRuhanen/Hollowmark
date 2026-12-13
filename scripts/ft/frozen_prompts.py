"""Render and judge on frozen world snapshots with the same engine."""
import json, os, subprocess
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
RES = f"{ROOT}/worlds/lab/ft/research"


def render_prompts(asks):
    """Refresh each menu once. A week of changes moved 19 of 36 menus, making refusals
    read 16% instead of 10% when judged with the old prompts (Nov 5 2026)."""
    whos = defaultdict(set)
    for x in asks:
        whos[x["dir"]].add(x["who"])
    fresh = {}
    for d, ids in whos.items():
        inp = "".join(json.dumps({"who": w}) + "\n" for w in sorted(ids))
        out = subprocess.run([f"{ROOT}/target/release/hollowmark", "judge", d, "--render"], input=inp, capture_output=True, text=True, check=True).stdout
        for line in out.splitlines():
            r = json.loads(line)
            fresh[d, r["who"]] = r["prompt"]
    for x in asks:
        x["prompt"] = fresh[x["dir"], x["who"]]


def judge(d, rows):
    """rows: [(who, reply)] judged on the frozen world d -> [{verb, wait, failed}]"""
    inp = "".join(json.dumps({"who": w, "reply": r}) + "\n" for w, r in rows)
    out = subprocess.run([f"{ROOT}/target/release/hollowmark", "judge", d], input=inp, capture_output=True, text=True, check=True).stdout
    return [json.loads(l) for l in out.splitlines()]
