# Hollowmark

A persistent fantasy valley inhabited by LLM characters. Two settlements, the
human village of Ashford and the Necropolis of Vel, gather, craft, build,
trade, make promises, raise skeletons and raid each other. Every character
decides for itself through a language model; the engine validates each
action and keeps the world consistent.

## Quick start

```bash
cargo build --release
./target/release/hollowmark new worlds/valley          # create a world from content/
./target/release/hollowmark run worlds/valley --ticks 30
./target/release/hollowmark serve worlds/valley         # viewer at http://127.0.0.1:8787
```

Run without any model calls (fast engine check):

```bash
./target/release/hollowmark run worlds/valley --brain scripted --ticks 48
```

Other commands:

| Command | What it does |
| --- | --- |
| `prompt <world> <id> [--night]` | Print exactly what a character sees now |
| `branch <world> <copy>` | Copy a world to experiment without touching the original |
| `health <world> [--session N]` | Session report (also written to `<world>/reports/`) |

Health's JSON field `productive` counts successful decisions other than move,
rest or unknown actions; it does not measure completed goals. `world_changing`
counts successful decisions for physical actions, including work still in progress.
The report's `Finished` counts come from completed events.

## How it works

- **One tick is one hour.** Actions take time (travel, gathering, crafting,
  building). A character decides again when its action ends.
- **Day**: an idle character gets a compact view (status, place, people,
  deals, goals and what they still need, recent events, last failure) and a
  numbered list of actions that can succeed right now. It answers with a
  choice, arguments and a short in-character reason. Default model: Luna.
- **Night (22:00)**: everyone sleeps. Each character reflects on the day
  (memories, relations, knowledge, lessons) and writes goals with concrete
  targets and a plan for tomorrow. Default model: Sol (`gpt-6.1-sol`).
- **Goals drive hints.** Goal targets (`build`, `craft`, `have`) are turned
  into "you still need X; get it at Y" lines in the day view.
- **Conversations** happen inside one tick (up to six lines). Deals are then
  made with real actions: `give`, `offer`/`accept`, debts with due dates.
- **Minions** (skeletons) are rule-based: they gather, guard or raid on orders.
- Eating and drinking happen automatically from what a character carries.

Before each model-backed session, small calls check that both the day and night
models respond, before taking in groups or changing the saved world. This checks
current access, not the remaining token balance or enough quota for a whole session.
If a model service fails during play, the failed tick is not saved. The play loop
retries automatically after 15 minutes, so restored access needs no manual restart.
Malformed model replies keep their usual retries and fallbacks. Old `MODEL_PAUSED`
markers are cleared after a successful startup check; new failures never create one.

Files in a world directory:

| File | Contents |
| --- | --- |
| `state.json` | The authoritative world state |
| `events.jsonl` | Append-only history (never read during play) |
| `decisions-N.jsonl` | Every prompt and reply of session N, for tuning |
| `sessions.jsonl` | Session start ticks |
| `reports/` | Health reports |

Content (items, recipes, buildings, places, factions, characters) is data in
`content/`. See `docs/architecture.md` and `docs/decisions.md`.
