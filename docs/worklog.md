# Worklog

Night of 2026-10-14/15. Built from scratch following `docs/decisions.md`.

## Done

- Rust engine (~3.3k lines): content as data, world state, 18 generic verbs,
  durations, validation at the edge, events archive, atomic state save.
- Character mind: compact day view with concrete options and goal hints,
  night reflection (memories, relations, knowledge, lessons, goals with
  targets, plan), morning planning for new characters, conversations inside
  one tick (parallel), retry once on a failed action with the reason.
- Social engine objects: offers, trades, debts with due dates, reputation,
  notices, faction goals by governance (council vs despot), raids, combat,
  permanent death.
- Skeleton minions with standing orders (gather, guard, raid).
- Hermes brain (Luna day, Astra night) and an offline scripted brain.
- Health report per session (decision mix, failures, travel bounces, key
  events, characters, economy, codebase size).
- Web viewer: map with moving tokens, people with thoughts, chronicle with
  filters, settlements, reports. `hollowmark serve`.

## Sessions run

(see below, newest last)

### World w1, session 1 (Day 1, 17 ticks)
- 60 decisions, 0 failed, 87% productive, 0 travel bounces (old world: 7% effective).
- Night reflections were rich: honest self-criticism, trust per person, concrete plans.
- Bugs found and fixed: minion orders overwrote the same skeleton; place names
  instead of ids; conversations ran sequentially (92 s/tick -> ~25 s);
  characters asked for "controls" inside conversations.

### World w1, session 2 (Days 2-3, 47 ticks)
- 133 decisions, 3% failed, 85% productive.
- First buildings: an ossuary (Grist + Mordekai), a bread oven (Brann);
  Ysolde raised a skeleton; Aldric and Wren baked bread; coins paid for stone.
- Problems seen and fixed: a second oven started right after the first
  (hint now says "already built"); talk was ~1/3 of decisions (cap of three
  conversations started per day); "bone" vs "bones"; Vel characters drifted
  into bureaucratic verifying ("witnessed counts") - system prompts now say
  the view is accurate; Old Barrow ran out of bones - added Ashford's
  churchyard as a contested bone source; hungry people at home now eat from
  the stockpile.

### World w1, session 3 (Days 4-5, 48 ticks)
- 141 decisions, 9% failed, 81% productive; gather 43, craft 18, give 14, talk 19.
- Aldric built a well at Ashford; Mordekai raised 2 skeletons (Vel has 5 minions).
- Problems: Lord Mordekai reached hunger 100 (Vel has no food chain; 51 stone
  in the stockpile but no bread); failures "you don't have..." x5 and
  "X is not here" x3; Ysolde wandered to Ashford carrying bones.
- Note: the session ended at 01:07 but the overnight waiter hung (its pgrep
  matched its own command line), so no work happened 01:07-08:07.

### World w1, session 4 (Days 6-7, 48 ticks)
- After the hunger fix: 132 decisions, 5% failed, 82% productive, 64% changed
  the physical world (crafted 29, gathered 36).
- Mordekai survived (health 63, eating raw meat and berries); Vel built a
  hearth and stocks 50 fish; Ysolde raised a skeleton and visits Ashford to
  learn salve-making; Ashford stockpile has 18 bread.
- Problem: Aldric gathered wood for two days "until I have twelve" while
  carrying 42. The build hint now says when you carry the full cost: stop
  gathering, go home and build.
- Session 5: the Grey Wardens (examples/group.json) joined w1 at the
  Crossroads; a fresh world w2 runs in parallel to test a clean start.

### World w1, session 5 (Days 8-9, 48 ticks, Grey Wardens joined)
- 187 decisions, 3% failed, 81% productive. Built: well, palisade, two forges
  (Vel and Ashford). Ysolde (Vel) finished Ashford's well - cross-faction help.
  Ysolde used "invent" twice (a herb-table lesson with Edda).
- Newcomers settled in: Tobias gathers for an inn, Hesk sells salves.
- Problem: Vel's skeletons emptied the valley (74 fish, Greenwood wood and
  meat depleted). Minions now stop gathering when the stockpile holds 30.
