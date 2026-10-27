// Hollowmark mailbox and public mirror.
//
// Public: the viewer reads the world (state, a lean state, events, reports, lives, painted buildings) and friends
// submit a group with an invite code; with the same code they whisper to
// their own characters, propose world events and ask Logos about the world. Admin (Bearer ADMIN_KEY): the world
// host pushes the world and pulls pending groups. Portraits live here only:
// a player uploads one or Workers AI paints it from the character's story. The engine is the only
// authority over the world; this worker just holds copies and a queue.

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};
const LIMITS = { groupName: 60, name: 60, persona: 500, goal: 300 };
// A code keeps up to six living characters in at most two peoples of its own; a group arrives with 1-3.
const MAX_CHARS = 6;
const GROUP_CHARS = 3;
const MAX_PEOPLES = 2;
const EVENT_PAGE = 4000;
// Events are kept 500 to a row: one row each sent a line cost ~95,000 D1 row writes
// a day (the free tier allows 100,000), a page a row costs one write per push.
const LINES = 500;
const PORTRAIT_BYTES = 400000;
// Seconds before a character can be painted again.
const PAINT_EVERY = 600;
// Questions to Logos: each costs a model call on the world's host (~$0.9 with Opus), so a code
// asks 30 a day at most (one waiting at a time, so a talk goes at Logos's pace) and the whole site 100.
const ASKS_A_DAY = 30;
const ALL_ASKS_A_DAY = 100;
// Feedback to the world's keepers: anyone may send it, the whole site 200 a day.
const FEEDBACK_A_DAY = 200;
// The tavern, where players with a code talk to each other: 300 lines a day per code, one each 3 s.
const TALK_A_DAY = 300;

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

// The world as the engine last pushed it, with its push time as an ETag: a viewer asking
// again before the next push (pushes come every 30 s, polls every 15 s) gets a bare 304.
async function world(env, req, key) {
  const t = await env.DB.prepare("SELECT updated FROM blobs WHERE key = ?").bind(key).first();
  // No state yet reads as null, as it always has; no lean state is a 404, so the viewer takes the whole.
  if (!t) return key === "state" ? raw("null", 10) : json({ error: "not pushed yet" }, 404);
  const tag = `"${t.updated}"`, h = { "Content-Type": "application/json", "Cache-Control": "no-cache", ETag: tag, ...CORS };
  if (req.headers.get("If-None-Match") === tag) return new Response(null, { status: 304, headers: h });
  return new Response(await blob(env, key), { headers: h });
}
const putBlob = (env, key, value) =>
  env.DB.prepare("INSERT INTO blobs (key, value, updated) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated = excluded.updated")
    .bind(key, value, now())
    .run();

// Lines held from the start; a gap (pages written after a deploy by an engine that kept
// counting) reads as none, so the engine's next start sends the whole log and fills it.
// Kept in a blob: counting the pages read every one of them on each viewer's poll, and
// 640 pages every 15 s ran through D1's 5 million free reads a day (2026-10-18).
async function eventCount(env) {
  const kept = await blob(env, "event_count");
  if (kept != null) return +kept;
  const last = await env.DB.prepare("SELECT page, lines FROM event_pages ORDER BY page DESC LIMIT 1").first();
  if (!last) return 0;
  const pages = await env.DB.prepare("SELECT COUNT(*) AS n FROM event_pages").first();
  const n = pages.n === last.page + 1 ? last.page * LINES + last.lines.split("\n").length : 0;
  await putBlob(env, "event_count", String(n));
  return n;
}

async function events(env, since) {
  const count = await eventCount(env);
  const from = Math.min(since, count);
  const first = Math.floor(from / LINES);
  const { results } = await env.DB.prepare("SELECT page, lines FROM event_pages WHERE page >= ? ORDER BY page LIMIT ?").bind(first, Math.ceil(EVENT_PAGE / LINES) + 1).all();
  // Only the lines held from the start, never a gap's empty places: a page written past a
  // gap after the deploy sent "[,,,]" and the viewer could not read the log at all.
  const lines = results.flatMap((r) => r.lines.split("\n")).slice(from - first * LINES, from - first * LINES + Math.min(EVENT_PAGE, count - from));
  // "total" is where the next poll continues, so a long log arrives in pages.
  return `{"from":${from},"total":${from + lines.length},"events":[${lines.join(",")}]}`;
}

const str = (v, max) => typeof v === "string" && v.trim().length > 0 && v.length <= max;

