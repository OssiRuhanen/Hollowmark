"""Summarise a harness result: python3 analyze.py <label> [<label> ...]"""
import json, sys, collections, statistics as st

ROOT = "/tmp/claude-1000/balance"
DANGEROUS = {"wolf", "bear", "bandit", "drowned", "wight"}
HOMES = {"ashford", "necropolis"}


def presence(events, snaps0_places, end_tick):
    """character-hours (not travelling) per place, from arrive/depart events."""
    where = dict(snaps0_places)  # char -> (place, since)
    since = {c: 6 for c in where}
    hours = collections.Counter()
    for e in events:
        if e["kind"] not in ("arrive", "depart") or not e.get("actors"):
            continue
        c = e["actors"][0]
        if e["kind"] == "depart":
            if where.get(c):
                hours[where[c]] += e["tick"] - since[c]
            where[c] = None
        else:
            where[c] = e["place"]
            since[c] = e["tick"]
    for c, p in where.items():
        if p:
            hours[p] += end_tick - since[c]
    return hours


def summarise(label):
    r = json.load(open(f"{ROOT}/results/{label}.json"))
    runs = r["runs"]
    days = r["days"]
    out = {"label": label, "runs": len(runs), "days": days, "errors": sum(1 for x in runs if x["err"])}
    amb_win = amb_lose = 0
    att_win = collections.Counter(); att_lose = collections.Counter(); launched = 0
    amb_place = collections.Counter()
    char_hours = collections.Counter()
    first_death = []
    deaths_by = collections.Counter()
    wild_by_day = collections.defaultdict(list)
    danger_by_day = collections.defaultdict(list)
    place_danger_days = collections.Counter()
    place_days = 0
    low_hp = []
    built = collections.Counter()
    food_lost = 0
    alive_by_day = collections.defaultdict(list)
    for x in runs:
        ev = x["events"]
        for e in ev:
            t = e.get("text", "")
            if e["kind"] == "combat" and "Beasts from the wilds" in t:
                fac = e["place"]
                if " fall on " in t:
                    att_win[fac] += 1
                else:
                    att_lose[fac] += 1
                    import re
                    m = re.search(r"carry off (.*) and slink", t)
                    if m and m.group(1) != "nothing":
                        food_lost += sum(int(n) for n in re.findall(r"(\d+) ", m.group(1)))
            elif e["kind"] == "combat" and " falls on " in t:
                amb_win += 1; amb_place[e["place"]] += 1
            elif e["kind"] == "combat" and " wounds " in t:
                amb_lose += 1; amb_place[e["place"]] += 1
            elif e["kind"] == "beasts":
                launched += 1
            elif e["kind"] == "death":
                by = t.split("killed by ")[1].split(".")[0]
                deaths_by[by] += 1
            elif e["kind"] == "built":
                built[e["data"]["building"] if e.get("data") else "?"] += 1
        d = [e["tick"] for e in ev if e["kind"] == "death"]
        first_death.append(min(d) / 24 if d else None)
        start_places = {"edda": "ashford", "brann": "ashford", "wren": "ashford", "aldric": "ashford", "mordekai": "necropolis", "ysolde": "necropolis", "grist": "necropolis"}
        if x["snaps"]:
            char_hours += presence(ev, start_places, x["snaps"][-1]["tick"])
        for k, s in enumerate(x["snaps"]):
            wild_by_day[k + 1].append(len(s["wild"]))
            danger_by_day[k + 1].append(sum(1 for w in s["wild"] if w[0] in DANGEROUS))
            alive_by_day[k + 1].append(s["alive"])
            low_hp.append(sum(1 for h in s["hp"].values() if h <= 10.0))
            places = {w[1] for w in s["wild"] if w[0] in DANGEROUS and not w[2]}
            for p in places:
                place_danger_days[p] += 1
            place_days += 1
    cd = len(runs) * days
    out["ambush_per_day"] = (amb_win + amb_lose) / cd
    out["ambush_lost_share"] = amb_lose / max(1, amb_win + amb_lose)
    out["wounds_per_day"] = amb_lose / cd
    out["raids_launched_per_day"] = launched / cd
    out["settlement_attacks"] = {f: {"won": att_win[f], "lost": att_lose[f], "per_day": (att_win[f] + att_lose[f]) / cd} for f in set(att_win) | set(att_lose)}
    out["food_lost_per_day"] = food_lost / cd
    out["wild_by_day"] = {d: round(st.mean(v), 1) for d, v in wild_by_day.items() if d in (1, 2, 3, 5, 10, 20, 30)}
    out["danger_by_day"] = {d: round(st.mean(v), 1) for d, v in danger_by_day.items() if d in (1, 2, 3, 5, 10, 20, 30)}
    out["alive_by_day"] = {d: round(st.mean(v), 2) for d, v in alive_by_day.items() if d in (1, 2, 3, 4, 5, 6, 8, 10, 12, 20, 30)}
    out["place_danger_share"] = {p: round(n / (len(runs) * days), 2) for p, n in place_danger_days.most_common()}
    out["ambush_per_100_char_hours"] = {p: round(100 * amb_place[p] / char_hours[p], 2) for p in amb_place if char_hours[p]}
    out["char_hours"] = dict(char_hours.most_common())
    fd = [f for f in first_death if f is not None]
    out["first_death_day_median"] = st.median(fd) if fd else None
    out["runs_with_death"] = len(fd)
    out["deaths_by"] = dict(deaths_by)
    out["chars_at_hp10_per_snapshot"] = round(st.mean(low_hp), 3) if low_hp else None
    out["built_per_run"] = {k: round(v / len(runs), 2) for k, v in built.most_common()}
    return out


if __name__ == "__main__":
    for label in sys.argv[1:]:
        o = summarise(label)
        print(json.dumps(o))
