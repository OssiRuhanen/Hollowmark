# Public site

```
friends ──> GitHub Pages (viewer/, static)
                │  GET world, POST group
                ▼
          Cloudflare worker + D1 (worker/): world copy, invite codes, group queue
                ▲
                │  run --publish: take groups in at session start, push after ticks
          world host (hollowmark run)
```

The engine is the only authority over the world. The worker holds a copy
(state, events, reports) and a queue of submitted groups.

## Setup (once)

```bash
cd worker
npx wrangler login
npx wrangler d1 create hollowmark          # put the database_id in wrangler.toml
npx wrangler d1 execute hollowmark --remote --file schema.sql
openssl rand -hex 32                       # the admin key
npx wrangler secret put ADMIN_KEY
npx wrangler deploy                        # prints https://hollowmark.<you>.workers.dev
```

Write `~/.config/hollowmark/site.json` (mode 600):
`{"url": "https://hollowmark.<you>.workers.dev", "key": "<admin key>"}`
and put the worker URL in `viewer/config.js`. GitHub Pages publishes
`viewer/` on every push (`.github/workflows/pages.yml`).

## Use

- `hollowmark site sync worlds/w1` - make w1 the public world.
- `hollowmark site codes --new 3 --note "for Matti"` - invite codes; `site codes` lists them with their group's status.
- `hollowmark run worlds/w1 --publish` - takes pending groups in before the session, then pushes the world every 30 s and at the end.
- `hollowmark site groups worlds/w1` - take groups in now (never while that world runs).

A submitted group always founds a new faction; a name that matches an
existing faction, an unknown home or a full valley is rejected with a
reason the sender sees and can fix.

Free-tier budget: D1 allows 100k row writes a day; a run pushes one state row
per 30 s plus one row per event.