// Shape check only; the engine decides whether the group may join the world.
function checkGroup(g) {
  if (!g || typeof g !== "object") return "no group";
  if (!str(g.name, LIMITS.groupName)) return "group name is missing or too long";
  if (g.join !== undefined) {
    if (!str(g.join, 40)) return "pick a faction to join";
  } else {
    if (!str(g.home, 40)) return "pick a home place";
    if (g.home === "new" && !str(g.region, 800)) return "describe your region (up to 800 characters)";
    if (!["council", "despot"].includes(g.governance)) return "governance is council or despot";
    if (!Array.isArray(g.hostile) || g.hostile.length > 8 || !g.hostile.every((h) => str(h, 40))) return "bad hostile list";
    if (g.sigil !== undefined && (typeof g.sigil !== "string" || g.sigil.length > 8)) return "a sigil is one emoji";
  }
  if (!Array.isArray(g.characters) || g.characters.length < 1 || g.characters.length > GROUP_CHARS) return `a group has 1-${GROUP_CHARS} characters`;
  for (const c of g.characters) {
    const err = checkChar(c);
    if (err) return err;
  }
  return null;
}

function checkChar(c) {
  if (!c || typeof c !== "object") return "no character";
  if (!str(c.name, LIMITS.name)) return "a character name is missing or too long";
  if (!str(c.persona, LIMITS.persona)) return `${c.name}: persona is missing or over ${LIMITS.persona} characters`;
  if (!str(c.seed_goal, LIMITS.goal)) return `${c.name}: goal is missing or over ${LIMITS.goal} characters`;
  if (c.secret !== undefined && (typeof c.secret !== "string" || c.secret.length > LIMITS.goal)) return `${c.name}: secret is over ${LIMITS.goal} characters`;
  if (!["human", "undead"].includes(c.species)) return `${c.name}: species is human or undead`;
  if (c.portrait !== undefined && c.portrait !== "auto" && !image(c.portrait)) return `${c.name}: a portrait is a JPEG, PNG or WebP under ${PORTRAIT_BYTES / 1000} kB`;
  return null;
}

const cleanChar = (c) => ({ name: c.name.trim(), persona: c.persona.trim(), seed_goal: c.seed_goal.trim(), secret: (c.secret || "").trim(), species: c.species });
const portraitOf = (c) => (c.portrait === "auto" ? { mime: "auto", data: "" } : c.portrait && image(c.portrait));

// A player adds a character to their group in the world, while it keeps fewer
// than six living; a dead one frees its place (players' dead have no heirs). With
// `found` the character founds the code's second people instead of joining one.
async function addCharacter(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  const g = await env.DB.prepare("SELECT body, ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return json({ error: "this code has no group in the world" }, 403);
  const err = checkChar(body.character);
  if (err) return json({ error: err }, 400);
  const join = body.join === undefined || body.join === "" ? undefined : body.join;
  if (join !== undefined && !str(join, 40)) return json({ error: "pick a faction to join" }, 400);
  const f = body.found;
  let found;
  if (f !== undefined) {
    const ferr = f && f.home === "new" ? "a second people settles in the known valley" : checkGroup({ ...f, characters: [body.character] });
    if (ferr) return json({ error: ferr }, 400);
    if ((await founded(env, code)) >= MAX_PEOPLES) return json({ error: `a code founds at most ${MAX_PEOPLES} peoples` }, 409);
    found = { name: f.name.trim(), home: f.home, governance: f.governance, hostile: f.hostile, sigil: (f.sigil || "").trim() };
  }
  const state = JSON.parse((await blob(env, "state")) ?? "null");
  const living = JSON.parse(g.ids || "[]").filter((id) => state?.characters?.[id]?.alive).length;
  const waiting = (await env.DB.prepare("SELECT COUNT(*) AS n FROM additions WHERE code = ? AND status = 'pending'").bind(code).first()).n;
  if (living + waiting >= MAX_CHARS) return json({ error: `a code keeps at most ${MAX_CHARS} living characters` }, 409);
  const t = now();
  const r = await env.DB.prepare("INSERT INTO additions (code, body, status, submitted, updated) VALUES (?, ?, 'pending', ?, ?)")
    .bind(code, JSON.stringify({ ...cleanChar(body.character), ...(found ? { found } : join ? { join } : {}) }), t, t)
    .run();
  const img = portraitOf(body.character);
  if (img) await putPortrait(env, `pending:add:${r.meta.last_row_id}`, img).run();
  return json({ status: "pending" });
}

// The code's characters who founded a people (its first group, unless it joined one, and a second
// people's founder): an aim from the voice goes to the people of one of them.
async function founders(env, code, g) {
  const { results } = await env.DB.prepare("SELECT body, cid FROM additions WHERE code = ? AND status = 'accepted'").bind(code).all();
  const joined = results.filter((a) => JSON.parse(a.body).join !== undefined).map((a) => a.cid);
  const found = results.filter((a) => JSON.parse(a.body).found !== undefined).map((a) => a.cid);
  const first = JSON.parse(g.body).join === undefined ? JSON.parse(g.ids || "[]") : [];
  return [...first.filter((id) => !joined.includes(id) && !found.includes(id)), ...found];
}

// Peoples a code has founded: its first group, and any second one sent or taken in.
async function founded(env, code) {
  const r = await env.DB.prepare("SELECT COUNT(*) AS n FROM additions WHERE code = ? AND status IN ('pending', 'accepted') AND json_extract(body, '$.found') IS NOT NULL").bind(code).first();
  return 1 + r.n;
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
    ...(g.join !== undefined ? { join: g.join } : { home: g.home, governance: g.governance, hostile: g.hostile, sigil: (g.sigil || "").trim() }),
    ...(g.join === undefined && g.home === "new" ? { region: g.region.trim() } : {}),
    characters: g.characters.map(cleanChar),
  };
  const t = now();
  await env.DB.prepare(
    "INSERT INTO groups (code, body, status, reason, ids, submitted, updated) VALUES (?, ?, 'pending', NULL, NULL, ?, ?) " +
      "ON CONFLICT(code) DO UPDATE SET body = excluded.body, status = 'pending', reason = NULL, submitted = excluded.submitted, updated = excluded.updated",
  )
    .bind(code, JSON.stringify(group), t, t)
    .run();
  // Portraits wait beside the group until it is taken in and its characters have ids.
  await env.DB.batch([
    env.DB.prepare("DELETE FROM portraits WHERE id LIKE ?").bind(`pending:${code}:%`),
    ...g.characters.flatMap((c, i) => {
      const img = portraitOf(c);
      return img ? [putPortrait(env, `pending:${code}:${i}`, img)] : [];
    }),
  ]);
  return json({ status: "pending" });
}

