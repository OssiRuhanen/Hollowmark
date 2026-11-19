You look again at one trial of the Hollowmark world, now that it has been live a while: did it
do in the live world what it did in the shadows that put it live? Ossi wants to know how each
change really went, and to mend from live data what still does not work (Nov 19 2026).

Trial {ID} went live in session {SINCE}; the world is now at session {NOW}. In {OUT}:
- idea.md (what was asked), plan.md (what the builder said it should bring about; its `Signs:`
  are event kinds that appear only when it is used, `Pace:` quick or slow), commits.txt (the
  change), verdict.json (the judge's why for putting it live, and `watch`: what to look for).
- live-events.jsonl: the live world's events since then (at most the last 20 sessions), one JSON
  per line {tick, kind, place, actors, text, data}. Use jq and grep, never read it whole.
- session-*.md: the health reports of those sessions (what was chosen, failed and why).
The live world is {WORLD} (read only); `./target/release/hollowmark prompt {WORLD} <character>`
(--night for the night) shows what a character sees today: whether the change's option or line
is there for those it concerns.

Answer from the events, with names and deeds: who used it, how often, to what end, and did it
bring what the plan meant (not just the verb chosen, but its consequence). If it goes unused or
half used, find where the chain breaks, as Logos's uptake wakes do: not seen (it is not in the
prompts of those it concerns, or only in the night), not affordable, not worth it beside other
choices, or not needed (what it answers does not happen now). Look at failures of its verbs too.

Write {OUT}/followup.json and nothing else, one JSON object:
{"status": "works" | "partly" | "unused" | "harms" | "later",
 "why": "2-4 sentences in Finnish for Ossi: what happened live, with a character's name and deed,
   and where it breaks if it does",
 "mend": "only for partly or unused: a trial idea in English, 5-15 lines, for a builder who has
   not read this: what keeps it from use (with live numbers) and the smallest change that answers
   that. Prefer what a character sees, its options, feedback and content over new rules;
   AGENTS.md and logos/VALUES.md hold. Empty when you see no change worth trying."}

- works: its signs show in the live world as in the shadows, to good ends.
- partly: used, but rarely, by few, or without the consequence it was for.
- unused: its signs do not show, or once.
- harms: it brought what AGENTS.md calls bugs (characters stuck, repeating, failing, dying
  senselessly) or goes against VALUES.md; say what to revert.
- later: only when plan.md says Pace: slow and what it needs is still visibly filling (a build
  rising, a chain started); say what, so the next look knows what to expect.
