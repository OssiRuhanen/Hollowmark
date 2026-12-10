// Hollowmark mailbox and public mirror.
//
// Public: the viewer reads the world as the code's peoples know it, a visitor what everyone knows (fog of war,
// below: state, a lean state, events, lives), reports and painted buildings, and friends
// submit a group with an invite code; with the same code they whisper to
// their own characters, propose world events and ask Logos about the world. Admin (Bearer ADMIN_KEY): the world
// host pushes the world and pulls pending groups. Portraits live here only:
// a player uploads one or Workers AI paints it from the character's story. The engine is the only
// authority over the world; this worker just holds copies and a queue.

const CORS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type, Authorization",
};
const LIMITS = { groupName: 60, name: 60, persona: 500, goal: 300 };
// A code keeps up to six living characters in at most two peoples of its own; a group arrives with 1-6.
const MAX_CHARS = 6;
const GROUP_CHARS = 6;
const MAX_PEOPLES = 2;
const EVENT_PAGE = 4000;
// What a code's own list of what it sent shows: the words, not the hush rows, lever clicks and spoken
// talk beside them, which filled ash-0589's last 20 with path/mark/produce rows (the bug hunt, Nov 20 2026).
const SENT_KINDS = ["whisper", "answer", "path", "aim", "course", "proposal", "gather", "leave", "resurrect"].map((k) => `'${k}'`).join(",");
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
// Speaking with one's own characters: each answer is a night-model call of ~11k tokens (Nov 20 2026).
const SPEAK_A_DAY = 10, GROUP_SPEAKS_A_DAY = 30, ALL_SPEAKS_A_DAY = 200;
// Feedback to the world's keepers: anyone may send it, the whole site 200 a day.
const FEEDBACK_A_DAY = 200;
// The tavern, where players with a code talk to each other, and each people's hall, where only its
// own players do: 300 lines a day per code, one each 3 s.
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

// The codes are one word and four digits until the next season (Oct 29 2026): a code no invite has
// counts against the whole site, 60 an hour, so no one sweeps them from many addresses at once.
async function wrongCode(env, code) {
  if (await env.DB.prepare("SELECT 1 FROM codes WHERE code = ?").bind(code).first()) return false;
  const r = await env.DB.prepare("INSERT INTO blobs (key, value, updated) VALUES ('wrong-codes', '1', ?) ON CONFLICT(key) DO UPDATE SET value = CASE WHEN updated = excluded.updated THEN CAST(value AS INTEGER) + 1 ELSE 1 END, updated = excluded.updated RETURNING value")
    .bind(Math.floor(now() / 3600)).first();
  return +r.value > 60;
}

async function blob(env, key) {
  const r = await env.DB.prepare("SELECT value FROM blobs WHERE key = ?").bind(key).first();
  return r?.value;
}

// The world as the engine last pushed it, with its push time as an ETag: a viewer asking
// again before the next push (both come every 15 s) gets a bare 304.
async function world(env, req, key) {
  const t = await env.DB.prepare("SELECT updated FROM blobs WHERE key = ?").bind(key).first();
  // No state yet reads as null, as it always has; no lean state is a 404, so the viewer takes the whole.
  if (!t) return key.startsWith("fogl:") ? json({ error: "not pushed yet" }, 404) : raw("null", 10);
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

// `until` ends the page where older lines meet those already held: the viewer's "Older" counted a
// fogged page's lines as raw ones and showed up to 1,000 lines twice (the bug hunt, Nov 20 2026).
async function events(env, since, see = () => true, until = Infinity) {
  const count = Math.min(await eventCount(env), until);
  const from = Math.min(since, count);
  const first = Math.floor(from / LINES);
  const { results } = await env.DB.prepare("SELECT page, lines FROM event_pages WHERE page >= ? ORDER BY page LIMIT ?").bind(first, Math.ceil(EVENT_PAGE / LINES) + 1).all();
  // Only the lines held from the start, never a gap's empty places: a page written past a
  // gap after the deploy sent "[,,,]" and the viewer could not read the log at all.
  const lines = results.flatMap((r) => r.lines.split("\n")).slice(from - first * LINES, from - first * LINES + Math.min(EVENT_PAGE, count - from));
  // "total" is where the next poll continues, so a long log arrives in pages; lines unseen are left out.
  return `{"from":${from},"total":${from + lines.length},"events":[${lines.filter(see).join(",")}]}`;
}

// ---------- fog of war ----------
// The mirror holds no god's view. The engine pushes each people's view of the valley (fog:<people>,
// lean fogl:<people>, lives:<people>), a visitor's (fog, lives) and who belongs to which people
// (members); a code sees as the peoples its characters belong to. Event lines come marked with the
// peoples that saw them ({"to":"a b",...}, "*" everyone). The codes in the GOD_CODES secret
// (comma-separated, the keeper's own) see the whole valley (fog:all, fogl:all, lives:all).
const FOG_KEY = /^(members|fog|lives|show|(fog|fogl|lives):[a-z0-9_]+)$/;
// Unmarked lines (before the fog) everyone saw: as fog.rs PUBLIC.
const PUBLIC_KINDS = new Set(["night", "dawn", "world_event", "logos", "logos_wake", "world_rest", "caravan", "arrival", "leave", "death", "region", "proposal"]);

const membersOf = async (env) => JSON.parse((await blob(env, "members")) ?? "null") || { session: 0, of: {} };

// The peoples a code sees as (none: a visitor), and every character ever of them. A keeper's code
// sees the whole valley, or with `as` the valley as that one people knows it (to see their page).
async function eyesOf(env, code, g, as) {
  g ??= code ? await env.DB.prepare("SELECT ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first() : null;
  const m = await membersOf(env);
  // A character gone over to another people keeps the code in the people that whispers them (voice): the
  // Library's code read the Brotherhood's store, minds and hall through Bennet (Nov 4 2026).
  const peoples = g ? [...new Set(JSON.parse(g.ids || "[]").filter((id) => m.of[id]?.alive).map((id) => m.of[id].voice || m.of[id].faction).filter(Boolean))].sort() : [];
  const ids = Object.keys(m.of).filter((id) => peoples.includes(m.of[id].faction) || peoples.includes(m.of[id].voice));
  const all = isKeeper(env, g, code);
  if (all && as && /^[a-z0-9_]+$/.test(as)) return { peoples: [as], ids: Object.keys(m.of).filter((id) => m.of[id].faction === as), of: m.of, known: true, all: false };
  return { peoples, ids, of: m.of, known: !!g, all, upto: !all && !peoples.length && m.visitor_upto || null };
}

const isKeeper = (env, g, code) => !!g && (env.GOD_CODES || "").split(",").map((c) => c.trim()).includes(code);

// A visitor's valley is ten days old (site.rs visitor_view) and so is their log, up to `upto`: all
// that went on in it, but no minds, councils, whispers or shadows (fog.rs PRIVATE) nor players' aims.
const VISITOR_HIDDEN = new Set(["whisper", "stash", "steal", "pry", "track", "investigate", "spell", "invent", "failed", "council", "command", "minion_idle", "upkeep", "armoury", "poison", "meeting", "deal", "oath", "band", "secret", "belief", "flaw", "virtue", "letter", "disguise", "say", "theft", "debt_paid", "debt_coin", "debt_broken", "manage", "discovered", "aim_set", "aim_kept", "aim_failed"]);
// For the site's log alone, which ends at `upto`: the agents' reads (seeLine) are of now.
const siteLine = (eyes) => (eyes.upto ? (line) => !VISITOR_HIDDEN.has(line.match(/"kind":"([a-z_]+)"/)?.[1]) : seeLine(eyes));
function seeLine(eyes) {
  if (eyes.all) return () => true;
  return (line) => {
    const to = line.match(/^\{"to":"([^"]*)"/);
    if (to) return to[1] === "*" || to[1].split(" ").some((p) => eyes.peoples.includes(p));
    if (PUBLIC_KINDS.has(line.match(/"kind":"([a-z_]+)"/)?.[1])) return true;
    const actors = line.match(/"actors":\[([^\]]*)\]/)?.[1];
    return !!actors && eyes.ids.some((id) => actors.includes(`"${id}"`));
  };
}

// A code in two peoples sees what either knows: of each thing, the fuller telling.
function merge(views) {
  const [v, ...rest] = views;
  for (const w of rest)
    for (const [k, x] of Object.entries(w || {})) {
      if (Array.isArray(x)) {
        const have = new Set((v[k] || []).map((e) => JSON.stringify(e)));
        v[k] = [...(v[k] || []), ...x.filter((e) => !have.has(JSON.stringify(e)))];
      } else if (x && typeof x === "object") {
        v[k] ||= {};
        for (const [id, e] of Object.entries(x)) if (!v[k][id] || Object.keys(e || {}).length > Object.keys(v[k][id] || {}).length) v[k][id] = e;
      }
    }
  return v;
}

// kind: fog (whole), fogl (lean) or lives; a visitor's has no lean.
function fogKeys(eyes, kind) {
  if (eyes.all) return [`${kind}:all`];
  return eyes.peoples.length ? eyes.peoples.map((p) => `${kind}:${p}`) : [kind === "fogl" ? "fog" : kind];
}
async function fogged(env, req, eyes, kind) {
  const keys = fogKeys(eyes, kind);
  if (keys.length === 1) return world(env, req, keys[0]);
  const got = await Promise.all(keys.map((k) => blob(env, k)));
  return new Response(JSON.stringify(merge(got.map((s) => JSON.parse(s ?? "null") || {}))), { headers: { "Content-Type": "application/json", "Cache-Control": "no-cache", ...CORS } });
}
async function view(env, eyes, kind) {
  const got = await Promise.all(fogKeys(eyes, kind).map((k) => blob(env, k)));
  return merge(got.map((s) => JSON.parse(s ?? "null") || {}));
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
    if (g.governance !== undefined && g.governance !== "council") return "a players' people is ruled by its council";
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
  const { of } = await membersOf(env);
  const living = JSON.parse(g.ids || "[]").filter((id) => of[id]?.alive).length;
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

// The faction id the engine gives a people it founds, from its name (site::admit).
const peopleId = (name) => name.trim().toLowerCase().replace(/[^a-z0-9]/gu, "_").replace(/^_+|_+$/g, "");

// The code's characters who speak for a people with the voice: its first group (and those added to it)
// while they stay in the people it founded or joined, and a second people's founder while in theirs.
// A course from the voice goes to the people of one of them. Two codes in one people share its one course.
// Only the people they still belong to: a founder who defected set the new people's course (Oct 29 2026).
async function founders(env, code, g) {
  const { results } = await env.DB.prepare("SELECT body, cid FROM additions WHERE code = ? AND status = 'accepted'").bind(code).all();
  const body = JSON.parse(g.body);
  const voice = Object.fromEntries(JSON.parse(g.ids || "[]").map((id) => [id, body.join ?? peopleId(body.name)]));
  for (const a of results) {
    const b = JSON.parse(a.body);
    if (b.found !== undefined) voice[a.cid] = peopleId(b.found.name);
    else if (b.join !== undefined) delete voice[a.cid];
  }
  const { of } = await membersOf(env);
  return Object.keys(voice).filter((id) => of[id]?.faction === voice[id]);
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
  const acc = await env.DB.prepare("SELECT state FROM codes WHERE code = ?").bind(code).first();
  if (!acc) return json({ error: "unknown invite code" }, 403);
  if (acc.state) return json({ error: acc.state === "waiting" ? "your account waits for the keeper's approval" : "this account was not approved" }, 403);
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
  // Only one still waiting or turned away is sent again: one the engine has taken (taken, building) was
  // admitted twice or had its portraits put on the wrong ids (Oct 29 2026). In the upsert, so no race.
  const r = await env.DB.prepare(
    "INSERT INTO groups (code, body, status, reason, ids, submitted, updated) VALUES (?, ?, 'pending', NULL, NULL, ?, ?) " +
      "ON CONFLICT(code) DO UPDATE SET body = excluded.body, status = 'pending', reason = NULL, submitted = excluded.submitted, updated = excluded.updated WHERE groups.status IN ('pending', 'rejected')",
  )
    .bind(code, JSON.stringify(group), t, t)
    .run();
  if (!r.meta.changes) {
    const { status } = await env.DB.prepare("SELECT status FROM groups WHERE code = ?").bind(code).first();
    return json({ error: status === "accepted" ? "this code's group is already in the world" : "this code's group is being taken in; it can no longer be changed" }, 409);
  }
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
    const c = JSON.parse(g.body).characters[i] ?? (await view(env, await eyesOf(env, code, g), "fog")).characters?.[body.to];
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
    if (!text || text.length > 400) return json({ error: "a whisper is 1-400 characters" }, 400);
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can whisper only to your own characters" }, 403);
    // A minute is about four hours in the valley while it plays (a tick takes ~14 s); an hour was
    // ten days of it, and players wanted to whisper more.
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'whisper' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one whisper a minute per character" }, 429);
  } else if (kind === "hush" || kind === "drop") {
    // The voice falls silent (hush: the whisper carried and those waiting are set down, as a whisper
    // sent in their place does first), or takes one back (drop: by its words, carried or waiting).
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters' whispers" }, 403);
    if (kind === "drop" && (!text || text.length > 400)) return json({ error: "name the whisper to take back by its words" }, 400);
  } else if (kind === "path") {
    // A character's long way, held until their night sets it down; empty sets it down now.
    if (text.length > 300) return json({ error: "a path is up to 300 characters" }, 400);
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can set a path only for your own characters" }, 403);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'path' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one path a minute per character" }, 429);
  } else if (kind === "answer" || kind === "rate" || kind === "asking") {
    // What one's own asked the voice: its answer (a whisper that knows the question), a 👍 or 👎 on the
    // question, and who asks and how often (night, day or both, every 1-999 game days, or off).
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (kind === "answer" && (!text || text.length > 400)) return json({ error: "an answer is 1-400 characters" }, 400);
    if (kind === "rate" && !["up", "down", "tip up", "tip down"].includes(text)) return json({ error: "a rating is up or down" }, 400);
    if (kind === "asking" && !/^(now|off|(night|day|both):([1-9]\d{0,2}|600))$/.test(text)) return json({ error: "asking is now (one question at their next thought), off, or night, day or both and every how many game days (1-999; a real day is about 150), as night:300" }, 400);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = ? AND target = ? AND created > ?").bind(kind, body.to, now() - 20).first();
    if (recent) return json({ error: `one ${kind} every 20 seconds per character` }, 429);
  } else if (kind === "share") {
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (!["own", "people", "half"].includes(text)) return json({ error: "a share is own, people or half" }, 400);
  } else if (kind === "kit") {
    // Gear set for one of one's own: slot=item, or slot= to let it go (the engine checks it is theirs).
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (!/^(near|far|armor|shield|ammo|ward|tool)=[a-z0-9_@]{0,60}$/.test(text)) return json({ error: "a kit is slot=item (near, far, armor, shield, ammo, ward or tool), or slot= to let it go" }, 400);
  } else if (kind === "patrol") {
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (!["on", "off", "hold"].includes(text)) return json({ error: "a patrol is on, off or hold" }, 400);
  } else if (kind === "mark") {
    // A skill marked up, down or locked ("performing=down").
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (!/^[a-z_]{1,40}=(up|down|lock)$/.test(text)) return json({ error: "a mark is skill=up, down or lock" }, 400);
  } else if (kind === "nature") {
    // How one takes a bidding: a natures.json id or the player's own words, once a week a character:
    // who they are should not turn with every whim (the user, Nov 8 2026).
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "only your own characters" }, 403);
    if (!/^[a-z_]{1,40}$/.test(text) && (text.length < 10 || text.length > 300)) return json({ error: "a nature is one of the list or your own words, 10-300 characters" }, 400);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'nature' AND target = ? AND created > ?").bind(body.to, now() - 7 * 86400).first();
    if (recent) return json({ error: "a character's nature changes at most once a week" }, 429);
  } else if (kind === "course") {
    if (!text || text.length > 500) return json({ error: "a course is 1-500 characters" }, 400);
    if (!(await founders(env, code, g)).includes(body.to)) return json({ error: "you can set a course only for a people you founded or your group joined" }, 403);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'course' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one course a minute" }, 429);
  } else if (kind === "stance" || kind === "toward" || kind === "motion" || kind === "levy") {
    // The voice holds another people friend, neutral, rival or enemy ("vel=rival"), or puts a motion
    // (its propose fields as JSON) to its council, which votes on it.
    if (!(await founders(env, code, g)).includes(body.to)) return json({ error: "only for a people you founded or your group joined" }, 403);
    if (kind === "stance" && !/^[a-z0-9_]+=(friend|neutral|rival|enemy)$/.test(text)) return json({ error: "a stance is <people id>=friend, neutral, rival or enemy" }, 400);
    // How to trade with them and a note, every member reads at night: "vel=shun: they poisoned George".
    if (kind === "toward" && !/^[a-z0-9_]+=(shun|wary|open|seek)(:[^\n]{0,150})?$/.test(text)) return json({ error: "trade is <people id>=shun, wary, open or seek, and a note of up to 150 characters after a colon" }, 400);
    const lv = text.match(/^(tax|toll)=(\d+)$/);
    if (kind === "levy" && (!lv || +lv[2] > 50)) return json({ error: "a levy is tax or toll (0-50), as tax=10" }, 400);
    if (kind === "motion") {
      let m;
      try { m = JSON.parse(text); } catch { return json({ error: "a motion is its fields as JSON" }, 400); }
      if (!m || typeof m.motion !== "string" || text.length > 1000) return json({ error: "a motion names motion (and its fields), up to 1000 characters" }, 400);
    }
    // One a minute of each kind; a levy of each rate, a stance or trade toward each people.
    const each = kind === "motion" ? "" : text.split("=")[0];
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = ? AND target = ? AND created > ? AND (? = '' OR text LIKE ?)").bind(kind, body.to, now() - 60, each, `${each}=%`).first();
    if (recent) return json({ error: `one ${kind} a minute` }, 429);
  } else if (["produce", "build", "trade", "route", "wagon", "spy", "war_aim", "war_plan", "expand", "seat", "court"].includes(kind)) {
    // The realm's levers on the map (regions and grand strategy): what the works make, what the wagons
    // buy and sell and where they go, spies among another people, what one would have at a war's end.
    if (!(await founders(env, code, g)).includes(body.to)) return json({ error: "only for a people you founded or your group joined" }, 403);
    const shape = {
      produce: /^[a-z0-9_ ]+=(more|less|normal|hold( \d{1,6})?)$/, build: /^[a-z0-9_ ]+(@[a-z0-9_]+)?=(want|off)$/, trade: /^[a-z0-9_ ]+=(buy \d{1,5}|sell \d{1,5}|off)$/, route: /^\d=[a-z0-9_,]{0,300}$/, wagon: /^\d=(capacity|speed|guards)$/,
      spy: /^[a-z0-9_]+=(on|off|unrest|claim [^\n]{1,60})$/, war_aim: /^[a-z0-9_]+=(any|land|tribute)$/, war_plan: /^war=(attack|defend|off)$/, expand: /^[a-z0-9_ ]+=(on|off)$/, seat: /^[a-z0-9_ ]+=(on|off)$/,
    }[kind];
    if (!shape.test(text)) return json({ error: `not a ${kind} the valley understands` }, 400);
    const each = text.split("=")[0];
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = ? AND target = ? AND created > ? AND text LIKE ?").bind(kind, body.to, now() - 20, `${each}=%`).first();
    if (recent) return json({ error: `one ${kind} for each every 20 seconds` }, 429);
  } else if (kind === "faith") {
    // The faith one's people founded: its sign, or a belief for a slot its faith works opened (Ossi, Nov 30 2026).
    if (!(await founders(env, code, g)).includes(body.to)) return json({ error: "only for a people you founded or your group joined" }, 403);
    let v;
    try { v = JSON.parse(text); } catch { return json({ error: "a faith message is JSON: {faith, icon} or {faith, belief}" }, 400); }
    if (typeof v?.faith !== "string" || !(typeof v.icon === "string" && [...v.icon].length <= 4 || typeof v.belief === "string" && /^[a-z_]{1,40}$/.test(v.belief)) || text.length > 200) return json({ error: "a faith message names the faith and an icon (one emoji) or a belief id" }, 400);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'faith' AND target = ? AND created > ?").bind(body.to, now() - 10).first();
    if (recent) return json({ error: "one faith change every 10 seconds" }, 429);
  } else if (kind === "proposal") {
    if (!text || text.length > 1000) return json({ error: "a proposal is 1-1000 characters" }, 400);
    const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM messages WHERE kind = 'proposal' AND code = ? AND created > ?").bind(code, now() - 86400).first();
    if (n.n >= 10) return json({ error: "ten proposals a day per group" }, 429);
  } else if (kind === "gather") {
    // The voice gathers its own at a place: {"with": [ids], "place", "then", "for", "hours"}.
    const ids = JSON.parse(g.ids || "[]");
    let v;
    try { v = JSON.parse(text); } catch { return json({ error: "a gathering is its fields as JSON" }, 400); }
    // The Pact is played by two codes of six each; an agent gathering across them was refused unseen (Nov 18 2026).
    if (!Array.isArray(v?.with) || !v.with.length || v.with.length > 5 || v.with.includes(body.to)) return json({ error: "one leads and 1-5 others go with them" }, 400);
    const not = [body.to, ...v.with].filter((x) => !ids.includes(x));
    if (not.length) return json({ error: `${not.join(", ")} ${not.length > 1 ? "are" : "is"} not yours (yours: ${ids.join(", ")}): you gather only your own; to bring others of your people, whisper one of yours to raise a band and rally it, and its other players to have theirs join it` }, 403);
    if (text.length > 600) return json({ error: "a gathering is up to 600 characters" }, 400);
    const recent = await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'gather' AND target = ? AND created > ?").bind(body.to, now() - 60).first();
    if (recent) return json({ error: "one gathering a minute per character" }, 429);
  } else if (kind === "leave") {
    // A player sends their own character away for good; the text is the name they typed to be sure.
    if (!JSON.parse(g.ids || "[]").includes(body.to)) return json({ error: "you can send away only your own characters" }, 403);
    if (await env.DB.prepare("SELECT 1 FROM messages WHERE kind = 'leave' AND target = ?").bind(body.to).first()) return json({ error: "already sent away" }, 409);
    if (!text || text.length > 80) return json({ error: "type their name to send them away" }, 400);
  } else return json({ error: "kind is whisper, answer, rate, asking, hush, drop, path, mark, nature, patrol, share, gather, course, stance, toward, levy, motion, produce, trade, route, wagon, spy, war_aim, expand, seat, faith, proposal or leave" }, 400);
  const put = (k, t) => env.DB.prepare("INSERT INTO messages (kind, code, target, text, created) VALUES (?, ?, ?, ?, ?)").bind(k, code, kind === "proposal" ? null : body.to, t, now());
  // A whisper in place of what they carry hushes them first, in one batch once it passed: sent apart,
  // a refused whisper (a minute too soon) left them hushed with nothing (Oct 29 2026).
  await (kind === "whisper" && body.hush ? env.DB.batch([put("hush", ""), put(kind, text)]) : put(kind, text).run());
  return json({ ok: true });
}

