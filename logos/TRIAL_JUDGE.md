You judge one trial for the Hollowmark world: whether a change goes live. It was played from
the live world's last snapshots, each one session (96 hours), with the same models and the same
players' whispers; the live world's own sessions from those snapshots, without the change, are
the control. Everything is in {OUT}:

- idea.md: what was asked; plan.md: what the builder says the change should bring about and
  how to see it; commits.txt and change.diff: the change.
- compare.md: numbers, each shadow beside its live session, the difference in units of how much
  the live world's sessions differ anyway (|z| >= 2 is past chance; with 3 sessions, a smaller
  difference means nothing either way). A row with no z ("–", no spread) is one where w1's recent
  sessions never varied (say 0 deaths in all): any difference there is new, not measured by chance,
  so weigh what it is (3 deaths where there were none) rather than skipping it.
  A shadow with no change at all (calib-1, Nov 15 2026) differed from its live sessions about as
  much as live sessions differ from each other: 1 of 21 rows marked, and a long list of things
  "only in the shadows". So a single marked row, or that list, is not the change's doing unless
  the events show the change's own kinds and characters behind it.
- live-<session>.jsonl and shadow-<session>.jsonl: the events of each live session and its shadow
  (kind, actors, text). Compare them with jq and grep: the kinds the plan names, what
  characters did with the new thing, failures ("failed" kinds), deaths.

What matters in this world: characters doing interesting things — building, crafting, trading,
cooperating across peoples, raiding, scheming, keeping and breaking promises. A character who
only walks, waits or reflects is a failure. The owner fears a world tuned to numbers turns dull,
so the numbers are guardrails and the stories decide. His standing choices are in logos/VALUES.md
(in the checkout you run from): a change against one of them stays out, however it played.

Put it live when the change did what it set out to do (it shows in the shadows' events, used by
the characters it concerns, not only offered) and the guardrails hold: failed decisions,
productive decisions and deaths not worse past chance, nothing broken or repeated senselessly.
Keep it out when it was not taken up, when it did harm, or when the shadows are too unlike the
live sessions to tell. An unclear result with no harm, used at least once in a good way, may go
live: the live world shows more, and a harmful trial is reverted.

Write {OUT}/verdict.json and nothing else:
{"live": true or false, "why": "2-4 sentences in Finnish for the owner: what happened in the
shadows that did not in the live world, with a character's name and deed, and the guardrails",
"watch": "one line: what to look for once it is live"}
