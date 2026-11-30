"""Resource inventory: where each raw item comes from and what uses it. python3 resources.py"""
import json, collections, os
C = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../content/")
W=json.load(open(C+'world.json'));B=json.load(open(C+'buildings.json'));R=json.load(open(C+'recipes.json'));I=json.load(open(C+'items.json'));CR=json.load(open(C+'creatures.json'))
src=collections.defaultdict(list); regen=collections.defaultdict(float)
for p in W['places'].values():
    for r in p.get('resources',[]):
        src[r['item']].append(p['name']); regen[r['item']]+=r['regen_per_day']
bsrc=collections.defaultdict(list)
for bid,b in B.items():
    if 'resource' in b: bsrc[b['resource']['item']].append(bid)
loot=collections.defaultdict(list)
for cid,c in CR.items():
    for k in list(c.get('loot',{}))+list(c.get('drops',{})): loot[k].append(cid)
found={k:v['found'] for k,v in I.items() if v.get('found')}
use_r=collections.Counter(); use_b=collections.Counter(); use_bq=collections.Counter()
for r in R.values():
    for i in r.get('inputs',{}): use_r[i]+=1
for b in B.values():
    for i,q in b['cost'].items(): use_b[i]+=1; use_bq[i]+=q
print("item | places | regen/d | buildings | creatures | found | recipes | building costs (n, qty)")
for k in sorted(set(src)|set(bsrc)|set(loot)|set(found), key=lambda k:-len(src.get(k,[]))):
    f=found.get(k); fs=f"{f['chance']} with {','.join(f['with'])} skill {f.get('min_skill')}" if f else ""
    print(f"{k} | {len(src.get(k,[]))} | {regen[k]:.1f} | {','.join(bsrc.get(k,[]))} | {','.join(loot.get(k,[]))[:50]} | {fs} | {use_r[k]} | {use_b[k]} ({use_bq[k]})")
