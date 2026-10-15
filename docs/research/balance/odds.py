"""Exact chance a settlement loses to one beast: defenders + d20 vs beast + d20 (defenders win ties)."""
beasts = {"wolf": 8, "bear": 14, "bandit": 11, "drowned": 12, "wight": 15}
def p_lose(ours, theirs):
    n = 0
    for a in range(1, 21):
        for b in range(1, 21):
            n += ours + a < theirs + b
    return n / 400
print("| defence | " + " | ".join(beasts) + " |")
print("|---|" + "---|" * len(beasts))
for label, ours in [("nobody home, no wall", 0), ("nobody home, palisade (4x3)", 12), ("1 person (str 9)", 9), ("2 people", 18), ("3 people", 27), ("1 person + palisade", 21)]:
    print(f"| {label} | " + " | ".join(f"{p_lose(ours, s):.0%}" for s in beasts.values()) + " |")
print()
print("lone character (str 9) ambushed, chance to lose:", {k: f"{p_lose(9, s):.0%}" for k, s in beasts.items()})
print("combat level 5 (str 19):", {k: f"{p_lose(19, s):.0%}" for k, s in beasts.items()})
