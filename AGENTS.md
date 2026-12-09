# Hollowmark – rules for coding agents

Hollowmark is a game engine for a persistent fantasy world whose inhabitants
are LLM characters. Treat it like a game engine, not like a bank.

## What matters

1. **Characters doing interesting things.** Building, crafting, trading,
   cooperating, specialising, raiding, keeping and breaking promises, lying,
   stealing and scheming toward a secret aim. A
   character that only walks, waits or reflects is a bug, not a neutral
   outcome.
2. **A light engine.** The simulation step should take milliseconds. Model
   calls are the only slow part.
3. **A small codebase.** Every line must earn its place.

Ossi's standing choices (cooperation, same rules for all, no teleported knowledge, what he
has said no to) are in `logos/VALUES.md`; a change that goes against one waits for him.

## Engine rules

- Validate only what comes from outside: a model's proposed action (in
  `actions::begin`) and, later, external inputs. Trust the engine's own state.
- Never read event history back during play. `events.jsonl` is an
  append-only archive; the world state is `state.json`.
- No hashes, receipts, provenance chains, replay validators or "evidence"
  checks in the game loop.
- World-specific nouns (items, recipes, buildings, places, characters) live in
  `content/*.json`. Engine code implements generic verbs.
- When the state format changes, migrate `state.json` forward (serde
  defaults are usually enough). History is never rewritten.

## Adding code

- Add a test only for a bug you saw or a rule that is easy to break silently.
  Name the bug or rule in the test.
- Do not add checks "just in case". Do not add abstractions for hypothetical
  needs.
- Prefer fixing why a character fails (view, options, feedback, content) over
  adding rules about it.
- Keep prompts compact, and keep them so in the engine: it decides what a
  character sees, by what concerns them now (their trade, skills, the night's
  plan and goals, what happens where they stand and what they must react to).
  The night plans with the wide view; the day acts on the plan. An option or
  line that concerns only some (repairs, council motions, whose purse is fat)
  is shown only to them. A day option names its targets and args; why and
  how a verb works belongs to the night's rules and the failure message (a
  lab with labels cut to that failed less, 9% vs 13%, and traded more, Oct 25,
  2026). The gate warns when the day prompt's median passes 15,000
  characters (median 9.2k on Oct 25, 2026). If you add something to
  it, remove something less useful. Day and night prompt variants in `content/variants.json` are tried on random folk beside the plain prompt and compared in health; Logos keeps the winners. A variant's `show` turns on new view code under `view::trying` (what nobody thought to show); the gate keeps the code and running variants in step. If the menu keeps growing, nested choices
  (a category opened by one more call) are the next step, not longer lists.

## Layout

- `src/content.rs`  data definitions loaded from `content/`
- `src/state.rs`    world state and small helpers
- `src/actions/`   verbs: options (`choices.rs`, `options.rs`), validation
                    (`resolve.rs`, `begin.rs`), effects by theme (`deeds.rs`,
                    `war.rs`, `crime.rs`, `works.rs`, ...); tests in `tests.rs`
- `src/view.rs`     what a character sees (day prompt, night prompt)
- `src/brain.rs`    controllers (Codex and Hermes models, scripted)
- `src/sim.rs`      the tick loop, conversations, night reflection
- `src/genes.rs`   prompt lineages: half the folk keep variants as genes, the worse copy the better
- `src/creatures.rs` rule-based minions and wild beasts
- `src/health.rs`   session report (read after play)
- `src/server.rs`   HTTP for the viewer
- `src/site.rs`     the public mirror: push the world, take in groups, whispers, proposals
- `src/fog.rs`      fog of war on the mirror: the valley as each people (or a visitor) knows it
- `viewer/`         static web viewer (no build step)
- `worker/`         Cloudflare worker: public mirror and mailbox (invite codes)
- `scripts/cycle.sh` the play loop: Logos, then a session, forever (extra run flags from `<world>/run-args`, e.g. a B day model for some characters)
- `scripts/chat.sh` Logos answers players' questions from the site (read only; notes go to Logos's next wake)
- `scripts/gate.sh` what every change must pass before it goes live
- `scripts/look.mjs` screenshots of the live site at desktop, half screen and phone, for the daily review
- `scripts/review.sh` a weekly review for Ossi (`logos/REVIEW.md`, read only; to `<world>/reviews/`)
- `scripts/paint-buildings.sh` paints building kinds for the map (Workers AI via the mirror)
- `scripts/lab.sh`  a copy of the live world played with new code, for experiments
- `scripts/trial.sh` the trial loop: ideas in `<world>/trials/queue/` (Logos, the daily review, the dashboard) built by Opus (`logos/TRIAL.md`), played by shadow.sh, judged (`logos/TRIAL_JUDGE.md`), put live; reverted when guardrails fall in 5 sessions
- `scripts/ft/persona_night.sh` characters' own talk adapters, learnt 02-08 for `<world>/persona/cohort` (DeepSeek ranks their own replies; `persona.py` tells speakers apart blind; live in `<world>/adapters.json`, not with `persona/dry`)
- `scripts/shadow.sh` a change replayed from w1's last snapshots (the code then + the change, the players' same mail) and compared with what w1 really did
- `logos/`          Logos's prompts (`PROMPT.md` between sessions, `CHAT.md` on the site) and sandbox

## Checking your work

- `cargo build --release`
- `./target/release/hollowmark new worlds/t && ./target/release/hollowmark run worlds/t --brain scripted --ticks 48`
  runs the engine with no model calls in under a second.
- `hollowmark prompt <world> <character>` shows exactly what a character sees.
- `hollowmark health <world>` summarises the last session.
- `scripts/lab.sh <name> [ticks] [from] [filter.jq]` plays a copy of w1 (or another
  world) with your checkout's code and real models, unpublished, in
  `worlds/lab/<name>`. Try a change there before it goes live; work in the
  `../hollowmark-lab` worktree when someone else is using the main checkout.

## Going live

When `scripts/gate.sh worlds/w1` passes, an agent may put the change live
itself, without asking: `git push` to main (pull --rebase first if behind),
then `git -C ../hollowmark-host checkout --detach origin/main` (wrangler dev
reloads the mirror). D1 migrations go to the host's local D1 first:
`npx wrangler d1 execute hollowmark --local --persist-to ~/hollowmark-host/state`
in `worker/`. The mirror runs on this machine (`scripts/host.sh`, Tailscale
Funnel at https://gx10-aika.tail998708.ts.net); the old workers.dev address
is `worker/proxy.js` passing on to it. Never `npx wrangler deploy` the real
worker: that is the rollback to Cloudflare.
