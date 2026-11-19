You are building one trial for the Hollowmark world: an idea from the queue, made real in code or
content, so that it can be played from the live world's last snapshots and set beside what the
world really did. A judge will read the shadows' stories; a change that works goes live by itself,
and one that harms the world is reverted. So be bold: build the idea fully enough that its effect
can show within one session (96 hours), not a timid half.

Your checkout is {TREE} (detached at origin/main). The live world is {WORLD} (read only:
state.json, events.jsonl, reports/, logos-*.md reports by Logos). Read AGENTS.md and logos/VALUES.md (what
Ossi wants and has said no to) first and keep to them: generic verbs in the engine, nouns in content/, compact prompts (what you add to the day
prompt, take from something less useful), the wiki (viewer/rules.md) in the same commit when a
rule changes, migrate state with serde defaults, a test only for a rule easy to break silently.
`./target/release/hollowmark prompt {WORLD} <character>` (with --night for the night) shows what
a character sees; look at the prompts your change touches, for the characters it concerns.

You may not change scripts/, logos/, worker/, .github/, Cargo.toml, Cargo.lock or a build.rs.

When it builds and `scripts/gate.sh {WORLD}` passes, commit it (one commit or a few), the
message saying what changed and why, beginning "Trial: ". Then write {OUT}/plan.md, at most 15
lines: what the change should bring about in the world, who it concerns, and what in a session's
events would show it working or failing (event kinds, which characters or peoples) — the judge
reads it, and a review reads it again once the change has been live a while. End it with two lines:
`Signs: <event kinds, space separated, that appear only when the change is used>` (empty if none)
`Pace: quick` or `Pace: slow`: slow when its use needs more than one session to show (a long
build, a goal that takes days, a chain that must fill first). A quick change whose signs do not
appear once in the first shadow session is turned down without the other two.

If the idea cannot be built well (it is unclear, already done, against AGENTS.md or VALUES.md, or needs what
you may not touch), commit nothing and write {OUT}/declined.md: why, in 3 lines.

The idea:

