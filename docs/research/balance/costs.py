"""Labour cost of every building at a place with N buildings already standing.
python3 costs.py <content-dir> [growth]"""
import json, sys

c = sys.argv[1]
growth = float(sys.argv[2]) if len(sys.argv) > 2 else 0.1
B = json.load(open(f"{c}/buildings.json"))
# hours per unit of each material, novice (skill 0, no tools) / skilled (level 3 gather and craft, tools)
G0, G1 = 1.0, 1.6 * 1.5   # gather multipliers
C0, C1 = 1.0, 1.6         # craft multipliers
raw = {"wood": 0.5, "stone": 0.75, "iron_ore": 1.5, "bones": 1.0}
def hours(item, g, cm):
    if item in raw:
        return raw[item] / g
    if item == "plank":
        return hours("wood", g, cm) + 1.0 / cm
    if item == "iron_ingot":
        return 2 * hours("iron_ore", g, cm) + 0.5 * hours("wood", g, cm) + 2.0 / cm
    if item == "tools":
        return hours("iron_ingot", g, cm) + hours("plank", g, cm) + 3.0 / cm
    raise KeyError(item)

def cost(d, n):
    m = 1.0 + growth * n
    return {k: max(1, round(v * m)) for k, v in d["cost"].items()}

print(f"growth {growth}")
print("| building | work h | cost at 0 | novice h (mat+work) | skilled h | cost at 10 | cost at 15 | cost at 19 | skilled h at 19 | iron ore at 19 |")
print("|---|---|---|---|---|---|---|---|---|---|")
for bid, d in B.items():
    def tot(n, g, cm, speed):
        cs = cost(d, n)
        return sum(hours(k, g, cm) * v for k, v in cs.items()) + d["work"] / speed
    def bag(n):
        return ", ".join(f"{v} {k}" for k, v in cost(d, n).items())
    ore = 0
    for k, v in cost(d, 19).items():
        ore += v * {"iron_ore": 1, "iron_ingot": 2, "tools": 2}.get(k, 0)
    print(f"| {bid} | {d['work']} | {bag(0)} | {tot(0, G0, C0, 1.0):.0f} | {tot(0, G1, C1, 1.6):.0f} | {bag(10)} | {bag(15)} | {bag(19)} | {tot(19, G1, C1, 1.6):.0f} | {ore} |")
