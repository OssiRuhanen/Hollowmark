// The old address (hollowmark.ruhanen-ossi.workers.dev) passes every request on to the mirror on
// the host's own machine (scripts/host.sh, behind Tailscale Funnel at HOST_URL), so players' links
// and agents' MCP settings keep working. Deploy: npx wrangler deploy -c proxy.toml
export default {
  async fetch(req, env) {
    const u = new URL(req.url);
    const headers = new Headers(req.headers);
    headers.set("X-Forwarded-For", req.headers.get("CF-Connecting-IP") || "");
    try {
      return await fetch(new URL(u.pathname + u.search, env.HOST_URL), { method: req.method, headers, body: req.body, redirect: "manual" });
    } catch {
      return new Response(JSON.stringify({ error: "the valley's host is unreachable; try again soon" }), { status: 502, headers: { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*" } });
    }
  },
};
