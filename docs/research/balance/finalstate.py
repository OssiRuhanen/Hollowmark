"""Final-state stats over a label's worlds: combat level, coins, coins looted."""
import json, sys, glob, math, statistics as st, re

ROOT = "/tmp/claude-1000/balance"
for label in sys.argv[1:]:
    lv, coins, looted, days = [], [], [], None
    for d in glob.glob(f"{ROOT}/worlds/{label}/*"):
        s = json.load(open(f"{d}/state.json"))
        days = s["tick"] / 24
        for c in s["characters"].values():
            if c["species"] == "human":
                lv.append(int(math.sqrt(c["skills"].get("combat", 0))))
                coins.append(c["coins"])
        n = 0
        for l in open(f"{d}/events.jsonl"):
            e = json.loads(l)
            if e["kind"] == "combat":
                m = re.search(r"takes (\d+) coins", e["text"])
                if m:
                    n += int(m.group(1))
        looted.append(n)
    print(label, f"days {days:.1f} human combat level mean {st.mean(lv):.1f} max {max(lv)}  coins/char mean {st.mean(coins):.0f}  coins looted per world {st.mean(looted):.0f} ({st.mean(looted)/days:.1f}/day)")
