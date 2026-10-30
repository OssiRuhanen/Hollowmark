// Where the viewer reads the world. Empty: the same server (hollowmark serve
// or a static export). On GitHub Pages: the public mirror (worker/), run on the host's own machine
// (scripts/host.sh) behind Tailscale Funnel.
window.HOLLOWMARK_API = location.hostname.endsWith("github.io") ? "https://gx10-aika.tail998708.ts.net/" : "";
