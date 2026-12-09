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
                          → contracts → night or decisions → offers answered → witness
                          → append events.jsonl → save state.json
                    │
        idle characters (parallel)
                    ▼
   actions::choices ──► view::day_prompt ──► Brain::decide ──► actions::begin
   (what can succeed)   (compact view)       (day model)       (validate + apply)
                    │
        22:00 night (parallel)
                    ▼
   view::night_prompt ──► Brain::reflect (night) ──► memories, relations,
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

**Everything social is real.** Offers (answered at once: yes, no or one counter), trades, debts (contracts with a due
tick), notices and raids are engine objects. Breaking a debt
is allowed; it costs reputation and trust and everyone involved remembers.

**Free hands.** Anyone builds or upgrades whatever they bring materials for.
A council meets once a week only when a motion waits (tearing down, the
treasury, war, peace); a despot's leader decides those alone. A building plan
that named what may be built (sessions 33-54) turned days into politicking:
in the test world, dropping it cut failed actions by a third.

**Validation only at the edge.** `actions::begin` checks the model's action
against the world. Nothing else in the loop re-checks history or state.

**Names are forgiving.** Models often write "Old Barrow" or "iron ore";
`actions::normalize` maps names, plurals and first names to ids before
validation.

## State and history

- `state.json` is the whole world: places (resources, buildings, sites,
  notices), factions (stockpile, treasury, goals), characters (needs,
  inventory, skills as practice hours, activity, mind, recent thoughts),
  creatures, contracts. Written atomically after each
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

`Brain` has three calls: `decide`, `reflect`, `say`. `Scripted` makes the
engine runnable without models. `Llm` answers them with models chosen by a
prefix: `local:` goes to a vLLM server on the same machine (the fine-tuned
day model, r19), `claude-` to the Claude plan through `claude -p`, `api:`,
`oai:` and `or:` to the Anthropic, OpenAI and OpenRouter APIs, and a bare
name to the Codex Responses API (`src/codex.rs`). A second day or night model
can take a fixed share of the characters (`--day-model-b`, `--night-model-b`)
so two models are compared in one world. A router sends the moments that
matter (hunger, wounds, a choice the engine just refused) to a cloud model.
A player's own agent over MCP is another source of decisions.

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

## Players

Friends join through the public site with an invite code: a group of 1-3
characters, at a known place or in a region of their own that Logos shapes from
their description. Players whisper to their own characters, set their people's
course and vote in its council; the characters weigh a whisper and are not
bound by it. The mirror (`worker/`) only holds copies and a mailbox; the engine
takes groups in at the start of a session and messages every tick. Fog of war
is cut on the host (`src/fog.rs`), so a people's page holds only what it knows.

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

## Trying changes

- `scripts/lab.sh` plays a copy of the live world with new code and real
  models, unpublished.
- `scripts/shadow.sh` replays a change from the live world's snapshots with
  the players' same mail and compares it with what really happened;
  `scripts/trial.sh` runs that as a loop of ideas, judged and reverted on its
  own if the guardrails fall.
- `content/variants.json` holds prompt variants tried on random characters;
  `src/genes.rs` keeps them as inherited genes for half the folk.
