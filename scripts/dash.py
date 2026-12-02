#!/usr/bin/env python3
"""Ossi's dashboard of a world: its health session by session, its peoples, what Logos changed and
the daily and weekly reviews, on one page behind the admin key (the user, Nov 15 2026: Logos goes
live by itself, so the world's state must be easy to follow every day).

It only reads the world's files; each morning it has scripts/daily.sh write the day's review.
Usage: scripts/dash.py <world dir> [port=8790]
On the net through Tailscale: tailscale serve --bg --set-path /dash http://127.0.0.1:8790
"""
import hashlib, hmac, html, json, os, re, subprocess, sys, threading, time, urllib.request
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

WORLD = Path(sys.argv[1]).resolve()
PORT = int(sys.argv[2]) if len(sys.argv) > 2 else 8790
REPO = Path(__file__).resolve().parent.parent
PAGE = Path(__file__).resolve().parent / "dash.html"
SESSIONS = 120
# The engine: this checkout's build, else Logos's (the dashboard runs from the host worktree, which has none).
BIN = next((b for b in (REPO / "target/release/hollowmark", REPO.parent / "hollowmark-logos/target/release/hollowmark") if b.exists()), "hollowmark")
DAILY_AT = 7  # the day's review is written after 07:00


def admin_key():
    for line in (Path.home() / ".config/hollowmark/host.env").read_text().splitlines():
        if line.startswith("ADMIN_KEY="):
            return line.split("=", 1)[1].strip().strip('"')
    sys.exit("no ADMIN_KEY in ~/.config/hollowmark/host.env")


KEY = admin_key()
TOKEN = hmac.new(KEY.encode(), b"dash", hashlib.sha256).hexdigest()
wrong = []  # times of wrong keys: twenty in an hour lock the door for the hour


