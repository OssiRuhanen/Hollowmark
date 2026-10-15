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
