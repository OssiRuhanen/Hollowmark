#!/usr/bin/env bash
# Paint building kinds for the map (Workers AI, through the mirror's admin route): every kind in
# content/buildings.json that has no painting yet, or the kinds named (painted again).
# Usage: scripts/paint-buildings.sh [kind ...]
set -euo pipefail
cfg=$HOME/.config/hollowmark/site.json
url=$(python3 -c "import json;print(json.load(open('$cfg'))['url'].rstrip('/'))")
key=$(python3 -c "import json;print(json.load(open('$cfg'))['key'])")
kinds=$(python3 - "$url" "$@" <<'EOF'
import json, sys, urllib.request
url, named = sys.argv[1], sys.argv[2:]
have = json.load(urllib.request.urlopen(url + "/api/art"))
b = json.load(open("content/buildings.json"))
for k, d in b.items():
    if (k in named) if named else (k not in have):
        print(k + "\t" + d.get("name", k))
EOF
)
[ -z "$kinds" ] && { echo "nothing to paint"; exit 0; }
while IFS=$'\t' read -r kind name; do
  printf '%s ... ' "$kind"
  curl -sf -X POST "$url/admin/art/$kind" -H "Authorization: Bearer $key" -H "Content-Type: application/json" \
    -d "$(python3 -c 'import json,sys;print(json.dumps({"name":sys.argv[1]}))' "$name")" && echo || echo "failed"
done <<< "$kinds"