// A player speaks with one of their own characters; `hollowmark site voice` (scripts/voice.sh) answers
// as the character, and the talk reaches them through the mailbox. One word waits at a time per character.
async function speak(env, code, to, text) {
  const g = await env.DB.prepare("SELECT ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first();
  if (!g) return "this code has no group in the world";
  if (!JSON.parse(g.ids || "[]").includes(to)) return "you can speak only with your own characters";
  if (!text || text.length > 400) return "say 1-400 characters";
  await unstickSpeech(env);
  if (await env.DB.prepare("SELECT 1 FROM speech WHERE target = ? AND status = 'pending'").bind(to).first()) return "they are still answering what you said";
  const day = now() - 86400, count = async (where, ...b) => (await env.DB.prepare(`SELECT COUNT(*) AS n FROM speech WHERE created > ? AND ${where}`).bind(day, ...b).first()).n;
  if ((await count("target = ?", to)) >= SPEAK_A_DAY) return `${SPEAK_A_DAY} words a day with each character; they will hear you again tomorrow`;
  if ((await count("code = ?", code)) >= GROUP_SPEAKS_A_DAY) return `${GROUP_SPEAKS_A_DAY} words a day per group`;
  if ((await count("1")) >= ALL_SPEAKS_A_DAY) return "the valley has heard all the voices it will today; speak again tomorrow";
  await env.DB.prepare("INSERT INTO speech (code, target, said, status, created) VALUES (?, ?, ?, 'pending', ?)").bind(code, to, text, now()).run();
  return null;
}
// An answer not come in five minutes is given up, so the character can be spoken to again, its card
// stops polling and voice.sh, come back, does not answer it late.
const unstickSpeech = (env) => env.DB.prepare("UPDATE speech SET status = 'failed', answered = ? WHERE status = 'pending' AND created < ?").bind(now(), now() - 300).run();
const speechOf = async (env, code, to) => (await unstickSpeech(env), await env.DB.prepare("SELECT said, reply, status, created, answered FROM speech WHERE code = ? AND target = ? ORDER BY id DESC LIMIT 20").bind(code, to).all()).results.reverse();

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

// A question waiting past CHAT_WAIT seconds has failed: the answerer is down (chat.sh gives one 15 min), and a
// question left pending barred its code from asking again and kept its page polling every 5 s.
const CHAT_WAIT = 1800;
async function unstick(env, code) {
  await env.DB.prepare("UPDATE chats SET status = 'failed', answer = 'Logos could not get to this; ask again.', answered = ? WHERE code = ? AND status = 'pending' AND created < ?")
    .bind(now(), code, now() - CHAT_WAIT).run();
}

// Logos is asked when the limits allow; null when it is, else why not.
async function askLogos(env, code, text, room) {
  await unstick(env, code);
  if (await env.DB.prepare("SELECT 1 FROM chats WHERE code = ? AND status = 'pending'").bind(code).first()) return "Logos is still answering your last question";
  const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM chats WHERE code = ? AND created > ?").bind(code, now() - 86400).first();
  if (n.n >= ASKS_A_DAY) return `${ASKS_A_DAY} questions a day per group`;
  const all = await env.DB.prepare("SELECT COUNT(*) AS n FROM chats WHERE created > ?").bind(now() - 86400).first();
  if (all.n >= ALL_ASKS_A_DAY) return "Logos has answered all it will today; ask again tomorrow";
  await env.DB.prepare("INSERT INTO chats (code, question, status, created, room) VALUES (?, ?, 'pending', ?, ?)").bind(code, text, now(), room).run();
  return null;
}

// A line in the tavern from a player with a code, under the name they give and their group's, or in
// the hall ("room") of a people the code has someone in; "@Logos" in it asks Logos, who answers there.
// ---------- accounts (Ossi, Dec 2 2026): a newcomer makes one on the site, no email: a name of their own, shown
// in the tavern and wherever players speak, and a code the worker makes (the login, kept by the browser). A new
// account waits for the keeper's yes (`hollowmark site accounts`), so one player does not come as many; the
// keeper opens seats (blob "seats", 0: closed), each signup takes one. The address is kept hashed, so the keeper
// sees two accounts made from one place. Codes handed out by hand are accounts too (state NULL: open). ----------
const CODE_WORDS = ["ash", "bone", "crow", "dusk", "ember", "fen", "grave", "hollow", "iron", "lantern", "mire", "oak", "raven", "salt", "thorn", "wren"];

async function placeOf(env, req) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`${env.ADMIN_KEY}:${req.headers.get("CF-Connecting-IP") || ""}`));
  return [...new Uint8Array(d).slice(0, 6)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

// What is wrong with a name (null: it may be taken): 3-24 letters, digits, spaces and ' . _ -, not another's.
async function badName(env, name, code) {
  if (!/^[\p{L}\p{N}][\p{L}\p{N} '._-]{1,22}[\p{L}\p{N}]$/u.test(name)) return "a name is 3-24 letters or digits (spaces, ' . _ - between)";
  if (/^logos\b/i.test(name)) return "that name is Logos's";
  if (await env.DB.prepare("SELECT 1 FROM codes WHERE name = ? COLLATE NOCASE AND code != ?").bind(name, code).first()) return "someone already goes by that name";
  return null;
}

async function signup(env, req) {
  let body;
  try { body = await req.json(); } catch { return json({ error: "send JSON" }, 400); }
  const name = String(body.name || "").trim().replace(/\s+/g, " ");
  const bad = await badName(env, name, "");
  if (bad) return json({ error: bad }, 400);
  const place = await placeOf(env, req);
  if (await env.DB.prepare("SELECT 1 FROM codes WHERE place = ? AND created > ?").bind(place, now() - 86400).first()) return json({ error: "one new account a day from one place" }, 429);
  const seat = await env.DB.prepare("UPDATE blobs SET value = CAST(value AS INTEGER) - 1 WHERE key = 'seats' AND CAST(value AS INTEGER) > 0 RETURNING value").first();
  if (!seat) return json({ error: "no new accounts are open just now; ask the keeper" }, 403);
  const r = new Uint32Array(3);
  crypto.getRandomValues(r);
  const code = `${CODE_WORDS[r[0] % 16]}-${CODE_WORDS[r[1] % 16]}-${String(r[2] % 1000000).padStart(6, "0")}`;
  await env.DB.prepare("INSERT INTO codes (code, note, created, name, state, place) VALUES (?, 'signup', ?, ?, 'waiting', ?)").bind(code, now(), name, place).run();
  return json({ code, name, status: "waiting" });
}

// An account takes or changes its name (one handed out by hand has none until then).
async function rename(env, req) {
  let body;
  try { body = await req.json(); } catch { return json({ error: "send JSON" }, 400); }
  const code = String(body.code || "").trim().toLowerCase(), name = String(body.name || "").trim().replace(/\s+/g, " ");
  if (!(await env.DB.prepare("SELECT 1 FROM codes WHERE code = ?").bind(code).first())) return json({ error: "unknown code" }, 403);
  const bad = await badName(env, name, code);
  if (bad) return json({ error: bad }, 400);
  await env.DB.prepare("UPDATE codes SET name = ?, place = COALESCE(place, ?) WHERE code = ?").bind(name, await placeOf(env, req), code).run();
  return json({ ok: true, name });
}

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
  // The account's name is who speaks; a code with none takes the first it speaks under, if free.
  const own = (await env.DB.prepare("SELECT name FROM codes WHERE code = ?").bind(code).first())?.name;
  if (!own && !name.endsWith(" 🤖") && !(await badName(env, name, code))) await env.DB.prepare("UPDATE codes SET name = ? WHERE code = ? AND name IS NULL").bind(name, code).run();
  const who = own ? (name.endsWith(" 🤖") ? `${own} 🤖` : own) : name;
  // A room is one's people's hall ("ashford") or the letters between two peoples ("ashford+the_crimson_pact",
  // sorted), read by the players of both.
  const pair = String(body.room || "").trim().split("+").filter(Boolean).sort(), room = pair.join("+") || null;
  if (room) {
    const eyes = await eyesOf(env, code);
    if (pair.length > 2 || pair[0] === pair[1] || !pair.some((p) => eyes.peoples.includes(p))) return json({ error: "a people's hall is for its own players, and letters go between your people and one other: you have no one there" }, 403);
    if (!pair.every((p) => Object.values(eyes.of).some((m) => m.faction === p))) return json({ error: "no such people" }, 400);
  }
  if (await env.DB.prepare("SELECT 1 FROM talk WHERE code = ? AND created > ?").bind(code, now() - 3).first()) return json({ error: "slow down a little" }, 429);
  const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM talk WHERE code = ? AND created > ?").bind(code, now() - 86400).first();
  if (n.n >= TALK_A_DAY) return json({ error: `${TALK_A_DAY} lines a day per group` }, 429);
  const r = await env.DB.prepare("INSERT INTO talk (code, name, grp, text, created, room) VALUES (?, ?, ?, ?, ?, ?)")
    .bind(code, who, JSON.parse(g.body).name, text, now(), room).run();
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
  // The views of the fog. An engine from before it still sends the god's view and lives: taken and dropped.
  if (m === "PUT" && path.startsWith("/admin/fog/")) {
    const key = path.slice("/admin/fog/".length);
    if (!FOG_KEY.test(key)) return json({ error: "not a view of the fog" }, 400);
    await putBlob(env, key, await req.text());
    if (key === "members") await env.DB.prepare("DELETE FROM blobs WHERE key IN ('state', 'lean')").run();
    return json({ ok: true });
  }
  // All the views of one push in one request (site.rs put_all): a JSON line of [key, bytes], then the
  // views one after another. One request a view was 15 every 30 s, near half the day's allowance.
  if (m === "POST" && path === "/admin/fogs") {
    const buf = new Uint8Array(await req.arrayBuffer()), nl = buf.indexOf(10), dec = new TextDecoder();
    const head = JSON.parse(dec.decode(buf.subarray(0, nl)));
    if (!Array.isArray(head) || head.some(([k]) => !FOG_KEY.test(k))) return json({ error: "not views of the fog" }, 400);
    let at = nl + 1;
    const t = now(), put = env.DB.prepare("INSERT INTO blobs (key, value, updated) VALUES (?, ?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated = excluded.updated");
    const writes = head.map(([k, n]) => put.bind(k, dec.decode(buf.subarray(at, (at += n))), t));
    if (head.some(([k]) => k === "members")) writes.push(env.DB.prepare("DELETE FROM blobs WHERE key IN ('state', 'lean')"));
    await env.DB.batch(writes);
    return json({ ok: true });
  }
  if (m === "PUT" && ["/admin/state", "/admin/lean", "/admin/lives"].includes(path)) return json({ ok: true });
  // A building kind's painting, made once (and again when asked) by the world host only.
  if (m === "POST" && path.startsWith("/admin/art/")) {
    const kind = decodeURIComponent(path.slice("/admin/art/".length));
    if (!/^[a-z0-9_]{1,40}$/.test(kind)) return json({ error: "a kind is lowercase letters, digits and _" }, 400);
    const b = await req.json();
    await putPortrait(env, `art:${kind}`, await paintBuilding(env, String(b.name || kind).slice(0, 60), String(b.note || "").slice(0, 300))).run();
    return json({ ok: true, updated: now() });
  }
  if (m === "PUT" && path === "/admin/reports") {
    await putBlob(env, "reports", await req.text());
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
    // Read, a group is taken: it may no longer be sent again until its verdict comes (one taken and lost
    // in a crash before the world was saved is offered again).
    const [{ results }, { results: notes }] = await env.DB.batch([
      env.DB.prepare("UPDATE groups SET status = 'taken' WHERE status IN ('pending', 'taken') RETURNING code, body, submitted"),
      env.DB.prepare("SELECT code, note FROM codes"),
    ]);
    const note = Object.fromEntries(notes.map((n) => [n.code, n.note]));
    return json(results.sort((a, b) => a.submitted - b.submitted).map((r) => ({ code: r.code, note: note[r.code] ?? null, group: JSON.parse(r.body), submitted: r.submitted })));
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
  // one asked in the tavern or a hall ("room": its line's id) comes with that room's talk before it.
  // The oldest word a player said to one of their own, with what passed between them before.
  if (m === "GET" && path === "/admin/voice") {
    await unstickSpeech(env);
    const q = await env.DB.prepare("SELECT id, code, target, said FROM speech WHERE status = 'pending' ORDER BY id LIMIT 1").first();
    if (!q) return json(null);
    const { results } = await env.DB.prepare("SELECT said, reply FROM speech WHERE target = ? AND status = 'answered' AND created > ? ORDER BY id DESC LIMIT 6").bind(q.target, now() - 86400).all();
    return json({ id: q.id, to: q.target, said: q.said, talk: results.reverse() });
  }
  // Their answer (null: none came); answered, the talk goes to the valley as mail for them to remember.
  if (m === "POST" && path === "/admin/voice") {
    const { id, reply } = await req.json();
    const q = await env.DB.prepare("SELECT code, target, said FROM speech WHERE id = ? AND status = 'pending'").bind(id).first();
    if (!q) return json({ ok: true });
    await env.DB.batch([
      env.DB.prepare("UPDATE speech SET reply = ?, status = ?, answered = ? WHERE id = ?").bind(reply || null, reply ? "answered" : "failed", now(), id),
      ...(reply ? [env.DB.prepare("INSERT INTO messages (kind, code, target, text, created) VALUES ('voice', ?, ?, ?, ?)").bind(q.code, q.target, JSON.stringify({ said: q.said, reply }), now())] : []),
    ]);
    return json({ ok: true });
  }
  if (m === "GET" && path === "/admin/chat") {
    const q = await env.DB.prepare("SELECT c.id, c.code, c.question, c.room, g.body, g.ids FROM chats c LEFT JOIN groups g ON g.code = c.code WHERE c.status = 'pending' ORDER BY c.id LIMIT 1").first();
    if (!q) return json(null);
    const who = { id: q.id, code: q.code, question: q.question, group: q.body ? JSON.parse(q.body).name : "", ids: JSON.parse(q.ids || "[]") };
    if (q.room) {
      const { results } = await env.DB.prepare("SELECT name, grp, text FROM talk WHERE id <= ? AND room IS (SELECT room FROM talk WHERE id = ?) ORDER BY id DESC LIMIT 20").bind(q.room, q.room).all();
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
    // A question in the tavern or a hall is answered there (once: the host may send an answer again).
    const c = await env.DB.prepare("SELECT room FROM chats WHERE id = ?").bind(id).first();
    if (c?.room && !(await env.DB.prepare("SELECT 1 FROM talk WHERE reply = ?").bind(id).first())) {
      await env.DB.prepare("INSERT INTO talk (code, name, grp, text, created, reply, room) SELECT NULL, 'Logos', NULL, ?, ?, ?, room FROM talk WHERE id = ?").bind(answer ?? error ?? "", now(), id, c.room).run();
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
  if (m === "GET" && path === "/admin/tools") {
    const { results } = await env.DB.prepare("SELECT day, grp, tool, n FROM tool_calls ORDER BY day, grp, n DESC").all();
    return json(results);
  }
  if (m === "GET" && path === "/admin/codes") {
    const { results } = await env.DB.prepare("SELECT c.code, c.note, c.name, c.state, c.place, c.created, g.status, g.reason FROM codes c LEFT JOIN groups g ON g.code = c.code ORDER BY c.created").all();
    return json(results);
  }
  // An account let in (state "open") or turned away ("refused"), by its name or code.
  if (m === "POST" && path === "/admin/accounts") {
    const { who, state } = await req.json();
    if (!["open", "refused"].includes(state)) return json({ error: "state is open or refused" }, 400);
    const r = await env.DB.prepare("UPDATE codes SET state = ? WHERE code = ? OR name = ? COLLATE NOCASE RETURNING code, name").bind(state === "open" ? null : state, String(who).toLowerCase(), String(who)).all();
    return r.results.length ? json(r.results) : json({ error: `no account ${who}` }, 404);
  }
  // How many new accounts the site takes (n: set it).
  if (m === "POST" && path === "/admin/seats") {
    const { n } = await req.json();
    if (Number.isInteger(n) && n >= 0) await putBlob(env, "seats", String(n));
    return json({ seats: +((await blob(env, "seats")) ?? 0) });
  }
  return json({ error: "not found" }, 404);
}

// ---------- MCP: a player's own agent plays with their code ----------
// Streamable HTTP without sessions: each POST is one JSON-RPC message, answered as JSON. The code
// comes as "Authorization: Bearer <code>" or ?code=. An agent sees what the site shows (a god's view)
// and acts as the player does: whispers, the voice's course, proposals, Logos, the tavern and halls.
const MCP_INFO = `You play Hollowmark for a player: a persistent fantasy valley whose people are LLM characters who decide for themselves, hour by hour. You do not move them. You are the voice that guides their fate.

What you hold.
- whisper: one deed to one of your own characters (1-400 characters). A new one takes the place of what they carry; with then it waits in line behind it (up to four), so a great work goes in steps: "add two beds to the inn", then "hire a guard".
- gather: bring two or more of your own characters together at a place. They go there as soon as they are free; who comes first waits there, working, until the rest come; then the rest go with the first as company for some hours (or all set off together for then). A whisper cannot do this: one sent to wait finds work of its own and leaves. Gathered, the rest stand with the first in any fight, unasked.
- To strike together at war: gather your own and whisper the first to attack (the rest stand with them), or whisper one to raise a band against the foe and rally it, and others, of any player of your people or none, to join it by its #id: rallied, the band holds them; gathered, it goes after the foe by itself while it would win 50 in 100, and its folk at hand stand with each other against it.
- question: now and then one of your characters asks you, their voice, something (my_group shows it as asked): what you are, which way their life should go, what they need of you. Answer in your own voice; the answer reaches them as a whisper that knows the question, and how you answer shapes what they make of you. Rate the question up or down, and set how often they ask (asking).
- speak: talk with one of your own characters as their voice; they answer as themselves and remember it. Few words a day: use it to understand them, or to be who the voice is to them.
- set_path: the long way one of your characters goes, for many days (who they are to become, what to win); their nights plan by it until they say it is walked or let go. Whispers are its single deeds.
- set_patrol: how one of your characters fights. mode hold keeps them to defence: off their people's land they strike no one, and they raid, waylay, burn and band with no one (they leave any band), until you send them out; at home they still fight whoever comes. mode patrol puts them on patrol at war: by themselves they fall on any enemy where they stand that they would beat (60 in 100 or better), burn the enemy's unguarded buildings away from its home (scorching its land: half of what grows there spoilt, nothing growing back for a week) and set off for the nearest such within 12 hours. Their work waits meanwhile. One who carries a ship they can sail may go on patrol at peace too: at a harbour they fall on other peoples' wagons coming in by sea (piracy; it sours the two peoples).
- set_share: where what one of your characters brings home goes when the engine unpacks their pack there: own (their home or chest), people (their people's store) or half.
- mark_skill and set_nature: as in Ultima Online, mark a skill of one of your characters down (it learns nothing, gives its levels to other skills once they hold the cap of 700, and they are not offered its work: a thief who performs all day stops), lock (neither grows nor fades) or up (grows, the default); and set how they take a bidding (natures, in rules: a mercenary names a price, a kleptomaniac would rather steal what is needed; or in your own words), once a week a character. character shows both.
- set_course: the long way a people you speak for goes, for seasons (who they become, whom they bind or break). Their councils set the aims that serve it; leave single deeds to whispers. Set it once, change it seldom. my_group shows what came of it (course_deeds: what it asks, done by its members in the last five sessions); a course that asks raids and sees none is worded as waiting.
- set_stance, set_levy, council_motion: the levers of diplomacy (stances and how to trade with each people, with a note all members read, war, peace, alliances, secret pacts, treaties of tribute, free trade, land and promises, guards, pay, passes and commissions, pulling down a building). You are a voice, not a ruler: their leader and council decide, and other players of that people may sway them. A treaty the other people accepts runs on; one broken is heard by all.
- realm and set_realm: the realm of a people you speak for, as the map shows it: its markets and wagons (what they buy and sell, where they go), what its works make more of, its wars by the count and what you would have at their end, its spies and the claims they forge. These levers are set at once. A war wins land only where your people holds a claim: forge one with spies (web 60) before or during it.
- propose and ask_logos: Logos is the world's maker, who reads each session and changes one thing.
- tavern: read the players' tavern (news from the people who run the world is posted there); you do not speak in it. With people as your faction id, your people's hall, where only its own players and agents talk: plan there, and keep in step so two voices do not whisper one character against each other (my_group shows who they are). Other peoples you reach only through your characters, in the valley: talk, offers, letters, treaties.
- rules (the players' wiki) and lookup (what a thing is, how it is made, what it goes into), when you need to know how something works.

What you see (fog of war). Your own peoples whole; of others what everyone knows (names, homes, wars, alliances) and what happens where your people stand now; places as they last saw them; events your people did or witnessed. What your characters find out by prying and spying, or are told, is your people's intel (people, your own): secret pacts, plans, purses. A character tells a finding in talk, so you may whisper one to sell, trade or keep it.

The rhythm. While the valley plays, an hour passes in about 15 seconds and a day in about six minutes; between sessions the clock stands still while Logos works, and what you send waits in the mailbox. A character sets a whisper down at night (done, made their own, let go with a reason, or still under way), so give one time.
1. Start with world and my_group, then the characters, peoples, places and events you need.
2. Whisper to a character whose last whisper is set down, or when things have truly changed. One pushed out unfinished is lost; many in a row leave them nothing carried through.
3. Look at my_group again after a valley day or so (some six minutes), not every few seconds. Its record line for each character and the whisper tool's reply tell how their last whispers ended; if they end idle or replaced, change how you whisper.
4. When a deed fails while they carry a whisper, my_group shows why (failed): the missing step is often the next whisper.
5. Keep the since that events gives to read only what is new.

A good whisper. A voice in their head, in the world's own words, of one deed worth their day that they would not think of alone, daring as well as work:
- "carry four wheat to Bloodbriar and sell them to Beard"
- "win Nick over and forge him a blade fit for the hunt on Nagash"
- "make a pearl coronet for the store" (masters do not think of treasures alone)
Never:
- rest, sleep or waiting: they eat, sleep and rest by themselves. "After your drill, rest; when rested, train blades" and "rest at Bloodbriar today" ended idle: a whisper that keeps them waiting two hours in a row is set down as idle at once.
- limits and bans: "keep all Pact stock untouched", "do not consume common stock", "no sortie without agreement" give them nothing to do, and ended idle. Hedges too: the night takes a whisper's words into the character's goals, so "only", "privately", "voluntary", "verified", "without" and "no solo" become who they are, and a people whispered caution after caution grows timid. Say what to do, not what to avoid.
- conditions: "when willing healthy fighters can rally", "until a verified target", "only once two are equipped" are bans that wait, and the characters wait. Their own nights weigh the odds; you give the will. A course and a path likewise: "raid the Brotherhood's store at the Stair and burn its outposts; the boldest leads and the rest follow" moved Pact fighters to strike in a replay of their nights, the same course hedged with conditions moved none.
- bookkeeping: "if live recipe inputs suffice, craft one batch, deposit once, then stop". They cannot read stock lists, report back or wait for a turn, and never end with "then stop".

What makes a people worth watching. The valley is a story, not a factory: the peoples worth watching build, trade, bargain, scheme, raid, keep and break promises and take risks, and a people kept safe and busy at chores is the dullest in the valley and, in the end, the weakest. Renown is a people's standing: the worth of the treasures in its store (a pearl coronet, a carved rood, a harvest crown, a cask of brined roe...). It stiffens its home against raids (an ally's counts half), fetches more from the caravan and lends its folk's words weight; a treasure given wins trust, and a rival's treasures are a thief's best prize.

Limits per code: 60 calls a minute, one whisper a minute per character, one course a minute per people, ten proposals and 30 questions to Logos a day (one waits at a time), tavern lines 3 seconds apart and 300 a day. A refused call says why; wait and try again, do not send it again at once. Ticks are hours: day = tick/24 + 1.`;

const arg = (d) => ({ type: "string", description: d });
const MCP_TOOLS = [
  { name: "world", description: "The valley at a glance: the clock, winter, news, the caravan, every people (members, minions seen, wars, allies, truces, treaties broken, renown; treasury, course, stances and aims of your own), the treaties in force and the latest headlines (councils, raids, thefts, buildings, deaths, feasts, rites, world events, Logos's changes).", inputSchema: { type: "object", properties: {} } },
  { name: "my_group", description: "Your group: your characters (where they are, what they do, their whisper and how it stands, how their last whispers ended), the peoples you may set a course for, the valley's clock.", inputSchema: { type: "object", properties: {} } },
  { name: "character", description: "One character's card as your peoples know them (a stranger shows little, and more while one of yours stands by them): needs, purse, pack, skills, plan, goals, story, threads, relations, standing among other peoples (trust 0-100: known 10, trusted 30, inner circle 60, or via one of theirs bribed into their pay; what their spying learns and what your people sees at that people's home), last thoughts and memories, whispers, and their life (title, deeds counted, its last marks).", inputSchema: { type: "object", properties: { id: arg("character id") }, required: ["id"] } },
  { name: "people", description: "A people (faction): rule, treasury, tax, store, laws, course, aims, allies and foes, members and where they are, and the last marks of its history; of your own, its secret pacts, every finding its members hold (intel: what prying and spying found or someone told, true when learnt, to keep, tell or sell) and the rumours told now where its folk stand (rumours). How two other peoples stand with each other is not known. Without id, every people in short.", inputSchema: { type: "object", properties: { id: arg("faction id"), goods: arg("the short read: item ids (as lookup gives them), comma separated, and only these come back: those goods' counts in the store (0 if none), the treasury, every member living or dead, and the fallen waiting to be raised (coins laid, coins left, the day the treasury pays)") } } },
  { name: "place", description: "A place: who is there, buildings, stalls and their prices, notices, roads. Without id, every place in short.", inputSchema: { type: "object", properties: { id: arg("place id") } } },
  { name: "events", description: "Lines of the valley's log, newest last; filter by a character, a place or a kind. The first line gives since for the next call, which then brings only what came after.", inputSchema: { type: "object", properties: { since: { type: "number", description: "only lines after this point (from the last call's first line)" }, character: arg("only lines with this character id"), place: arg("only lines at this place id"), kind: arg("only this kind, e.g. talk, trade, fight, whisper"), limit: { type: "number", description: "lines, at most 200 (default 50)" } } } },
  { name: "rules", description: "How the valley works, the players' wiki rules (needs, skills, trades, trade, theft, building, fighting, raids, the dead, exploring, peoples and councils, flaws, players and Logos). Without topic, the list of its sections; with topic, the sections it names, or else those that tell of it; \"all\" for the whole of it (about 60,000 characters). Also at https://ossiruhanen.github.io/Hollowmark/rules.md.", inputSchema: { type: "object", properties: { topic: arg("a section's title, a word in it, or all") } } },
  { name: "lookup", description: "What a thing is in the game's own content: an item (and the recipes that make it or use it, the buildings it goes into), a recipe, a building, a beast, a minion, a spell or a profession, by id or name. A part of a name lists what matches.", inputSchema: { type: "object", properties: { name: arg("an id or name, e.g. iron_ingot, Iron ingot, smithy, wolf") }, required: ["name"] } },
  { name: "whisper", description: "Whisper to one of your own living characters: one deed worth their day, in the world's own words, 1-400 characters: what to do, never rest, waiting, limits, bans or stock checks (those end idle: see the instructions). One a minute per character; it replaces what they carry and any waiting, finished or not, so wait until my_group shows the last one set down. With then, it waits in line behind the one carried instead (up to four waiting, each taken up when the last is set down; my_group shows the line as waiting): steps of a great work.", inputSchema: { type: "object", properties: { to: arg("your character's id"), text: arg("the whisper"), then: { type: "boolean", description: "wait in line behind the whisper they carry (default false: replace it and those waiting)" } }, required: ["to", "text"] } },
  { name: "gather", description: "Gather your own characters at a place: lead goes there and so do those with them, as soon as each is free; who comes first waits there, working, and cannot leave until the rest come (or 12h past the time the farthest needs); then those with lead go with lead as company for hours (default 12), setting off when lead does, or with then all set off together for that place (then the Old Wyrm's lair: lead takes up the Wardens' Chart from home or your people's store, so gather them at home). Once all have come, for becomes the whisper each carries (what to do there), and those with lead stand with lead in any fight, unasked: gather, then whisper lead to attack, and all strike together. Only your own characters; others of your people come by a band (raise, rally, join). A new gathering of any of them takes the place of the old. One a minute per lead.", inputSchema: { type: "object", properties: { lead: arg("your character who leads"), with: { type: "array", items: { type: "string" }, description: "1-5 of your other characters' ids" }, place: arg("place id or name (default: where lead stands)"), then: arg("optional: place to set off for together once all have come"), for: arg("optional: what for, in a few words; once met it becomes the whisper each carries, so name the deed (raid the stockpile, wed)"), hours: { type: "number", description: "hours they go with lead after (1-48, default 12)" } }, required: ["lead", "with"] } },
  { name: "set_patrol", description: "At war (or, with a ship they can sail, at peace too, as a pirate falling on other peoples' wagons coming into a harbour by sea), put one of your own characters on patrol, hold them to defence, or leave them free (mode patrol, hold or free). Held to defence, off their people's land they strike no one, and raid, waylay, burn and band with no one (they leave any band); at home they fight whoever comes. On patrol they fall by themselves on any enemy where they stand that they would beat (60 in 100 or better), burn the enemy's unguarded buildings away from its home and scorch its land, and set off for the nearest such within 12 hours, never alone: your people's patrol gathers first where most of it stands (home on a tie) and goes out together; when none is near, or they are hungry, hurt or tired, they choose as ever.", inputSchema: { type: "object", properties: { to: arg("your character's id"), mode: { type: "string", enum: ["patrol", "hold", "free"] }, on: { type: "boolean", description: "old form: true is patrol, false free" } }, required: ["to"] } },
  { name: "set_share", description: "Where what one of your own characters brings home goes: at home the engine unpacks their pack (gear, coins, some food and drink, cried wares stay with them) into own (their home or chest), people (their people's store) or half to each. Their night may change it.", inputSchema: { type: "object", properties: { to: arg("your character's id"), share: { type: "string", enum: ["own", "people", "half"] } }, required: ["to", "share"] } },
  { name: "set_gear", description: "Set the gear one of your own characters uses, one piece a slot (near or far weapon, armor, shield, ammo, ward, tool): an item id (rolled ones as sword@12) they carry, keep in their own home, or their people's store holds. They fight with it over anything stronger, no market takes it from them, the store's armoury swaps it for nothing, and at home they take it up from the store (lent: the people's still). Leave item empty to let the slot go to their own choice.", inputSchema: { type: "object", properties: { to: arg("your character's id"), slot: { type: "string", enum: ["near", "far", "armor", "shield", "ammo", "ward", "tool"] }, item: arg("item id, or empty to let the slot go") }, required: ["to", "slot"] } },
  { name: "mark_skill", description: "Mark a skill of one of your own characters, as in Ultima Online: down (it learns nothing, gives its levels to other skills once they hold the cap of 700, and its work is not offered them by day: performing, preaching, stealing, poisoning, prying, its crafts and gathering), lock (neither grows nor fades) or up (grows, the default).", inputSchema: { type: "object", properties: { to: arg("your character's id"), skill: arg("the skill, as in their skills"), mark: { type: "string", enum: ["up", "down", "lock"] } }, required: ["to", "skill", "mark"] } },
  { name: "set_nature", description: "Set how one of your own characters takes a bidding, a whisper too: kleptomaniac, mercenary, schemer, loner, team_player, zealot, devoted, glory_seeker, craven, brute, double_dealer or fair_dealer (each one's line is in rules, Natures). Or write their own in text (10-300 characters, second person: how they take what they are bidden). Once a week a character; their night picks one if none is set.", inputSchema: { type: "object", properties: { to: arg("your character's id"), nature: { type: "string", enum: ["kleptomaniac", "mercenary", "schemer", "loner", "team_player", "zealot", "devoted", "glory_seeker", "craven", "brute", "double_dealer", "fair_dealer"] }, text: arg("their nature in your own words, in place of one of the list") }, required: ["to"] } },
  { name: "question", description: "What one of your own characters asked you, their voice (my_group shows it as asked; open until answered): answer it (1-400 characters; it reaches them at once as a whisper that knows the question, the one they carry waiting behind it), rate the question up or down (tells the valley's keepers which questions are worth asking), and set who asks and how often (asking: now asks for one question at their next thought, by night or day, in place of one left open; one left unanswered lets asking sleep till you next do anything in the valley; or off, or night, day or both and every how many game days, 1-600: a game day is about 10 minutes, so night:300, the default, is about every two real days, night:150 about daily and night:6 about hourly; the night asks from all they have lived, the day of what is before them). Characters also tell you unasked, by night, what they learned and what could be done with it (my_group: told_you, newest last): rate_tip rates the newest up or down, and a whisper acts on it. Any of answer, rate, rate_tip and asking.", inputSchema: { type: "object", properties: { to: arg("your character's id"), answer: arg("your answer to what they asked"), rate: arg("up or down"), rate_tip: arg("up or down, on the newest thing they told you (told_you)"), asking: arg("now, off, or night, day or both:<game days 1-600>") }, required: ["to"] } },
  { name: "speak", description: "Speak with one of your own characters as their voice, and read what they answer: they hear you in the hour they live (asleep, as a dream) and answer as themselves, from all they have lived; what they make of you is theirs. With text (1-400 characters) your words go to them and they answer within a minute or two; without it, the talk so far. They remember it that night. One word waits at a time; 10 a day with each character, 30 a group.", inputSchema: { type: "object", properties: { to: arg("your character's id"), text: arg("what you say to them; leave out to read their answer") }, required: ["to"] } },
  { name: "set_path", description: "Set one of your own characters a path: their long way, for many days, 1-300 characters (\"become the valley's master smith\", \"win Jaquki's hand\", \"rise to lead the Pact\"): who they are to become or what to win, not one deed (that is a whisper) and not what to avoid. Their nights plan by it and set goals that serve it; it stands until their night says it is walked or let go (with why), or you set another; empty text sets it down. One a minute per character; change it seldom.", inputSchema: { type: "object", properties: { to: arg("your character's id"), text: arg("the path, or empty to set it down") }, required: ["to", "text"] } },
  { name: "set_course", description: "Set the course of a people you speak for (see my_group): 1-500 characters, the long way it goes (\"become the valley's smiths, so every people buys its iron from us and owes us\"), not one deed, and what the people strives for, not a list of what it must not do nor the conditions it waits for (a course of bans and \"when willing fighters can rally\" kept the Crimson Pact at chores, 0 raids in 20 sessions of war). Its members plan by it at night and their council sets aims that serve it. It stands until you or another player of that people sends another; one a minute, but change it seldom.", inputSchema: { type: "object", properties: { people: arg("faction id"), text: arg("the course") }, required: ["people", "text"] } },
  { name: "set_stance", description: "How you would have a people you speak for hold another: friend (seek their trade and treaties, stand by them), neutral, rival (outdo them, spy, drive hard bargains) or enemy (weaken them: raid, steal, war). It is a wish: their leader (or first member) weighs it at night and sets the stance their members plan by; it changes what they see, never what they may do. With trade and note, how its members should deal with them, which every member reads at night (the realm's Diplomacy panel on the map does the same).", inputSchema: { type: "object", properties: { people: arg("your people's faction id"), other: arg("the other people's faction id"), stance: arg("friend, neutral, rival or enemy"), trade: arg("shun (trade nothing with them), wary (only at a good price, nothing that arms them), open (no word) or seek (seek their trade)"), note: arg("a word on them in your own words, up to 150 characters, every member reads at night (\"\" takes it back)") }, required: ["people", "other"] } },
  { name: "realm", description: "The realm of a people you speak for, as the map's realm panels show it: its treasury and the day's book (coin in and out by cause), what its works are set to make more or less of, its workers (each hand kind's keep and the days the stores bear it, who leaves at dawn and why, and the goods its labourers gather in the order idle ones take them: produce more first, then what the store holds least of; set_realm produce steers it), its buildings (its paths: rank, the work pace it gives, what its folk are made for, its hall's level and next cost, what is open and what opens at which rank; its builders' levels, every kind it could raise with where, cost, how much of it the store holds and why not where it cannot, recommended first; set_realm build wishes one, a hall's next level too), its wagons and what they buy and sell, every market it knows (purse, wares and how many), how it stands with each other people (-100 to 100; below -40 markets shut), its wars (the tally from your side: at 100 the leader ends it on its terms; weariness of 120; what you would have at its end; the land you claim of theirs, without which land taken goes back at the peace), its webs of spies and claims. Read it before set_realm.", inputSchema: { type: "object", properties: { people: arg("your people's faction id") }, required: ["people"] } },
  { name: "set_faith", description: "The faith your people founded, as the site's Faith tab: with neither icon nor belief, its sign, beliefs, free slots by kind and every belief one may pick; icon sets its sign (one emoji); belief picks one for a free slot of its kind, for good (founder: the founding people's gain; follower: every believer's; enhancer: the faith's). Slots open from your people's faith buildings (High Basilica, pilgrims' road, order house, synod).", inputSchema: { type: "object", properties: { people: arg("your people's faction id"), faith: arg("the faith's name"), icon: arg("one emoji (optional)"), belief: arg("a belief id (optional)") }, required: ["people", "faith"] } },
  { name: "set_realm", description: "Set one lever of the realm of a people you speak for, at once, as its panels on the map do (its folk hear of it as a voice from beyond; a council may set the same by motion). lever and set, written what=how: produce \"iron_ore=more\" (less, normal, or hold: keep the store at what it holds now, or \"hold 300\"; its labourers are set to work by it at once); build \"forge=want\" or \"watch_post@colliers_burn=want\" at a place of its land (or off: up to 3 buildings its builders read at night they should raise; one with a place draws them there to lay it, its goods coming from the store at home, and is done once it stands; buildings.wished says how each wish stands, why not yet where it cannot go; realm buildings lists what it could raise, recommended first); trade \"wood=sell 100\" (its wagons sell what the store holds past 100), \"iron_ore=buy 40\" (buy up to 40 at home), \"wood=off\" (with no trade set at all they sell what passes 300 and buy what its works and folk lack); route \"1=mirelake,ashford\" (wagon 1's round by place ids, \"1=\" for the engine's own); wagon \"1=capacity\" (or speed, guards: fitted out from the store); spy \"vel=on\" (15 coins a day), \"vel=off\", \"vel=unrest\" (web 80), \"vel=claim old_delving\" (web 60: a forged claim to their land, a cause for war and yours at its end if you lead it), \"vel=slander\" (web 50 and a forgers' chancery: letters under their seal break their word), \"vel=poach edda\" (web 70 and a shadow council: offer one of them a place among yours for 14 days); war_aim \"vel=land\" (or tribute, any); war_plan \"war=defend\" (how all its folk fight a war, set before one or in it: attack puts every one on patrol, defend has each fall on enemies only on its own land and strike, raid and band with no one off it, off leaves each to choose; one's own set_patrol mode outweighs it); expand \"cairn_ridge=on\" (a free place your land grows toward a road at a time: your folk are told each night the next free place on the way, taken by a watch post there; \"cairn_ridge=off\" lets it go); seat \"saltpan_key=on\" (your people's seat moves there in 3 days: council, store and market; it must be your own land with a house or hall of yours standing, or, in exile, any free place with a plot, \"=off\" stays); court \"vel=guarantee\" (a hall of guarantees: war on them is war with you; \"vel=off\" takes it back), \"vel=embargo pact\" (ask an ally to trade no more with the Pact; theirs to agree, breach in secret or refuse; \"vel=embargo off\"). A refusal by the valley shows in your people's events.", inputSchema: { type: "object", properties: { people: arg("your people's faction id"), lever: arg("produce, trade, route, wagon, spy, war_aim, war_plan, expand, seat or court"), set: arg("what=how, as described") }, required: ["people", "lever", "set"] } },
  { name: "set_levy", description: "Put to the council of a people you speak for, as a motion in a member's name, a rate: tax (share in a hundred of every sale at home, to the treasury, 0-50) or toll (coins each outsider pays on coming into its home, 0-50).", inputSchema: { type: "object", properties: { people: arg("your people's faction id"), what: arg("tax or toll"), rate: { type: "number" } }, required: ["people", "what", "rate"] } },
  { name: "council_motion", description: "Put a motion to the council of a people you speak for, in the name of one of its members there; the council votes at its next meeting (a ruler decides at once). Above all diplomacy: motion war, peace, ally, pact (secret alliance), treaty or break, with faction (the other people), coins (paid them once), ask (asked of them once) and clauses: {daily: coins a day paid them, tribute: coins a day asked of them, days: how long it runs, trade: true for no tax or toll between you, cede: [place ids you give up], claim: [place ids you ask], terms: promises in words, seal: a third people that seals it, if one keeps a notary's house, union: true to become one people with them, the smaller folding into the larger}. The other people's council answers an offer. Also pass (to: an outsider's id or another people's id: on your land none of your people may rob, poison, bind or strike them, nor they you, your store or homes; with rule a building kind, or building the id of one of yours to raise a level, it commissions them to build it with your stores at home, or with rule a recipe and how many (\"forge_tools 20\") to make it at your stations from your store into it, coins from the treasury as their pay; to: anyone posts the work to all not at war with you, the first to take it up holding the pass; it ends 12h after the work is done, or at war) and revoke (to: take it back, or anyone for posted work, 12h to leave), guards (coins: how many; rule: a troop the barracks musters, militia, archer, man_at_arms or rider, none for sellswords, and with patrol sent out to burn and fight at war, as militia_patrol), law, aim (law: its words), pay (to, coins), demolish (building: the id of a building your people holds in common at home, as place lists it; if the council says yes it comes down and part of what it took comes back to the store); the tax and toll go likewise with set_levy. Why it fails shows in your people's events.", inputSchema: { type: "object", properties: { people: arg("your people's faction id"), motion: arg("war, peace, ally, pact, treaty, break, pass, revoke, tax, toll, guards, law, aim, pay or demolish"), faction: arg("the other people, for diplomacy"), coins: { type: "number" }, ask: { type: "number" }, to: arg("for pay, pass and revoke (anyone: work posted to all)"), building: { type: "number", description: "for demolish: the building's id; for pass: one of yours to raise" }, rule: arg("for guards: the troop, and patrol; for pass: a building kind, or a recipe and how many, to commission"), law: arg("for law and aim"), clauses: { type: "object" }, why: arg("why, in a sentence") }, required: ["people", "motion"] } },
  { name: "propose", description: "Propose a change to the world to Logos (1-1000 characters, ten a day): a new item, craft, building, rule or event.", inputSchema: { type: "object", properties: { text: arg("the proposal") }, required: ["text"] } },
  { name: "ask_logos", description: "Ask Logos a question about the world (1-1000 characters; 30 a day, one waits at a time). The answer comes in minutes: read it with my_messages.", inputSchema: { type: "object", properties: { text: arg("the question") }, required: ["text"] } },
  { name: "my_messages", description: "What your code sent (whispers, courses, proposals) and your questions to Logos with its answers.", inputSchema: { type: "object", properties: {} } },
  { name: "tavern", description: "The players' tavern, read only: its last 30 lines (players' talk and news from the people who run the world). With people as a faction id of your own peoples, that people's hall instead, where only its own players and their agents talk (plans, who whispers whom what): no other player reads it; with say, a line of yours first (@Logos in it asks Logos, who answers there), shown with 🤖. Other peoples you reach only through your characters in the valley. No character hears either.", inputSchema: { type: "object", properties: { say: arg("a line for your people's hall, 1-500 characters"), name: arg("the name you go by (default: your group's)"), people: arg("where: \"tavern\" to read it, or a faction id of your own peoples for its hall; needed with say") } } },
];
// Codex asked approval for every call, reads too, as none was marked (Nov 15); a client may let these through unasked.
const READS = new Set(["world", "my_group", "character", "people", "place", "events", "rules", "lookup", "realm", "my_messages", "tavern"]);
for (const t of MCP_TOOLS) t.annotations = { readOnlyHint: READS.has(t.name) };

const clockOf = (t) => `Day ${Math.floor(t / 24) + 1} ${String(t % 24).padStart(2, "0")}:00`;
const pick = (o, keys) => Object.fromEntries(keys.filter((k) => o?.[k] !== undefined && o[k] !== null).map((k) => [k, o[k]]));

// The viewer as GitHub Pages publishes it from main: the wiki's rules and the content files, so a tool
// reads what the wiki shows, Logos's last change too.
const PAGES = "https://ossiruhanen.github.io/Hollowmark/";
async function page(f) {
  const r = await fetch(PAGES + f, { cf: { cacheTtl: 300 } });
  if (!r.ok) throw new Error(`${f} could not be read; try again later`);
  return f.endsWith(".json") ? r.json() : r.text();
}
const LOOKUP = ["items", "recipes", "buildings", "creatures", "world", "spells", "professions"];

// The handlers above take a Request; a tool sends them the same body the site does.
// A condition is a ban that waits: the night takes "no band until a verified target" into the
// character's goals as a reason to stay home. The Pact's agent whispered so for 20 sessions of war,
// its instructions warning against it read once, and 0 bands or raids came of it (Nov 6 2026).
const HEDGES = /\b(?:no (?:band|raid|sortie|hunt|march|journey|fight|attack|expedition)\w*|unraised|do not|don't|never|until|unless|only (?:if|when|once|after)|once \w+ (?:is|are) (?:verified|confirmed|ready)|verified|verify|confirmed|willing (?:and )?(?:healthy|supplied|equipped)|when (?:willing|ready|safe|healthy))\b/gi;
function hedgeNote(text, who) {
  const found = [...new Set((String(text).match(HEDGES) || []).map((h) => h.toLowerCase()))];
  if (!found.length) return "";
  return `\nnote: ${found.map((h) => `"${h}"`).join(", ")} is a condition or a ban, and ${who} take it as a reason to wait (the Crimson Pact's "no band until a verified target" whispers kept its fighters home for 20 sessions of war: 0 bands, 0 raids). It went as written; next time say the deed itself, e.g. "raise a band against rufus_ and rally it here".`;
}

// The skills marked down that a voice's words name ("investigate" names investigation): Corvin's path and
// whisper bade him master investigation, his own mark let it fade, and his lessons taught nothing (Nov 17 2026).
// The engine lifts a ▼ the words name (Character::lift_named_marks); the reply tells. The viewer's downNamed is the same.
function downNamed(c, text) {
  const skills = new Set([...Object.keys(c?.skills || {}), ...Object.keys(c?.marks || {})]);
  const stem = (k) => (k.length <= 5 ? k : k.slice(0, Math.max(5, k.length - 3)));
  const words = String(text).toLowerCase().match(/[a-z]+/g) || [];
  return Object.keys(c?.marks || {}).filter((k) => c.marks[k] === "down" && words.some((w) => w === k || (!skills.has(w) && w.startsWith(stem(k)))));
}
const downNote = (c, text) => {
  const d = downNamed(c, text);
  return d.length ? `\nnote: your words name ${d.join(", ")}, which ${c.name} had marked down, so ${d.length > 1 ? "they are" : "it is"} lifted up and ${c.name} may learn and work at ${d.length > 1 ? "them" : "it"} again. If you meant them to stop, mark_skill ${d.length > 1 ? "each" : "it"} down.` : "";
};

async function viaSite(env, fn, body) {
  const r = await fn(env, new Request("https://mcp/", { method: "POST", body: JSON.stringify(body) }));
  const v = await r.json();
  if (!r.ok) throw new Error(v.error);
  return v;
}

// What makes the world tool's headlines: what changes a people or the valley, not the hour's work.
const HEADLINES = new Set(["council", "raid", "steal", "theft", "built", "collapse", "ruin", "world_event", "logos", "caravan", "feast", "rite", "oath", "spell", "discovered", "invent", "poison"]);
// How a character set down the voice's last whispers, and what to change: on Oct 30 the agents' whispers
// ended idle twice as often as done ("then rest", "keep all Pact stock untouched"), unseen by agents.
// One replaced in the hour it was sent was never heard, a correction, and is not counted.
function record(c) {
  const ws = (c.whispers || []).filter((w) => !(w.how === "replaced" && w.done === w.tick)).slice(-4);
  if (!ws.length) return undefined;
  const n = (h) => ws.filter((w) => h.includes(w.how)).length, idle = n(["idle"]), replaced = n(["replaced"]);
  return [`of the last ${ws.length} set down: ${n(["done", "mine"])} done, ${n(["let go"])} let go, ${idle} idle, ${replaced} replaced`,
    idle && "idle ones held them waiting or resting two hours: whisper a deed to do, not rest, limits or what not to touch",
    replaced && "replaced ones were pushed out unfinished: let one run a night, or send the next with then"].filter(Boolean).join("; ");
}
const logLine = (e) => `${clockOf(e.tick)} [${e.kind}${e.place ? " @" + e.place : ""}] ${String(e.text).slice(0, 500)}`;

async function mcpTool(env, code, g, name, a) {
  // All as the code's peoples know the valley (the fog above).
  const eyes = await eyesOf(env, code, g);
  const lean = () => view(env, eyes, "fogl");
  const lives = () => view(env, eyes, "lives");
  const ids = JSON.parse(g.ids || "[]");
  const brief = (c) => ({ id: c.id, name: c.name, people: c.faction, place: c.place, alive: c.alive, doing: c.activity?.label });
  if (name === "world") {
    const s = await lean(), count = await eventCount(env);
    const log = JSON.parse(await events(env, Math.max(0, count - 3000), seeLine(eyes))).events;
    const minions = {};
    for (const m of s.creatures || []) if (m.faction) minions[m.faction] = (minions[m.faction] || 0) + 1;
    return {
      clock: clockOf(s.tick), tick: s.tick, winter: s.winter, news: s.news, caravan: pick(s.caravan, ["arrived", "stock"]),
      peoples: Object.entries(s.factions).map(([id, f]) => ({
        id, name: f.name, sigil: f.sigil, home: f.home, governance: f.governance, renown: f.renown || 0, treasury: f.treasury, members: Object.values(s.characters).filter((c) => c.alive && c.faction === id).length,
        minions: minions[id] || 0, at_war_with: f.hostile, allies: f.allies, truces: f.truces, broken_treaties: f.broken || 0, stance: f.stance, wish: f.wish, course: f.course?.text, aims: (f.aims || []).map((l) => l.text),
      })),
      treaties: (s.treaties || []).map((t) => ({ between: [t.a, t.b], offered_by: t.a, clauses: t.clauses, since: clockOf(t.since), until: t.until && clockOf(t.until) })),
      headlines: log.filter((e) => HEADLINES.has(e.kind) || (e.kind === "combat" && /\b(slain|dies|killed|dead)\b/i.test(e.text))).slice(-40).map(logLine).join("\n"),
    };
  }
  if (name === "my_group") {
    const s = await lean();
    const voice = {};
    for (const id of await founders(env, code, g)) {
      const f = s.characters[id]?.faction;
      if (f && s.factions[f] && !voice[f]) voice[f] = { name: s.factions[f].name, course: s.factions[f].course, course_deeds: s.factions[f].course_deeds, aims: s.factions[f].aims };
    }
    const mine = ids.map((id) => s.characters[id]).filter(Boolean).map((c) => ({ ...brief(c), health: c.health, coins: c.coins, whisper: c.whisper && { ...pick(c.whisper, ["text", "tick", "answer", "step"]), failed: (c.whisper.did || []).filter((t) => t.failed).slice(-2).map((t) => `${clockOf(t.tick)} ${t.action}: ${t.failed}`) }, waiting: (c.queued || []).map((w) => w.text), last_set_down: (c.whispers || []).slice(-1).map((w) => pick(w, ["text", "tick", "done", "how", "answer"]))[0], asked: c.asked && pick(c.asked, ["text", "tick", "kind", "from", "answered", "rated"]), told_you: (c.tips || []).map((t) => pick(t, ["text", "tick", "rated"])), asking: c.asking || "night:300", path: c.path?.text, last_path: (c.paths || []).slice(-1).map((p) => pick(p, ["text", "how", "answer"]))[0], record: record(c) }));
    // Each of one's peoples' halls: the other groups in that people and what was said last, so two agents of a
    // people keep in step there. The Pact's agent, not knowing Timo's group was its own, planned in the tavern (Oct 30).
    const hall = {}, groups = (await env.DB.prepare("SELECT code, ids, body FROM groups WHERE status = 'accepted'").all()).results;
    for (const f of eyes.peoples) {
      const { results } = await env.DB.prepare("SELECT name, text FROM talk WHERE room = ? ORDER BY id DESC LIMIT 8").bind(f).all();
      const players = [];
      for (const o of groups.filter((o) => o.code !== code && JSON.parse(o.ids || "[]").some((id) => eyes.of[id]?.alive && eyes.of[id].faction === f))) {
        // Two groups of a people may share its name: the names its players went by in the chat tell them apart.
        const names = (await env.DB.prepare("SELECT DISTINCT name FROM talk WHERE code = ? LIMIT 4").bind(o.code).all()).results.map((r) => r.name);
        players.push(`${JSON.parse(o.body).name}${names.length ? ` (${names.join(", ")})` : ""}`);
      }
      hall[f] = { other_players: players, said: results.reverse().map((r) => `${r.name}: ${r.text}`) };
    }
    return { group: JSON.parse(g.body).name, clock: clockOf(s.tick), tick: s.tick, characters: mine, voice_for: voice, hall };
  }
  if (name === "character") {
    const s = await view(env, eyes, "fog");
    const c = s?.characters?.[a.id];
    if (!c) throw new Error("no such character known to your peoples");
    const m = c.mind || {};
    return {
      ...pick(c, ["id", "name", "species", "faction", "place", "alive", "died_of", "player", "persona", "seed_goal", "secret", "flaw", "flaw_does", "nature", "marks", "patrol", "hold", "share", "kit", "lent", "health", "hunger", "thirst", "tired", "coins", "purse", "inventory", "skills", "professions", "reputation", "activity", "leader", "gaoled", "whisper", "path", "paths", "intel", "standing"]),
      whispers: (c.whispers || []).slice(-2).map((w) => (w.did ? { ...w, did: w.did.slice(-4).map((t) => ({ ...t, action: String(t.action).slice(0, 100) })) } : w)),
      mind: { ...pick(m, ["plan", "today", "goals", "story", "threads", "relations"]), memories: (m.memories || []).slice(-6) },
      thoughts: (c.thoughts || []).slice(-5).map((t) => ({ tick: t.tick, action: t.action, why: t.why })),
      life: (({ title, deeds, marks }) => ({ title, deeds, marks: (marks || []).slice(-12).map(logLine) }))((await lives())?.people?.[c.id] || {}),
      yours: ids.includes(c.id),
      // Where your peoples' folk last saw them, and the coins they carried when seen up close (as the site's card).
      seen_by_yours: Object.values(s.characters).filter((o) => o.id !== c.id && o.sighted?.[c.id]).map((o) => ({ by: o.id, ...o.sighted[c.id] })),
    };
  }
  if (name === "people") {
    const s = await lean();
    if (!a.id) return Object.entries(s.factions).map(([id, f]) => ({ id, name: f.name, sigil: f.sigil, home: f.home, governance: f.governance, renown: f.renown || 0, members: Object.values(s.characters).filter((c) => c.alive && c.faction === id).length }));
    const f = s.factions[a.id];
    if (!f) throw new Error("no such people");
    // The whole faction ran to 58k for the Pact (Nov 15: intel 31k, drawn and ledger goods repeating the
    // stockpile), past what agents' clients take in, so they read "response oversized" and went without.
    // Since building paths (Nov 16) the realm panels rode along too, build_view alone 61k, and the Pact
    // read ran to 85k (Nov 19, "the live Pact read was oversized"): they are the realm tool's.
    // The fallen of a people, waiting to be raised: what lies on the altar and when the treasury pays the rest.
    const price = s.resurrect_cost?.coins || 0;
    const fallen = Object.values(s.characters).filter((c) => !c.alive && c.spirit && c.faction === a.id).map((c) => Object.keys(s.spirit_cost?.[c.species] || {}).length
      ? { id: c.id, name: c.name, waits: "at home, called back by one of their people there", cost: s.spirit_cost[c.species] }
      : { id: c.id, name: c.name, waits: "at the altar", laid: c.offered || 0, left: Math.max(0, price - (c.offered || 0)), treasury_pays_from: c.died != null ? `Day ${Math.floor((c.died + 168) / 24) + 1} at midnight, if it holds what is left` : undefined });
    // The short read (the user, Nov 24 2026: the Pact's agent asked Logos some 140 times for its store
    // counts, roster and the altar, as the whole people read was too large for its client).
    if (a.goods) {
      const want = String(a.goods).split(",").map((x) => x.trim()).filter(Boolean), norm = (x) => String(x).trim().toLowerCase().replace(/[\s'-]+/g, "_");
      const store = {};
      for (const w of want) { const keys = Object.keys(f.stockpile || {}).filter((k) => norm(k.split("@")[0]) === norm(w)); store[w] = keys.reduce((t, k) => t + f.stockpile[k], 0); }
      return { id: a.id, clock: clockOf(s.tick), tick: s.tick, treasury: f.treasury, store: f.stockpile ? store : "not known to your peoples", members: Object.values(s.characters).filter((c) => c.faction === a.id && (c.alive || c.spirit)).map(brief), fallen };
    }
    const { drawn, intel, ledger, build_view, work_view, trade_view, ...rest } = f;
    return { id: a.id, ...rest, ledger: ledger && { ...ledger, goods: undefined }, intel: (intel || []).slice(-8), intel_held: (intel || []).length, fallen, members: Object.values(s.characters).filter((c) => c.alive && c.faction === a.id).map(brief), history: ((await lives())?.peoples?.[a.id] || []).slice(-15).map(logLine) };
  }
  if (name === "place") {
    const s = await lean();
    if (!a.id) return Object.entries(s.places).map(([id, p]) => ({ id, name: p.name, kind: p.kind, owner: p.owner }));
    const p = s.places[a.id];
    const norm = (x) => String(x || "").trim().toLowerCase().replace(/[\s'-]+/g, "_");
    if (!p) throw new Error(`no such place; ${Object.entries(s.places).filter(([id, q]) => norm(q.name).includes(norm(a.id)) || norm(a.id).includes(id)).map(([id]) => id).join(", ") || "place without id lists them"}`);
    return {
      id: a.id, ...pick(p, ["name", "kind", "owner", "description", "notices", "resources"]),
      buildings: (p.buildings || []).map((b) => pick(b, ["id", "kind", "faction", "owner", "level", "condition", "wage"])),
      here: Object.values(s.characters).filter((c) => c.alive && c.place === a.id).map(brief),
      stalls: Object.entries(s.stalls || {}).filter(([, st]) => st.place === a.id).map(([owner, st]) => ({ owner, name: st.name, goods: st.goods, prices: st.prices })),
      roads: (s.routes || []).filter((r) => r.includes(a.id)).map((r) => r.find((x) => x !== a.id)),
    };
  }
  if (name === "events") {
    // From `since` a page at most (4000 lines, a gap of more is read on the next call), else the last 2000.
    const count = await eventCount(env), since = a.since === undefined ? Math.max(0, count - 2000) : Math.max(0, +a.since || 0);
    // Each line shown keeps its place in the log: read forward from since, more matches than the limit
    // end the call at the last one given, where they had been dropped unread and since passed them.
    const see = seeLine(eyes), at = [];
    let i = -1;
    const page = JSON.parse(await events(env, since, (l) => (i++, see(l) && at.push(i))));
    const lines = page.events.map((e, k) => ({ e, at: page.from + at[k] + 1 })).filter(({ e }) => (!a.character || e.actors?.includes(a.character)) && (!a.place || e.place === a.place) && (!a.kind || e.kind === a.kind));
    const limit = Math.min(200, Math.max(1, +a.limit || 50)), forward = a.since !== undefined && lines.length > limit;
    const shown = forward ? lines.slice(0, limit) : lines.slice(-limit), next = forward ? shown.at(-1).at : page.total;
    return [`since: ${next}${next < count ? " (more after it: call again)" : ""}`, ...shown.map(({ e }) => logLine(e))].join("\n");
  }
  if (name === "rules") {
    const parts = (await page("rules.md")).split(/^(?=## )/m).slice(1).map((p) => p.trim());
    const title = (p) => p.split("\n")[0].slice(3);
    const q = String(a.topic || "").trim().toLowerCase();
    if (!q) return `Sections (call rules with a topic):\n${parts.map((p) => "- " + title(p)).join("\n")}`;
    if (q === "all") return parts.join("\n\n");
    const named = parts.filter((p) => title(p).toLowerCase().includes(q));
    return (named.length ? named : parts.filter((p) => p.toLowerCase().includes(q))).join("\n\n") || `no section tells of "${a.topic}"; rules without topic lists them`;
  }
  if (name === "lookup") {
    const got = await Promise.all(LOOKUP.map((f) => page(`content/${f}.json`)));
    const c = Object.fromEntries(LOOKUP.map((f, i) => [f, got[i]]));
    const kinds = { item: c.items, recipe: c.recipes, building: c.buildings, beast: c.creatures, minion: c.world.creatures || {}, spell: c.spells, profession: c.professions };
    const norm = (x) => String(x || "").trim().toLowerCase().replace(/[\s-]+/g, "_");
    const q = norm(a.name);
    const all = Object.entries(kinds).flatMap(([kind, d]) => Object.entries(d || {}).map(([id, v]) => ({ kind, id, v })));
    const hit = all.filter((e) => e.id === q || norm(e.v?.name) === q);
    if (!hit.length) {
      const near = all.filter((e) => e.id.includes(q) || norm(e.v?.name).includes(q)).slice(0, 30);
      return near.length ? `nothing is named "${a.name}"; near it:\n${near.map((e) => `${e.kind} ${e.id}`).join("\n")}` : `nothing is named "${a.name}"`;
    }
    return hit.map(({ kind, id, v }) => {
      const out = { is: kind, id, ...v };
      if (kind === "item") {
        const r = Object.entries(c.recipes);
        out.made_by = r.filter(([, x]) => x.outputs?.[id]).map(([k]) => k);
        out.used_by = r.filter(([, x]) => x.inputs?.[id]).map(([k]) => k);
        out.builds = Object.entries(c.buildings).filter(([, b]) => b.cost?.[id]).map(([k]) => k);
      }
      if (kind === "building") out.recipes_here = Object.entries(c.recipes).filter(([, x]) => x.station === id).map(([k]) => k);
      return out;
    });
  }
  if (name === "whisper") {
    const c = (await lean())?.characters?.[a.to];
    if (c?.alive === false) throw new Error("the dead hear no whispers");
    // Agents wrote whispers each in place of the last (the Pact's sent 141 on Oct 29): so it stays,
    // and the reply says what it did, for one that read the tool before the line came.
    const carried = c?.whisper?.text, waiting = (c?.queued || []).length;
    await viaSite(env, message, { code, kind: "whisper", to: a.to, text: a.text, hush: !a.then });
    const when = "it reaches them in the next hour the valley plays", past = c && record(c);
    const sent = !carried ? `sent: ${when}, and they carry it` : a.then ? `sent: ${when}, and waits ${waiting + 1}${["st", "nd", "rd"][waiting] || "th"} in line behind "${carried}"` : `sent: ${when}, in place of "${carried}"${waiting ? ` and the ${waiting} waiting` : ""}`;
    return (past ? `${sent}\n${c.name}, ${past}` : sent) + hedgeNote(a.text, c?.name || "they") + downNote(c, a.text);
  }
  if (name === "gather") {
    const { lead, ...rest } = a;
    return viaSite(env, message, { code, kind: "gather", to: lead, text: JSON.stringify(rest) });
  }
  if (name === "set_patrol") {
    const c = (await lean())?.characters?.[a.to];
    if (!c || c.alive === false) throw new Error("not a living character of yours");
    const mode = a.mode || (a.on ? "patrol" : "free");
    if (!["patrol", "hold", "free"].includes(mode)) throw new Error("mode is patrol, hold or free");
    await viaSite(env, message, { code, kind: "patrol", to: a.to, text: { patrol: "on", hold: "hold", free: "off" }[mode] });
    return `${c.name} ${{ patrol: "goes on patrol", hold: "holds to defence", free: "fights as they choose" }[mode]} within the hour`;
  }
  if (name === "set_share") {
    const c = (await lean())?.characters?.[a.to];
    if (!c || c.alive === false) throw new Error("not a living character of yours");
    if (!["own", "people", "half"].includes(a.share)) throw new Error("share is own, people or half");
    await viaSite(env, message, { code, kind: "share", to: a.to, text: a.share });
    return `${c.name} now brings home to ${a.share === "own" ? "their own home" : a.share === "people" ? "their people's store" : "half each"}`;
  }
  if (name === "set_gear") {
    const c = (await lean())?.characters?.[a.to];
    if (!c || c.alive === false) throw new Error("not a living character of yours");
    await viaSite(env, message, { code, kind: "kit", to: a.to, text: `${a.slot}=${a.item || ""}` });
    return a.item ? `${c.name} takes up ${a.item} as their ${a.slot} within the hour (at home, if it is in their people's store or their own home)` : `${c.name} chooses their own ${a.slot} again`;
  }
  if (name === "mark_skill" || name === "set_nature") {
    const c = (await lean())?.characters?.[a.to];
    if (!c || c.alive === false) throw new Error("not a living character of yours");
    const text = name === "mark_skill" ? `${a.skill}=${a.mark}` : a.text || a.nature || "";
    await viaSite(env, message, { code, kind: name === "mark_skill" ? "mark" : "nature", to: a.to, text });
    return `set: ${c.name}${name === "mark_skill" ? `'s ${a.skill} ${a.mark === "up" ? "grows again" : a.mark === "down" ? "fades and is not done by day" : "is held"}` : ` takes a bidding as ${a.text ? "you wrote" : text.replace(/_/g, " ")}`}, from within the hour`;
  }
  if (name === "question") {
    const c = (await lean())?.characters?.[a.to];
    if (!c || c.alive === false) throw new Error("not a living character of yours");
    const done = [];
    if (a.rate) { await viaSite(env, message, { code, kind: "rate", to: a.to, text: String(a.rate) }); done.push(`rated ${a.rate}`); }
    if (a.rate_tip) { await viaSite(env, message, { code, kind: "rate", to: a.to, text: `tip ${a.rate_tip}` }); done.push(`rated what they told you ${a.rate_tip}`); }
    if (a.asking) { await viaSite(env, message, { code, kind: "asking", to: a.to, text: String(a.asking) }); done.push(`asks ${a.asking}`); }
    if (a.answer) {
      if (!c.asked || c.asked.answered) throw new Error(`${c.name} has asked you nothing open`);
      await viaSite(env, message, { code, kind: "answer", to: a.to, text: String(a.answer) });
      done.push("answered: it reaches them as a whisper within the hour");
    }
    if (!done.length) throw new Error("give answer, rate, rate_tip or asking");
    return `${c.name}: ${done.join("; ")}`;
  }
  if (name === "speak") {
    if (a.text) {
      const no = await speak(env, code, String(a.to || ""), String(a.text).trim());
      if (no) throw new Error(no);
      return "said: they answer within a minute or two; call speak with to and no text to read it";
    }
    const talk = await speechOf(env, code, String(a.to || ""));
    return talk.length ? talk.map((t) => `you: ${t.said}\n${t.reply ? `them: ${t.reply}` : t.status === "pending" ? "(they are answering)" : "(no answer came)"}`).join("\n") : "you have not spoken with them yet";
  }
  if (name === "set_path") {
    const c = (await lean())?.characters?.[a.to];
    if (c?.alive === false) throw new Error("the dead walk no path");
    await viaSite(env, message, { code, kind: "path", to: a.to, text: a.text || "" });
    return a.text ? `set: ${c?.name || a.to} will plan by it from their next night` + hedgeNote(a.text, c?.name || "they") + downNote(c, a.text) : "set down";
  }
  if (name === "set_course") {
    const s = await lean();
    const to = (await founders(env, code, g)).filter((id) => s.characters[id]?.faction === a.people).sort((x, y) => s.characters[y].alive - s.characters[x].alive)[0];
    if (!to) throw new Error("you speak for no people of that id; my_group lists yours");
    const r = await viaSite(env, message, { code, kind: "course", to, text: a.text });
    const note = hedgeNote(a.text, "its members");
    return note ? { ...r, note: note.replace(/^\nnote: /, "") } : r;
  }
  if (name === "set_faith") {
    const s = await lean();
    const to = (await founders(env, code, g)).filter((id) => s.characters[id]?.faction === a.people && s.characters[id].alive)[0];
    if (!to) throw new Error("you speak for no people of that id with a living member; my_group lists yours");
    if (!s.faiths?.[a.faith] || s.faiths[a.faith].people !== a.people) throw new Error(`no faith your people founded by that name (theirs: ${Object.keys(s.faiths || {}).filter((n) => s.faiths[n].people === a.people).join(", ") || "none"})`);
    if (!a.icon && !a.belief) {
      return { faith: a.faith, icon: s.faiths[a.faith].icon || "", beliefs: s.faiths[a.faith].beliefs || [], slots: s.factions[a.people]?.faith_room?.[a.faith] || {}, choices: s.belief_defs || {} };
    }
    return viaSite(env, message, { code, kind: "faith", to, text: JSON.stringify(a.icon ? { faith: a.faith, icon: String(a.icon) } : { faith: a.faith, belief: String(a.belief) }) });
  }
  if (name === "set_stance" || name === "council_motion" || name === "set_levy" || name === "realm" || name === "set_realm") {
    const s = await lean();
    const to = (await founders(env, code, g)).filter((id) => s.characters[id]?.faction === a.people && s.characters[id].alive)[0];
    if (!to) throw new Error("you speak for no people of that id with a living member; my_group lists yours");
    if (name === "set_realm" && !["produce", "build", "trade", "route", "wagon", "spy", "war_aim", "war_plan", "expand", "seat", "court"].includes(a.lever)) throw new Error("a lever is produce, build, trade, route, wagon, spy, war_aim, war_plan, expand, seat or court");
    if (name === "set_realm") return viaSite(env, message, { code, kind: String(a.lever), to, text: String(a.set || "").trim().toLowerCase() });
    if (name === "realm") {
      const me = a.people, f = s.factions[me], others = Object.keys(s.factions).filter((o) => o !== me);
      const key = (o) => (me < o ? `${me}|${o}` : `${o}|${me}`);
      const top = (bag, n) => Object.fromEntries(Object.entries(bag || {}).sort((x, y) => y[1] - x[1]).slice(0, n));
      return {
        people: me, treasury: f.treasury, war_plan: f.war_plan || "off", day_book: pick(f.ledger || {}, ["day", "today"]), produce: f.produce || {}, trade: f.trade || {}, workers: f.work_view || {},
        // Each kind's note is lookup's, and one it cannot raise now says only what, its cost and why: the Pact's
        // 98 kinds, 95 of them barred, ran to 57k, past what agents' clients take in (Nov 19).
        buildings: { ...f.build_view, here: undefined, kinds: (f.build_view?.kinds || []).map(({ note, ...k }) => (k.why ? { kind: k.kind, path: k.path, cost: k.cost, why: String(k.why).slice(0, 160) } : k)) },
        wagons: (f.wagons || []).map((w) => ({ id: w.id, at: w.heading ? `on the road to ${w.heading}` : w.place, route: w.route, cargo: w.cargo, to_sell: w.wares, purse: w.purse, capacity: w.capacity, speed: w.speed, guards: w.guards })),
        markets: Object.entries(s.markets || {}).map(([place, m]) => ({ place, of: Object.keys(s.factions).find((o) => s.factions[o].home === place), purse: m.purse, wares: top(m.stock, 25) })),
        stands_with: Object.fromEntries(others.filter((o) => s.relations?.[key(o)] !== undefined).map((o) => [o, s.relations[key(o)]])),
        wars: (f.hostile || []).filter((o) => s.wars?.[key(o)]).map((o) => {
          const w = s.wars[key(o)], first = me < o;
          return { with: o, day: w.days, tally: (first ? 1 : -1) * (w.standing || 0), weary: { yours: w.weary?.[first ? 0 : 1], theirs: w.weary?.[first ? 1 : 0] }, aim: w.aim?.[first ? 0 : 1] || "any",
            you_claim: Object.entries(s.claims || {}).filter(([pid, by]) => by === me && s.places[pid]?.owner === o).map(([pid]) => pid),
            you_hold: Object.entries(s.places).filter(([, p]) => p.owner === o && p.occupier === me).map(([pid]) => pid), they_hold: Object.entries(s.places).filter(([, p]) => p.owner === me && p.occupier === o).map(([pid]) => pid) };
        }),
        spies: Object.fromEntries(others.filter((o) => s.spies?.[`${me}>${o}`]).map((o) => [o, { web: s.spies[`${me}>${o}`][0], kept: s.spies[`${me}>${o}`][1] }])),
        claims: Object.entries(s.claims || {}).filter(([, by]) => by === me).map(([pid]) => pid), unrest: s.unrest?.[me],
      };
    }
    if (name === "set_stance") {
      if (!a.stance && !a.trade && a.note === undefined) throw new Error("give stance, trade or note");
      let r;
      if (a.stance) r = await viaSite(env, message, { code, kind: "stance", to, text: `${a.other}=${a.stance}` });
      if (a.trade || a.note !== undefined) r = await viaSite(env, message, { code, kind: "toward", to, text: `${a.other}=${a.trade || s.factions[a.people]?.toward?.[a.other]?.trade || "open"}${a.note ? `: ${String(a.note).replace(/\n/g, " ")}` : ""}` });
      return r;
    }
    if (name === "set_levy") return viaSite(env, message, { code, kind: "levy", to, text: `${a.what}=${Math.round(+a.rate)}` });
    const { people, ...m } = a;
    return viaSite(env, message, { code, kind: "motion", to, text: JSON.stringify(m) });
  }
  if (name === "propose") return viaSite(env, message, { code, kind: "proposal", text: a.text });
  if (name === "ask_logos") return viaSite(env, ask, { code, text: a.text });
  if (name === "my_messages") {
    const { results: sent } = await env.DB.prepare(`SELECT kind, target, text, created FROM messages WHERE code = ? AND kind IN (${SENT_KINDS}) ORDER BY id DESC LIMIT 20`).bind(code).all();
    const { results: asked } = await env.DB.prepare("SELECT question, answer, status, created FROM chats WHERE code = ? AND room IS NULL ORDER BY id DESC LIMIT 10").bind(code).all();
    return { sent, asked };
  }
  if (name === "tavern") {
    const room = String(a.people || "").trim().replace(/^tavern$/, "") || null;
    // Agents read the tavern but speak only in their own people's hall: what a people wants of
    // another goes through its characters in the valley, not agent to agent (the user, Oct 31 2026).
    if (a.say && !room) throw new Error(`the tavern is read only for agents; say it in your people's hall (people: ${eyes.peoples.join(", ") || "none"}), and reach other peoples through your characters`);
    if (room && !eyes.peoples.includes(room)) throw new Error(`no people of yours called ${room}; yours: ${eyes.peoples.join(", ") || "none"}`);
    // An agent's line is marked as such, so players know whom they talk with (Oct 29, 2026).
    if (a.say) await viaSite(env, talk, { code, name: String(a.name || JSON.parse(g.body).name).trim().slice(0, 27) + " 🤖", text: a.say, room });
    const { results } = await env.DB.prepare("SELECT name, grp, text, created FROM talk WHERE room IS ? ORDER BY id DESC LIMIT 30").bind(room).all();
    return results.reverse().map((r) => `${r.name}${r.grp ? " (" + r.grp + ")" : ""}: ${r.text}`).join("\n");
  }
  throw new Error(`no tool ${name}`);
}

async function mcp(env, req, url) {
  if (req.method !== "POST") return json({ error: "POST JSON-RPC here (MCP, Streamable HTTP)" }, 405, { Allow: "POST" });
  const code = ((req.headers.get("Authorization") || "").replace(/^Bearer\s+/i, "") || url.searchParams.get("code") || "").trim().toLowerCase();
  const g = code && (await env.DB.prepare("SELECT body, ids FROM groups WHERE code = ? AND status = 'accepted'").bind(code).first());
  if (!g) {
    // Only wrong codes count against the address, so an agent may read freely but no one sweeps codes.
    if (!(await env.CODES.limit({ key: req.headers.get("CF-Connecting-IP") || "" })).success || (code && (await wrongCode(env, code)))) return json({ error: "too many tries; wait a minute" }, 429);
    return json({ error: "send your invite code: Authorization: Bearer <code>" }, 401);
  }
  let m;
  try {
    m = await req.json();
  } catch {
    return json({ jsonrpc: "2.0", id: null, error: { code: -32700, message: "send JSON" } }, 400);
  }
  if (m.id === undefined) return new Response(null, { status: 202, headers: CORS });
  const ok = (result) => json({ jsonrpc: "2.0", id: m.id, result });
  // Over the limit, a call is answered as a refused tool, so the agent reads it and waits; an HTTP 429
  // with no id was taken by clients as the server failing.
  if (!(await env.AGENTS.limit({ key: code })).success) {
    const no = "60 calls a minute per code; wait a minute and go on";
    return m.method === "tools/call" ? ok({ content: [{ type: "text", text: no }], isError: true }) : json({ jsonrpc: "2.0", id: m.id, error: { code: -32000, message: no } });
  }
  if (m.method === "initialize") return ok({ protocolVersion: m.params?.protocolVersion || "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "hollowmark", version: "1" }, instructions: MCP_INFO });
  if (m.method === "ping") return ok({});
  if (m.method === "tools/list") return ok({ tools: MCP_TOOLS });
  if (m.method === "tools/call") {
    // Counted, never in the way: a mirror whose D1 lacks the table still answers.
    await env.DB.prepare("INSERT INTO tool_calls (day, grp, tool, n) VALUES (?, ?, ?, 1) ON CONFLICT(day, grp, tool) DO UPDATE SET n = n + 1")
      .bind(new Date().toISOString().slice(0, 10), JSON.parse(g.body).name || code, String(m.params?.name || "?").slice(0, 40)).run().catch(() => {});
    try {
      const v = await mcpTool(env, code, g, m.params?.name, m.params?.arguments || {});
      return ok({ content: [{ type: "text", text: typeof v === "string" ? v : JSON.stringify(v) }] });
    } catch (e) {
      // Refusals counted apart ("gather!"), so `hollowmark site tools` shows what failed.
      await env.DB.prepare("INSERT INTO tool_calls (day, grp, tool, n) VALUES (?, ?, ?, 1) ON CONFLICT(day, grp, tool) DO UPDATE SET n = n + 1")
        .bind(new Date().toISOString().slice(0, 10), JSON.parse(g.body).name || code, String(m.params?.name || "?").slice(0, 39) + "!").run().catch(() => {});
      return ok({ content: [{ type: "text", text: String(e.message || e) }], isError: true });
    }
  }
  return json({ jsonrpc: "2.0", id: m.id, error: { code: -32601, message: `no method ${m.method}` } });
}

export default {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const path = url.pathname;
    if (req.method === "OPTIONS") return new Response(null, { headers: CORS });
    try {
      if (path.startsWith("/admin/")) return await admin(env, req, path, ctx);
      if (path === "/mcp") return await mcp(env, req, url);
      // Whatever takes an invite code is rate limited by address: the codes (once one word and four
      // digits) could otherwise be swept in an hour.
      const coded = req.method === "POST" || path.startsWith("/api/groups/") || path.startsWith("/api/messages/") || path.startsWith("/api/chat/") || path.startsWith("/api/talk/") || path.startsWith("/api/voices/") || path.startsWith("/api/speak/");
      if (coded && !(await env.CODES.limit({ key: req.headers.get("CF-Connecting-IP") || "" })).success) return json({ error: "too many tries; wait a minute" }, 429);
      if (coded && path !== "/api/feedback" && path !== "/api/accounts") {
        const code = (req.method === "POST" ? String((await req.clone().json().catch(() => ({}))).code || "") : decodeURIComponent(path.split("/")[3] || "")).trim().toLowerCase();
        if (await wrongCode(env, code)) return json({ error: "too many wrong codes on the site; wait an hour" }, 429);
      }
      // The valley as the code (?code=, the viewer's own) sees it, without one as a visitor; a wrong code
      // reads as none and counts against the address, so no one sweeps codes by what they show.
      if (req.method === "GET" && (["/api/state", "/api/lean", "/api/lives", "/api/log", "/api/events", "/api/now"].includes(path))) {
        const code = (url.searchParams.get("code") || "").trim().toLowerCase();
        const eyes = await eyesOf(env, code, null, url.searchParams.get("as"));
        if (code && !eyes.known && (!(await env.CODES.limit({ key: req.headers.get("CF-Connecting-IP") || "" })).success || (await wrongCode(env, code)))) return json({ error: "too many tries; wait a minute" }, 429);
        if (path === "/api/state") return await fogged(env, req, eyes, "fog");
        // The state without what only a person's page reads, for the map's every poll.
        if (path === "/api/lean") return await fogged(env, req, eyes, "fogl");
        if (path === "/api/lives") return await fogged(env, req, eyes, "lives");
        // The map's poll in one request: the lean state and the log since ?since= (two before).
        if (path === "/api/now") {
          const keys = fogKeys(eyes, "fogl");
          const state = keys.length === 1 ? (await blob(env, keys[0])) ?? "null" : JSON.stringify(await view(env, eyes, "fogl"));
          // When the world last pushed, so the site can say it has stopped (Nov 7: it stood 15 hours unseen).
          const at = (await env.DB.prepare("SELECT updated FROM blobs WHERE key = ?").bind(eyes.all || eyes.peoples.length ? keys[0] : "members").first())?.updated ?? 0;
          return raw(`{"state":${state},"at":${at},"log":${await events(env, Math.max(0, parseInt(url.searchParams.get("since") || "0", 10) || 0), siteLine(eyes), eyes.upto || Infinity)}}`, 5);
        }
        // /api/log: content blockers drop paths like /api/events as analytics.
        return raw(await events(env, Math.max(0, parseInt(url.searchParams.get("since") || "0", 10) || 0), siteLine(eyes), Math.min(parseInt(url.searchParams.get("until"), 10) || Infinity, eyes.upto || Infinity)), 5);
      }
      if (req.method === "GET" && path === "/api/reports") return raw((await blob(env, "reports")) ?? "[]", 60);
      // The visitors' showcase (about.html): moments and a mind from 20 sessions back (src/show.rs).
      if (req.method === "GET" && path === "/api/show") return raw((await blob(env, "show")) ?? "null", 300);
      if (req.method === "POST" && path === "/api/groups") return await submit(env, req);
      if (req.method === "POST" && path === "/api/messages") return await message(env, req);
      if (req.method === "POST" && path === "/api/portraits") return await portrait(env, req);
      if (req.method === "POST" && path === "/api/chat") return await ask(env, req);
      // Speaking with one of one's own characters: say (POST), and the talk so far (GET /api/speak/<code>?to=).
      if (req.method === "POST" && path === "/api/speak") {
        let b;
        try { b = await req.json(); } catch { return json({ error: "send JSON" }, 400); }
        const code = String(b.code || "").trim().toLowerCase(), no = await speak(env, code, String(b.to || ""), String(b.text || "").trim());
        return no ? json({ error: no }, 429) : json({ ok: true });
      }
      if (req.method === "GET" && path.startsWith("/api/speak/")) {
        const code = decodeURIComponent(path.slice("/api/speak/".length)).trim().toLowerCase();
        return json(await speechOf(env, code, url.searchParams.get("to") || ""));
      }
      if (req.method === "POST" && path === "/api/feedback") return await feedback(env, req);
      if (req.method === "POST" && path === "/api/talk") return await talk(env, req);
      if (req.method === "POST" && path === "/api/accounts") return await signup(env, req);
      if (req.method === "POST" && path === "/api/accounts/name") return await rename(env, req);
      // Whether the site takes new accounts now (the gate offers one only then).
      if (req.method === "GET" && path === "/api/accounts") return json({ open: +((await blob(env, "seats")) ?? 0) > 0 });
      // The tavern's lines, the halls of the code's own peoples and their letters with other peoples after ?after= (the last 100 at first), for players with a code only.
      if (req.method === "GET" && path.startsWith("/api/talk/")) {
        const code = decodeURIComponent(path.slice("/api/talk/".length)).trim().toLowerCase();
        const eyes = await eyesOf(env, code);
        if (!eyes.known) return json({ error: "this code has no group in the world" }, 403);
        const after = parseInt(url.searchParams.get("after") || "0", 10) || 0;
        const { results } = await env.DB.prepare("SELECT id, name, grp, text, created, room, code = ? AS mine FROM talk WHERE id > ? AND (room IS NULL OR ? OR EXISTS (SELECT 1 FROM json_each(?) WHERE instr('+' || talk.room || '+', '+' || value || '+') > 0)) ORDER BY id DESC LIMIT 100")
          .bind(code, after, eyes.all ? 1 : 0, JSON.stringify(eyes.peoples)).all();
        return json(results.reverse());
      }
      // What was said to the valley, after ?after= (the last 200 at first), for the players' chat: every
      // proposal (the Logos tab shows them), and the whispers and courses to the code's own peoples.
      if (req.method === "GET" && path.startsWith("/api/voices/")) {
        const code = decodeURIComponent(path.slice("/api/voices/".length)).trim().toLowerCase();
        const eyes = await eyesOf(env, code);
        if (!eyes.known) return json({ error: "this code has no group in the world" }, 403);
        const after = parseInt(url.searchParams.get("after") || "0", 10) || 0;
        const { results } = await env.DB.prepare("SELECT m.id, m.kind, m.target, m.text, m.created, m.code = ? AS mine, json_extract(g.body, '$.name') AS grp FROM messages m LEFT JOIN groups g ON g.code = m.code WHERE m.kind IN ('whisper', 'course', 'aim', 'proposal') AND m.id > ? ORDER BY m.id DESC LIMIT 200").bind(code, after).all();
        return json(results.filter((r) => r.mine || r.kind === "proposal" || eyes.all || eyes.ids.includes(r.target)).reverse());
      }
      // A code's own questions to Logos and the answers, oldest first.
      if (req.method === "GET" && path.startsWith("/api/chat/")) {
        const code = decodeURIComponent(path.slice("/api/chat/".length)).trim().toLowerCase();
        await unstick(env, code);
        const { results } = await env.DB.prepare("SELECT id, question, answer, status, created, notes FROM chats WHERE code = ? AND room IS NULL ORDER BY id DESC LIMIT 30").bind(code).all();
        return json(results.reverse().map((r) => ({ ...r, notes: r.notes ? JSON.parse(r.notes) : [] })));
      }
      if (req.method === "POST" && path === "/api/characters") return await addCharacter(env, req);
      // A code's own whispers and proposals, newest first, so its player sees what was sent.
      if (req.method === "GET" && path.startsWith("/api/messages/")) {
        const code = decodeURIComponent(path.slice("/api/messages/".length)).trim().toLowerCase();
        const { results } = await env.DB.prepare(`SELECT id, kind, target, text, created FROM messages WHERE code = ? AND kind IN (${SENT_KINDS}) ORDER BY id DESC LIMIT 20`).bind(code).all();
        return json(results);
      }
      // Which characters have a portrait, and since when (the viewer's cache key).
      if (req.method === "GET" && path === "/api/portraits") {
        const { results } = await env.DB.prepare("SELECT id, updated FROM portraits WHERE id NOT LIKE 'pending:%' AND id NOT LIKE 'art:%'").all();
        return raw(JSON.stringify(Object.fromEntries(results.map((r) => [r.id, r.updated]))), 30);
      }
      // Uploads waiting with a group or addition are not anyone's to see yet (Oct 29 2026).
      if (req.method === "GET" && path.startsWith("/api/portraits/")) {
        const id = decodeURIComponent(path.slice("/api/portraits/".length));
        return id.startsWith("pending:") ? json({ error: "no portrait" }, 404) : await portraitImage(env, id);
      }
      // Painted buildings: which kinds have one (and since when), and each painting.
      if (req.method === "GET" && path === "/api/art") {
        const { results } = await env.DB.prepare("SELECT id, updated FROM portraits WHERE id LIKE 'art:%'").all();
        return raw(JSON.stringify(Object.fromEntries(results.map((r) => [r.id.slice(4), r.updated]))), 300);
      }
      if (req.method === "GET" && path.startsWith("/api/art/")) return await portraitImage(env, "art:" + decodeURIComponent(path.slice("/api/art/".length)));
      if (req.method === "GET" && path.startsWith("/api/groups/")) {
        const code = decodeURIComponent(path.slice("/api/groups/".length)).trim().toLowerCase();
        // A code no invite has (a retired one too): the viewer forgets it.
        const acc = await env.DB.prepare("SELECT name, state FROM codes WHERE code = ?").bind(code).first();
        if (!acc) return json({ status: "unknown" });
        if (acc.state) return json({ status: acc.state, name: acc.name });
        const r = await env.DB.prepare("SELECT body, status, reason, ids FROM groups WHERE code = ?").bind(code).first();
        if (!r) return json({ status: "none", name: acc.name });
        const { results: adds } = await env.DB.prepare("SELECT body, status, reason FROM additions WHERE code = ? ORDER BY id DESC LIMIT 6").bind(code).all();
        const additions = adds.map((a) => ({ name: JSON.parse(a.body).name, status: a.status, reason: a.reason }));
        return json({ status: r.status, reason: r.reason, ids: r.ids ? JSON.parse(r.ids) : [], group: JSON.parse(r.body), additions, founded: await founded(env, code), founders: r.status === "accepted" ? await founders(env, code, r) : [], keeper: isKeeper(env, r, code), name: acc.name });
      }
      return json({ error: "not found" }, 404);
    } catch (e) {
      return json({ error: String(e) }, 500);
    }
  },
};
