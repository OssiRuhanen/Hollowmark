"""Labour hours per building (cheapest source, no travel or skill): python3 labour.py"""
import json, collections, math
import os; C=os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../content/")
B=json.load(open(C+"buildings.json")); R=json.load(open(C+"recipes.json")); I=json.load(open(C+"items.json")); W=json.load(open(C+"world.json"))
raw={}
def walk(o):
    if isinstance(o,dict):
        if "item" in o and "hours_per_unit" in o: raw[o["item"]]=min(raw.get(o["item"],99),o["hours_per_unit"])
        for v in o.values(): walk(v)
    elif isinstance(o,list):
        for v in o: walk(v)
walk(W)
for b in B.values():
    if "resource" in b: walk(b["resource"])
for k,v in {"hide":1.5,"bear_fat":4.0,"raw_meat":0.7,"fleece":1.0,"bones":1.0,"holy_water":2.0,"grave_ash":4.0}.items(): raw.setdefault(k,v)
rare={k:v["found"] for k,v in I.items() if v.get("found")}
H={k:v for k,v in raw.items()}
for k,v in I.items():
    if v.get("drawn"): H[k]=min(H.get(k,9e9),0.1)
for k in rare: H[k]=0.0   # counted separately
for it in range(60):
    ch=False
    for rid,r in R.items():
        outs=r.get("outputs",{})
        if not outs: continue
        ins=r.get("inputs",{})
        if any(i not in H for i in ins): continue
        tot=r.get("hours",1)+sum(H[i]*q for i,q in ins.items())
        for o,n in outs.items():
            if o in rare: continue
            # split cost across outputs by value
            vt=sum(I.get(x,{}).get("value",1)*m for x,m in outs.items()) or 1
            share=I.get(o,{}).get("value",1)*n/vt
            h=tot*share/n
            if h < H.get(o,9e9)-1e-9: H[o]=h; ch=True
    if not ch: break
def hrs(k): return H.get(k,math.inf)
def bag_h(bag): return sum(hrs(k)*v for k,v in bag.items() if k not in rare)
def bag_rare(bag): return {k:v for k,v in bag.items() if k in rare}
if __name__=="__main__":
    json.dump(H,open("/tmp/hrs.json","w"),indent=0)
    for bid,b in sorted(B.items(),key=lambda kv:(kv[1].get("path") or "-",bag_h(kv[1]["cost"])+kv[1]["work"])):
        mat=bag_h(b["cost"]); unk=[k for k in b["cost"] if hrs(k)==math.inf]
        rr=bag_rare(b["cost"])
        print(f"{b.get('path') or '-':7s} {bid:20s} w{b['work']:4d} mat{mat:6.0f} tot{mat+b['work']:6.0f} L{str(b.get('max_level',1)):>3s} rank{b.get('path_rank',0):3d} skill{b.get('min_skill',0):3d} req:{','.join(b.get('requires',[])) or '-'} {'RARE:'+str(rr) if rr else ''} {'UNK:'+','.join(unk) if unk else ''}")