def cached(fn):
    """Recompute only when the newest session report changes, or once a minute."""
    memo = {}

    def run():
        stamp = (newest_report(), int(time.time() // 60))
        if memo.get("stamp") != stamp:
            memo["value"], memo["stamp"] = fn(), stamp
        return memo["value"]

    run.cache_clear = memo.clear
    return run


def newest_report():
    ns = [int(m.group(1)) for p in (WORLD / "reports").glob("session-*.json") if (m := re.match(r"session-(\d+)\.json", p.name))]
    return max(ns, default=0)


def read_json(p):
    try:
        return json.loads(Path(p).read_text())
    except (OSError, ValueError):
        return None


def section(md, title):
    """A '## title' section of a health report, its lines."""
    m = re.search(r"^## " + re.escape(title) + r".*?$\n(.*?)(?=^## |\Z)", md, re.S | re.M)
    return [l[2:] if l.startswith("- ") else l for l in (m.group(1).strip().splitlines() if m else []) if l.strip()]


KINDS = ["death", "raid", "theft", "steal", "combat", "arson", "built", "deal", "council", "band", "poison", "wed", "defect", "market", "persuade"]


def sessions():
    last = newest_report()
    out = []
    for n in range(max(1, last - SESSIONS + 1), last + 1):
        p = WORLD / f"reports/session-{n}.json"
        j = read_json(p)
        if not j:
            continue
        md = (WORLD / f"reports/session-{n}.md").read_text() if (WORLD / f"reports/session-{n}.md").exists() else ""
        median = re.search(r"median (\d+) chars", md)
        # Reports before Nov 20 2026 counted kept deeds ("then") as decisions, all productive, none failed.
        then = 0 if "kept" in j else j.get("by_verb", {}).get("then", 0)
        d = max(j.get("decisions", 0) - then, 1)
        i = {k: v for k, v in (j.get("interest") or {}).items() if k != "signatures"}
        ev = j.get("events") or {}
        out.append({
            "n": n, "t": int(p.stat().st_mtime), "decisions": j.get("decisions", 0),
            "failed": round(100 * j.get("failed", 0) / d, 1), "productive": round(100 * (j.get("productive", 0) - then) / d, 1),
            "bounces": j.get("bounces", 0), "prompt": int(median.group(1)) if median else None, "deaths": (j.get("events") or {}).get("death", 0),
            "interest": i, "events": {k: ev.get(k, 0) for k in KINDS if ev.get(k)},
            # Reports before Dec 2 2026 have no thefts: theft + steal counted each burglary twice.
            "thefts": j.get("thefts"),
        })
    return out


def peoples():
    s = read_json(WORLD / "state.json") or {}
    chars = s.get("characters", {})
    out = []
    for fid, f in (s.get("factions") or {}).items():
        folk = [c for c in chars.values() if c.get("faction") == fid and c.get("alive")]
        if not folk and not f.get("treasury"):
            continue
        out.append({
            "id": fid, "name": f.get("name", fid), "folk": len(folk), "treasury": f.get("treasury", 0),
            "store": sum(v for k, v in (f.get("stockpile") or {}).items() if k != "coins"),
            "war": f.get("hostile", []), "allies": f.get("allies", []), "truces": list((f.get("truces") or {}).keys()),
            "aims": [a.get("text", a) if isinstance(a, dict) else a for a in f.get("aims", [])][:3],
            "players": sum(1 for c in folk if c.get("player")),
        })
    out.sort(key=lambda p: -p["folk"])
    return {
        "tick": s.get("tick", 0), "day": s.get("tick", 0) // 24 + 1, "peoples": out,
        "treaties": len(s.get("treaties", [])), "passes": [{k: p.get(k) for k in ("by", "to", "build", "craft", "count", "done", "site")} for p in s.get("passes", [])],
        "alive": sum(1 for c in chars.values() if c.get("alive")),
    }


def logos():
    """Logos's latest wakes from its reports, and the commits of the last day."""
    reps = sorted((WORLD / "reports").glob("logos-*.md"), key=lambda p: p.stat().st_mtime)[-12:]
    wakes = []
    for p in reversed(reps):
        t = p.read_text()
        live = re.search(r"\*\*Live:\*\* (.*)", t)
        no = re.search(r"\*\*Not applied:\*\* (.*)", t)
        first = next((l.strip("# ").strip() for l in t.splitlines()[1:] if l.strip() and not l.startswith("#")), "")
        wakes.append({"n": p.stem.split("-")[1], "t": int(p.stat().st_mtime), "live": live.group(1)[:220] if live else None,
                      "not": no.group(1)[:200] if no else None, "what": first[:300]})
    try:
        log = subprocess.run(["git", "-C", str(REPO), "log", "origin/main", "--since=26 hours ago", "--format=%ct\t%h\t%s"],
                             capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.SubprocessError):
        log = ""
    commits = [{"t": int(c[0]), "h": c[1], "s": c[2][:260], "logos": c[2].startswith("Logos")} for c in (l.split("\t", 2) for l in log.splitlines()) if len(c) == 3]
    return {"wakes": wakes, "commits": commits}


def loop():
    """Is the world playing: the loop's last lines, STOP, the local model's load."""
    lines = (WORLD / "cycle-sol.log").read_text(errors="replace").splitlines()[-400:] if (WORLD / "cycle-sol.log").exists() else []
    sess = [l for l in lines if re.match(r"\[\d\d:\d\d\] (session|Logos)", l)][-3:]
    ticks = [float(m.group(1)) for l in lines[-200:] if (m := re.search(r"tick done in ([\d.]+)s", l))]
    vllm = None
    try:
        m = urllib.request.urlopen("http://127.0.0.1:8001/metrics", timeout=2).read().decode()
        g = lambda k: sum(float(x) for x in re.findall(r"^vllm:" + k + r"\{[^}]*\} ([\d.e+]+)", m, re.M))
        vllm = {"running": g("num_requests_running"), "waiting": g("num_requests_waiting"), "done": g("request_success_total")}
    except Exception:
        pass
    lim = (WORLD / "limits.jsonl").read_text().splitlines()[-1:] if (WORLD / "limits.jsonl").exists() else []
    return {"stop": (WORLD / "STOP").exists(), "last": sess, "tick_s": round(sum(ticks) / len(ticks), 1) if ticks else None,
            "log_age": int(time.time() - (WORLD / "cycle-sol.log").stat().st_mtime) if (WORLD / "cycle-sol.log").exists() else None,
            "vllm": vllm, "codex_pct": (json.loads(lim[0]).get("to") if lim else None)}


def reviews():
    d = WORLD / "reviews"
    daily = sorted(d.glob("daily-*.md"))
    weekly = sorted(d.glob("review-*.md"))
    return {"daily": daily[-1].read_text() if daily else "", "daily_name": daily[-1].stem if daily else "",
            "weekly": [p.stem for p in weekly[-6:]][::-1], "dailies": [p.stem for p in daily[-14:]][::-1]}


def shadows():
    """Shadow trials (scripts/shadow.sh): a change replayed from w1's snapshots, beside what w1 did."""
    out = []
    for d in sorted((WORLD.parent / "lab/shadow").glob("*/"), key=lambda p: p.stat().st_mtime, reverse=True)[:8]:
        about = (d / "about.txt").read_text().splitlines() if (d / "about.txt").exists() else [""]
        c = read_json(d / "compare.json")
        marked = [{"k": k, **v} for k, v in (c or {}).get("metrics", {}).items() if (abs(v["z"]) >= 2 if v["z"] is not None else v["live"] != v["shadow"])]
        played = sum(1 for s in d.glob("s-*/reports/session-*.json") if s.stem.split("-")[1] == s.parent.parent.name[2:])
        out.append({"name": d.name, "change": about[0].removeprefix("change: "), "done": c is not None,
                    "played": played, "of": len(about) - 1, "marked": marked, "only": (c or {}).get("only_shadow", [])[:8]})
    return out


def trials():
    """The trial loop (scripts/trial.sh): ideas waiting, what became of each, what is live."""
    T = WORLD / "trials"
    log = [json.loads(l) for l in (T / "log.jsonl").read_text().splitlines()] if (T / "log.jsonl").exists() else []
    running = sorted((T / "runs").glob("*/")) if (T / "runs").exists() else []
    done = {e["id"] for e in log}
    now = [r.name for r in running if r.name not in done]
    return {"queue": [p.stem for p in sorted((T / "queue").glob("*.md"))] if (T / "queue").exists() else [],
            "running": now[-1:], "log": log[-15:][::-1], "stopped": (T / "STOP").exists()}


def sh(*cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


RUNS = re.compile(r"hollowmark run |lab\.sh|shadow\.sh|nightlab|wild\.sh|cycle\.sh|trial\.sh|chat\.sh|vllm|train|sft|dpo|finetune|research", re.I)


def work():
    """What is unfinished on the machine (the user, Nov 15 2026: "en muista mitä mulla on kesken"):
    what runs, and the worktrees holding changes not on origin/main."""
    procs = []
    for l in sh("ps", "-eo", "etimes=,args=").splitlines():
        t, _, args = l.strip().partition(" ")
        if RUNS.search(args) and "grep" not in args and not args.startswith(("bash -c", "/bin/sh -c", "timeout")):
            procs.append({"for": int(t), "what": re.sub(r"/home/\w+/(projects/)?", "~/", args)[:160]})
    trees = []
    for block in sh("git", "-C", str(REPO), "worktree", "list", "--porcelain").split("\n\n"):
        path = re.search(r"^worktree (.+)$", block, re.M)
        if not path or "/tmp/" in path.group(1):
            continue
        p = path.group(1)
        branch = re.search(r"^branch refs/heads/(.+)$", block, re.M)
        dirty = [l for l in sh("git", "-C", p, "status", "--porcelain", "-uno").splitlines() if l.strip()]
        ahead = sh("git", "-C", p, "rev-list", "--count", "origin/main..HEAD").strip()
        if dirty or (ahead not in ("", "0")):
            age = sh("git", "-C", p, "log", "-1", "--format=%ct").strip()
            trees.append({"path": p.replace(str(Path.home()), "~"), "branch": branch.group(1) if branch else "", "dirty": len(dirty),
                          "ahead": int(ahead or 0), "t": int(age or 0)})
    units = [u.split()[0] for u in sh("systemctl", "--user", "list-units", "hollowmark*", "--type=service", "--state=running", "--no-legend", "--plain").splitlines() if u.strip()]
    procs.sort(key=lambda p: -p["for"])
    trees.sort(key=lambda t: -t["t"])
    return {"procs": procs[:20], "trees": trees, "units": units}


def mirror(method, path, body=None):
    """The mirror's admin API (the site's own config, as `hollowmark site`)."""
    cfg = json.loads((Path.home() / ".config/hollowmark/site.json").read_text())
    req = urllib.request.Request(cfg["url"].rstrip("/") + path, method=method, data=None if body is None else json.dumps(body).encode(),
                                 headers={"Authorization": f"Bearer {cfg['key']}", "Content-Type": "application/json"})
    return json.load(urllib.request.urlopen(req, timeout=10))


def accounts():
    """Accounts made on the site that wait for Ossi's yes, each with those made from the same place, and the open seats."""
    try:
        codes, seats = mirror("GET", "/admin/codes"), mirror("POST", "/admin/seats", {})["seats"]
    except (OSError, ValueError, KeyError):
        return None
    waiting = [{"name": c["name"], "code": c["code"], "t": c["created"],
                "same": [o["name"] or o["code"] for o in codes if o["code"] != c["code"] and o.get("place") and o["place"] == c.get("place")]}
               for c in codes if c.get("state") == "waiting"]
    return {"waiting": waiting, "seats": seats, "named": sum(1 for c in codes if c.get("name") and not c.get("state"))}


def report_lists():
    md = (WORLD / f"reports/session-{newest_report()}.md")
    md = md.read_text() if md.exists() else ""
    return {k: section(md, k) for k in ("Fallen out of play", "New in the world", "Day models")}


data = cached(lambda: {"world": WORLD.name, "now": int(time.time()), "sessions": sessions(), "state": peoples(), "logos": logos(),
                       "loop": loop(), "reviews": reviews(), "lists": report_lists(), "shadows": shadows(), "trials": trials(), "work": work(), "accounts": accounts()})


def daily_writer():
    """After DAILY_AT each day, once, the day's review (scripts/daily.sh, an Opus run that only reads)."""
    while True:
        today = datetime.now().strftime("%F")
        if datetime.now().hour >= DAILY_AT and not (WORLD / f"reviews/daily-{today}.md").exists() and not (WORLD / "reviews/daily.lock").exists():
            (WORLD / "reviews").mkdir(exist_ok=True)
            (WORLD / "reviews/daily.lock").write_text(today)
            try:
                subprocess.run([str(REPO / "scripts/daily.sh"), str(WORLD)], timeout=3600, capture_output=True)
            except (OSError, subprocess.SubprocessError):
                pass
            (WORLD / "reviews/daily.lock").unlink(missing_ok=True)
            # A failed run tries again in an hour, not at once.
            if not (WORLD / f"reviews/daily-{today}.md").exists():
                time.sleep(3600)
        time.sleep(600)


class Door(BaseHTTPRequestHandler):
    def send(self, code, body, kind="text/html; charset=utf-8", extra=()):
        b = body.encode() if isinstance(body, str) else body
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Robots-Tag", "noindex")
        for k, v in extra:
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(b)

    def authed(self):
        c = self.headers.get("Cookie", "")
        m = re.search(r"(?:^|; )dash=([0-9a-f]+)", c)
        return bool(m) and hmac.compare_digest(m.group(1), TOKEN)

    def do_GET(self):
        u = urlparse(self.path)
        path = u.path.removeprefix("/dash").rstrip("/") or "/"
        if path == "/login":
            return self.send(200, LOGIN)
        if not self.authed():
            return self.send(303, "", extra=[("Location", "/dash/login")])
        if path == "/":
            return self.send(200, PAGE.read_text())
        if path == "/data.json":
            return self.send(200, json.dumps(data()), "application/json")
        if m := re.fullmatch(r"/review/((?:daily|review)-[\d-]+)", path):
            p = WORLD / f"reviews/{m.group(1)}.md"
            if p.exists():
                return self.send(200, p.read_text(), "text/plain; charset=utf-8")
        if m := re.fullmatch(r"/trial/([\w.-]+)", path):
            d = WORLD / f"trials/runs/{m.group(1)}"
            if d.is_dir():
                parts = [f"# {f.name}\n\n{(d / f.name).read_text()[:20000]}" for f in sorted(d.iterdir()) if f.name in ("idea.md", "plan.md", "declined.md", "verdict.json", "compare.md", "commits.txt")]
                return self.send(200, "\n\n".join(parts), "text/plain; charset=utf-8")
        if m := re.fullmatch(r"/shadow/([\w.-]+)", path):
            p = WORLD.parent / f"lab/shadow/{m.group(1)}/compare.md"
            if p.exists():
                return self.send(200, p.read_text(), "text/plain; charset=utf-8")
        self.send(404, "not found", "text/plain")

    def do_POST(self):
        """The key comes by form, never in the address (it would stay in history and logs)."""
        path = urlparse(self.path).path.rstrip("/")
        if path == "/dash/idea" and self.authed():
            # Ossi's idea for the trial loop; same-site only (the cookie is SameSite=Strict).
            body = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 20000)).decode(errors="replace")
            text = (parse_qs(body).get("idea") or [""])[0].strip()
            if text:
                (WORLD / "trials/queue").mkdir(parents=True, exist_ok=True)
                slug = re.sub(r"[^a-z0-9]+", "-", text.lower())[:30].strip("-") or "idea"
                (WORLD / f"trials/queue/ossi-{time.strftime('%m%d-%H%M')}-{slug}.md").write_text(text + "\n\n(Ossi, from the dashboard)\n")
                data.cache_clear()
            return self.send(303, "", extra=[("Location", "/dash/#trials")])
        if path == "/dash/account" and self.authed():
            # Let an account in, turn it away, or set the seats for new ones (SameSite=Strict cookie: same-site only).
            body = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 4096)).decode(errors="replace")
            f = {k: v[0] for k, v in parse_qs(body).items()}
            try:
                if f.get("state") in ("open", "refused") and f.get("who"):
                    mirror("POST", "/admin/accounts", {"who": f["who"], "state": f["state"]})
                elif f.get("seats", "").isdigit():
                    mirror("POST", "/admin/seats", {"n": int(f["seats"])})
            except (OSError, ValueError):
                pass
            data.cache_clear()
            return self.send(303, "", extra=[("Location", "/dash/#accounts")])
        if path == "/dash/code" and self.authed():
            # A new invite code for a friend (the user asked for one by hand a dozen times).
            out = sh(str(BIN), "site", "codes", "--new", "1")
            return self.send(200, f"<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><pre style='font:18px monospace;padding:16px'>{html.escape(out or 'Ei onnistunut.')}</pre><a href=/dash/>takaisin</a>")
        if path != "/dash/login":
            return self.send(404, "not found", "text/plain")
        body = self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 4096)).decode(errors="replace")
        key = (parse_qs(body).get("key") or [""])[0]
        now = time.time()
        wrong[:] = [t for t in wrong if now - t < 3600]
        if len(wrong) < 20 and hmac.compare_digest(key.encode(), KEY.encode()):
            return self.send(303, "", extra=[("Location", "/dash/"), ("Set-Cookie", f"dash={TOKEN}; Path=/dash; Max-Age=31536000; HttpOnly; Secure; SameSite=Strict")])
        wrong.append(now)
        self.send(200, LOGIN.replace("<form", "<p>Väärä avain.</p><form"))

    def log_message(self, *a):
        pass


LOGIN = """<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Hollowmark dashboard</title><style>body{font:16px system-ui;max-width:420px;margin:15vh auto;padding:0 16px;background:#f6f5f2;color:#222}
@media(prefers-color-scheme:dark){body{background:#16161a;color:#ddd}input{background:#222;color:#ddd;border-color:#444}}
input{font:inherit;padding:10px;width:100%;box-sizing:border-box;border:1px solid #bbb;border-radius:8px;margin:8px 0}</style>
<h1>Hollowmark</h1><form method=post action=/dash/login><input name=key type=password placeholder="Admin key" autofocus><input type=submit value="Avaa"></form>"""

if __name__ == "__main__":
    threading.Thread(target=daily_writer, daemon=True).start()
    ThreadingHTTPServer(("127.0.0.1", PORT), Door).serve_forever()
