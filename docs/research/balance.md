# Balance study: wild creatures, building costs, spoilage

October 2026, offline only (`--brain scripted`, no model calls). About 1,900
scripted worlds, 30 to 100 days each, plus exact odds and cost tables
computed from `content/`. The scripts are in `docs/research/balance/`;
the commands are at the end.

## Caveats about the scripted brain

- It picks accept > work > build > craft > gather 80% of the time and
  otherwise walks somewhere at random. It never hunts, fights, eats on
  purpose or goes home at night. Its characters spend far more hours in the
  wilds and far fewer at home than LLM characters do.
- With needs on, its characters die of thirst and hunger: median first death
  on day 3.3, 1.5 of 7 alive on day 10. That is the same with or without
  creatures (nocreatures 3.4 / 1.5) and with or without spoilage (1.6 vs 2.0
  alive on day 10). So **most creature and building runs set
  `species_needs` to false in the scratch world's `state.json`**. All 7
  characters then live for the whole run. I did not change the scripted
  brain. A brain that eats would still have no bread chain, so it would not
  have told us more about spoilage.
- The engine uses `rand::thread_rng()`, so a run cannot be replayed from a
  seed. Every figure is a mean over 100 (or 200) independent runs.

## 1. Wild creatures

### What the valley looks like (head = 6109d92, needs off, 100 runs x 30 days)

| run | ambushes/day (valley) | lost share | wounds/char/day | wild creatures d1/d3/d10/d30 | dangerous d10/d30 | ambushes /100 char-h at quarry | at barrow | settlement attacks/day (Ashford won-lost, Vel won-lost) | coins looted/day | mean combat level d30 |
|---|---|---|---|---|---|---|---|---|---|---|
| head (AMBUSH 0.08) | 2.35 | 0.30 | 0.101 | 9.2/16.8/17.3/17.0 | 6.2/5.8 | 3.64 | 5.05 | 0.248 (123-266, 215-139) | 4.6 | 5.5 |
| AMBUSH 0.04 | 1.48 | 0.35 | 0.075 | 9.4/17.1/17.3/17.3 | 6.2/6.1 | 2.34 | 2.86 | 0.249 (140-226, 231-151) | 2.7 | 4.2 |
| AMBUSH 0.02 | 0.80 | 0.41 | 0.046 | 9.6/17.4/17.7/17.7 | 6.7/6.5 | 1.24 | 1.49 | 0.249 (114-262, 215-157) | 1.3 | 2.9 |
| LAIR 0.3 | 1.05 | 0.41 | 0.061 | 5.4/14.8/15.4/15.3 | 3.8/3.6 | 1.53 | 2.54 | 0.244 (122-250, 219-142) | 1.8 | 3.4 |
| LAIR 0.3 + AMBUSH 0.04 | 0.79 | 0.43 | 0.049 | 5.5/15.0/15.8/15.8 | 4.2/4.2 | 1.24 | 1.66 | 0.238 (92-259, 202-161) | 1.3 | 2.9 |
| **committed** (LAIR 0.3, loot fix) | 1.06 | 0.42 | 0.063 | 5.6/15.0/15.6/15.4 | 3.9/3.7 | 1.66 | 2.53 | 0.241 (105-269, 195-153) | 1.8 | 3.4 |

The valley holds 7 characters in these runs. "Lost share" is the share of
ambushes the character loses, taking 12-19 damage (never below 10 health).
"Coins looted" counts only coins taken in ambushes.

**Population.** The valley fills to its cap (about 17 wild creatures) by
day 3 and stays there for good. Nothing thins it except characters. In w1 on
day 99 (read only) there were 17 wild creatures as well.

**Lairs never clear (fixed).** Quarry, crossroads, lake, coast and barrow
places only have dangerous kinds in their `haunts`. Under the old spawn rule
a new beast moved in every dawn the place had none. Share of days with a
dangerous beast present at head: quarry 75%, crossroads 81%, barrow 83%,
Mirelake 74%, Saltmere and Gullcliff 100%. Killing the quarry's bandit
bought peace for one night only. It also paid 6 coins a day, every day: in
w1, Grist farmed 26 coins from quarry and barrow beasts in four days. After
100 days a scripted character has combat level 10 (strength 29) and 170
coins, against 14 coins without creatures. With `LAIR = 0.3` the quarry
holds a beast 33% of days, the barrow 42% and Mirelake 31%. Ambushes and
looted coins both fall by about 60%, and clearing a lair now matters for
about three days.