- Problem: two people started the same building in the same hour (w2: two
  ossuaries, two ovens). A second build now joins the existing site.

### World w2, session 1 (fresh, Days 1-2, 40 ticks)
- 102 decisions, 4% failed, 81% productive, 64% world-changing. By Day 2:
  palisade, oven and ossuary finished, a skeleton raised.

### World w1, session 6 (Days 10-11) and w2, session 2 (Days 3-4)
- w1: 194 decisions, 9% failed, 81% productive. Built: storehouse (Ashford),
  two more ossuaries and a palisade (Vel), Tobias's house at the Crossroads.
  Ashford stockpile holds 47 bread. Vel's skeletons emptied Ashford's
  churchyard of bones (no one in Ashford reacted).
- w2: 119 decisions, 6% failed, 79% productive; Mordekai and Ysolde hungry
  again by Day 4 (Vel has no food source of its own).
- Most failures were "you don't have X": the model trusted its plan or
  memory ("I still carry the meat") over the Carrying line. Give, offer and
  deposit choices now repeat exactly what you carry; accept shows what the
  offer costs and warns when you lack it.
- New content: grave mushrooms in the Necropolis crypts (new worlds only).

### w1 session 7 (Days 12-13), w2 session 3 (Days 5-6), w3 session 1 (fresh)
- w1: 197 decisions, 9% failed, 79% productive, 66% world-changing. Two
  wheat farms (Ashford), wells at Vel and the Crossroads, a hearth for
  Tobias's inn. Minion stock cap working (Vel fish settled at 30).
- w2: 104 decisions, 3% failed, 80% productive; forge and storehouse.
- w3 (with mushrooms and carry hints): 87 decisions, 1% failed, 76%
  productive; palisade and ossuary on Day 2, no hunger.
- Remaining failures are mostly "X is not here": both decided in the same
  hour and the other left first. The retry covers it.
- Notices older than three days no longer show on the board.
- Open question for Ossi: in 13 days there were no raids or fights. Hostile
  factions trade and help each other; the combat engine is unused.

### w1 session 8 (Days 14-15), w2 session 4 (Days 7-8), w3 session 2 (Days 3-4)
- w1: 214 decisions, 3% failed, 89% productive, 76% world-changing.
  First conflict, emerged on its own: Mira (Grey Wardens, "hates the dead")
  paid Brann in planks for a sword from his forge, then destroyed five Vel
  skeletons digging Ashford's churchyard (Day 14, 17:00-21:00).
  Tobias finished a well and a storehouse at the Crossroads.
- Bug: Grist built four wells at the Necropolis in a row. Wells and farms
  no longer stack at the same place (not offered, and refused).
- w2: 120 decisions, 4% failed, 82% productive; a mill in Ashford, Ysolde
  built a hearth at Mirelake.
- w3: 104 decisions, 2% failed, 83% productive; oven, forge, two ossuaries.

### w1 session 9 (Days 16-17), w2 session 5 (Days 9-10), w3 session 3 (Days 5-6)
- w1 211 decisions 3% failed 85% productive; w2 5% / 82%; w3 4% / 84%.
- w1 late game saturates: Ashford hoards 119 bread and 28 planks, the
  Wardens 88 water; nothing new was built in w1 this session.
- Mordekai never learned that Mira destroyed five of his skeletons (he only
  noticed "three skeletons"). Events can now carry `news_for: <faction>`:
  a faction hears when its minions are destroyed or its home is raided.
- `housing` did nothing. Now: a faction with free housing at home and 10+
  food in its stockpile draws one newcomer at dawn (max 24 characters).
  The night model invents name, persona and goal; the newcomer plans the
  morning it arrives. Added a watchtower and an inn (data only).

### w1 session 10 (Days 18-19), w2 session 6 (Days 11-12), w3 session 4 (Days 7-8)
- w1 223 decisions 4% failed 84%; w2 159 / 4% / 84%; w3 131 / 4% / 89%.
- Newcomers work: w1 got Oswin Rusk (ditch-digger) and Cerys Thatch (granary
  keeper); w2 got Merrit Rusk, who laid a well on his first evening, and
  Oswin Reed (a mill clerk who teaches letters).
