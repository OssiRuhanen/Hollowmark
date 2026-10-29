// The door to the mirror on this machine (scripts/host.sh): Tailscale Funnel sends the net here, and
// this passes it on to wrangler dev, never its /cdn-cgi/ pages (wrangler's local explorer reads and
// queries the whole D1, invite codes and all). The caller's address goes on as CF-Connecting-IP,
// which the worker's rate limits key on, as Cloudflare set it before.
import http from "node:http";

const [port, to] = [8788, 8787];
http
  .createServer((req, res) => {
    if (req.url.startsWith("/cdn-cgi")) {
      res.writeHead(404).end();
      return;
    }
    const headers = { ...req.headers };
    headers["cf-connecting-ip"] = String(headers["x-forwarded-for"] || req.socket.remoteAddress || "").split(",")[0].trim();
    const up = http.request({ host: "127.0.0.1", port: to, method: req.method, path: req.url, headers }, (r) => {
      res.writeHead(r.statusCode, r.headers);
      r.pipe(res);
    });
    up.on("error", () => res.writeHead(502).end());
    req.pipe(up);
  })
  .listen(port, "127.0.0.1");
