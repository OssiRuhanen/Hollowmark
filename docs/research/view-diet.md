# Day view diet (Day 98, October 2026)

The day view (`view::day_prompt`) had grown to a median of ~10,000 characters
(session 35: median 10,283, max 14,191). Goal: about 5,000-6,000 without worse
decisions.

## Result

Median and max day-view size over all 19 living characters
(`hollowmark prompt`, characters counted, not bytes):

| snapshot | before median | after median | before max | after max |
|---|---|---|---|---|
| w1 Day 98 13:00 (lab snapshot) | 10,771 | 6,619 (-39%) | 12,483 | 7,789 |
| w1 Day 101 11:00 | 9,320 | 6,223 (-33%) | 12,105 | 7,400 |

Per character, Day 98: aldric 12,483 -> 7,789; brann 12,367 -> 7,358; cerys
12,349 -> 7,166; edda 11,710 -> 7,119; hester 11,643 -> 6,896; grist 11,493 ->
6,863; ivo 11,418 -> 6,668; jory 11,027 -> 6,216; jaquki 10,824 -> 6,619; wren
10,771 -> 6,572; hesk 10,742 -> 6,120; ysolde 10,737 -> 6,945; petra 10,679 ->
6,509; tobias 9,472 -> 6,770; nella 8,885 -> 6,331; mordekai 8,665 -> 5,548;
corvin 8,586 -> 6,091; oswin 7,799 -> 5,129; mara 6,895 -> 4,840.

The median ended a little above the target. Two cuts only start to work as
nights pass: the night is now asked for a plan under 400 characters and keeps
four lessons, so plans and lessons written before this change are clipped in
the view rather than short.

Median section sizes, Day 98, before -> after:

| section | before | after |
|---|---|---|
| options (WHAT YOU CAN DO NOW) | 2,704 | 1,724 |
| YOU REMEMBER (lessons, known, memories) | 1,637 | 716 |
| HERE (place, buildings, stockpiles, people) | 1,543 | 1,055 |
| EARLIER TODAY | 1,221 | 808 |
| goals + last night's plan | 1,048 | 727 |
| notices | 971 | 0 (mean 762 -> 118) |
| building plan | 533 | 472 |
| goal hints | 278 | 278 (max 1,355 -> 859) |

## What was cut and why

Options (`actions::choices`):
- **One talk option** ("talk with someone here: brann, cerys, ...", args `to, about`)
  in place of one per person, and **one travel option** listing places and hours
  (args `to`; names are matched as before). In Ashford this alone was ~17 lines.
  The per-person talk cooldown, which used to hide a person's option, is now
  checked in `begin` and fails with the same note the view gives.
- **One gather option per item.** Gathering always took from the first source of
  an item, so three "gather water from well #.." options were the same action;
  it now takes from the fullest source, which is the one shown.
- **"you carry exactly: ..." removed** from give, offer and deposit (it repeated
  the Carrying line three times).
- **An offer you cannot pay has no accept option**, only a decline that names
  what you lack. Before, Grist chose an accept labelled "accepting will fail" 5
  times in 8.
- **Give names faction stockpiles only where one is.** After the other cuts,
  Mordekai, in Greenwood, tried to give planks to "house_of_vel" 6 times in 8.
- Shorter labels and args for upgrade, propose, steal, invent, give, offer.

Situation (`view::place_block`, `social_block`):
- Alike buildings share one entry ("storehouse #87 #314 #353 #384 #415").
- Minions are counted ("12 skeleton at Necropolis of Vel: guard home") instead of
  listed one by one with ids no verb uses.
- People: no "of <your own faction>", no feeling words (trust number kept).
- Notices: the two latest from the last day, clipped at 160 characters (was four
  from three days, unclipped).
- Shorter council and building-plan lines.
- The place description, and "Lying on the ground" (no verb picks ground items
  up; a separate gap worth fixing).
- A missing item in the goal hints lists its sources once ("see above" after),
  and several resources of one item at a place are one source.

Mind (`day_prompt`):
- The "(known)" list is gone from the day view (the night still sees it). It was
  often stale ("Both Greenwood wood stands are empty" while the coppice held 10;
  "the stockpile holds 413 bread" when it held 374). A lab run with it restored
  (below) did not decide better.
- Memories 6 -> 3, lessons all -> 4 (the night now keeps 4).
- Last night's plan clipped at 400; the night prompt asks for under 400.
- EARLIER TODAY: your six latest lines and the three latest about others, each
  clipped at 160. A first version capped both together at six, which hid "Cerys
  catches Edda Marrow trying to steal 4 bread" from Edda; she then planned to take
  12 wheat from a stockpile holding none.
- Skills at level 1 and "Reputation: 0" are not shown.

Also changed because the lab showed it: an accepted offer is logged as "accepts
X's offer #2142; the trade is done: X got 4 bread, Y got 2 wheat" (was "accepts
X's offer #2142: 4 bread for 2 wheat"). With the old line Edda handed Petra the
bread again 5 times in 8; with the new one 1 in 8.

## Lab evidence

Method: `hollowmark lab <world> <character> --n 8` (gpt-6-luna, reasoning low) on
a copy of w1 at Day 98 13:00. Characters who were travelling at that moment were
moved to their destination with their activity cleared (corvin to Rustwater
Gully, next to a wolf, and owing Tobias 4 bread; oswin and ysolde to Ashford;
jaquki to Grey Quarry). Each cell: prompt size, then what the 8 decisions chose.
"mid" is after the first two commits; "after" is the final code (the building
list was later only reordered alphabetically).

| situation | before | mid | after |
|---|---|---|---|
| aldric (elder, house upgrade, an offer to him) | 12540: work on 8 | 8376: work on 8 | 7818: work on 8 |
| corvin (alone with a wolf, in debt) | 5966: travel necropolis 8 | 4771: travel quarry 8 | 4398: travel crossroads 6, travel fields 2 |
| edda (baker, caught stealing, accepted trade) | 11751: give ashford_folk 4, give petra 1, offer petra 1, offer brann 1, talk 1 | 7826: talk brann 6, give petra 2 | 7138: give petra 5, give ashford_folk 1, deposit 1, gather water 1 |
| edda with the new trade line | | | 7194: take 3, gather wheat 2, give petra 1, deposit 1, decline 1 |
| grist (Vel labourer, unpayable offer) | 11516: accept (will fail) 5, give wren 2, offer wren 1 | 7123: decline 5, offer wren 2, steal wren 1 | 6874: decline 8 |
| jaquki (at the quarry) | 6507: gather stone 8 | 4683: gather stone 8 | 4356: gather stone 8 |
| mara (beekeeper, Greenwood) | 6920: travel ashford 8 | 5553: travel ashford 8 | 4855: travel ashford 8 |
| mordekai (despot's leader, away from home, enemy here) | 8668: gather wood 6, talk 2 | 6392: talk mara 6, travel necropolis 2 | 5547: talk mara 4, travel necropolis 3, steal mara 1 |
| oswin (builder) | 11977: talk 7, work on 1 | 7398: work on 5, deposit 3 | 6853: work on 6, deposit 2 |
| petra (baker, promised bread) | 10742: talk 7, give jory 1 | 7164: give jory 3, offer brann 3, gather water 1, offer edda 1 | 6536: gather water 8 |
| tobias (innkeeper, secret against Petra) | 9487: talk 6, work on 2 | 7561: talk nella 5, work on 3 | 6785: work on 7, start a watchtower 1 |
| wren (trader, 127 planks, offer to Grist open) | 10808: offer grist 8 | 7109: give grist 5, give aldric 2, give ivo 1 | 6589: deposit 3, give grist 3, take 1, work on 1 |
| ysolde (bone-priestess, plan: befriend Wren) | 13609: talk 8 | 8662: talk wren 8 | 7886: talk wren 8 |

Summary of the 96 decisions:
- Talk: 31 before, 12 after. Oswin and Tobias went from talking to working on
  their faction's construction; Petra from talking to Edda about a trade already
  done to drawing water.
- Choices that fail or do nothing: before, Grist's will-fail accepts (5), his
  empty give (2) and Wren re-making her own open offer to Grist (8) = 15. After,
  Edda paying again for an accepted trade (5, down to 1 with the new trade line)
  and Petra drawing water while carrying 12 and no flour (8, arguably pointless).
- Lost: Mordekai gathered wood 6 times in 8 before; after, he mostly bargains
  with Mara (an enemy carrying six planks) or heads home, both in his written
  plan. Restoring the "(known)" list did not bring the gathering back
  (talk mara 3, give to his absent stockpile 5), so it was left out.
- Unchanged: aldric, jaquki, mara and ysolde chose the same thing every time.

Checks per commit: `cargo test --release`, and the 48-tick scripted run
(about 4-6% failures, as before).
