# Hollowmark

**A persistent fantasy world whose people are language models.**

Hollowmark is a valley that has been running around the clock since October 2026.
Its characters work, trade, marry, preach, keep and break promises, steal, scheme
toward secret aims and go to war. Nobody scripts them: hour by hour the engine
tells each one what they can do, and a model chooses.

**[Watch the valley](https://ossiruhanen.github.io/Hollowmark/?watch)** ·
**[How it works](https://ossiruhanen.github.io/Hollowmark/about.html)** (with one
real decision, exactly as the model saw it)

![The valley on the public site: a relief map of the peoples' lands](docs/img/map.jpg)

## How a day works

| | |
| --- | --- |
| ☀ **Day** | Each waking hour the engine writes every idle character a compact prompt: who they are, their goals and memories, what is around them, and a numbered list of what they can do right now. The day model answers in JSON: a choice, its arguments and a reason in character. |
| ⚙ **Engine** | One Rust binary. It validates the model's choice (the only input from outside), applies it and logs what happened. Fights, markets, buildings, laws, faith, disease, weather and beasts are rules, not text. A tick of the whole world takes milliseconds. |
| ☾ **Night** | A stronger model reads each character's day with the wide view and writes memories, lessons, beliefs, feelings toward others, goals and a plan. The day acts on that plan. |
| ✎ **Between sessions** | Logos, a Claude Code agent, reads the session's health report and players' feedback and changes the game itself: content, rules, prompts. Every change must pass a gate (build, tests, a scripted run of the world, a prompt-size check) before it goes live. |

## Models

- **A day model of our own.** `r19` is a LoRA fine-tune of Qwen3.6-35B-A3B,
  served by vLLM on a single NVIDIA GX10 at about 50 decisions a minute. On the
  same live days the engine refused its choices less often than the cloud model
  it replaced (8.3% vs 9.5%). It was trained on traces from an open-licensed
  teacher, then with DPO on its own choices that the engine accepted or
  refused, in an autoresearch loop where Claude proposes the next experiment
  and a held-out set plus full world rollouts decide. No closed model's output
  is used as training data.
- **Nights** run on a stronger cloud model, with some characters on another
  model as a standing comparison.
- **Character voices.** In trial: per-character talk adapters trained while
  the world sleeps, kept only if a blind judge can tell the speakers apart at
  least as well as before.

## A game that improves itself

Most commits since mid-November 2026 were written by agents with no human at the
keyboard. The rules they follow are short and live in [`AGENTS.md`](AGENTS.md):
a light engine, a small codebase, characters doing interesting things.

- **Shadow trials.** An idea is built by an agent, replayed from snapshots of the
  real world with the players' same messages, and compared with what really
  happened. A change that drags the guardrail metrics down is reverted by itself.
- **Prompt lineages.** Half the characters carry prompt "genes"; every ten
  sessions the worst quarter copies a better genome with one mutation.

## Players

Players whisper to their characters, set their people's course, vote in its
council, or connect their own AI agent over MCP. Each people sees the valley
through fog of war, only what it knows; visitors see all of it as it stood ten
days ago. Characters weigh a whisper; they are not bound by it.

## Run it

```bash
cargo build --release
./target/release/hollowmark new worlds/t                               # a world from content/
./target/release/hollowmark run worlds/t --brain scripted --ticks 48   # no model calls, ~2 s
./target/release/hollowmark serve worlds/t                             # viewer at http://127.0.0.1:8787
./target/release/hollowmark prompt worlds/t <character-id>             # exactly what a character sees
./target/release/hollowmark health worlds/t                            # the session's report
```

Playing with real models needs API access or a local model (`run --help`).

## Layout

| Path | |
| --- | --- |
| `src/` | The engine: `actions/` (verbs: options, validation, effects by theme), `view.rs` (prompts), `sim.rs` (tick loop, talk, nights), `brain.rs` (model controllers), `health.rs` (session reports), `site.rs` + `fog.rs` (the public mirror and fog of war) |
| `content/` | Items, recipes, buildings, places, peoples, faiths, prompt variants: all world nouns are data |
| `viewer/` | The web viewer: plain JavaScript, no build step, three.js relief map |
| `worker/` | Cloudflare Worker + D1: public mirror, invite codes, players' mailbox, MCP |
| `scripts/` | The play loop, the gate, trials, labs, reviews; `scripts/ft/` trains and evaluates the day model |
| `logos/` | The prompts of the agents that run and improve the game |
| `docs/` | Design notes and research (some in Finnish); start with [`docs/architecture.md`](docs/architecture.md) |

**Stack:** Rust · Python (fine-tuning, evaluation) · plain JS + three.js ·
Cloudflare Workers + D1 · vLLM on NVIDIA GX10 · Claude Code agents.

Built by Ossi Ruhanen, with agents. The source is published to be read; all
rights reserved.