- Grist built three palisades at the Necropolis in a row. Now only
  buildings that add capacity (housing, ossuary, storehouse) stack.
- w3: Vel trades mushrooms for Ashford bread.

### w1 session 11 (Days 20-21), w2 session 7 (Days 13-14), w3 session 5 (Days 9-10)
- w1 267 decisions 2% failed 86%; w2 184 / 5% / 85%; w3 126 / 2% / 84%.
- News works: Mordekai learned that Mira destroyed his skeleton. His
  relation to her is now "cold hostility" (trust -4): he refuses her trade
  and keeps his servants out of Ashford. Ysolde decided the same.
- The Grey Wardens got two newcomers at the Crossroads (Nella Flint, a
  wheelwright; Sabine Voss, a tally clerk) once Tobias's house had food.
- Newcomer names and traits repeated (two Oswins, two stiff knees); the
  prompt now asks for fresh names and traits.

### w1 session 12 (Days 22-23), w2 session 8 (Days 15-16), w3 session 6 (Days 11-12)
- w1 333 decisions 3% failed 89%; w2 169 / 6% / 74% (10 travel bounces);
  w3 168 / 2% / 86%. Old batch code: w1 average tick 37 s (14 characters).
- Tobias "invented" an inn the day before the inn existed in content; he
  now plans it with real costs. Aldric invented planting wheat seed.
- Model calls now run on a 16-worker pool (was batches of 8).

### w1 session 13 (Days 24-25), w2 session 9, w3 session 7 - worker pool
- w1 305 decisions 4% failed 86%; w2 186 / 5% / 82%; w3 162 / 4% / 78%.
- Worker pool: w1 average tick 37 s -> 27 s with 14 characters (about 30%
  faster). The remaining time is the serial phases (retries, conversations);
  place shards would address that (docs/decisions.md).
- Replies cut off inside "why" (3 in w1) are now salvaged: choice and args
  still parse.
- w3 had 13 "travel bounces", but they are commutes (Fields wheat <-> Ashford
  oven, Grist trading in Ashford), not confusion.
- Mordekai built a wheat farm at the Necropolis in both w1 and w3.

### w1 session 14 (Days 26-27), w2 session 10 (Days 19-20), w3 session 8 (Days 15-16)
- w1 280 decisions 2% failed 83%; w2 200 / 6% / 82%; w3 173 / 1% / 90%.
- Tobias finished his inn at the Crossroads (Day 27), a goal he has carried
  since joining on Day 8. Oswin (newcomer) started Ashford's mill. Mira
  destroyed another Vel skeleton, this time at Old Barrow.
- Vel built a bread oven and a mill in w3 (Mordekai is farming now).
- Invent loop: Sabine, Wren and Tessa re-invented the same missing action
  (fence clearing, drain digging) 3-4 times a day. Invent is now offered
  once a day. The ideas themselves point to a missing generic "labour on
  a shared project" action - a candidate for the feature designer.
- Truncated replies: not a timeout (a timeout fails with exit 124). 24
  identical test calls gave no truncation; the full raw reply is now kept
  in the failure record for the next one.
- w2: Brann and Wren swapped 1 wood <-> 1 iron tools back and forth five
  times on Day 20 (a pointless trade loop; watching).

### w1 session 15 (Days 28-29), w2 session 11 (Days 21-22), w3 session 9 (Days 17-18)
- w1 324 decisions 5% failed 82%; w2 160 / 4% / 82%; w3 174 / 1% / 89%.
- w1: Petra Bellweather (newcomer, Grey Wardens) built a bread oven at the
  Crossroads; Cerys built a storehouse at the quarry; Mira destroyed a third
  skeleton (Greenwood). w2: Aldric and Brann built a watchtower; Vel farms.
- Sabine (Grey Wardens) tried to give a loaf to "ashford_folk" as thanks for
  hospitality. Give now accepts a faction id at its home and fills that
  stockpile (coins go to its treasury).
- First fully logged bad reply: Petra broke character ("I don't have a
  world-action tool in this session"). Not truncation; the retry covered it.

### Night model: Astra -> Sol (Ossi's request)
- Same night prompt (Davin, 6.4k chars), 3 calls each: gpt-6-astra medium
  46 s; gpt-6-sol medium 23 s; gpt-6-sol low 22 s; gpt-6-luna medium 9 s.
  Sol's plans and goals are as concrete as Astra's (Luna's are thinner).
  The night tick was the slowest tick (100+ s); default night model is now
  gpt-6-sol with medium reasoning.
- "Fast" (OpenAI priority tier) cannot be switched on through `hermes -z`:
  the one-shot path builds its agent without a service tier and ignores the
  user config we bypass. Hermes startup alone costs ~4 s per call
  ("Reply with just: ok" took 4.0 s); a direct API client would remove that
  but needs the Codex OAuth token outside Hermes - not done without asking.

### w1 session 16 (Days 30-31), w2 session 12, w3 session 10 (last Astra nights)
- w1 370 decisions 4% failed 86%; w2 163 / 4% / 80%; w3 181 / 3% / 86%.
- Nella (newcomer, Grey Wardens) destroyed a Vel skeleton - the Wardens as
  a whole now hunt the dead. Vel built a watchtower in w3.
- Hoarding: Ashford's stockpile reached 501 bread, Vel's 69 cooked fish.
  `storage` did nothing (like `housing` before), yet Ashford built three
  storehouses in two days. Now:
  - stockpile capacity = 60 + 200 per storehouse (shown in the view);
    deposits beyond it are refused with a hint;
  - food spoils daily (bread and cooked food 10%, berries and mushrooms 15%,
    raw meat and fish 20%), in stockpiles and packs.
- Wren tried to sell planks "to ashford_folk" (a settlement as buyer). An
  idea for later: factions buying from their treasury.

### Hermes update broke the runs (w1/17, w2/13, w3/11)
- Ossi updated Hermes mid-run. Every call then failed fast ("an update is
  still running", later "Gateway starting: deadline"), and the worlds kept
  ticking with no decisions and no night reflections for about a game day
  (w1 Day 32-33, w2 Day 25-26, w3 Day 21-22). Runs stopped by hand.
- The engine now stops a run when every model call in a batch of 3+ fails
  at the service (not a bad reply), after saving the tick.

### Direct Codex API brain
- `--brain codex` (now the default): POST to
  chatgpt.com/backend-api/codex/responses with our own system prompt as
  `instructions`, SSE stream, `originator: hollowmark`. Retries 401/429/5xx
  and stalled streams (60 s read, 150 s total). `--tier priority` is
  accepted but measured no faster.
- `hollowmark login`: device-code sign-in into hollowmark's own token store.
  Until then the Codex CLI's access token is borrowed read-only.
- Lab: 3 parallel Luna decisions in 2.0 s (Hermes ~10 s). Test run on a
  copy of w1, 24 ticks: 222 decisions, 0 transport failures, 10% game
  failures ("X is not here", "you don't have 1 bread"), 81% productive;
  day ticks 5-15 s, nightfall 42 s. One stream hung 189 s - hence the
  shorter read timeout.

### First Codex rounds (w1/18, w2/14, w3/12, 48 ticks each)
- w1 448 decisions, 7% failed, 83% productive; w2 221 / 4% / 90%;
  w3 189 / 3% / 87%. No transport failures. Nightfall 26-44 s.
- Some calls still stalled ~155 s: the stream stays open, so the read
  timeout never fires. Low-effort (day) calls now get a 45 s total limit.

### Public site live
- Worker https://hollowmark.ruhanen-ossi.workers.dev (D1 `hollowmark`,
  EEUR), viewer https://ossiruhanen.github.io/Hollowmark/ (Pages from
  viewer/). Admin key only in ~/.config/hollowmark/site.json and the
  worker secret. w1 is the public world: run it with `--publish`.
- Five invite codes made (note "friends").