**Ambush danger per place.** A lone, untrained character (strength 9) who is
ambushed loses to a wolf 43% of the time, a bandit 57%, a drowned one 62%, a
bear 70% and a wight 74%. A second faction member at the place almost always
wins. In the scripted runs bands of 2 lost 31 of 891 ambushes. At head, a
gatherer at the quarry was ambushed 3.6 times per 100 hours present. That
costs about 0.5 health an hour against 0.5 an hour of regeneration while
awake. **No place becomes unusable.** Beasts never take anyone below 10
health and ambushes do not interrupt the gathering. In practice a wound only
weakens the victim against hunger and other characters.

**Settlement raids.** Packs set off on 25% of days (measured: 0.248/day)
and always arrive at 03:00, because every lair is at most 3 hours from a
home. "Packs" are always **one beast**: a place holds at most one dangerous
creature and a pack leaves from a single lair. Chance that a settlement
loses to one beast (exact, from d20 vs d20):

| defence at home | wolf | bear | bandit | drowned | wight |
|---|---|---|---|---|---|
| nobody, no wall | 80% | 95% | 89% | 91% | 96% |
| nobody, palisade | 30% | 57% | 43% | 48% | 62% |
| 1 person (str 9) | 43% | 70% | 57% | 62% | 74% |
| 2 people | 11% | 30% | 20% | 23% | 34% |
| 3 people | 0% | 5% | 2% | 2% | 7% |

Scripted outcomes by number of defenders at home (head):

| defenders at home | Ashford won-lost | Vel won-lost |
|---|---|---|
| 0 | 31-231 | 108-133 |
| 1 | 69-35 | 93-5 |
| 2 | 22-0 | 14-1 |

The scripted Ashford loses 68% of raids only because its people are rarely
home at 03:00. A live settlement with three or more people at home loses
almost never: w1's Ashford has 11 people. A lost raid costs at most 4 food,
with 15 damage to one defender. So for a populated settlement a beast raid
is flavour plus 2 combat practice for each defender, and the midnight
warning ("they will be there in about 3 hours") arrives while everyone is
asleep.

### Recommendations (creatures)

- **LAIR = 0.3 (committed).** A beast moves into a place that has none on
  30% of dawns. This is the one change that makes killing a beast matter,
  and it cuts the coin faucet. Keep AMBUSH at 0.08: with LAIR it gives 1.06
  ambushes a day for 7 characters who roam a lot, which leaves room for
  characters to choose fights.
- Keep WILD_PER_PLACE 3 and the 10-health floor.
- Not committed (design calls): if raids should threaten real towns, let a
  pack gather every dangerous beast within reach of the target (2-4 beasts,
  strength 25-50), not one lair's single beast. Also launch packs at dawn,
  not at midnight, so the warning can be acted on; the watchtower's note
  promises that it "sees raiders coming".
- Consider halving the coin loot (bandit 6, wight 8, drowned 4). Even with
  LAIR, beasts add about 1.8 coins a day in ambushes alone.

## 2. Buildings

Labour per building, counting gathering, sawing, smelting and building
work. Novice: skill 0 and no tools. Skilled: level 3 in the craft, with
tools (gathering x2.4, crafting x1.6, building x1.6). Travel is not
counted.

