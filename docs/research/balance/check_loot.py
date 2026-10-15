import json, subprocess
B = "/home/ossi/projects/hollowmark/.claude/worktrees/agent-a77a7c008a1413298/target/release/hollowmark"
C = "/home/ossi/projects/hollowmark/.claude/worktrees/agent-a77a7c008a1413298/content"
found = 0
for i in range(20):
    d = f"/tmp/claude-1000/balance/worlds/loot/{i}"
    subprocess.run(["rm", "-rf", d])
    subprocess.run([B, "--content", C, "new", d], capture_output=True, check=True)
    s = json.load(open(f"{d}/state.json")); s["species_needs"] = {k: False for k in s["species_needs"]}; json.dump(s, open(f"{d}/state.json", "w"))
    subprocess.run([B, "--content", C, "run", d, "--brain", "scripted", "--ticks", "480"], capture_output=True, check=True)
    for l in open(f"{d}/events.jsonl"):
        e = json.loads(l)
        if "leaving" in e["text"]:
            found += 1
            if found <= 3:
                print(e["text"])
    s = json.load(open(f"{d}/state.json"))
    g = {p: v["ground"] for p, v in s["places"].items() if v["ground"]}
    if g:
        print("ground", g)
print("defended raids", found)
