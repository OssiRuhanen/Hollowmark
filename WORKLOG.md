# Worklog

Night of 2026-10-14/15. Built from scratch following `docs/decisions.md`.

## Done

- Rust engine (~3.3k lines): content as data, world state, 18 generic verbs,
  durations, validation at the edge, events archive, atomic state save.
- Character mind: compact day view with concrete options and goal hints,
  night reflection (memories, relations, knowledge, lessons, goals with
  targets, plan), morning planning for new characters, conversations inside
  one tick (parallel), retry once on a failed action with the reason.
- Social engine objects: offers, trades, debts with due dates, reputation,
  notices, faction goals by governance (council vs despot), raids, combat,
  permanent death.
- Skeleton minions with standing orders (gather, guard, raid).
- Hermes brain (Luna day, Astra night) and an offline scripted brain.
- Health report per session (decision mix, failures, travel bounces, key
  events, characters, economy, codebase size).
- Web viewer: map with moving tokens, people with thoughts, chronicle with
  filters, settlements, reports. `hollowmark serve`.

## Sessions run

(see below, newest last)