// A data URL from the viewer, which shrinks the picture first.
function image(url) {
  const m = /^data:(image\/(?:jpeg|png|webp));base64,([A-Za-z0-9+/=]+)$/.exec(String(url || ""));
  if (!m || (m[2].length * 3) / 4 > PORTRAIT_BYTES) return null;
  const magic = { "image/jpeg": "\xff\xd8\xff", "image/png": "\x89PNG", "image/webp": "RIFF" }[m[1]];
  return atob(m[2].slice(0, 16)).startsWith(magic) ? { mime: m[1], data: m[2] } : null;
}

const putPortrait = (env, id, img) =>
  env.DB.prepare("INSERT INTO portraits (id, mime, data, updated) VALUES (?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET mime = excluded.mime, data = excluded.data, updated = excluded.updated")
    .bind(id, img.mime, img.data, now());

async function paint(env, c) {
  const a = /^[aeiou]/i.test(c.species) ? "an" : "a";
  const prompt = `Painted portrait of ${c.name}, ${a} ${c.species} of a dark fantasy valley. Head and shoulders, candlelit oil painting, muted earthy colours, no text. ${c.persona}`;
  const r = await env.AI.run("@cf/black-forest-labs/flux-1-schnell", { prompt, steps: 6 });
  // The painting comes at 1024 px, about 700 kB: too heavy for a page of faces.
  const big = Uint8Array.from(atob(r.image), (ch) => ch.charCodeAt(0));
  const out = await env.IMAGES.input(new Blob([big]).stream()).transform({ width: 384, height: 384 }).output({ format: "image/jpeg", quality: 85 });
  const small = new Uint8Array(await out.response().arrayBuffer());
  let bin = "";
  for (let i = 0; i < small.length; i += 0x8000) bin += String.fromCharCode(...small.subarray(i, i + 0x8000));
  return { mime: "image/jpeg", data: btoa(bin) };
}

// A building of the valley painted alone on white, which the map cuts out and stands on its lot.
async function paintBuilding(env, name, note) {
  const prompt = `A single ${name} of a medieval fantasy village${note ? ` (${note})` : ""}, one small building alone, seen from above at a three-quarter angle, hand-painted storybook game art, warm soft daylight, muted earthy colours, isolated on a plain pure white background, no ground, no people, no text.`;
  const r = await env.AI.run("@cf/black-forest-labs/flux-1-schnell", { prompt, steps: 6 });
  const big = Uint8Array.from(atob(r.image), (ch) => ch.charCodeAt(0));
  const out = await env.IMAGES.input(new Blob([big]).stream()).transform({ width: 320, height: 320 }).output({ format: "image/png" });
  const small = new Uint8Array(await out.response().arrayBuffer());
  let bin = "";
  for (let i = 0; i < small.length; i += 0x8000) bin += String.fromCharCode(...small.subarray(i, i + 0x8000));
  return { mime: "image/png", data: btoa(bin) };
}