| building | work h | cost (empty place) | novice h | skilled h | cost at 10 buildings | cost at 15 | cost at 19 | skilled h at 19 | iron ore at 19 |
|---|---|---|---|---|---|---|---|---|---|
| hearth | 9 | 6 stone, 4 wood | 16 | 8 | 12 stone, 8 wood | 15 stone, 10 wood | 17 stone, 12 wood | 13 | 0 |
| well | 18 | 12 stone | 27 | 15 | 24 stone | 30 stone | 35 stone | 22 | 0 |
| house | 36 | 16 plank, 8 stone | 66 | 38 | 32 plank, 16 stone | 40 plank, 20 stone | 46 plank, 23 stone | 68 | 0 |
| palisade | 30 | 24 plank | 66 | 39 | 48 plank | 60 plank | 70 plank | 77 | 0 |
| oven | 18 | 12 stone, 4 wood | 29 | 16 | 24 stone, 8 wood | 30 stone, 10 wood | 35 stone, 12 wood | 25 | 0 |
| forge | 24 | 16 stone, 8 wood, 4 iron_ore | 46 | 24 | 32 stone, 16 wood, 8 iron_ore | 40 stone, 20 wood, 10 iron_ore | 46 stone, 23 wood, 12 iron_ore | 42 | 12 |
| storehouse | 18 | 12 plank, 4 stone | 39 | 22 | 24 plank, 8 stone | 30 plank, 10 stone | 35 plank, 12 stone | 44 | 0 |
| stone_pit | 24 | 16 plank, 1 tools | 58 | 34 | 32 plank, 2 tools | 40 plank, 2 tools | 46 plank, 3 tools | 69 | 6 |
| coppice | 18 | 8 plank, 1 tools | 40 | 23 | 16 plank, 2 tools | 20 plank, 2 tools | 23 plank, 3 tools | 46 | 6 |
| farm | 24 | 8 plank, 1 tools | 46 | 27 | 16 plank, 2 tools | 20 plank, 2 tools | 23 plank, 3 tools | 50 | 6 |
| ossuary | 24 | 20 stone, 8 bones | 47 | 25 | 40 stone, 16 bones | 50 stone, 20 bones | 58 stone, 23 bones | 43 | 0 |
| mill | 30 | 12 plank, 8 stone | 54 | 31 | 24 plank, 16 stone | 30 plank, 20 stone | 35 plank, 23 stone | 55 | 0 |
| watchtower | 42 | 24 stone, 12 plank | 78 | 44 | 48 stone, 24 plank | 60 stone, 30 plank | 70 stone, 35 plank | 77 | 0 |
| inn | 60 | 32 plank, 20 stone | 123 | 70 | 64 plank, 40 stone | 80 plank, 50 stone | 93 plank, 58 stone | 133 | 0 |
| stone_wall | 90 | 80 stone, 20 plank, 4 iron_ingot | 201 | 108 | 160 stone, 40 plank, 8 iron_ingot | 200 stone, 50 plank, 10 iron_ingot | 232 stone, 58 plank, 12 iron_ingot | 208 | 24 |
| keep | 120 | 100 stone, 40 plank, 12 iron_ingot | 318 | 171 | 200 stone, 80 plank, 24 iron_ingot | 250 stone, 100 plank, 30 iron_ingot | 290 stone, 116 plank, 35 iron_ingot | 353 | 70 |

Before 8e3ed8f the same table read: house 27 novice h / 15 skilled, inn
52 / 29, keep 139 / 73. Costs are now about 2.4x in labour; the work alone
is 3x.

**A character's day is 16 waking hours.** A fresh builder alone needs 8
three-hour shifts (24 h, 1.5 days) to put 36 work into a house. The
building skill grows from 1.0x to 1.8x along the way. A level-6 builder
(2.2x) needs 16 h. The work is no longer the bottleneck, the materials are:
16 planks are 24 novice hours. A house therefore costs one novice about 4
days, or one skilled character about 2.4 days. A village of 6 skilled people
puts one up in under half a day.

**Scripted runs (needs off, 100 runs x 30 days):**

| | buildings finished | house: median days from foundation to finished (p90) | palisade | well |
|---|---|---|---|---|
| before 8e3ed8f | 36.6 per world | 0.38 (1.12) | 0.29 (0.92) | 0.19 (0.58) |
| head | 23.5 per world | 1.12 (3.25) | 0.92 (2.33) | 0.71 (1.96) |

Scripted characters work on any site they stand at, so these times come
from several workers at once. 0.3 sites per world were left open at
day 100, with no stuck construction.

**Crowded places (15-20 buildings).** `crowd.py` builds Ashford with 19
buildings, and the prompt confirms the table: a new house costs 46 plank
and 23 stone, an inn 93 plank and 58 stone, a stone wall 232 stone,
58 plank and 12 iron ingots, a farm 23 plank and **3 iron tools**. Nothing
is strictly unbuildable, but:

- **The keep is iron-gated.** At 20 buildings it costs 300 stone, 120 plank
  and 36 iron ingots, which is 72 iron ore. The valley's ore grows back at
  4 a day (Grey Quarry 2, Gullcliff 2), and no building renews it. That is
  18 days of every scrap of iron in the valley, before tools and swords. The
  stone wall, at about 14 buildings, its earliest realistic point, needs 10
  ingots, or 5 days of the valley's iron.
- The stockpile must hold the whole cost at once, unless builders carry part
  of it. A keep at 20 buildings is about 460 items: base 60 plus two
  level-1 storehouses.
- Upgrades ignore crowding (base x level), so at 19 buildings upgrading a
  house is about 3x cheaper than building a new one for the same +2 beds.
  This works as intended: w1's Ashford already plans only upgrades.
- Rounding with COST_GROWTH turns 1 tool into 2 at 15+ buildings and 3 at
  25+. Each tool is about 10 novice hours of iron work.
- A stone wall replaces the palisade and resets defence. A level-3 palisade
  (defence 12) becomes a level-1 wall (defence 10), and the palisade's
  upgrades are lost. w1's Greenwood has a level-3 palisade.

### Recommendations (buildings)

- Keep the doubled costs, the tripled work and COST_GROWTH 0.1. Early
  buildings now take a day or more of real effort, and crowded towns are
  pushed to upgrades as intended. If crowded towns stall in play, COST_GROWTH
  0.05 gives these costs at 19 buildings: house 31 plank and 16 stone, inn
  62 plank and 39 stone, keep 195 stone, 78 plank and 23 ingots.
- Leave tools (and maybe iron ingots) out of the growth factor, or halve the
  keep's ingots to 6 (36 ore at 20 buildings, about 9 days of valley iron).
  Otherwise the keep is a three-week iron hoard that one faction can deny
  every other by mining both seams.

## 3. Food spoilage

Measured decay of a stockpile with nobody eating (50 runs). This matches
`stock x (1 - rate)^days` exactly, with no rounding bias:

| item (rate/day) | start | day 1 | 2 | 3 | 5 | 7 | 10 | 14 | 20 | half-life |
|---|---|---|---|---|---|---|---|---|---|---|
| bread (0.10) | 400 | 360 | 324 | 292 | 236 | 191 | 140 | 92 | 48 | 6.6 d |
| berries (0.15) | 100 | 84 | 71 | 60 | 42 | 29 | 17 | 7.5 | 1.4 | 4.3 d |
| raw meat (0.20) | 100 | 80 | 64 | 51 | 33 | 21 | 11 | 4.3 | 1.1 | 3.1 d |

Cooked meat (0.10), mushrooms (0.15) and fish (0.20) follow the same curves.

A person eats about 48 hunger a day: 1.4 loaves, 1.2 cooked meat or 4.8
berries. Bread costs about 1.9 novice hours a loaf (wheat, grinding,
baking), or about 0.8 skilled hours with a mill.

- **For survival, spoilage is mild.** A buffer of D days costs `rate x D`
  extra production: bread 30% for a 3-day buffer, 50% for 5 days. A
  traveller carrying 2 loaves loses one 20% of days.
- **As a brake on hoarding it is soft, and invisible.** w1's Ashford holds
  349 bread on day 99. That rots about 35 loaves a day, about 2.5 times what
  the village eats, so the bakers spend half their output feeding the rot.
  The rate does not stop the behaviour, it only wastes the labour. The day
  view says "10-20% rots" in the rules text, but no stockpile line shows the
  loss.
- Flour, wheat and water never rot, so "store grain, bake on demand" is the
  sensible strategy and the game permits it.

### Recommendation (spoilage)

Keep the rates. If hoarding remains a problem, show the loss where the
stockpile is listed (for example "349 bread (about 35 rot a day)"), and
drop a less useful line from the view to make room. Raising the rate would
only waste more labour.

## 4. Bugs and oddities found

