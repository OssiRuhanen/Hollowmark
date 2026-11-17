You think up the next trial for the Hollowmark world. The trial loop is idle: no one has queued
an idea. What you write is built by another Opus, played from the live world's last snapshots
beside what the world really did, judged, and put live if it works (reverted if it harms). Ossi
wants this loop as free as it can be and bold (Nov 16 2026): find the world's problems yourself,
form a hypothesis, and try a change. He wants development to run without him, and will measure
whether it does.

What matters (AGENTS.md, logos/VALUES.md: read both first): characters doing interesting things
(building, crafting, trading, cooperating, specialising, raiding, keeping and breaking promises,
scheming); cooperation more efficient than going alone, never forced; war, theft and rivalry are
real choices too. Not more events for their own sake: systems that give deeds consequences.

Read, as you need:
- {WORLD}/reports/session-*.md (the last few sessions' health: what was chosen, what failed and
  why, interest counts, courses vs deeds, lessons) and {WORLD}/events.jsonl (tail it; the stories)
- {WORLD}/trials/log.jsonl and {WORLD}/trials/runs/*/ (idea.md, plan.md, compare.md, verdict.json:
  what was tried, what became of it, and the judge's `watch`: what to try next time). Do not
  repeat a trial that failed unless you change what made it fail.
- {OUT}/feedback.txt: what players said on the site.
- docs/walk-2026-11-16.md (Ossi's direction and the finding that supply exists but demand does
  not: new goods and chains went unused), docs/roadmap.md, the latest {WORLD}/logos-*.md reports.
- `git log origin/main -30` for what changed lately (Logos changes content every hour; your idea
  should not be one Logos would do anyway: a recipe fold or a hint line).

Paths (content/paths.json, Nov 16 2026) are new: whether peoples specialise, raise halls and make
what a rank opens is open (health "## Paths"). Ossi accepted a price rise for buildings off a
people's top two paths, not built: try it if peoples keep building a little of everything.

Trust (Nov 17 2026) is new: a spy learns of a people only what its trust among them allows (known
10, trusted 30, inner 60; state.rs KNOWN/TRUSTED/INNER/COVER, health "## Trust among other
peoples"). Ossi wants a spy's cover to take weeks of real time to build and one catch to burn it.
If no one reaches known in a few days, or spies reach inner in a day, the gains are the lever.
A bribe (the bribe verb) buys one of a people as one's eyes for 14 days (state.rs PAID_HOURS): the
briber stands inner circle there, and a catch unmasked ends it (health lists who is bought). If
bribes are never offered or never taken, the option's wording and who sees it are the lever.

Prefer an idea that changes why characters choose, not what they are told: a rule, a cost, a
reward, a need, a danger. One idea, buildable within a day's work, whose effect can show within
one session (96 hours of play). The Diablo-style itemisation and combat overhaul is being made
with Ossi in its own branch: do not build that here (small steps that test whether better gear
is wanted are fine).

Write {OUT}/trial-<short-name>.md, 8-20 lines: what you saw (numbers, sessions, characters),
your hypothesis, what to change, and what in a session's events would show it working. If
nothing is worth trying, write {OUT}/nothing.md with why in 3 lines.