// Once a group is in the world, its waiting portraits go to the characters' ids.
async function settlePortraits(env, code, ids) {
  const g = await env.DB.prepare("SELECT body FROM groups WHERE code = ?").bind(code).first();
  const chars = g ? JSON.parse(g.body).characters : [];
  for (const [i, id] of ids.entries()) await settlePortrait(env, `pending:${code}:${i}`, id, chars[i]);
}

async function settlePortrait(env, key, id, c) {
  const p = await env.DB.prepare("SELECT mime, data FROM portraits WHERE id = ?").bind(key).first();
  if (!p) return;
  try {
    await putPortrait(env, id, p.mime === "auto" ? await paint(env, c) : p).run();
  } catch (e) {
    console.error(`portrait for ${id}: ${e}`);
  }
  await env.DB.prepare("DELETE FROM portraits WHERE id = ?").bind(key).run();
}

// A player gives one of their own characters a new portrait: their upload, or a painting.
async function portrait(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  const g = await env.DB.prepare("SELECT body, ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return json({ error: "this code has no group in the world" }, 403);
  const i = JSON.parse(g.ids || "[]").indexOf(body.to);
  if (i < 0) return json({ error: "you can change only your own characters" }, 403);
  let img;
  if (body.image) {
    img = image(body.image);
    if (!img) return json({ error: `a portrait is a JPEG, PNG or WebP under ${PORTRAIT_BYTES / 1000} kB` }, 400);
  } else {
    const old = await env.DB.prepare("SELECT updated FROM portraits WHERE id = ?").bind(body.to).first();
    if (old && old.updated > now() - PAINT_EVERY) return json({ error: "this portrait is fresh; paint again in a few minutes" }, 429);
    // A character added after the group came is not in its body: paint them from the world.
    const c = JSON.parse(g.body).characters[i] ?? JSON.parse((await blob(env, "state")) ?? "null")?.characters?.[body.to];
    if (!c) return json({ error: "this character is not in the world yet" }, 409);
    img = await paint(env, c);
  }
  await putPortrait(env, body.to, img).run();
  return json({ ok: true, updated: now() });
}

async function portraitImage(env, id) {
  const p = await env.DB.prepare("SELECT mime, data FROM portraits WHERE id = ? AND mime != 'auto'").bind(id).first();
  if (!p) return json({ error: "no portrait" }, 404);
  const bytes = Uint8Array.from(atob(p.data), (ch) => ch.charCodeAt(0));
  // The viewer asks with ?v=<updated>, so a new portrait is a new address.
  return new Response(bytes, { headers: { "Content-Type": p.mime, "X-Content-Type-Options": "nosniff", "Cache-Control": "public, max-age=86400", ...CORS } });
}

// A whisper or a sending away reaches only the code's own characters; a proposal
// is open to any player. The engine takes them in while it plays (the dead rise at the altar, not by message).
async function message(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  const g = await env.DB.prepare("SELECT body, ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return json({ error: "this code has no group in the world" }, 403);
  const text = String(body.text || "").trim();
  const kind = body.kind;
  if (kind === "whisper") {
    if (!text || text.length > 200) return json({ error: "a whisper is 1-200 characters" }, 400);
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can whisper only to your own characters" }, 403);
    // A minute is about four hours in the valley while it plays (a tick takes ~14 s); an hour was
    // ten days of it, and players wanted to whisper more.
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'whisper' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one whisper a minute per character" }, 429);
  } else if (kind === "aim") {
    if (!text || text.length > 200) return json({ error: "an aim is 1-200 characters" }, 400);
    if (!(await founders(env, code, g)).includes(body.to)) return json({ error: "you can set an aim only for a people you founded" }, 403);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'aim' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one aim a minute" }, 429);
  } else if (kind === "proposal") {
    if (!text || text.length > 1000) return json({ error: "a proposal is 1-1000 characters" }, 400);
    const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM messages WHERE kind = 'proposal' AND code = ? AND created > ?").bind(code, now() - 86400).first();
    if (n.n >= 10) return json({ error: "ten proposals a day per group" }, 429);
  } else if (kind === "leave") {
    // A player sends their own character away for good; the text is the name they typed to be sure.
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can send away only your own characters" }, 403);
    if (await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'leave' AND target = ?").bind(body.to).first()) return json({ error: "already sent away" }, 409);
    if (!text || text.length > 80) return json({ error: "type their name to send them away" }, 400);
  } else return json({ error: "kind is whisper, aim, proposal or leave" }, 400);
  await env.DB.prepare("INSERT INTO messages (kind, code, target, text, created) VALUES (?, ?, ?, ?, ?)")
    .bind(kind, code, kind === "proposal" ? null : body.to, text, now())
    .run();
  return json({ ok: true });
}

// A player with a code asks Logos about the world; the world's host answers (scripts/chat.sh).
// One question waits at a time per code.
async function ask(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  if (!(await env.DB.prepare("SELECT 1 FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first())) return json({ error: "this code has no group in the world" }, 403);
  const text = String(body.text || "").trim();
  if (!text || text.length > 1000) return json({ error: "a question is 1-1000 characters" }, 400);
  const no = await askLogos(env, code, text, null);
  return no ? json({ error: no }, 429) : json({ ok: true });
}

// Logos is asked when the limits allow; null when it is, else why not.
async function askLogos(env, code, text, room) {
  if (await env.DB.prepare("SELECT 1 FROM chats WHERE code = ? AND status = 'pending'").bind(code).first()) return "Logos is still answering your last question";
  const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM chats WHERE code = ? AND created > ?").bind(code, now() - 86400).first();
  if (n.n >= ASKS_A_DAY) return `${ASKS_A_DAY} questions a day per group`;
  const all = await env.DB.prepare("SELECT COUNT(*) AS n FROM chats WHERE created > ?").bind(now() - 86400).first();
  if (all.n >= ALL_ASKS_A_DAY) return "Logos has answered all it will today; ask again tomorrow";
  await env.DB.prepare("INSERT INTO chats (code, question, status, created, room) VALUES (?, ?, 'pending', ?, ?)").bind(code, text, now(), room).run();
  return null;
}

// A line in the tavern from a player with a code, under the name they give and their group's;
// "@Logos" in it asks Logos, who answers in the tavern for all to read.
async function talk(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const code = String(body.code || "").trim().toLowerCase();
  const g = await env.DB.prepare("SELECT body FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return json({ error: "this code has no group in the world" }, 403);
  const text = String(body.text || "").trim(), name = String(body.name || "").trim();
  if (!text || text.length > 500) return json({ error: "a line is 1-500 characters" }, 400);
  if (!name || name.length > 30 || /^logos$/i.test(name)) return json({ error: "pick a name (up to 30 characters)" }, 400);
  if (await env.DB.prepare("SELECT 1 FROM talk WHERE code = ? AND created > ?").bind(code, now() - 3).first()) return json({ error: "slow down a little" }, 429);
  const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM talk WHERE code = ? AND created > ?").bind(code, now() - 86400).first();
  if (n.n >= TALK_A_DAY) return json({ error: `${TALK_A_DAY} lines a day per group` }, 429);
  const r = await env.DB.prepare("INSERT INTO talk (code, name, grp, text, created) VALUES (?, ?, ?, ?, ?)")
    .bind(code, name, JSON.parse(g.body).name, text, now()).run();
  const logos = /@logos\b/i.test(text) ? await askLogos(env, code, text, r.meta.last_row_id) : undefined;
  return json({ ok: true, logos });
}

// Feedback from anyone on the site to the people who run the world, read with `hollowmark site feedback`.
async function feedback(env, req) {
  let body;
  try {
    body = await req.json();
  } catch {
    return json({ error: "send JSON" }, 400);
  }
  const text = String(body.text || "").trim();
  if (!text || text.length > 2000) return json({ error: "feedback is 1-2000 characters" }, 400);
  const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM feedback WHERE created > ?").bind(now() - 86400).first();
  if (n.n >= FEEDBACK_A_DAY) return json({ error: "the mailbox is full for today; try again tomorrow" }, 429);
  await env.DB.prepare("INSERT INTO feedback (code, name, text, created) VALUES (?, ?, ?, ?)")
    .bind(String(body.code || "").trim().toLowerCase().slice(0, 40) || null, String(body.name || "").trim().slice(0, 60) || null, text, now())
    .run();
  return json({ ok: true });
}

async function admin(env, req, path, ctx) {
  // An unset secret must not make "Bearer undefined" the key.
  if (!env.ADMIN_KEY || !sameKey(req.headers.get("Authorization") || "", `Bearer ${env.ADMIN_KEY}`)) return json({ error: "forbidden" }, 403);
  const m = req.method;
  if (m === "PUT" && path === "/admin/state") {
    await putBlob(env, "state", await req.text());
    return json({ ok: true });
  }
  if (m === "PUT" && path === "/admin/lean") {
    await putBlob(env, "lean", await req.text());
    return json({ ok: true });
  }
  // A building kind's painting, made once (and again when asked) by the world host only.
  if (m === "POST" && path.startsWith("/admin/art/")) {
    const kind = decodeURIComponent(path.slice("/admin/art/".length));
    if (!/^[a-z0-9_]{1,40}$/.test(kind)) return json({ error: "a kind is lowercase letters, digits and _" }, 400);
    const b = await req.json();
    await putPortrait(env, `art:${kind}`, await paintBuilding(env, String(b.name || kind).slice(0, 60), String(b.note || "").slice(0, 300))).run();
    return json({ ok: true, updated: now() });
  }
  // The chronicler's chapters, a book of sessions at a time (all of them outgrew the reports blob).
  if (m === "PUT" && /^\/admin\/stories\/\d+$/.test(path)) {
    await putBlob(env, `stories:${path.split("/").pop()}`, await req.text());
    return json({ ok: true });
  }
  if (m === "PUT" && path === "/admin/reports") {
    await putBlob(env, "reports", await req.text());
    return json({ ok: true });
  }
  if (m === "PUT" && path === "/admin/lives") {
    await putBlob(env, "lives", await req.text());
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/events/count") {
    return json({ n: await eventCount(env) });
  }
  if (m === "POST" && path === "/admin/events") {
    const { from, lines } = await req.json();
    // Each page these lines touch is read, filled in at their places and written once.
    const pages = {};
    lines.forEach((l, j) => ((pages[Math.floor((from + j) / LINES)] ||= []).push([(from + j) % LINES, l])));
    const writes = [];
    for (const [page, put] of Object.entries(pages)) {
      const row = await env.DB.prepare("SELECT lines FROM event_pages WHERE page = ?").bind(+page).first();
      const have = row ? row.lines.split("\n") : [];
      for (const [i, l] of put) have[i] = l;
      writes.push(env.DB.prepare("INSERT OR REPLACE INTO event_pages (page, lines) VALUES (?, ?)").bind(+page, have.join("\n")));
    }
    if (writes.length) await env.DB.batch(writes);
    // Lines that follow on from those held extend the count; ones past a gap leave it where it was.
    const held = await eventCount(env);
    if (from <= held) await putBlob(env, "event_count", String(Math.max(held, from + lines.length)));
    return json({ ok: true, n: from + lines.length });
  }
  if (m === "POST" && path === "/admin/reset") {
    await env.DB.batch([env.DB.prepare("DELETE FROM event_pages"), env.DB.prepare("DELETE FROM blobs")]);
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
    // Painting takes seconds a character; the engine does not wait for it.
    if (status === "accepted" && ids) ctx.waitUntil(settlePortraits(env, code, ids));
    return json({ ok: true });
  }
  // Characters added to groups in the world; "owners" are the group's, the first still there gives the faction they join.
  if (m === "GET" && path === "/admin/additions") {
    const { results } = await env.DB.prepare("SELECT a.id, a.code, a.body, g.ids FROM additions a JOIN groups g ON g.code = a.code WHERE a.status = 'pending' ORDER BY a.id").all();
    return json(results.map((r) => ({ id: r.id, code: r.code, character: JSON.parse(r.body), owners: JSON.parse(r.ids || "[]") })));
  }
  if (m === "POST" && path.startsWith("/admin/additions/")) {
    const id = parseInt(path.slice("/admin/additions/".length), 10);
    const { status, reason, ids } = await req.json();
    const a = await env.DB.prepare("SELECT code, body FROM additions WHERE id = ?").bind(id).first();
    if (!a) return json({ error: "no such addition" }, 404);
    const cid = ids?.[0] ?? null;
    await env.DB.prepare("UPDATE additions SET status = ?, reason = ?, cid = ?, updated = ? WHERE id = ?").bind(status, reason ?? null, cid, now(), id).run();
    if (status === "accepted" && cid) {
      const g = await env.DB.prepare("SELECT ids FROM groups WHERE code = ?").bind(a.code).first();
      const all = [...JSON.parse(g?.ids || "[]"), cid];
      await env.DB.prepare("UPDATE groups SET ids = ?, updated = ? WHERE code = ?").bind(JSON.stringify(all), now(), a.code).run();
      ctx.waitUntil(settlePortrait(env, `pending:add:${id}`, cid, JSON.parse(a.body)));
    }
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
  // The oldest waiting question, with its group and the code's last exchanges for context;
  // one asked in the tavern ("room": its line's id) comes with the tavern's talk before it.
  if (m === "GET" && path === "/admin/chat") {
    const q = await env.DB.prepare("SELECT c.id, c.code, c.question, c.room, g.body, g.ids FROM chats c LEFT JOIN groups g ON g.code = c.code WHERE c.status = 'pending' ORDER BY c.id LIMIT 1").first();
    if (!q) return json(null);
    const who = { id: q.id, code: q.code, question: q.question, group: q.body ? JSON.parse(q.body).name : "", ids: JSON.parse(q.ids || "[]") };
    if (q.room) {
      const { results } = await env.DB.prepare("SELECT name, grp, text FROM talk WHERE id <= ? ORDER BY id DESC LIMIT 20").bind(q.room).all();
      return json({ ...who, room: results.reverse() });
    }
    const { results } = await env.DB.prepare("SELECT question, answer FROM chats WHERE code = ? AND status = 'answered' AND room IS NULL ORDER BY id DESC LIMIT 6").bind(q.code).all();
    return json({ ...who, history: results.reverse() });
  }
  if (m === "POST" && path.startsWith("/admin/chat/")) {
    const id = parseInt(path.slice("/admin/chat/".length), 10);
    const { answer, error, notes } = await req.json();
    await env.DB.prepare("UPDATE chats SET answer = ?, status = ?, answered = ?, notes = ? WHERE id = ?")
      .bind(answer ?? error ?? "", answer ? "answered" : "failed", now(), notes?.length ? JSON.stringify(notes) : null, id).run();
    // A tavern question is answered in the tavern (once: the host may send an answer again).
    const c = await env.DB.prepare("SELECT room FROM chats WHERE id = ?").bind(id).first();
    if (c?.room && !(await env.DB.prepare("SELECT 1 FROM talk WHERE reply = ?").bind(id).first())) {
      await env.DB.prepare("INSERT INTO talk (code, name, grp, text, created, reply) VALUES (NULL, 'Logos', NULL, ?, ?, ?)").bind(answer ?? error ?? "", now(), id).run();
    }
    return json({ ok: true });
  }
  // What Logos did with a note between sessions, so the player who raised it hears of it.
  if (m === "POST" && path === "/admin/chat-note") {
    const { id, outcome, session } = await req.json();
    const row = await env.DB.prepare("SELECT notes FROM chats WHERE id = ?").bind(parseInt(String(id), 10)).first();
    if (!row?.notes) return json({ ok: false });
    const notes = JSON.parse(row.notes).map((n) => (n.id === id ? { ...n, outcome, session } : n));
    await env.DB.prepare("UPDATE chats SET notes = ? WHERE id = ?").bind(JSON.stringify(notes), parseInt(String(id), 10)).run();
    return json({ ok: true });
  }
  if (m === "POST" && path === "/admin/codes") {
    const { codes } = await req.json();
    const ins = env.DB.prepare("INSERT OR IGNORE INTO codes (code, note, created) VALUES (?, ?, ?)");
    await env.DB.batch(codes.map((c) => ins.bind(c.code.toLowerCase(), c.note ?? null, now())));
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/feedback") {
    const after = parseInt(new URL(req.url).searchParams.get("after") || "0", 10) || 0;
    const { results } = await env.DB.prepare("SELECT id, code, name, text, created FROM feedback WHERE id > ? ORDER BY id").bind(after).all();
    return json(results);
  }
  if (m === "GET" && path === "/admin/codes") {
    const { results } = await env.DB.prepare("SELECT c.code, c.note, g.status, g.reason FROM codes c LEFT JOIN groups g ON g.code = c.code ORDER BY c.created").all();
    return json(results);
  }
  return json({ error: "not found" }, 404);
}

export default {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const path = url.pathname;
    if (req.method === "OPTIONS") return new Response(null, { headers: CORS });
    try {
      if (path.startsWith("/admin/")) return await admin(env, req, path, ctx);
      // Whatever takes an invite code is rate limited by address: the codes (once one word and four
      // digits) could otherwise be swept in an hour.
      const coded = req.method === "POST" || path.startsWith("/api/groups/") || path.startsWith("/api/messages/") || path.startsWith("/api/chat/") || path.startsWith("/api/talk/");
      if (coded && !(await env.CODES.limit({ key: req.headers.get("CF-Connecting-IP") || "" })).success) return json({ error: "too many tries; wait a minute" }, 429);
      if (req.method === "GET" && path === "/api/state") return await world(env, req, "state");
      // The state without what only a person's page reads, for the map's every poll.
      if (req.method === "GET" && path === "/api/lean") return await world(env, req, "lean");
      if (req.method === "GET" && path === "/api/reports") return raw((await blob(env, "reports")) ?? "[]", 60);
      if (req.method === "GET" && path === "/api/books") {
        const { results } = await env.DB.prepare("SELECT key FROM blobs WHERE key LIKE 'stories:%'").all();
        return json(results.map((r) => +r.key.slice("stories:".length)).sort((a, b) => a - b));
      }
      if (req.method === "GET" && /^\/api\/stories\/\d+$/.test(path)) return raw((await blob(env, `stories:${path.split("/").pop()}`)) ?? "[]", 60);
      if (req.method === "GET" && path === "/api/lives") return raw((await blob(env, "lives")) ?? "null", 60);
      // /api/log: content blockers drop paths like /api/events as analytics.
      if (req.method === "GET" && (path === "/api/log" || path === "/api/events")) {
        return raw(await events(env, Math.max(0, parseInt(url.searchParams.get("since") || "0", 10) || 0)), 5);
      }
      if (req.method === "POST" && path === "/api/groups") return await submit(env, req);
      if (req.method === "POST" && path === "/api/messages") return await message(env, req);
      if (req.method === "POST" && path === "/api/portraits") return await portrait(env, req);
      if (req.method === "POST" && path === "/api/chat") return await ask(env, req);
      if (req.method === "POST" && path === "/api/feedback") return await feedback(env, req);
      if (req.method === "POST" && path === "/api/talk") return await talk(env, req);
      // The tavern's lines after ?after= (the last 100 at first), for players with a code only.
      if (req.method === "GET" && path.startsWith("/api/talk/")) {
        const code = decodeURIComponent(path.slice("/api/talk/".length)).trim().toLowerCase();
        if (!(await env.DB.prepare("SELECT 1 FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first())) return json({ error: "this code has no group in the world" }, 403);
        const after = parseInt(url.searchParams.get("after") || "0", 10) || 0;
        const { results } = await env.DB.prepare("SELECT id, name, grp, text, created, code = ? AS mine FROM talk WHERE id > ? ORDER BY id DESC LIMIT 100").bind(code, after).all();
        return json(results.reverse());
      }
      // A code's own questions to Logos and the answers, oldest first.
      if (req.method === "GET" && path.startsWith("/api/chat/")) {
        const code = decodeURIComponent(path.slice("/api/chat/".length)).trim().toLowerCase();
        const { results } = await env.DB.prepare("SELECT id, question, answer, status, created, notes FROM chats WHERE code = ? AND room IS NULL ORDER BY id DESC LIMIT 30").bind(code).all();
        return json(results.reverse().map((r) => ({ ...r, notes: r.notes ? JSON.parse(r.notes) : [] })));
      }
      if (req.method === "POST" && path === "/api/characters") return await addCharacter(env, req);
      // A code's own whispers and proposals, newest first, so its player sees what was sent.
      if (req.method === "GET" && path.startsWith("/api/messages/")) {
        const code = decodeURIComponent(path.slice("/api/messages/".length)).trim().toLowerCase();
        const { results } = await env.DB.prepare("SELECT id, kind, target, text, created FROM messages WHERE code = ? ORDER BY id DESC LIMIT 20").bind(code).all();
        return json(results);
      }
      // Which characters have a portrait, and since when (the viewer's cache key).
      if (req.method === "GET" && path === "/api/portraits") {
        const { results } = await env.DB.prepare("SELECT id, updated FROM portraits WHERE id NOT LIKE 'pending:%' AND id NOT LIKE 'art:%'").all();
        return raw(JSON.stringify(Object.fromEntries(results.map((r) => [r.id, r.updated]))), 30);
      }
      if (req.method === "GET" && path.startsWith("/api/portraits/")) return await portraitImage(env, decodeURIComponent(path.slice("/api/portraits/".length)));
      // Painted buildings: which kinds have one (and since when), and each painting.
      if (req.method === "GET" && path === "/api/art") {
        const { results } = await env.DB.prepare("SELECT id, updated FROM portraits WHERE id LIKE 'art:%'").all();
        return raw(JSON.stringify(Object.fromEntries(results.map((r) => [r.id.slice(4), r.updated]))), 300);
      }
      if (req.method === "GET" && path.startsWith("/api/art/")) return await portraitImage(env, "art:" + decodeURIComponent(path.slice("/api/art/".length)));
      if (req.method === "GET" && path.startsWith("/api/groups/")) {
        const code = decodeURIComponent(path.slice("/api/groups/".length)).trim().toLowerCase();
        const r = await env.DB.prepare("SELECT body, status, reason, ids FROM groups WHERE code = ?").bind(code).first();
        if (!r) return json({ status: "none" });
        const { results: adds } = await env.DB.prepare("SELECT body, status, reason FROM additions WHERE code = ? ORDER BY id DESC LIMIT 6").bind(code).all();
        const additions = adds.map((a) => ({ name: JSON.parse(a.body).name, status: a.status, reason: a.reason }));
        return json({ status: r.status, reason: r.reason, ids: r.ids ? JSON.parse(r.ids) : [], group: JSON.parse(r.body), additions, founded: await founded(env, code), founders: r.status === "accepted" ? await founders(env, code, r) : [] });
      }
      return json({ error: "not found" }, 404);
    } catch (e) {
      return json({ error: String(e) }, 500);
    }
  },
};
