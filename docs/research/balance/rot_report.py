import json, statistics as st
r = json.load(open('/tmp/claude-1000/balance/results/R_rot.json'))
print("errors", [x["err"] for x in r["runs"] if x["err"]][:1])
for k in ['bread', 'berries', 'raw_meat', 'cooked_meat', 'mushrooms', 'fish']:
    print(k, [round(st.mean(x['snaps'][d]['food']['ashford'].get(k, 0) for x in r['runs']), 1) for d in [0, 1, 2, 4, 6, 9, 13, 19]])
