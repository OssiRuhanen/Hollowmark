"""Cheapest path-rank climb per path: python3 climb.py [human|undead]"""
import os
import json,math,sys
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)),"labour.py")).read().split('if __name__')[0])
P=json.load(open(C+"paths.json"))
species=sys.argv[1] if len(sys.argv)>1 else "human"
def ok(b): return not b.get("factions") and (not b.get("species") or species in b["species"])
def topl(b): return b.get("max_level") or 3
def lvl_cost(b,L):  # cost to go from L to L+1 (L=0 lay)
    if L==0: bag=b["cost"]
    else:
        m=(1<<min(L,20)) if b.get("plots") else L
        bag={k:(v if k in rare else v*m) for k,v in b["cost"].items()}
    return bag_h(bag)+b["work"], {k:v for k,v in bag.items() if k in rare}
for p in P:
    kinds={k:b for k,b in B.items() if b.get("path")==p and ok(b)}
    lv={k:0 for k in kinds}; rank=0; spent=0; base_built=set(); order=[]; rares={}
    unlock={}
    for step in range(400):
        best=None
        for k,b in kinds.items():
            if lv[k]>=topl(b) or b.get("path_rank",0)>rank: continue
            extra=0
            for r in b.get("requires",[]):
                if r in base_built or (r in kinds and lv[r]>0): continue
                if r in kinds: extra=math.inf; break
                rb=B[r]; extra+=bag_h(rb["cost"])+rb["work"]
            h,rr=lvl_cost(b,lv[k]); h+=extra
            if h==math.inf: continue
            # rank gained: new max(level*ranks) vs old
            rk=b.get("ranks") or 1
            gain=rk
            score=h/gain
            if best is None or score<best[0]: best=(score,k,h,gain,rr)
        if not best: break
        _,k,h,g,rr=best
        for r in kinds[k].get("requires",[]):
            if r not in kinds: base_built.add(r)
        lv[k]+=1; rank+=g; spent+=h
        for x,n in rr.items(): rares[x]=rares.get(x,0)+n
        order.append((k,lv[k],rank,round(spent)))
        for k2,b2 in kinds.items():
            pr=b2.get("path_rank",0)
            if pr and k2 not in unlock and rank>=pr: unlock[k2]=(pr,round(spent))
        if rank>=100: break
    print(f"== {p} ({species}) kinds={len(kinds)}")
    s=[]; 
    for k,l,r,sp in order[:14]: s.append(f"{k}{'' if l==1 else ' L'+str(l)}")
    print("   first 14 steps:", " > ".join(s))
    for mark in [10,20,30,45,60]:
        hit=next((o for o in order if o[2]>=mark),None)
        print(f"   rank {mark}: {'~'+str(hit[3])+'h' if hit else 'NOT REACHABLE'}", end="")
    print()
    print("   unlocks:", ", ".join(f"{k}@{v[0]}:{v[1]}h" for k,v in sorted(unlock.items(),key=lambda x:x[1])))
    locked=[k for k,b in kinds.items() if b.get("path_rank",0)>rank]
    if locked: print("   never unlocked within 100 rank:", locked)
    if rares: print("   rare finds used:", rares)