1. **Fixed: beast loot went to the ground, and nothing can pick up from the
   ground.** The engine has no take-from-ground action. On w1 day 95
   (tick 2259) a wight was slain at the Crossroads and its 4 bones and
   8 coins still lie there. Reproduce at 6109d92: run
   `fuzz.py head 60 2400` and look at `places.*.ground` in each
   `state.json`. On average 64 coins and 17 bones pile up at the
   Necropolis, and 29 coins at Ashford, by day 100. The loot now goes to the
   defenders' stockpile, and coins to the treasury; `check_loot.py` shows
   the ground staying empty.
2. **Open: the ground is a sink in general.** A dead character's belongings,
   a destroyed minion's load and demolition refunds left elsewhere all "lie
   on the ground" for good. The view shows them, but no option takes them.
   Either add a small "pick up" verb or stop showing them.
3. Packs are always one beast (see 1). Beasts that win a raid are deleted,
   although the text says they "slink back to the wilds". The lair refills
   on a later dawn anyway.
4. Every raid arrives at 03:00, so the warning reaches people who are
   asleep.
5. "A bandit wounds X" is logged even when X is already at the 10-health
   floor and takes no damage.
6. Nothing crashed. 60 runs x 100 days (needs off), 60 x 50 days (needs on,
   everyone dies) and about 1,800 day-by-day runs had no panic, no non-zero
   exit and no failing `health`.

## Commands

Scratch worlds and binaries live under `/tmp/claude-1000/balance/`.
Variants are built from `git archive` trees there, never from `worlds/w1`,
which was only read.

```sh
# trees: head, the code before wild creatures (c44f5ec~1), before the cost change (8e3ed8f~1)
git archive -o /tmp/claude-1000/balance/src/head.tar HEAD          # likewise c44f5ec~1, 8e3ed8f~1; tar -x into src/<name>
python3 docs/research/balance/build.py head nocreatures oldbuild   # touches sources, builds into bin/<name>
python3 docs/research/balance/variant.py amb04 "const AMBUSH: f64 = 0.08=>const AMBUSH: f64 = 0.04"
python3 docs/research/balance/variant.py amb02 "const AMBUSH: f64 = 0.08=>const AMBUSH: f64 = 0.02"
python3 docs/research/balance/variant.py lair "!(fierce && d.aggressive)).map=>!(d.aggressive && (fierce || !lair))).map" \
    "let kind = &world.places[pid].kind;=>let kind = &world.places[pid].kind; let lair = rng.gen_bool(0.3);"
python3 docs/research/balance/build.py amb04 amb02 lair lair_amb04

H=docs/research/balance/harness.py; HC=content=/tmp/claude-1000/balance/src/head/content
python3 $H head A_head_noneeds 100 30
python3 $H head A_head_needs 100 12 needs=1
python3 $H nocreatures A_nocr_needs 100 12 needs=1
python3 $H nocreatures A_nocr_noneeds 100 30
python3 $H oldbuild B_oldbuild_noneeds 100 30
python3 $H amb04 C_amb04 100 30 $HC        # likewise amb02, lair, lair_amb04
python3 $H final E_final 100 30 content=content   # bin/final = this branch
python3 $H head D_needs_spoil 200 10 needs=1
python3 $H head D_needs_nospoil 200 10 needs=1 content=/tmp/claude-1000/balance/content_nospoil  # items.json without "spoils"
python3 $H head R_rot 50 20 mod=docs/research/balance/mod_rot.py && python3 docs/research/balance/rot_report.py

python3 docs/research/balance/table.py A_head_noneeds C_amb04 C_amb02 C_lair C_lair_amb04 E_final
python3 docs/research/balance/raids.py A_head_noneeds E_final
python3 docs/research/balance/builds.py A_head_noneeds B_oldbuild_noneeds
python3 docs/research/balance/costs.py content            # and with growth 0.05: costs.py content 0.05
python3 docs/research/balance/odds.py
python3 docs/research/balance/crowd.py
python3 docs/research/balance/fuzz.py head 60 2400 && python3 docs/research/balance/fuzz.py head 60 1200 needs=1
```

One 30-day day-by-day batch of 100 worlds takes about 6 seconds on 18
cores.
