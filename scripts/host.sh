#!/bin/bash
# The mirror on this machine: the worker's own code under workerd (wrangler dev), D1 a local SQLite
# in ~/hollowmark-host/state, the viewer served beside it. It runs from the ../hollowmark-host
# worktree, so going live is `git -C ../hollowmark-host reset --hard origin/main` (wrangler reloads).
# Tailscale Funnel puts port 8788 (worker/host-front.mjs, which keeps wrangler's /cdn-cgi/ pages off
# the net) on the net; the old workers.dev worker (worker/proxy.js) passes on to it.
# Secrets (ADMIN_KEY, GOD_CODES) are in ~/.config/hollowmark/host.env.
set -e
tree="${HOLLOWMARK_HOST_TREE:-$(dirname "$0")/../../hollowmark-host}"
cd "$tree/worker"
node host-front.mjs &
trap 'kill $!' EXIT
npx wrangler dev --ip 127.0.0.1 --port 8787 --assets ../viewer \
  --persist-to "$HOME/hollowmark-host/state" --env-file "$HOME/.config/hollowmark/host.env" \
  --show-interactive-dev-session=false
