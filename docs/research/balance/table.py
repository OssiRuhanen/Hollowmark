"""One markdown row per label for the creature comparison."""
import sys, os, json, subprocess, re
S = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, S)
from analyze import summarise
print("| run | ambushes/day (valley) | lost share | wounds/char/day | wild d1/d3/d10/d30 | dangerous d10/d30 | quarry ambush /100 char-h | barrow | settlement attacks/day (A won-lost, V won-lost) | coins looted/day | combat lvl d30 |")
print("|---|---|---|---|---|---|---|---|---|---|---|")
for label in sys.argv[1:]:
    o = summarise(label)
    fs = subprocess.run(["python3", f"{S}/finalstate.py", label], capture_output=True, text=True).stdout
    lvl = re.search(r"combat level mean ([\d.]+)", fs).group(1)
    coins = re.search(r"\(([\d.]+)/day\)", fs).group(1)
    sa = o["settlement_attacks"]
    a = sa.get("ashford", {"won": 0, "lost": 0}); v = sa.get("necropolis", {"won": 0, "lost": 0})
    per = sum(x["per_day"] for x in sa.values())
    w = o["wild_by_day"]; dd = o["danger_by_day"]; ap = o["ambush_per_100_char_hours"]
    print(f"| {label} | {o['ambush_per_day']:.2f} | {o['ambush_lost_share']:.2f} | {o['wounds_per_day']/7:.3f} | {w.get(1)}/{w.get(3)}/{w.get(10)}/{w.get(30)} | {dd.get(10)}/{dd.get(30)} | {ap.get('quarry', 0)} | {ap.get('barrow', 0)} | {per:.3f} ({a['won']}-{a['lost']}, {v['won']}-{v['lost']}) | {coins} | {lvl} |")
