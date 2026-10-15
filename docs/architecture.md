# Hollowmark architecture

Hollowmark is a small game engine. The only slow part is the language model;
everything else should be cheap enough to forget about.

```
content/*.json ──► Content (items, recipes, buildings)        static rules
content/world.json ──► World::from_def ──► state.json          the world
                                             │
                    ┌────────────────────────┘
                    ▼
   Sim::step (one hour) ─ needs → finish activities → creatures → daily regen
                          → contracts/offers → night or decisions → witness
                          → append events.jsonl → save state.json
                    │
        idle characters (parallel)
                    ▼
   actions::choices ──► view::day_prompt ──► Brain::decide ──► actions::begin
   (what can succeed)   (compact view)       (Luna)            (validate + apply)
                    │
        22:00 night (parallel)
                    ▼
   view::night_prompt ──► Brain::reflect (Astra) ──► memories, relations,
                                                     knowledge, lessons,
                                                     goals+targets, plan
```

## Core ideas

**Actions take time.** A character with an activity is busy until it ends.
Gathering, crafting and building pay out when the activity completes; travel
moves the character on arrival. Only idle characters cost a model call.

**Only possible actions are offered.** `actions::choices` lists what can
succeed right now, with concrete numbers ("gather stone, about 5 per 2h").
The model picks a number and fills a few arguments. Nothing is hidden behind
extra menus.

**Goals become directions.** At night a character writes goals with
machine-readable targets (`{"build": "oven"}`, `{"craft": "bake_bread"}`,
`{"have": {"stone": 6}}`). The day view turns them into "need 6 stone: gather
at Grey Quarry (4h away), Ashford stockpile has 2". This is the main defence
against characters wandering aimlessly.

**Failures teach.** A rejected action comes back immediately with a reason,
and the character gets one retry in the same tick. The reason stays in the
view as "your last attempt failed". Night reflection can turn it into a
lesson.

**Everything social is real.** Offers, trades, debts (contracts with a due
tick), notices, building plans and raids are engine objects. Breaking a debt
is allowed; it costs reputation and trust and everyone involved remembers.

**A plan instead of permission.** Each faction has a building plan of up to
three buildings or upgrades, and only those may be started; anyone in the
faction may start one, bring materials or work on it. A despot's leader sets
it at night. A council meets once a week (or the first evening its plan is
empty or built), each member names one choice, and the three most named win;
motions (tearing down, the treasury, war, peace) are voted there too. Without
the plan, characters spent their days negotiating who may build what.

**Validation only at the edge.** `actions::begin` checks the model's action
against the world. Nothing else in the loop re-checks history or state.

**Names are forgiving.** Models often write "Old Barrow" or "iron ore";
`actions::normalize` maps names, plurals and first names to ids before
validation.

## State and history

- `state.json` is the whole world: places (resources, buildings, sites,
  notices), factions (stockpile, treasury, goals), characters (needs,
  inventory, skills as practice hours, activity, mind, recent thoughts),
  creatures, offers, contracts. Written atomically after each
  tick.
- `events.jsonl` is history: appended each tick, never read during play.
  The viewer and the health report read it.
- `decisions-N.jsonl` keeps every prompt and reply of session N for tuning;
  old sessions' files can be deleted or compressed.
- When the format changes, add serde defaults or a one-off migration of
  `state.json`. Old events are never rewritten.

## Characters' minds

`Mind` holds memories (capped at 40), relations (trust, feeling, note),
knowledge, lessons, goals, the plan and `today` (lines witnessed since last
night). The day view shows a small slice; the night view shows everything
and rewrites the summaries. Memory is part of the world state, so branching
a world branches minds too.

## Controllers

`Brain` has three calls: `decide`, `reflect`, `say`. `Llm` answers them
with models (`gpt-6-luna` by day at low reasoning, `gpt-6-sol` at night at
medium) over a transport: `Codex` (default, `src/codex.rs`) posts straight
to the Codex Responses API on the ChatGPT subscription; `Hermes` goes
through the Hermes CLI (~4 s extra per call plus its own agent framing).
`hollowmark login` gives the engine its own OAuth token family
(`~/.config/hollowmark/codex-auth.json`, refreshed under a file lock since
refresh tokens are single use); without it a still-valid Codex CLI access
token is borrowed read-only and never refreshed. `Scripted` makes
the engine runnable without models. A remote player's agent would be another
`Brain`.

## Creatures

Skeletons and similar minions have no model. Characters with authority give
standing orders (gather, guard, raid, idle). Ossuaries limit how many a
faction can raise.

Wild creatures (`content/creatures.json`) breed at dawn outside the
settlements, by place kind, and wander along the roads in their own kind of
country: shy game to hunt and dangerous beasts that fall on people nearby.
Raiding bands (goblins, the restless dead) come three together, roam anywhere,
are drawn to settlements with food in store, and fight whoever is home when
they arrive; nothing is scheduled or announced. A faction's people at the
place fight together and learn combat; a beast never takes anyone below 10
health, so fleeing always works.

## Chronicle

After each session, `hollowmark chronicle` (started by the loop in the
background, so play never waits) has a slow model (Astra) write one chapter per
player group about its own characters, from the event archive. Chapters are
reports named `chronicle-<faction>-<session>.md` and show in the viewer's
Stories tab.

## Players

Friends join through the public site with an invite code: a group of 1-3
characters, at a known place or in a region of their own that Logos shapes from
their description. Player characters never leave; when the valley is full
(24), the least busy non-player characters set off on a journey to make room.
With the same code a player whispers to their own characters (heard for a day)
and proposes world events. The worker only holds copies and a queue; the
engine takes groups in at the start of a session and messages every tick.

## Regions and exploring

A place can be hidden. Roads into hidden places are unknown until someone
explores from a neighbouring place (`explore`, 4h, 3 food, exploring skill);
characters see only places and people they can reach. The southern coast and
every player region lie behind four hidden places. New places in
`content/world.json` join existing worlds at the next run.

## Logos and the play loop

`scripts/cycle.sh` runs forever: Logos (Opus, `claude -p`) reads the last
session's health report, the characters' ideas and the players' proposals,
then makes at most one small change (content, view, bug fix), picks at most
one world event and shapes any requested regions. It reads the live world but
cannot write it: the event and regions go as JSON into an out directory
(tried first with `--check`), and the loop applies them with the code that is
live after Logos's turn. Only committed changes count; what Logos leaves
uncommitted is dropped before the gate. The change must pass `scripts/gate.sh`
and is pushed to main; then the next session plays. Logos works in its own
worktree inside Claude Code's sandbox (no network, no credentials) and may not
change `scripts/`, `logos/`, `worker/` or `.github/`. The engine it changes
still runs outside the sandbox, so the gate and the review of its commits are
the real check on its code. Stop the loop with
`touch <world>/STOP`; it stops after the current step.

## What is deliberately missing (for now)

- Reviewers beyond the gate
- A lab: `hollowmark branch` + `hollowmark prompt` are the starting point
