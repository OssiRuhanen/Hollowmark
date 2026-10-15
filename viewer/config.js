// Where the viewer reads the world. Empty: the same server (hollowmark serve
// or a static export). On GitHub Pages: the public mirror (worker/).
window.HOLLOWMARK_API = location.hostname.endsWith("github.io") ? "https://hollowmark.WORKERS_SUBDOMAIN.workers.dev/" : "";
