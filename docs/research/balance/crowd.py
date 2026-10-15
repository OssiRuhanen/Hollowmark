import json, subprocess, sys
B = "/tmp/claude-1000/balance/bin/head"
C = "/tmp/claude-1000/balance/src/head/content"
d = "/tmp/claude-1000/balance/worlds/crowd"
subprocess.run(["rm", "-rf", d])
subprocess.run([B, "--content", C, "new", d], capture_output=True, check=True)
s = json.load(open(f"{d}/state.json"))
a = s["places"]["ashford"]
kinds = ["palisade", "watchtower", "well", "oven", "forge", "storehouse", "storehouse", "house", "house", "house", "ossuary", "mill", "inn", "storehouse", "house", "storehouse", "house"]
tmpl = a["buildings"][0]
for k in kinds:
    b = dict(tmpl); b["kind"] = k; b["id"] = s["next_id"]; s["next_id"] += 1; b["faction"] = "ashford"
    a["buildings"].append(b)
a["plots"] = 40
s["factions"]["ashford"]["stockpile"] = {"stone": 999, "plank": 999, "wood": 999, "iron_ingot": 99, "iron_ore": 99, "tools": 9, "bones": 99}
s["characters"]["aldric"]["skills"]["building"] = 100.0
json.dump(s, open(f"{d}/state.json", "w"))
print("buildings at ashford:", len(a["buildings"]))
out = subprocess.run([B, "--content", C, "prompt", d, "aldric"], capture_output=True, text=True).stdout
for line in out.splitlines():
    if "start building" in line or "upgrade" in line.lower():
        print(line[:260])
