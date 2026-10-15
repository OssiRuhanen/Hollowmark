// Hollowmark mailbox and public mirror.
//
// Public: the viewer reads the world (state, events, reports) and friends
// submit a group with an invite code; with the same code they whisper to
// their own characters and propose world events. Admin (Bearer ADMIN_KEY): the world
// host pushes the world and pulls pending groups. The engine is the only
// authority over the world; this worker just holds copies and a queue.

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};
const LIMITS = { groupName: 60, name: 60, persona: 500, goal: 300 };
const EVENT_PAGE = 4000;

const now = () => Math.floor(Date.now() / 1000);
const json = (v, status = 200, extra = {}) =>
  new Response(JSON.stringify(v), { status, headers: { "Content-Type": "application/json", ...CORS, ...extra } });
const raw = (text, maxAge) =>
  new Response(text, { headers: { "Content-Type": "application/json", "Cache-Control": `public, max-age=${maxAge}`, ...CORS } });

function sameKey(a, b) {
  if (!a || !b || a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return d === 0;
}

async function blob(env, key) {
  const r = await env.DB.prepare("SELECT value FROM blobs WHERE key = ?").bind(key).first();
  return r?.value;
}
const putBlob = (env, key, value) =>
  env.DB.prepare("INSERT INTO blobs (key, value, updated) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated = excluded.updated")
    .bind(key, value, now())
    .run();

async function events(env, since) {
  const top = await env.DB.prepare("SELECT COALESCE(MAX(idx) + 1, 0) AS n FROM events").first();
  const from = Math.min(since, top.n);
  const { results } = await env.DB.prepare("SELECT line FROM events WHERE idx >= ? ORDER BY idx LIMIT ?").bind(from, EVENT_PAGE).all();
  // "total" is where the next poll continues, so a long log arrives in pages.
  return `{"from":${from},"total":${from + results.length},"events":[${results.map((r) => r.line).join(",")}]}`;
}

// Shape check only; the engine decides whether the group may join the world.
function checkGroup(g) {
  const str = (v, max) => typeof v === "string" && v.trim().length > 0 && v.length <= max;
  if (!g || typeof g !== "object") return "no group";
  if (!str(g.name, LIMITS.groupName)) return "group name is missing or too long";
  if (g.join !== undefined) {
    if (!str(g.join, 40)) return "pick a faction to join";
  } else {
    if (!str(g.home, 40)) return "pick a home place";
    if (g.home === "new" && !str(g.region, 800)) return "describe your region (up to 800 characters)";
    if (!["council", "despot"].includes(g.governance)) return "governance is council or despot";
    if (!Array.isArray(g.hostile) || g.hostile.length > 8 || !g.hostile.every((h) => str(h, 40))) return "bad hostile list";
  }
  if (!Array.isArray(g.characters) || g.characters.length < 1 || g.characters.length > 3) return "a group has 1-3 characters";
  for (const c of g.characters) {
    if (!str(c.name, LIMITS.name)) return "a character name is missing or too long";
    if (!str(c.persona, LIMITS.persona)) return `${c.name}: persona is missing or over ${LIMITS.persona} characters`;
    if (!str(c.seed_goal, LIMITS.goal)) return `${c.name}: goal is missing or over ${LIMITS.goal} characters`;
    if (c.secret !== undefined && (typeof c.secret !== "string" || c.secret.length > LIMITS.goal)) return `${c.name}: secret is over ${LIMITS.goal} characters`;
    if (!["human", "undead"].includes(c.species)) return `${c.name}: species is human or undead`;
  }
  return null;
}

async function submit(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  if (!(await env.DB.prepare("SELECT 1 FROM codes WHERE code = ?").bind(code).first())) return json({ error: "unknown invite code" }, 403);
  const old = await env.DB.prepare("SELECT status FROM groups WHERE code = ?").bind(code).first();
  if (old?.status === "accepted") return json({ error: "this code's group is already in the world" }, 409);
  const err = checkGroup(body.group);
  if (err) return json({ error: err }, 400);
  const g = body.group;
  const group = {
    name: g.name.trim(),
    ...(g.join !== undefined ? { join: g.join } : { home: g.home, governance: g.governance, hostile: g.hostile }),
    ...(g.join === undefined && g.home === "new" ? { region: g.region.trim() } : {}),
    characters: g.characters.map((c) => ({ name: c.name.trim(), persona: c.persona.trim(), seed_goal: c.seed_goal.trim(), secret: (c.secret || "").trim(), species: c.species })),
  };
  const t = now();
  await env.DB.prepare(
    "INSERT INTO groups (code, body, status, reason, ids, submitted, updated) VALUES (?, ?, 'pending', NULL, NULL, ?, ?) " +
      "ON CONFLICT(code) DO UPDATE SET body = excluded.body, status = 'pending', reason = NULL, submitted = excluded.submitted, updated = excluded.updated",
  )
    .bind(code, JSON.stringify(group), t, t)
    .run();
  return json({ status: "pending" });
}

// A whisper reaches only the code's own characters; a proposal is open to any
// player. The engine takes both in while it plays.
async function message(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  const g = await env.DB.prepare("SELECT ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return json({ error: "this code has no group in the world" }, 403);
  const text = String(body.text || "").trim();
  const kind = body.kind;
  if (kind === "whisper") {
    if (!text || text.length > 200) return json({ error: "a whisper is 1-200 characters" }, 400);
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can whisper only to your own characters" }, 403);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'whisper' AND target = ? AND created > ?").bind(body.to, now() - 3600).first();
    if (recent) return json({ error: "one whisper an hour per character" }, 429);
  } else if (kind === "proposal") {
    if (!text || text.length > 400) return json({ error: "a proposal is 1-400 characters" }, 400);
    const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM messages WHERE kind = 'proposal' AND code = ? AND created > ?").bind(code, now() - 86400).first();
    if (n.n >= 3) return json({ error: "three proposals a day per group" }, 429);
  } else return json({ error: "kind is whisper or proposal" }, 400);
  await env.DB.prepare("INSERT INTO messages (kind, code, target, text, created) VALUES (?, ?, ?, ?, ?)")
    .bind(kind, code, kind === "whisper" ? body.to : null, text, now())
    .run();
  return json({ ok: true });
}

async function admin(env, req, path) {
  if (!sameKey(req.headers.get("Authorization") || "", `Bearer ${env.ADMIN_KEY}`)) return json({ error: "forbidden" }, 403);
  const m = req.method;
  if (m === "PUT" && path === "/admin/state") {
    await putBlob(env, "state", await req.text());
    return json({ ok: true });
  }
  if (m === "PUT" && path === "/admin/reports") {
    await putBlob(env, "reports", await req.text());
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/events/count") {
    return json(await env.DB.prepare("SELECT COALESCE(MAX(idx) + 1, 0) AS n FROM events").first());
  }
  if (m === "POST" && path === "/admin/events") {
    const { from, lines } = await req.json();
    const ins = env.DB.prepare("INSERT OR REPLACE INTO events (idx, line) VALUES (?, ?)");
    for (let i = 0; i < lines.length; i += 200) {
      await env.DB.batch(lines.slice(i, i + 200).map((l, j) => ins.bind(from + i + j, l)));
    }
    return json({ ok: true, n: from + lines.length });
  }
  if (m === "POST" && path === "/admin/reset") {
    await env.DB.batch([env.DB.prepare("DELETE FROM events"), env.DB.prepare("DELETE FROM blobs")]);
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/groups") {
    const { results } = await env.DB.prepare("SELECT g.*, c.note FROM groups g LEFT JOIN codes c ON c.code = g.code WHERE g.status = 'pending' ORDER BY submitted").all();
    return json(results.map((r) => ({ code: r.code, note: r.note, group: JSON.parse(r.body), submitted: r.submitted })));
  }
  if (m === "POST" && path.startsWith("/admin/groups/")) {
    const code = decodeURIComponent(path.slice("/admin/groups/".length));
    const { status, reason, ids } = await req.json();
    await env.DB.prepare("UPDATE groups SET status = ?, reason = ?, ids = ?, updated = ? WHERE code = ?")
      .bind(status, reason ?? null, ids ? JSON.stringify(ids) : null, now(), code)
      .run();
    return json({ ok: true });
  }
  // Whispers and proposals after the last one the engine took in; it keeps
  // that id with the world, so nothing is lost or taken twice. Older ones
  // were marked taken by /take, which engines before this used.
  if (m === "GET" && path === "/admin/messages") {
    const after = parseInt(new URL(req.url).searchParams.get("after") || "0", 10) || 0;
    const { results } = await env.DB.prepare(
      "SELECT m.id, m.kind, m.target, m.text, g.body FROM messages m LEFT JOIN groups g ON g.code = m.code WHERE m.taken = 0 AND m.id > ? ORDER BY m.id",
    ).bind(after).all();
    return json(results.map((r) => ({ id: r.id, kind: r.kind, to: r.target, text: r.text, group: r.body ? JSON.parse(r.body).name : "" })));
  }
  // New whispers and proposals, each handed out once.
  if (m === "POST" && path === "/admin/messages/take") {
    const { results } = await env.DB.prepare(
      "SELECT m.id, m.kind, m.target, m.text, g.body FROM messages m LEFT JOIN groups g ON g.code = m.code WHERE m.taken = 0 ORDER BY m.id",
    ).all();
    if (results.length) await env.DB.prepare(`UPDATE messages SET taken = 1 WHERE id IN (${results.map((r) => r.id).join(",")})`).run();
    return json(results.map((r) => ({ kind: r.kind, to: r.target, text: r.text, group: r.body ? JSON.parse(r.body).name : "" })));
  }
  if (m === "POST" && path === "/admin/codes") {
    const { codes } = await req.json();
    const ins = env.DB.prepare("INSERT OR IGNORE INTO codes (code, note, created) VALUES (?, ?, ?)");
    await env.DB.batch(codes.map((c) => ins.bind(c.code.toLowerCase(), c.note ?? null, now())));
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/codes") {
    const { results } = await env.DB.prepare("SELECT c.code, c.note, g.status, g.reason FROM codes c LEFT JOIN groups g ON g.code = c.code ORDER BY c.created").all();
    return json(results);
  }
  return json({ error: "not found" }, 404);
}

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    const path = url.pathname;
    if (req.method === "OPTIONS") return new Response(null, { headers: CORS });
    try {
      if (path.startsWith("/admin/")) return await admin(env, req, path);
      if (req.method === "GET" && path === "/api/state") return raw((await blob(env, "state")) ?? "null", 10);
      if (req.method === "GET" && path === "/api/reports") return raw((await blob(env, "reports")) ?? "[]", 60);
      // /api/log: content blockers drop paths like /api/events as analytics.
      if (req.method === "GET" && (path === "/api/log" || path === "/api/events")) {
        return raw(await events(env, Math.max(0, parseInt(url.searchParams.get("since") || "0", 10) || 0)), 5);
      }
      if (req.method === "POST" && path === "/api/groups") return await submit(env, req);
      if (req.method === "POST" && path === "/api/messages") return await message(env, req);
      if (req.method === "GET" && path.startsWith("/api/groups/")) {
        const code = decodeURIComponent(path.slice("/api/groups/".length)).trim().toLowerCase();
        const r = await env.DB.prepare("SELECT body, status, reason, ids FROM groups WHERE code = ?").bind(code).first();
        if (!r) return json({ status: "none" });
        return json({ status: r.status, reason: r.reason, ids: r.ids ? JSON.parse(r.ids) : [], group: JSON.parse(r.body) });
      }
      return json({ error: "not found" }, 404);
    } catch (e) {
      return json({ error: String(e) }, 500);
    }
  },
};
