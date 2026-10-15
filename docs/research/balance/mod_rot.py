def mod(s):
    for c in s["characters"].values():
        c["alive"] = False
    s["factions"]["ashford"]["stockpile"] = {"bread": 400, "berries": 100, "raw_meat": 100, "cooked_meat": 100, "mushrooms": 20, "fish": 10}
    s["creatures"] = []
