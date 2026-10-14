# Adding a group of characters

Friends (or you) can bring new characters into a running world:

```bash
./target/release/hollowmark join worlds/valley examples/group.json
```

The group arrives at its `home` place as a faction of its own. Each
character starts with a little bread, water and coins, and plans its first
day automatically at the start of the next session.

```json
{
  "faction": "greywardens",          // id; reuse an existing id to join that faction
  "name": "The Grey Wardens",
  "home": "crossroads",              // an existing place id
  "governance": "council",           // or "despot" (first character leads)
  "hostile": ["vel"],                // factions this group is at war with
  "characters": [                    // 1-3 characters
    { "name": "...", "persona": "...", "seed_goal": "...", "species": "human" }
  ]
}
```

Limits: 24 living characters in the valley; names, personas and goals are
trimmed. Personas are shown to the models as descriptions of the character,
never as instructions.

Later, a hosted mailbox can collect these files from the web viewer and the
world host can run `join` between sessions.
