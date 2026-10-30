#!/usr/bin/env python3
"""Drop teacher rows a student should not copy: a wait (ft5000 waited three times as often as its
teacher, mostly for someone to wake or something to arrive), an arg the option does not name, or an
item the prompt never mentions (made-up goods failed ft5000's buys and takes). Talk rows pass.
Usage: scripts/ft/clean.py <in.jsonl> <out.jsonl>"""
import json, re, sys
from collections import Counter


def why(r):
    d = json.loads(r["reply"])
    if "choice" not in d:
        return None
    line = re.search(rf"^{d['choice']}\. (.*)$", r["prompt"], re.M).group(1)
    if line.startswith("wait"):
        return "wait"
    args = d.get("args") or {}
    if not isinstance(args, dict):
        return "args not an object"
    m = re.search(r"\[args: (.*)\]$", line)
    named = set(re.findall(r"(?:^|, |or )([a-z_]+)", m.group(1))) if m else set()
    # The engine takes a stray extra arg; goods put where an arg's name belongs ({"wheat": 4}) fail.
    if args and named and not set(args) & named:
        return "no named arg"
    # The engine takes "iron_ingot" and "planks" for "iron ingot", "plank".
    text = r["prompt"].lower()
    for v in args.values():
        if isinstance(v, dict) and any(k != "coins" and k.lower().replace("_", " ").rstrip("s") not in text for k in v):
            return "unknown item"
    return None


out, dropped, kept = open(sys.argv[2], "w"), Counter(), 0
for l in open(sys.argv[1]):
    w = why(json.loads(l))
    if w:
        dropped[w] += 1
    else:
        out.write(l)
        kept += 1
print(f"kept {kept}, dropped {dict(dropped)}", file=sys.stderr)
