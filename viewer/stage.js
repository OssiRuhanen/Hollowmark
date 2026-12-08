// The map: the valley drawn live on a canvas. People walk the roads between
// polls, speak in bubbles and fight in bursts, from the same state and log the
// map reads. Click a place to step into it: its buildings stand round a square
// and its people work by the building their task needs. Positions inside a
// place are only for show. Uses app.js's and terrain.js's globals.

const stage = { zoom: 1, yaw: 0, turn: 0,
  on: false, last: 0, seen: -1, pollAt: 0, pollTick: 0, rate: 0,
  cam: { x: 500, y: 320, s: 1 }, aim: { x: 500, y: 320, s: 1 }, back: null,
  actors: {}, near: {}, fx: [], queue: [], images: {}, hover: null, drag: null,
  // The place stepped into (null on the valley), the one still drawn while fading out, and how far in.
  scene: null, shown: null, fade: 0, layout: null, cache: null,
  // The open card ({ person } or { building }), and whom the camera follows.
  card: null, follow: null, cardTab: "now",
  // Conversations playing (one line at a time each), and what was said lately in each place.
  talks: {}, heard: {}, pan: { x: 0, y: 0 },
  // The dead's graves for two days, and buildings finished in that time (by id).
  graves: [], newIds: new Set(),
  // What of the valley is shown: each can be put out in the map's Show list (kept in the browser).
  show: { folk: true, names: true, beasts: true, wagons: true, places: true, deeds: true, talk: true, ways: true, borders: true, woods: true, houses: true, weather: true },
};
try { Object.assign(stage.show, JSON.parse(localStorage.getItem("hollowmark-show") || "{}")); } catch {}
const VERB_ICONS = {
  gather: "🧺", craft: "🔨", build: "🪚", work: "🪚", supply: "🪵", repair: "🔧", rest: "💤", talk: "💬", perform: "🎭", stall: "🪙",
  sell: "🪙", buy: "🪙", offer: "📜", give: "🎁", order: "🧾", steal: "🫳", backstab: "🗡️", attack: "⚔️", raid: "⚔️", tend: "🌿",
  explore: "🧭", investigate: "🔎", stash: "📦", deposit: "📦", withdraw: "📤", pickup: "🫴", command: "📯", tame: "🦴", dice: "🎲", preach: "📿", sanctuary: "⛪",
  post: "📌", invent: "💡", poison: "🧪", propose: "📨",
};
const BEAST_ICONS = {
  skeleton: "💀", bone_knight: "💀", wight: "👻", unburied: "🧟", drowned: "🧟", ashen: "👻", wolf: "🐺", boar: "🐗", deer: "🦌",
  hare: "🐇", aurochs: "🐂", honey_bear: "🐻", bear: "🐻", drake: "🐉", troll: "👹", weir_troll: "👹", orc: "👹", plague_rats: "🐀",
  rat_king: "🐀", conger: "🐍", bandit: "🥷", highwayman: "🥷", hound: "🐕", fell_sheep: "🐑",
  hen: "🐔", pig: "🐖", sheep: "🐑", cow: "🐄",
};
// A building's sign on its roof; one Logos adds later shows a plain house.
const BUILDING_ICONS = {
  storehouse: "📦", ossuary: "🦴", well: "🪣", house: "🏠", oven: "🍞", hearth: "🔥", coppice: "🌳", watchtower: "🗼", cart_shed: "🛒",
  apiary: "🐝", farm: "🌾", forge: "⚒️", stone_pit: "🪨", inn: "🍺", bone_shrine: "💀", charnel_pit: "⚱️", crypt: "⚰️", tannery: "🥾",
  mill: "🥣", hideout: "🕳️", infirmary: "🩹", loom: "🧵", sawpit: "🪚", flax_field: "🌿", war_shrine: "⚔️", quarter: "🏘️",
  still: "🧪", lookout: "👁️", keep: "🏰", bone_vault: "🗄️", deathforge: "⚒️", bone_spire: "🗼", black_pyramid: "🔺", stable: "🐎", den: "🐺", gaol: "⛓️", market: "🏪", chandlery: "🕯️", kiln: "🏺", smokehouse: "🍖", coop: "🐔", sty: "🐖", fold: "🐑", byre: "🐄", church: "⛪",
};
// Walls ring the square instead of standing on a lot: [colour, width, dash].
const WALLS = { stone_wall: ["#6e6a62", 7, []], palisade: ["#6b4a2a", 5, [6, 3]], ditch: ["#3c2a19", 3, [2, 4]], wall_of_skulls: ["#d6ccb0", 7, [3, 2]], grave_trench: ["#241a1e", 3, [2, 4]], briar_hedge: ["#7a2a26", 5, [2, 2]] };
// Beasts that walk on two legs are drawn as figures, the dead among them pale.
const UPRIGHT = new Set(["skeleton", "bone_knight", "wight", "unburied", "drowned", "ashen", "wraith", "orc", "troll", "weir_troll", "bandit", "highwayman", "sellsword", "oathsworn", "moneyer", "collier", "brazen_warden", "colossus"]);
const RISEN = new Set(["skeleton", "bone_knight", "wight", "unburied", "drowned", "ashen", "wraith", "colossus"]);
const WORKING = new Set(["craft", "build", "work", "repair", "gather", "supply", "upgrade", "demolish", "tend", "perform"]);
const FIGHTS = new Set(["combat", "raid", "beasts", "backstab"]);
const HANDED = { give: "🎁", trade: "🤝", market: "🪙", deliver: "📦" };
const POPS = new Set(["crafted", "gathered", "built", "trade", "give", "market", "invent", "discovered", "feast", "perform", "rite", "raised", "debt_paid", "deposit", "withdraw"]);
const SQUARE = { x: 500, y: 330 };

function stageSync() {
  if (!state) return;
  const now = performance.now();
  // Ticks per millisecond, so walkers keep going between polls.
  if (stage.pollAt && state.tick > stage.pollTick) stage.rate = (state.tick - stage.pollTick) / (now - stage.pollAt);
  if (state.tick !== stage.pollTick) { stage.pollAt = now; stage.pollTick = state.tick; }
  // New lines from the log play out over the time until the next batch is due: the mirror sends
  // two or three hours' lines at once every half minute or so, and the time between batches is measured.
  if (stage.seen < 0) stage.seen = eventTotal;
  // Back on the tab after a while, only the latest of what was missed plays.
  const n = Math.min(120, eventTotal - stage.seen), first = events.length - n, fresh = events.slice(Math.max(0, first));
  stage.seen = eventTotal;
  if (!stage.seeded) {
    stage.seeded = true;
    // Opened from a link: follow that person, or step into that place.
    const [, what, id] = /^#(follow|place)=(.+)$/.exec(decodeURIComponent(location.hash)) || [];
    if (what === "follow" && state.characters[id]) setTimeout(() => followPerson(id), 300);
    if (what === "place" && state.places[id]) setTimeout(() => enterPlace(id), 300);
    for (const e of events) if (state.tick - e.tick < 48) remember(e);
  }
  if (fresh.length) {
    if (stage.batchAt) stage.gap = Math.min(120000, Math.max(3000, 0.6 * (stage.gap || now - stage.batchAt) + 0.4 * (now - stage.batchAt)));
    stage.batchAt = now;
    const span = 0.9 * (stage.gap || (BASE ? 30000 : 4000));
    // What is left of the last batch hurries through first.
    const left = stage.queue.length, hurry = Math.min(3000, left * 150);
    stage.queue.forEach((q, i) => (q[0] = now + (hurry * i) / Math.max(1, left)));
    // A line said keeps where its speaker was then (the log says where they last went before it).
    fresh.forEach((e, i) => {
      if (e.kind === "say" && !e.place) e.at = whereAt(e.actors?.[0], first + i);
      stage.queue.push([now + hurry + (span * i) / fresh.length, e]);
    });
  }
  if (!stage.on) { stage.on = true; stage.last = now; requestAnimationFrame(stageFrame); }
  drawMine_();
  loadArt();
  // Buildings and recipes come from the content the wiki reads.
  stage.loading ||= wiki ? Promise.resolve() : loadWiki();
  cardRefresh();
  chatDraw();
  // The relief map (map3d.js) draws the valley from the same world.
  window.map3d?.sync(state, lives, factionColor);
  realmSync();
}

// A narrow screen (a phone held upright) gets its own framing.
const narrow = (W) => W < 700;
// The whole valley: on a phone the map fills the screen's height, and one drags along it.
const homeView = (W, H) => ({ x: 500, y: 320, s: narrow(W) ? Math.min(3, Math.max(1, (H / 640) / (W / 1000))) : 1 });
// How a place's 1000x640 is scaled: all of it on a wide screen; on a phone its height, dragged sideways.
const sceneFit = (W, H) => (narrow(W) ? Math.max(W / 1000, (H * 0.85) / 640) : Math.min(W / 1000, H / 640));
// The painted part of a place, around its 1000x640: as far as the screen shows, and the outer ring past the walls.
// On the relief map a place is seen in depth, and its far side shows more ground.
const relief = () => !!window.map3d?.on;
const sceneExt = (W, H, f, m = relief() ? 1.35 : 1) => ({ hw: (Math.max(W / 2 / f, 580) + 20) * m, hh: (Math.max(H / 2 / f, 340) + 20) * m });

// What stays after a line is played: a grave for two days, a building new for two days.
function remember(e) {
  if (e.kind === "death" && e.actors?.[0] && e.place) stage.graves.push({ who: e.actors[0], at: e.place, tick: e.tick });
  if (e.kind === "built") { const id = +(/#(\d+)/.exec(e.text)?.[1]); if (id) stage.newIds.add(id); }
}

// A first visit gets a line of help, until a place is stepped into or it is closed.
function hideHint() {
  $("#stage-hint").hidden = true;
  try { localStorage.setItem("hollowmark-hint", "1"); } catch {}
}
// A visitor (no code) has no folk of their own, and may not know what they are looking at.
try {
  if (!localStorage.getItem("hollowmark-code")) $("#stage-hint").innerHTML = `A live world played by language models. Click a place to step in · anyone for their card · drag and scroll to move · <a href="about.html">What is this? ›</a> <button onclick="hideHint()">×</button>`;
  if (!localStorage.getItem("hollowmark-hint")) $("#stage-hint").hidden = false;
} catch {}

// The panels drawn on the map ("talk", "log") may be folded to their title; the choice is kept.
stage.folded = {};
try { stage.folded = JSON.parse(localStorage.getItem("hollowmark-panels") || "{}"); } catch {}
// A panel's title row with its fold button at the right; folded, the row alone is the panel. Returns the
// row's height, or null when folded (the caller draws nothing more).
function panelHead(ctx, x, y, w, title, key) {
  const folded = !!stage.folded[key];
  ctx.font = "bold 12px Georgia, serif"; ctx.textAlign = "left";
  if (folded) w = ctx.measureText(title).width + 40;
  if (folded) { ctx.fillStyle = "rgba(30,22,12,.82)"; ctx.beginPath(); ctx.roundRect(x, y, w, 22, 8); ctx.fill(); }
  ctx.fillStyle = "#d9a441"; ctx.fillText(title, x + 9, y + 12);
  ctx.fillStyle = "#f0e2be"; ctx.font = "bold 14px Georgia, serif"; ctx.textAlign = "center";
  ctx.fillText(folded ? "+" : "–", x + w - 13, y + 11);
  stage.panelBtns.push([x + w - 26, y, 26, 22, key]);
  return folded ? null : 22;
}

// Where someone was at the log's line i: the place of their latest line before it that names one
// (a departure names where they left from), or where they are now.
function whereAt(cid, i) {
  for (let j = Math.min(i, events.length) - 1; j >= 0 && j > i - 600; j--) {
    const e = events[j];
    if (e.place && e.actors?.[0] === cid) return e.place;
  }
  return state.characters[cid]?.place;
}

// A number in [0, 1) from a string; the last mixing keeps "a1" and "a2" apart (trees stood in lines without it).
const hashOf = (s) => {
  let h = 7;
  for (const ch of String(s)) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b); h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
// How far apart two angles are, the short way round.
const turn = (a, b) => Math.abs(((a - b + 3 * Math.PI) % (2 * Math.PI)) - Math.PI);
const stageTick = (now) => state.tick + Math.min(2, stage.rate * (now - stage.pollAt));
const progress = (a, tick) => Math.min(1, Math.max(0, (tick - a.started) / Math.max(1, a.ends - a.started)));

// Where the caravan is, by its timetable in caravan.json (as the engine reckons it): at a stop,
// or on the road between two, rolling from the last to the next while it is away.
function caravanWhere(tick) {
  const d = wiki?.caravan;
  if (!d?.route?.length) return null;
  const period = 24 * d.every_days, first = 24 * (d.day - 1) + d.arrive_hour;
  const since = (((tick - (first % period)) % period) + period) % period;
  const stop = (t) => d.route[Math.floor(Math.max(0, t - first) / period) % d.route.length];
  const t = Math.floor(tick), next = t + period - since;
  if (since < d.stays_hours) return { at: stop(t), until: t - since + d.stays_hours, boats: d.port };
  return { from: stop(t), to: stop(next), f: (since - d.stays_hours) / (period - d.stays_hours), arrives: next };
}

// ---------- what happened lately: marks on the map ----------

// The deeds worth a mark on the map; fights only between people, council only over war and peace.
function headline(e) {
  switch (e.kind) {
    case "combat": return (e.actors || []).filter((id) => state.characters[id]).length >= 2 ? "⚔️" : null;
    case "raid": return "🔥";
    case "death": return "☠️";
    case "steal": case "theft": return "🫳";
    case "arrest": case "gaol": return "⛓️";
    case "poison": return "🧪";
    case "built": return "🏗️";
    case "feast": return "🍖";
    case "oath": return "🤝";
    case "defect": return "🏳️";
    case "ruin": return "🏚️";
    case "world_event": return "⚡";
    case "council": return /war|peace|alliance/i.test(e.text) ? "📜" : null;
  }
  return null;
}

// How long a deed keeps its mark: a session (96 hours), some 20-40 minutes of play, so one coming back finds it.
const MARK_HOURS = 96;
// The latest session's marks by place, newest first: [{ icon, e }]. A deed with no place is where its doer was.
function lately() {
  if (stage.marksAt === eventTotal && stage.marksTick === state.tick) return stage.marks;
  stage.marksAt = eventTotal; stage.marksTick = state.tick;
  const by = {};
  for (let i = events.length - 1; i >= 0 && events[i].tick > state.tick - MARK_HOURS; i--) {
    const e = events[i], icon = headline(e);
    if (!icon) continue;
    const at = e.place || whereAt(e.actors?.[0], i);
    if (state.places[at]) (by[at] ||= []).push({ icon, e });
  }
  return (stage.marks = by);
}

// ---------- the valley ----------

// Where each person and beast stands now, in the map's 1000x640 coordinates plus a screen offset.
// A sea lane's way over the water from one place to the other (2D map), and the point a share along it.
function seaWay(from, to) {
  if (window.map3d?.on) return null;
  const w = stage.lanes?.[`${from}|${to}`] || stage.lanes?.[`${to}|${from}`]?.slice().reverse();
  return w?.length > 1 ? w : null;
}
function along(pts, f) {
  const lens = pts.slice(1).map((p, k) => Math.hypot(p[0] - pts[k][0], p[1] - pts[k][1]));
  let left = Math.max(0, Math.min(1, f)) * lens.reduce((s, l) => s + l, 0);
  for (let k = 0; k < lens.length; k++) {
    if (left <= lens[k] || k === lens.length - 1) { const t = lens[k] ? Math.min(1, left / lens[k]) : 0; return [pts[k][0] + (pts[k + 1][0] - pts[k][0]) * t, pts[k][1] + (pts[k + 1][1] - pts[k][1]) * t]; }
    left -= lens[k];
  }
  return pts[pts.length - 1];
}

function valleyTargets(proj, now) {
  const tick = stageTick(now);
  const out = {};
  const ring = Math.min(120, 30 + 24 * (stage.cam.s - 1));
  const at = {};
  for (const c of Object.values(state.characters)) {
    // Out of the people's sight (fog of war): no place.
    if (!c.alive || !state.places[c.place]) continue;
    const a = c.activity;
    if (a?.action?.verb === "move" && state.places[a.action.to]) {
      const [x, y] = proj(state.places[c.place].x, state.places[c.place].y);
      const [tx, ty] = proj(state.places[a.action.to].x, state.places[a.action.to].y);
      const f = progress(a, tick), way = seaWay(c.place, a.action.to);
      const [px, py] = way ? along(way, f) : [x + (tx - x) * f, y + (ty - y) * f];
      out[c.id] = { x: px, y: py, ox: (hashOf(c.id) - 0.5) * 16, oy: (hashOf(c.id + "y") - 0.5) * 16, c };
    } else if (c.species === "dragon") out[c.id] = wyrmSpot(c, proj, ring, now);
    else (at[c.place] ||= []).push(c);
  }
  for (const [pid, cs] of Object.entries(at)) {
    const [x, y] = proj(state.places[pid].x, state.places[pid].y);
    // Players on the inner ring, so their faces show first.
    cs.sort((a, b) => b.player - a.player || (a.id < b.id ? -1 : 1)).forEach((c, i) => {
      const per = 9, row = Math.floor(i / per), n = Math.min(per, cs.length - row * per);
      const ang = -Math.PI / 2 + (2 * Math.PI * (i % per)) / n + row * 0.35;
      const r = ring * (1 + row * 0.7);
      out[c.id] = { x, y, ox: Math.cos(ang) * r, oy: Math.sin(ang) * r * 0.8, c };
    });
  }
  const beasts = {};
  for (const m of state.creatures) {
    // A creature on its way walks the road from where it was to where it heads (half an hour a map unit).
    const a = state.places[m.place], b = state.places[m.heading];
    if (a && b && m.busy_until > state.tick) {
      const hours = Math.max(1, Math.hypot(a.x - b.x, a.y - b.y) * 0.5), f = Math.min(1, Math.max(0, 1 - (m.busy_until - tick) / hours));
      const [ax, ay] = proj(a.x, a.y), [bx, by] = proj(b.x, b.y);
      out["m" + m.id] = { x: ax + (bx - ax) * f, y: ay + (by - ay) * f, ox: (hashOf(m.id) - 0.5) * 18, oy: (hashOf(m.id + "y") - 0.5) * 18, m, walking: true };
      continue;
    }
    (beasts[m.place] ||= []).push(m);
  }
  for (const [pid, ms] of Object.entries(beasts)) {
    if (!state.places[pid]) continue;
    const [x, y] = proj(state.places[pid].x, state.places[pid].y);
    ms.forEach((m, i) => {
      const ang = Math.PI * 0.15 + i * 0.55 + (hashOf(m.id) - 0.5) * 0.3;
      const r = ring * 1.7 + (i % 3) * 7;
      out["m" + m.id] = { x, y, ox: Math.cos(ang) * r, oy: Math.sin(ang) * r * 0.7, m };
    });
  }
  return out;
}

// Everyone eases toward where they should be; one who moves fast walks.
function ease(store, targets, dt) {
  for (const id of Object.keys(store)) if (!targets[id]) delete store[id];
  const k = 1 - Math.exp(-dt * 3);
  for (const [id, t] of Object.entries(targets)) {
    const s = (store[id] ||= { x: t.x, y: t.y, ox: t.ox || 0, oy: t.oy || 0, step: hashOf(id) * 6 });
    const px = s.x + s.ox, py = s.y + s.oy;
    s.x += (t.x - s.x) * k; s.y += (t.y - s.y) * k;
    s.ox += ((t.ox || 0) - s.ox) * k; s.oy += ((t.oy || 0) - s.oy) * k;
    s.walking = Math.hypot(s.x + s.ox - px, s.y + s.oy - py) / Math.max(dt, 0.001) > 2 || t.walking || t.c?.activity?.action?.verb === "move";
    if (s.walking) s.step += dt * 9;
    s.c = t.c; s.m = t.m; s.inside = t.inside; s.circling = t.circling;
  }
}

// The valley's land, drawn at three times the map's size so it stays sharp when near.
function landHi(proj) {
  const ids = known().map(([id]) => id);
  // Each place's land is its owner's: tinted in their colour, a border where two lands meet.
  const places = known().map(([, p]) => { const [x, y] = proj(p.x, p.y); return { x, y, kind: p.kind, fid: p.owner || null, col: p.owner ? hexRgb(factionColor[p.owner]) : null, occ: p.occupier ? hexRgb(factionColor[p.occupier]) : null }; });
  // Trips along each road in the last month (lives), in four steps of wear; before they come, all alike.
  const trips = lives?.roads, most = Math.max(1, ...Object.values(trips || {}));
  const wear = (a, b) => {
    if (!trips) return 2;
    const n = trips[a < b ? `${a}|${b}` : `${b}|${a}`] || 0;
    return n >= most / 6 ? 3 : n >= most / 25 ? 2 : n ? 1 : 0;
  };
  // A sea lane is sailed, not walked: drawn on the water, not as a road.
  const sea = new Set((state.lanes || []).flatMap(([a, b]) => [`${a}|${b}`, `${b}|${a}`]));
  const roads = state.routes.filter(([a, b]) => !sea.has(`${a}|${b}`)).map(([a, b]) => [ids.indexOf(a), ids.indexOf(b), wear(a, b)]).filter(([a, b]) => a >= 0 && b >= 0);
  const lanes = (state.lanes || []).map(([a, b]) => [ids.indexOf(a), ids.indexOf(b), a, b]).filter(([a, b]) => a >= 0 && b >= 0);
  const key = JSON.stringify([places, roads, lanes]);
  if (stage.landKey !== key) {
    stage.land ||= document.createElement("canvas");
    stage.land.width = 3000; stage.land.height = 1920;
    const ways = drawTerrain(stage.land, places, roads, state.name, lanes);
    stage.lanes = Object.fromEntries(lanes.map(([, , a, b], k) => [`${a}|${b}`, ways[k]]));
    stage.landKey = key;
  }
  return stage.land;
}

// The valley: land, settlements, people and beasts. Returns what is drawn over the light (names, bubbles).
function drawValley(ctx, W, H, now, dt, season) {
  const fit = Math.min(W / 1000, H / 640), cam = stage.cam, show = stage.show;
  // With the relief map on (map3d.js), the land is its: it is drawn now, from where this camera stands, and
  // all that follows (folk, names, pins, words) is laid over it through its eye.
  const relief = window.map3d?.on && map3d.frame(now, cam);
  const toScreen = relief ? map3d.project : (wx, wy) => [(wx - cam.x) * cam.s * fit + W / 2, (wy - cam.y) * cam.s * fit + H / 2];
  stage.toWorld = relief ? map3d.unproject : (sx, sy) => [(sx - W / 2) / (cam.s * fit) + cam.x, (sy - H / 2) / (cam.s * fit) + cam.y];
  // Pixels to a map unit, across and down the screen (the relief map looks at the land aslant).
  stage.pxPer = relief ? map3d.scale() : [cam.s * fit, cam.s * fit];
  const proj = projector();
  const [lx, ly] = toScreen(0, 0), lw = 1000 * cam.s * fit, lh = 640 * cam.s * fit;
  stage.valleyView = { ox: lx, oy: ly, k: stage.pxPer[0] };
  if (relief) ctx.clearRect(0, 0, W, H);
  else {
  ctx.fillStyle = "#a8946c";
  ctx.fillRect(0, 0, W, H);
  const land = landHi(proj);
  // Past the map's edge the land runs on, dim and out of focus, so a wide screen shows no bare bands.
  if (stage.blurKey !== stage.landKey) {
    stage.blurKey = stage.landKey;
    stage.blur ||= document.createElement("canvas");
    stage.blur.width = 250; stage.blur.height = 160;
    const b = stage.blur.getContext("2d");
    b.filter = "blur(5px) brightness(.62) saturate(.8)"; b.drawImage(land, -25, -16, 300, 192);
  }
  ctx.drawImage(stage.blur, lx - lw * 0.3, ly - lh * 0.3, lw * 1.6, lh * 1.6);
  ctx.drawImage(land, lx, ly, lw, lh);
  // Snow lies over winter, a russet over autumn.
  if (season === 3) { ctx.fillStyle = "rgba(242,246,252,.3)"; ctx.fillRect(lx, ly, lw, lh); }
  if (season === 2) { ctx.fillStyle = "rgba(190,110,40,.07)"; ctx.fillRect(lx, ly, lw, lh); }
  }

  const places = known().map(([pid, p]) => { const [wx, wy] = proj(p.x, p.y); const [x, y] = toScreen(wx, wy); return { pid, p, x, y }; });
  stage.places = places;
  for (const { p, x, y } of places) {
    // On the relief map the houses are its own; a place with any is lit by night.
    if (relief) { if (p.buildings.length) stage.lights.push({ x, y, r: 16 * Math.max(1, cam.s * 0.7), col: [255, 196, 110], k: 0.8 }); continue; }
    const set = settlement(ctx, x, y, p, cam.s, now);
    if (!set) {
      // A place with no houses: its sign on a parchment disc, as a map's marker.
      const r = 10 + 2 * Math.min(2, cam.s - 1);
      ctx.fillStyle = "rgba(244,232,204,.92)"; ctx.strokeStyle = "rgba(60,42,25,.85)"; ctx.lineWidth = 1.3;
      ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.fill(); ctx.stroke();
      ctx.font = `${Math.round(r * 1.15)}px serif`; ctx.fillStyle = "#2a1c0f"; ctx.fillText(placeIcon(p.kind), x, y + 1);
      continue;
    }
    for (const [hx, hy] of set.spots) stage.lights.push({ x: hx, y: hy - 3 * set.s, r: 12 * set.s, col: set.dead ? [170, 255, 210] : [255, 196, 110], k: 0.8 });
  }

  const altar = places.find((p) => p.pid === state.altar), spirits = altarSpirits();
  if (altar && spirits.length) stage.lights.push({ x: altar.x, y: altar.y, r: 40, col: [170, 210, 255], k: 0.75 + 0.25 * Math.sin(now / 600) });

  ease(stage.actors, valleyTargets(proj, now), dt);
  // Where travellers are bound: a faint dashed line in their people's colour to the end of the road.
  ctx.setLineDash([4, 5]); ctx.lineWidth = 1.5;
  for (const s of Object.values(stage.actors)) {
    const to = show.ways && s.c?.activity?.action?.verb === "move" && state.places[s.c.activity.action.to];
    if (!to) continue;
    const [fx, fy] = toScreen(s.x, s.y), [tx, ty] = toScreen(...proj(to.x, to.y));
    ctx.strokeStyle = rgb(hexRgb(factionColor[s.c.faction]) || [60, 42, 25], 1, 0.55);
    // At sea, along the lane's way still ahead.
    const way = seaWay(s.c.place, s.c.activity.action.to), ahead = way ? way.slice(Math.floor(progress(s.c.activity, stageTick(now)) * (way.length - 1)) + 1) : [];
    ctx.beginPath(); ctx.moveTo(fx + s.ox, fy + s.oy);
    for (const [x, y] of ahead) ctx.lineTo(...toScreen(x, y));
    ctx.lineTo(tx, ty); ctx.stroke();
  }
  ctx.setLineDash([]);
  // Beasts under people, and only once the map comes closer; near enough, people are figures.
  const near = cam.s > 2.6, people = [];
  for (const s of Object.values(stage.actors)) {
    let [x, y] = toScreen(s.x, s.y);
    x += s.ox; y += s.oy;
    if (s.walking && !near) y -= Math.abs(Math.sin(s.step)) * 3;
    if (s.shake && now - s.shake < 3200) { x += Math.sin(now / 45 + s.step) * 4; y -= Math.abs(Math.cos(now / 60 + s.step)) * 3; }
    s.sx = x; s.sy = y;
    if (!s.m) { people.push(s); continue; }
    // A people's minions show from the middle distance; wild things only near, where they matter.
    if (cam.s < (s.m.faction ? 1.5 : 2.6) || !show.beasts) { s.sx = -999; continue; }
    if (cam.s > 2.2) creature(ctx, s, x, y + 6, near ? 1.1 : 0.8, now);
    else { ctx.beginPath(); ctx.arc(x, y, 3.5, 0, 7); ctx.fillStyle = s.m.faction ? (factionColor[s.m.faction] || "#ddd") : "#5a4632"; ctx.fill(); }
  }
  // A band on the march (a people's minions bound for one place) goes under its banner.
  const bands = {};
  for (const s of Object.values(stage.actors)) if (s.m?.faction && s.m.heading && s.walking) (bands[s.m.faction + "|" + s.m.heading] ||= []).push(s);
  for (const [key, band] of Object.entries(bands)) {
    if (band.length < 2 || !show.ways) continue;
    const [x, y] = toScreen(band.reduce((t, s) => t + s.x, 0) / band.length, band.reduce((t, s) => t + s.y, 0) / band.length);
    const col = factionColor[key.split("|")[0]] || "#ccc";
    // An arrow to where the band is bound, bold when it is another people's home (a raid).
    const [fid, target] = key.split("|"), goal = state.places[target];
    if (goal) {
      const [gx, gy] = toScreen(...proj(goal.x, goal.y)), hostile = homeOf(target) && homeOf(target) !== fid;
      const a = Math.atan2(gy - y, gx - x), tip = [gx - Math.cos(a) * 16, gy - Math.sin(a) * 16];
      ctx.strokeStyle = col; ctx.globalAlpha = hostile ? 0.9 : 0.5; ctx.lineWidth = hostile ? 3 : 1.5;
      ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(...tip); ctx.stroke();
      ctx.fillStyle = col; ctx.beginPath(); ctx.moveTo(...tip);
      ctx.lineTo(tip[0] - Math.cos(a - 0.45) * 12, tip[1] - Math.sin(a - 0.45) * 12); ctx.lineTo(tip[0] - Math.cos(a + 0.45) * 12, tip[1] - Math.sin(a + 0.45) * 12); ctx.fill();
      ctx.globalAlpha = 1;
    }
    ctx.strokeStyle = "#3a2a1a"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 26); ctx.stroke();
    ctx.fillStyle = col; ctx.beginPath(); ctx.moveTo(x, y - 26); ctx.lineTo(x + 16, y - 22 + Math.sin(now / 200) * 2); ctx.lineTo(x, y - 17); ctx.fill();
    ctx.font = "bold 11px Georgia, serif"; outlined(ctx, `×${band.length}`, x + 12, y - 8);
  }
  if (cam.s > 1.3 && show.deeds) for (const g of stage.graves) {
    if (state.tick - g.tick >= 48 || !state.places[g.at]) continue;
    const [gx, gy] = toScreen(...proj(state.places[g.at].x, state.places[g.at].y));
    ctx.font = "13px serif"; ctx.fillText("✝", gx + 26 + hashOf(g.who) * 10, gy - 14);
  }
  if (!show.folk) { for (const s of people) s.sx = s.sy = -999; people.length = 0; }
  // Players last, so their faces are on top where many crowd.
  people.sort((a, b) => a.c.player - b.c.player || a.sy - b.sy);
  // Seen from afar, a crowd at a place is one pill with a few faces and how many; a click steps in.
  const crowds = {};
  if (cam.s < (relief ? 2.3 : 1.6)) for (const s of people) if (s.c.activity?.action?.verb !== "move" && s.c.species !== "dragon" && s.c.id !== stage.follow && s.c.id !== stage.card?.person) (crowds[s.c.place] ||= []).push(s);
  stage.crowdBoxes = [];
  for (const [pid, cs] of Object.entries(crowds)) {
    if (cs.length < 5) continue;
    const pl = places.find((p) => p.pid === pid);
    if (!pl) continue;
    for (const s of cs) { s.sx = s.sy = -999; s.hidden = true; }
    const faces = cs.filter((s) => portraits[s.c.id]).slice(0, 3), w = 26 + faces.length * 16 + 22, x = pl.x - w / 2, y = pl.y - 52;
    ctx.fillStyle = "rgba(30,22,12,.88)"; ctx.beginPath(); ctx.roundRect(x, y, w, 26, 13); ctx.fill();
    faces.forEach((s, i) => { const img = portraitImage(s.c.id); ctx.save(); ctx.beginPath(); ctx.arc(x + 16 + i * 16, y + 13, 10, 0, 7); ctx.clip(); if (img.complete && img.naturalWidth) ctx.drawImage(img, x + 6 + i * 16, y + 3, 20, 20); ctx.restore(); });
    ctx.fillStyle = "#f0e2be"; ctx.font = "bold 12px Georgia, serif"; ctx.fillText(`👤${cs.length}`, x + w - 20, y + 13.5);
    stage.crowdBoxes.push([x, y, w, 26, pid]);
  }
  // One sailing a sea lane rides a ship, its sail in their people's colour, and the faint wake behind.
  for (const s of people) if (!s.hidden && /^sailing/.test(s.c.activity?.label || "")) boat(ctx, s.sx, s.sy + 14, factionColor[s.c.faction] || "#e8e0cc", now, near ? 1.6 : 1.1);
  for (const s of people) if (s.hidden) s.hidden = false; else if (s.c.species === "dragon") wyrm(ctx, s, s.sx, s.sy + 14, now, near ? 2.2 : 1.5); else if (near) person(ctx, s, s.sx, s.sy + 14, now, 1.1); else { s.feet = undefined; token(ctx, s, now, 12); }
  return () => {
    const boxes = [];
    stage.placeNames = [];
    // Every place is named: peoples' homes first (with their sign and a bar of their colour), then
    // places with houses, then the rest in small italics where they find room.
    const rank = ({ pid, p }) => (homeOf(pid) ? 0 : p.buildings.length ? 1 : 2);
    // The relief map names its places itself (its names say what its views show).
    for (const pl of relief || !show.places ? [] : [...places].sort((a, b) => rank(a) - rank(b))) {
      const { pid, p, x, y } = pl, r = rank(pl), fid = homeOf(pid);
      const name = fid && state.factions[fid]?.sigil ? `${state.factions[fid].sigil} ${p.name}` : p.name;
      ctx.font = r === 0 ? "bold 14px Georgia, serif" : r === 1 ? "bold 12px Georgia, serif" : "italic 11px Georgia, serif";
      const w = ctx.measureText(name).width + 8, h = r === 0 ? 18 : 15, by = y + (r === 2 ? 13 : 14);
      const box = [x - w / 2, by, w, h];
      if (r && stage.hoverPlace !== pid && boxes.some((b) => b[0] < box[0] + box[2] && box[0] < b[0] + b[2] && b[1] < box[1] + box[3] && box[1] < b[1] + b[3])) continue;
      outlined(ctx, name, x, by + h / 2);
      if (fid) { ctx.fillStyle = factionColor[fid] || "#888"; ctx.fillRect(x - w / 2 + 4, by + h, w - 8, 2.5); }
      boxes.push(box);
      stage.placeNames.push([pid, ...box]);
    }
    if (show.names) for (const s of [...people].reverse()) nameTag(ctx, s, near || s.c.species === "dragon" ? s.feet + 9 : s.sy + 21, boxes);
    // The latest deeds: a pin by each place with up to three signs and how many; hovered, what happened.
    // Beside a crowd's pill when there is one, else above and right of the place.
    stage.markBoxes = [];
    const marks = lately();
    for (const { pid, x, y } of places) {
      const list = show.deeds && marks[pid];
      if (!list) continue;
      const icons = [...new Set(list.map((m) => m.icon))].slice(0, 3), more = list.length > icons.length ? `${list.length}` : "";
      ctx.font = "bold 11px Georgia, serif";
      const w = 8 + icons.length * 17 + (more ? ctx.measureText(more).width + 6 : 0), crowd = stage.crowdBoxes.find((c) => c[4] === pid);
      const bx = crowd ? crowd[0] + crowd[2] + 4 : x + 16, by = crowd ? crowd[1] + 2 : y - 40;
      ctx.strokeStyle = "rgba(42,28,15,.7)"; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(x + 4, y - 6); ctx.lineTo(bx + 6, by + 20); ctx.stroke();
      ctx.fillStyle = "rgba(244,232,204,.95)"; ctx.strokeStyle = "#7a5530"; ctx.lineWidth = 1.2;
      ctx.beginPath(); ctx.roundRect(bx, by, w, 22, 6); ctx.fill(); ctx.stroke();
      ctx.font = "13px serif";
      icons.forEach((ic, i) => ctx.fillText(ic, bx + 12 + i * 17, by + 11.5));
      if (more) { ctx.font = "bold 11px Georgia, serif"; ctx.fillStyle = "#5a3a1c"; ctx.fillText(more, bx + w - 4 - ctx.measureText(more).width / 2, by + 12); }
      stage.markBoxes.push([bx, by, w, 22, pid]);
      if (stage.hoverMark !== pid) continue;
      ctx.font = "12px Georgia, serif"; ctx.textAlign = "left";
      const lines = list.slice(0, 4).map((m) => `${m.icon} ${clock(m.e.tick).replace(/^Day \d+ /, "")} ${m.e.text.length > 90 ? m.e.text.slice(0, 88) + "…" : m.e.text}`);
      const tw = Math.max(...lines.map((l) => ctx.measureText(l).width)) + 16, tx = Math.min(bx, W - tw - 8), ty = by + 26;
      ctx.fillStyle = "rgba(30,22,12,.94)"; ctx.beginPath(); ctx.roundRect(tx, ty, tw, lines.length * 17 + 10, 6); ctx.fill();
      ctx.fillStyle = "#f0e2be"; lines.forEach((l, i) => ctx.fillText(l, tx + 8, ty + 14 + i * 17));
      ctx.textAlign = "center";
    }
    if (altar) altarPlaque(ctx, altar, spirits, now);
    // The caravan: its wagons at a stop or on the road, its boats at the cove while it is in the valley.
    stage.caravanBox = null;
    const cw = caravanWhere(stageTick(now)), spot = (pid) => state.places[pid] && toScreen(...proj(state.places[pid].x, state.places[pid].y));
    let cx = null;
    if (cw?.at && spot(cw.at)) { const [x, y] = spot(cw.at); cx = [x - 26, y + 20]; }
    else if (cw?.from && spot(cw.from) && spot(cw.to)) { const [ax, ay] = spot(cw.from), [bx, by] = spot(cw.to); cx = [ax + (bx - ax) * cw.f, ay + (by - ay) * cw.f]; }
    if (cw?.at && cw.boats && cw.boats !== cw.at && spot(cw.boats)) { const [x, y] = spot(cw.boats); ctx.font = "16px serif"; ctx.fillText("⛵", x + 26, y + 20); }
    if (cx && show.wagons && !(cw.at && state.caravan?.fled)) {
      const [x, y] = cx;
      ctx.fillStyle = "rgba(244,232,204,.95)"; ctx.strokeStyle = "#7a5530"; ctx.lineWidth = 1.3;
      ctx.beginPath(); ctx.arc(x, y, 12, 0, 7); ctx.fill(); ctx.stroke();
      ctx.font = "15px serif"; ctx.fillText("🐪", x, y + 1);
      stage.caravanBox = [x - 12, y - 12, 24, 24];
      if (stage.hoverCaravan) {
        const name = (pid) => state.places[pid]?.name || pid, cv = state.caravan || {};
        const wares = Object.entries(cv.stock || {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]).slice(0, 6).map(([k, n]) => `${wiki.items?.[k]?.name || k} ×${n}`);
        const lines = [cw.at ? `🐪 The caravan at ${name(cw.at)} until ${clock(cw.until)}` : `🐪 The caravan on the road to ${name(cw.to)}, there ${clock(cw.arrives)}`,
          `Purse ${cv.purse ?? "?"} coins; ${Object.keys(cv.stock || {}).length} kinds of ware`, ...(wares.length ? [wares.join(", ")] : [])];
        ctx.font = "12px Georgia, serif"; ctx.textAlign = "left";
        const tw = Math.max(...lines.map((l) => ctx.measureText(l).width)) + 16, tx = Math.max(8, Math.min(x - tw / 2, W - tw - 8)), ty = y + 18;
        ctx.fillStyle = "rgba(30,22,12,.94)"; ctx.beginPath(); ctx.roundRect(tx, ty, tw, lines.length * 17 + 10, 6); ctx.fill();
        ctx.fillStyle = "#f0e2be"; lines.forEach((l, i) => ctx.fillText(l, tx + 8, ty + 14 + i * 17));
        ctx.textAlign = "center";
      }
    }
    fxLayer(ctx, W, now, (f) => {
      if (f.place) { const p = state.places[f.place]; return p && toScreen(...proj(p.x, p.y)); }
      const s = stage.actors[f.who];
      if (!s || s.sx > -900) return s && [s.sx, s.sy];
      // One not drawn (folded into a crowd's pill from afar) speaks from the pill, else from their place:
      // their bubbles went to the top left corner of the map (the user, Nov 10 2026).
      const crowd = stage.crowdBoxes?.find((c) => c[4] === s.c?.place), p = state.places[s.c?.place];
      return crowd ? [crowd[0] + crowd[2] / 2, crowd[1] + 12] : p && toScreen(...proj(p.x, p.y));
    }, () => show.talk, 4);
  };
}

// The altar's sign: what raising one costs, and each spirit waiting with a bar of what lies there.
// A click opens the altar's card; its "–" folds it to a chip by the altar (the user, Oct 31 2026: it sat
// in the middle of the map), kept like the panels, and the chip's "+" unfolds it.
function altarPlaque(ctx, { pid, p, x, y }, spirits, now) {
  const price = state.resurrect_cost?.coins || 0;
  if (!price) return;
  // From afar on the relief map it stands folded, off the names of the homes beside it.
  const far = relief() && stage.cam.s < 2.2 && !stage.folded.altar;
  if (stage.folded.altar || far) {
    const t = `🕯️ ${spirits.length}`;
    ctx.font = "bold 12px Georgia, serif"; ctx.textAlign = "left";
    const w = ctx.measureText(t).width + 34, bx = x - w - 18, by = y - 40;
    ctx.fillStyle = "rgba(24,22,34,.85)"; ctx.beginPath(); ctx.roundRect(bx, by, w, 22, 8); ctx.fill();
    ctx.fillStyle = "#cfe0ff"; ctx.fillText(t, bx + 8, by + 12);
    ctx.textAlign = "center";
    if (!far) { ctx.fillStyle = "#f0e2be"; ctx.font = "bold 14px Georgia, serif"; ctx.fillText("+", bx + w - 13, by + 11); stage.panelBtns.push([bx + w - 24, by, 24, 22, "altar"]); }
    // The chip itself opens the altar's card, from afar too (the user, Nov 15 2026: a click on it fell
    // through to the land beneath, and one had to zoom about to see what was laid for the fallen).
    stage.markBoxes.push([bx - 4, by - 4, w + 8, 30, pid]);
    return;
  }
  const title = `🕯️ ${p.name}`, sub = `Raises the fallen for ${num(price)} coins`;
  const rows = spirits.slice(0, 4).map((c) => [`👻 ${c.name}`, `${num(c.offered || 0)} / ${num(price)}`, Math.min(1, (c.offered || 0) / price), c]);
  ctx.textAlign = "left";
  ctx.font = "bold 12px Georgia, serif";
  let w = ctx.measureText(title).width;
  ctx.font = "11px Georgia, serif";
  w = Math.max(w, ctx.measureText(sub).width);
  for (const [n, v] of rows) w = Math.max(w, ctx.measureText(n).width + ctx.measureText(v).width + 14);
  w += 16;
  const h = 36 + rows.length * 24 + (spirits.length > rows.length ? 14 : 0), bx = x - w - 30, by = y - h - 34;
  ctx.strokeStyle = "rgba(170,210,255,.7)"; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(x - 8, y - 8); ctx.lineTo(bx + w - 12, by + h); ctx.stroke();
  ctx.fillStyle = "rgba(24,22,34,.92)"; ctx.strokeStyle = spirits.length ? `rgba(170,210,255,${0.6 + 0.4 * Math.sin(now / 600)})` : "#7a6a9a"; ctx.lineWidth = 1.5;
  ctx.beginPath(); ctx.roundRect(bx, by, w, h, 7); ctx.fill(); ctx.stroke();
  ctx.font = "bold 12px Georgia, serif"; ctx.fillStyle = "#f0e2be"; ctx.fillText(title, bx + 8, by + 13);
  ctx.font = "italic 11px Georgia, serif"; ctx.fillStyle = "#e8c77a"; ctx.fillText(sub, bx + 8, by + 28);
  rows.forEach(([n, v, f, c], i) => {
    const ry = by + 38 + i * 24;
    ctx.font = "11px Georgia, serif"; ctx.fillStyle = "#cfe0ff"; ctx.fillText(n, bx + 8, ry + 6);
    ctx.fillStyle = "#f0e2be"; ctx.fillText(v, bx + w - 8 - ctx.measureText(v).width, ry + 6);
    ctx.fillStyle = "rgba(255,255,255,.12)"; ctx.fillRect(bx + 8, ry + 13, w - 16, 5);
    ctx.fillStyle = factionColor[c.faction] || "#d9a441"; ctx.fillRect(bx + 8, ry + 13, (w - 16) * f, 5);
  });
  if (spirits.length > rows.length) { ctx.font = "italic 11px Georgia, serif"; ctx.fillStyle = "#cfe0ff"; ctx.fillText(`and ${spirits.length - rows.length} more`, bx + 8, by + h - 8); }
  ctx.textAlign = "center"; ctx.font = "bold 14px Georgia, serif"; ctx.fillStyle = "#f0e2be"; ctx.fillText("–", bx + w - 11, by + 11);
  stage.panelBtns.push([bx + w - 24, by, 24, 22, "altar"]);
  stage.markBoxes.push([bx, by, w, h, pid]);
}

// ---------- a place ----------

// One's home, as the engine finds it: the first building one owns that keeps a stash (a house, a crypt).
function homeIdOf(cid) {
  for (const p of Object.values(state.places)) for (const b of p.buildings) if (b.owner === cid && wiki?.buildings?.[b.kind]?.stash > 0) return b.id;
  return null;
}

// Lots round the square for each kind of building (and site), roads out to the neighbours, walls.
// A home stands on a lot of its own, "home:<owner>".
function layoutOf(pid) {
  const p = state.places[pid];
  const lots = {}, walls = [];
  for (const b of p.buildings) if (b.owner && homeIdOf(b.owner) === b.id) lots["home:" + b.owner] = { kind: "home:" + b.owner, base: b.kind, home: b.owner, n: 1, f: { [b.faction || ""]: 1 }, site: 0, progress: 0, ids: [b.id] };
  const add = (kind, b, site) => {
    if (WALLS[kind]) { if (!site && !walls.includes(kind)) walls.push(kind); return; }
    const l = (lots[kind] ||= { kind, n: 0, f: {}, site: 0, progress: 0, ids: [] });
    if (site) { l.site++; l.progress = Math.max(l.progress, b.work_done / b.work_needed); } else { l.n++; l.ids.push(b.id); }
    if (b.faction) l.f[b.faction] = (l.f[b.faction] || 0) + 1;
  };
  for (const b of p.buildings) if (!lots["home:" + b.owner] || homeIdOf(b.owner) !== b.id) add(b.kind, b, false);
  for (const s of p.sites) add(s.kind, s, true);
  const proj = projector();
  const [px, py] = proj(p.x, p.y);
  const roads = state.routes.filter((r) => r.includes(pid)).map(([a, b]) => (a === pid ? b : a))
    .filter((o) => state.places[o])
    .map((o) => { const [ox, oy] = proj(state.places[o].x, state.places[o].y); return { to: o, ang: Math.atan2(oy - py, ox - px) }; })
    .sort((a, b) => a.ang - b.ang);
  // Roads leave by at most four gates: inside the walls a street runs from the square to each gate,
  // and only past it does each road go its own way (a dozen roads crossed the whole village).
  // The roads are cut into groups at the widest gaps between them; a gate stands at each group's middle.
  const gates = [];
  if (roads.length) {
    const gaps = roads.map((r, i) => [((roads[(i + 1) % roads.length].ang - r.ang + 4 * Math.PI) % (2 * Math.PI)) || 2 * Math.PI, i]);
    const cuts = gaps.sort((a, b) => b[0] - a[0]).slice(0, Math.min(4, roads.length)).map(([, i]) => i).sort((a, b) => a - b);
    cuts.forEach((c, k) => {
      const group = [];
      for (let i = (c + 1) % roads.length; ; i = (i + 1) % roads.length) { group.push(roads[i]); if (i === cuts[(k + 1) % cuts.length]) break; }
      const ang = Math.atan2(group.reduce((s, r) => s + Math.sin(r.ang), 0), group.reduce((s, r) => s + Math.cos(r.ang), 0));
      const t = Math.atan2(470 * Math.sin(ang), 292 * Math.cos(ang));
      const gate = { ang, t, x: SQUARE.x + 470 * Math.cos(t), y: SQUARE.y + 292 * Math.sin(t) };
      gates.push(gate);
      for (const r of group) r.gate = gate;
    });
  }
  // Streets (square to gate) and roads (gate outward) as segments; a lot keeps a building's half width off them.
  const segs = [...gates.map((g) => [SQUARE, g]), ...roads.map((r) => [r.gate, { x: r.gate.x + Math.cos(r.ang) * 900, y: r.gate.y + Math.sin(r.ang) * 900 }])];
  const offRoad = (x, y) => segs.every(([a, b]) => {
    const dx = b.x - a.x, dy = b.y - a.y, t = Math.max(0, Math.min(1, ((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy)));
    return Math.hypot(x - a.x - t * dx, y - a.y - t * dy) > 40;
  });
  // Water lies to one side of a lake or a shore, where the fewest roads leave.
  let water = null;
  if (WATERY.has(p.kind)) {
    let best = 0, a = 0;
    for (let i = 0; i < 16; i++) {
      const t = (i / 16) * 2 * Math.PI, gap = Math.min(...roads.map((r) => Math.abs(((t - r.ang + 3 * Math.PI) % (2 * Math.PI)) - Math.PI)), 9);
      if (gap > best) { best = gap; a = t; }
    }
    water = { x: SQUARE.x + Math.cos(a) * 610, y: SQUARE.y + Math.sin(a) * 400, rx: 320, ry: 210 };
  }
  const dry = (x, y) => !water || ((x - water.x) / (water.rx + 50)) ** 2 + ((y - water.y) / (water.ry + 40)) ** 2 > 1;
  const slots = [];
  // Four rings inside the walls, and a fifth outside them where the last lots (homes, mostly) go.
  [[172, 108, 11], [258, 163, 16], [342, 214, 21], [425, 262, 26], [530, 305, 30]].forEach(([rx, ry, n], ri) => {
    for (let i = 0; i < n; i++) {
      const a = ((i + 0.5) / n) * 2 * Math.PI + ri * 0.2;
      const x = SQUARE.x + Math.cos(a) * rx, y = SQUARE.y + Math.sin(a) * ry;
      // Not on a road, not in the water, not past the picture's edge (the outer ring runs off at the sides
      // and under the title), and not overlapping a lot already laid (the rings run close at top and bottom).
      if (x > 60 && x < 940 && y > 85 && y < 600 && offRoad(x, y) && dry(x, y) && slots.every((o) => ((o.x - x) / 66) ** 2 + ((o.y - y) / 62) ** 2 > 1)) slots.push({ x, y, ring: ri, ang: Math.atan2((y - SQUARE.y) / ry, (x - SQUARE.x) / rx) });
    }
  });
  // A big count shows as a quarter: a lot more for every four, up to three more, beside the first.
  for (const l of Object.values(lots)) {
    if (l.home || l.n < 4) continue;
    for (let k = 1; k <= Math.min(3, Math.floor((l.n - 1) / 4)); k++) lots[`${l.kind}#${k}`] = { ...l, n: Math.min(3, l.n - 3 * k), site: 0, ids: [], extra: l };
  }
  // Buildings stand in quarters by what they are for: stores by the square to the north, workshops east,
  // homes west, holy ground north-west, fields and hives south on the outer rings, towers on the edge.
  const QUARTERS = { store: [-Math.PI / 2, 0, 1], craft: [0, 0, 2], holy: [-2.3, 1, 2], home: [Math.PI, 1, 4], land: [Math.PI / 2, 2, 4], guard: [-0.8, 3, 4] };
  const quarterOf = (l) => {
    if (l.home) return "home";
    const d = wiki?.buildings?.[l.kind] || {}, a = archetype(l.kind, d);
    if (["field", "hives", "pit", "grove", "pen", "yard"].includes(a) || d.resource) return "land";
    if (["tower", "keep"].includes(a) || d.defense) return "guard";
    if (["shrine", "chapel", "crypt"].includes(a)) return "holy";
    if (a === "barn" || d.storage) return "store";
    if (d.housing || a === "house") return "home";
    return "craft";
  };
  const free = new Set(slots.keys());
  // A landmark (the Black Library, a cathedral) stands first, behind the square to the north, and keeps
  // the lots around it clear, so it rises over the village instead of hiding among the houses.
  const landmark = (l) => !l.home && !l.extra && l.n > 0 && !!wiki?.buildings?.[l.kind]?.landmark;
  Object.values(lots).sort((a, b) => landmark(b) - landmark(a) || !!a.extra - !!b.extra || !!a.home - !!b.home || b.n + b.site - a.n - a.site || (a.kind < b.kind ? -1 : 1))
    .forEach((l) => {
      const [ang, lo, hi] = QUARTERS[quarterOf(l)];
      const cost = (s) => landmark(l) ? Math.hypot(s.x - SQUARE.x, s.y - SQUARE.y + 110) / 100
        : l.extra ? Math.hypot(s.x - l.extra.x, s.y - l.extra.y) / 100 : turn(s.ang, ang) + 0.7 * Math.max(0, lo - s.ring, s.ring - hi);
      const best = [...free].sort((i, j) => cost(slots[i]) - cost(slots[j]))[0];
      if (best === undefined || (l.extra && l.extra.x === undefined)) return delete lots[Object.keys(lots).find((k) => lots[k] === l)];
      free.delete(best);
      if (landmark(l)) { l.landmark = true; for (const i of [...free]) if (((slots[i].x - slots[best].x) / 120) ** 2 + ((slots[i].y - slots[best].y + 80) / 170) ** 2 < 1) free.delete(i); }
      Object.assign(l, { x: slots[best].x, y: slots[best].y, owner: Object.entries(l.f).sort((a, b) => b[1] - a[1])[0]?.[0] || "" });
    });
  return { pid, lots, roads, gates, walls, water, dry, clear: offRoad };
}

// The still part of a place, drawn once into an offscreen canvas: ground, water, roads, the square,
// trees and stones, walls and buildings, nearest last. What lights up, smokes or waves is kept on L.
function paintScene(L, W, H, dpr, season) {
  const p = state.places[L.pid];
  const f = sceneFit(W, H), { hw, hh } = sceneExt(W, H, f);
  const cv = document.createElement("canvas");
  cv.width = Math.round(2 * hw * f * dpr); cv.height = Math.round(2 * hh * f * dpr);
  let ctx = cv.getContext("2d");
  ctx.setTransform(dpr * f, 0, 0, dpr * f, dpr * (hw - 500) * f, dpr * (hh - 320) * f);
  ctx.textAlign = "center"; ctx.textBaseline = "middle";
  const x0 = 500 - hw, y0 = 320 - hh, w = 2 * hw, h = 2 * hh;
  const seed = Math.floor(hashOf(L.pid) * 1e9);
  const [, , earth] = groundOf(p.kind, season);
  Object.assign(L, { lights: [], smoke: [], flags: [], bees: [], sails: [] });
  paintGround(ctx, p.kind, season, seed, x0, y0, w, h);
  if (L.water) {
    const { x, y, rx, ry } = L.water;
    ctx.fillStyle = season === 3 ? "#d6dde2" : "#c8b88a"; ctx.beginPath(); ctx.ellipse(x, y, rx + 18, ry + 14, 0, 0, 7); ctx.fill();
    const g = ctx.createRadialGradient(x, y, 20, x, y, rx);
    g.addColorStop(0, season === 3 ? "#9fb4c4" : "#3e6a80"); g.addColorStop(1, season === 3 ? "#c4d2dc" : "#6f9aa8");
    ctx.fillStyle = g; ctx.beginPath(); ctx.ellipse(x, y, rx, ry, 0, 0, 7); ctx.fill();
    ctx.strokeStyle = "rgba(255,255,255,.35)"; ctx.lineWidth = 2; ctx.beginPath(); ctx.ellipse(x, y, rx - 4, ry - 3, 0, 0, 7); ctx.stroke();
  }
  for (const g of L.gates) paintRoad(ctx, SQUARE, g, { x: 0, y: 0 }, earth, season);
  for (const rd of L.roads) {
    const to = { x: rd.gate.x + Math.cos(rd.ang) * 900, y: rd.gate.y + Math.sin(rd.ang) * 900 }, b = (hashOf(rd.to) - 0.5) * 160;
    paintRoad(ctx, rd.gate, to, { x: -Math.sin(rd.ang) * b, y: Math.cos(rd.ang) * b }, earth, season);
  }
  paintSquare(ctx, SQUARE.x, SQUARE.y, p.buildings.length >= 6, earth, season, L.pid);
  // Walls ring everything, open at the gates: a stone wall with its coping and gate towers, a palisade of stakes, a ditch.
  const open = (a) => L.gates.some((g) => turn(a, g.t) < 0.075);
  const arcs = (rx, ry, dy) => { for (let a = 0; a < 2 * Math.PI; a += 0.01) if (!open(a)) { ctx.beginPath(); ctx.ellipse(SQUARE.x, SQUARE.y + dy, rx, ry, 0, a, a + 0.012); ctx.stroke(); } };
  for (const kind of L.walls) {
    const [rx, ry] = [470, 292];
    if (kind === "ditch") { ctx.strokeStyle = "rgba(60,44,28,.55)"; ctx.lineWidth = 7; arcs(rx + 16, ry + 12, 0); continue; }
    if (kind === "stone_wall") {
      ctx.strokeStyle = "#7a766c"; ctx.lineWidth = 9; arcs(rx, ry, 0);
      ctx.strokeStyle = "#a8a296"; ctx.lineWidth = 3; arcs(rx, ry, -4);
      for (const g of L.gates) for (const s of [-1, 1]) {
        const a = g.t + s * 0.085, x = SQUARE.x + Math.cos(a) * rx, y = SQUARE.y + Math.sin(a) * ry;
        ctx.fillStyle = "#8a857a"; ctx.fillRect(x - 7, y - 22, 14, 24); ctx.fillStyle = "#a8a296"; ctx.fillRect(x - 8, y - 25, 16, 4);
      }
      continue;
    }
    if (kind === "briar_hedge") {
      // Red thorn on its stakes, berried.
      ctx.strokeStyle = "#4a3022"; ctx.lineWidth = 9; arcs(rx - 30, ry - 20, 0);
      ctx.strokeStyle = "#7a2a26"; ctx.lineWidth = 4; arcs(rx - 30, ry - 20, -5);
      ctx.fillStyle = "#b03a34";
      for (let a = 0; a < 2 * Math.PI; a += 0.04) if (!open(a)) { const h = hashOf("briar" + a.toFixed(2)); ctx.beginPath(); ctx.arc(SQUARE.x + Math.cos(a) * (rx - 30) + (h - 0.5) * 8, SQUARE.y + Math.sin(a) * (ry - 20) - 5 - h * 6, 1.6, 0, 7); ctx.fill(); }
      continue;
    }
    ctx.fillStyle = "#6b4a2a";
    for (let a = 0; a < 2 * Math.PI; a += 0.022) if (!open(a)) ctx.fillRect(SQUARE.x + Math.cos(a) * (rx - 8) - 1.5, SQUARE.y + Math.sin(a) * (ry - 6) - 12, 3, 12);
  }
  // Things to draw, nearest last: trees and stones on the edges, lamps by the square, the buildings.
  const things = [];
  const { f: forms, n } = propsFor(p.kind);
  const kinds = forms.split(" "), lots = Object.values(L.lots);
  for (let i = 0, put = 0; i < 1500 && put < n; i++) {
    const x = x0 + hashOf(seed + "x" + i) * w, y = y0 + hashOf(seed + "y" + i) * h;
    if (((x - SQUARE.x) / 160) ** 2 + ((y - SQUARE.y) / 105) ** 2 < 1) continue;
    if (lots.some((l) => Math.abs(l.x - x) < 70 && y > l.y - 50 && y < l.y + 50)) continue;
    if (!L.dry(x, y)) continue;
    if (!L.clear(x, y)) continue;
    const h_ = hashOf(seed + "k" + i);
    things.push({ x, y, hw: 50, up: 140, down: 14, draw: () => prop(ctx, kinds[Math.floor(h_ * kinds.length)], x, y, 0.9 + h_ * 0.5, season, h_) });
    put++;
  }
  if (L.water) for (let i = 0; i < 24; i++) {
    const a = hashOf(seed + "r" + i) * 2 * Math.PI, x = L.water.x + Math.cos(a) * (L.water.rx + 10), y = L.water.y + Math.sin(a) * (L.water.ry + 8);
    things.push({ x, y, hw: 22, up: 44, down: 8, draw: () => reeds(ctx, x, y, 1) });
  }
  if (p.buildings.length >= 4) for (const a of [0.8, 2.35, 3.9, 5.45]) {
    const x = SQUARE.x + Math.cos(a) * 138, y = SQUARE.y + Math.sin(a) * 88;
    things.push({ x, y, hw: 10, up: 38, down: 6, draw: () => {
      shadow(ctx, x, y, 4, 1.5);
      ctx.strokeStyle = "#3a2c20"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 24); ctx.stroke();
      ctx.fillStyle = "#e8c070"; ctx.fillRect(x - 3, y - 30, 6, 6);
      L.lights.push({ x, y: y - 27, r: 50, col: [255, 190, 110], k: 1, flicker: true });
    } });
  }
  // A signpost inside each gate, an arm for every road that leaves by it, pointing its way, with the
  // hours it takes (half an hour a map unit, as the engine counts). Edge labels for a dozen roads piled
  // up at the sides, far from their roads, and covered one another. The post is painted here; its arms
  // go over the light (drawScene), so they read by night.
  L.signs = [];
  const left = Math.max(x0, -W / 2 / f + 500) + 8, right = Math.min(x0 + w, W / 2 / f + 500) - 8;
  for (const g of L.gates) {
    const out = Math.hypot(g.x - SQUARE.x, g.y - SQUARE.y), ox = (g.x - SQUARE.x) / out, oy = (g.y - SQUARE.y) / out;
    const arms = L.roads.filter((r) => r.gate === g).sort((a, b) => Math.sin(a.ang) - Math.sin(b.ang));
    const step = arms.length > 8 ? 11 : 13, px = g.x - ox * 52 - oy * 30, py = g.y - oy * 52 + ox * 30 + (oy < -0.5 ? arms.length * step : 0);
    const top = py - 12 - arms.length * step;
    things.push({ x: px, y: py, hw: 9, up: py - top + 8, down: 5, draw: () => {
      shadow(ctx, px, py, 6, 2);
      ctx.fillStyle = "#4a3320"; ctx.fillRect(px - 2, top - 2, 4, py - top + 2);
      ctx.fillStyle = "#6b4a2a"; ctx.beginPath(); ctx.arc(px, top - 2, 3, 0, 7); ctx.fill();
    } });
    arms.forEach((rd, i) => {
      const to = state.places[rd.to], fid = homeOf(rd.to), sig = fid && state.factions[fid]?.sigil;
      const hours = Math.max(1, Math.ceil(Math.hypot(to.x - state.places[L.pid].x, to.y - state.places[L.pid].y) * 0.5));
      const text = `${sig ? sig + " " : ""}${to.name} · ${hours}h`;
      ctx.font = `${fid ? "bold " : ""}10px Georgia, serif`;
      const aw = ctx.measureText(text).width + 16, y = top + 4 + i * step;
      let dir = Math.cos(rd.ang) >= 0 ? 1 : -1;
      if (px + dir * (aw + 2) > right || px + dir * (aw + 2) < left) dir = -dir;
      L.signs.push({ foot: { x: px, y: py }, to: rd.to, text, bold: !!fid, dir, x1: px + dir * 2, x2: px + dir * aw, y, h: step - 1 });
    });
  }
  for (const l of lots) things.push({ x: l.x, y: l.y, hw: l.landmark ? 210 : 100, up: l.landmark ? 380 : 180, down: 40, draw: () => l.home ? drawHome(ctx, l, wiki?.buildings?.[l.base] || {}, L, season) : drawBuilding(ctx, l, wiki?.buildings?.[l.kind] || {}, L, season, l.progress) });
  things.sort((a, b) => a.y - b.y);
  // What a thing lights, flies or smokes stands over its foot (the relief map raises them with it).
  const FX = ["lights", "smoke", "flags", "bees", "sails"];
  const draw = (t) => { const was = FX.map((k) => L[k].length); t.draw(); FX.forEach((k, i) => { for (const e of L[k].slice(was[i])) e.foot = t; }); };
  if (!relief()) things.forEach(draw);
  else {
    // For the relief map each standing thing is painted into a cell of its own on a second canvas, and
    // stands up from the ground as a picture; the cells shrink until the canvas is one a phone can hold.
    const wide = matchMedia("(pointer: coarse)").matches ? 2048 : 4096;
    let A = Math.min(2.5, f * dpr * 1.25), tall;
    for (;; A *= 0.85) {
      let x = 0, y = 0, row = 0;
      for (const t of [...things].sort((a, b) => b.up + b.down - a.up - a.down)) {
        const cw = Math.ceil(2 * t.hw * A) + 2, ch = Math.ceil((t.up + t.down) * A) + 2;
        if (x + cw > wide) { x = 0; y += row; row = 0; }
        Object.assign(t, { cx: x + 1, cy: y + 1, cw: cw - 2, ch: ch - 2 });
        x += cw; row = Math.max(row, ch);
      }
      tall = y + row;
      if (tall <= (wide === 2048 ? 3072 : 4096)) break;
    }
    const atlas = document.createElement("canvas"), ground = ctx;
    atlas.width = wide; atlas.height = Math.max(1, tall);
    ctx = atlas.getContext("2d");
    ctx.textAlign = "center"; ctx.textBaseline = "middle";
    for (const t of things) {
      ctx.save();
      ctx.setTransform(A, 0, 0, A, t.cx - (t.x - t.hw) * A, t.cy - (t.y - t.up) * A);
      ctx.beginPath(); ctx.rect(t.x - t.hw, t.y - t.up, 2 * t.hw, t.up + t.down); ctx.clip();
      draw(t);
      ctx.restore();
    }
    ctx = ground;
    Object.assign(cv, { atlas, sprites: things });
  }
  return cv;
}

// Where everyone stands in the place, in its 1000x640 coordinates.
function sceneTargets(L, now) {
  const pid = L.pid, tick = stageTick(now), out = {}, groups = {};
  const here = (id) => state.characters[id]?.alive && state.characters[id].place === pid;
  const lotOf = (kind) => kind && L.lots[kind];
  const byId = (id) => [...state.places[pid].buildings, ...state.places[pid].sites].find((b) => b.id === id);
  const put = (key, x, y, c) => (groups[key] ||= { x, y, list: [] }).list.push(c);
  const roadTo = (o) => {
    const r = L.roads.find((rd) => rd.to === o);
    if (r) return r.ang;
    const [ax, ay] = [state.places[pid].x, state.places[pid].y], [bx, by] = [state.places[o].x, state.places[o].y];
    return Math.atan2(ay - by, bx - ax);
  };
  for (const c of Object.values(state.characters)) {
    if (!c.alive) continue;
    const a = c.activity, act = a?.action || {}, verb = act.verb;
    if (verb === "move" && state.places[act.to] && (c.place === pid || act.to === pid)) {
      // Leaving down the road toward where they go, or coming in up the road they come by.
      const f = progress(a, tick), out_ = c.place === pid;
      const o = out_ ? act.to : c.place, rd = L.roads.find((r) => r.to === o), d = out_ ? 40 + f * 900 : 40 + (1 - f) * 1400;
      // Down the street to the gate, then out along the road.
      const g = rd?.gate, inner = g ? Math.hypot(g.x - SQUARE.x, g.y - SQUARE.y) : 0, ang = rd ? rd.ang : roadTo(o);
      const [x, y] = g && d < inner ? [SQUARE.x + ((g.x - SQUARE.x) * d) / inner, SQUARE.y + ((g.y - SQUARE.y) * d) / inner]
        : g ? [g.x + Math.cos(ang) * (d - inner), g.y + Math.sin(ang) * (d - inner)] : [SQUARE.x + Math.cos(ang) * d, SQUARE.y + Math.sin(ang) * d];
      if (d < 900) out[c.id] = { x, y, ox: (hashOf(c.id) - 0.5) * 20, c, walking: true };
      continue;
    }
    if (c.place !== pid) continue;
    // Asleep at home, one is indoors; at home otherwise, one stands at its door.
    const home = L.lots["home:" + c.id];
    if (home && c.asleep) { out[c.id] = { x: home.x, y: home.y, c, inside: true }; continue; }
    let lot = null;
    // A craft wanting no workshop is done at home, when home is here.
    if (verb === "craft") { const st = wiki?.recipes?.[act.recipe]?.station; lot = st ? lotOf(st) : home; }
    else if (["work", "supply"].includes(verb)) lot = lotOf(byId(act.site)?.kind);
    else if (verb === "build") lot = lotOf(act.building);
    else if (["upgrade", "repair", "demolish", "manage", "acquire"].includes(verb)) lot = lotOf(byId(act.building)?.kind);
    else if (["deposit", "withdraw"].includes(verb)) lot = lotOf("storehouse");
    else if (home && (verb === "rest" || verb === "stash")) lot = home;
    else if (c.asleep || verb === "rest" || verb === "stash") lot = lotOf("house") || lotOf("inn") || lotOf("hearth");
    // Who works a building stands at its side, at work; who only waits by it stands before it.
    if (lot) { if (WORKING.has(verb)) put("at" + lot.kind, lot.x + 52, lot.y + 4, c); else put("lot" + lot.kind, lot.x, lot.y + 40, c); continue; }
    if (verb === "gather") {
      const g = hashOf(act.item) * 2 * Math.PI;
      put("g" + act.item, SQUARE.x + Math.cos(g) * 350, SQUARE.y + Math.sin(g) * 215, c);
      continue;
    }
    // Those talking, trading or fighting stand together.
    const other = act.to || act.target || act.from || act.who;
    if (other && here(other)) {
      const key = "w" + [c.id, other].sort().join(), g = hashOf(key) * 2 * Math.PI;
      put(key, SQUARE.x + Math.cos(g) * 70, SQUARE.y + Math.sin(g) * 40, c);
      continue;
    }
    put("square", SQUARE.x, SQUARE.y, c);
  }
  stage.atLot = {};
  for (const [key, gr] of Object.entries(groups)) {
    const n = gr.list.length;
    if (key.startsWith("lot") || key.startsWith("at")) (stage.atLot[key.replace(/^(lot|at)/, "")] ||= []).push(...gr.list);
    gr.list.sort((a, b) => (a.id < b.id ? -1 : 1)).forEach((c, i) => {
      if (key === "square" && n > 3) {
        const ang = (2 * Math.PI * i) / n - Math.PI / 2;
        out[c.id] = { x: gr.x + Math.cos(ang) * (60 + n * 4), y: gr.y + Math.sin(ang) * (38 + n * 2.5), c };
      } else if (key.startsWith("at")) {
        // Workers line up along the building's side, a step apart.
        out[c.id] = { x: gr.x + (i % 3) * 22, y: gr.y + Math.floor(i / 3) * 30 + (i % 3) * 5, c };
      } else {
        const row = Math.floor(i / 4), m = Math.min(4, n - row * 4);
        out[c.id] = { x: gr.x + (i % 4 - (m - 1) / 2) * 40, y: gr.y + row * 44, c };
      }
    });
  }
  // Beasts roam the edges; a people's minions keep near the square.
  state.creatures.filter((m) => m.place === pid).forEach((m) => {
    const h = hashOf(m.id), wild = !m.faction;
    const ang = h * 2 * Math.PI + Math.sin(now / 5000 + h * 9) * (wild ? 0.08 : 0.03);
    const [rx, ry] = wild ? [455, 280] : [235 + (h * 40 | 0), 150];
    out["m" + m.id] = { x: SQUARE.x + Math.cos(ang) * rx, y: SQUARE.y + Math.sin(ang) * ry, m };
  });
  // Livestock is goods in its people's store, but it walks its pen (before the storehouse while
  // there is none): up to eight of a kind, each ambling to a new spot every few seconds.
  for (const [fid, f] of Object.entries(state.factions)) {
    if (f.home !== pid) continue;
    for (const [k, n] of Object.entries(f.stockpile || {})) {
      const h = wiki?.items?.[k]?.herd, pen = h && L.lots[h.pen];
      if (!h || !n) continue;
      const [cx, cy, rx, ry] = pen ? [pen.x + 7, pen.y - 15, 26, 11] : [(L.lots.storehouse || SQUARE).x, (L.lots.storehouse || SQUARE).y + 70, 80, 30];
      for (let i = 0; i < Math.min(n, 8); i++) {
        const id = `herd:${fid}:${k}:${i}`, t = Math.floor(now / 6000 + hashOf(id) * 5);
        const a = hashOf(id + t) * 2 * Math.PI, r = Math.sqrt(hashOf(id + t + "r"));
        out["m" + id] = { x: cx + Math.cos(a) * rx * r, y: cy + Math.sin(a) * ry * r, m: { id, kind: k, faction: fid, herd: n } };
      }
    }
  }
  return out;
}

// A place: its painted ground and buildings, what moves on them, and its people.
// Returns what is drawn over the light (names, bubbles, the bar along the top, what happened here).
function drawScene(ctx, W, H, now, dt, season) {
  const pid = stage.shown, p = state.places[pid];
  if (!p) { stage.shown = stage.scene = null; return null; }
  // On the relief map a place left is gone at once: its ground is not the stage's to fade.
  if (relief() && !stage.scene) { stage.shown = null; return null; }
  const dpr = window.devicePixelRatio || 1;
  const key = JSON.stringify([relief(), art.v, art.off, pid, p.buildings.map((b) => [b.kind, b.faction, b.owner]), p.sites.map((s) => [s.kind, Math.round(10 * s.work_done / s.work_needed)]), W, H, dpr, season, Object.keys(factionColor).length, !!wiki]);
  if (stage.cache?.key !== key) { stage.layout = layoutOf(pid); stage.cache = { key, cv: paintScene(stage.layout, W, H, dpr, season) }; }
  const L = stage.layout;
  const R = !!stage.cache.cv.sprites, f0 = sceneFit(W, H), { hw, hh } = sceneExt(W, H, f0), pan = stage.pan;
  // In relief one comes down into the place, and may come nearer and turn it.
  stage.turn += (stage.yaw - stage.turn) * (1 - Math.exp(-dt * 6));
  const f = R ? f0 * stage.zoom * (0.7 + 0.3 * Math.min(1, stage.fade * 1.1)) : f0;
  // A phone shows part of a place; dragging moves along it, no further than its painted edge.
  pan.x = Math.max(-(hw - 20 - W / 2 / f), Math.min(hw - 20 - W / 2 / f, pan.x));
  pan.y = Math.max(-(hh - 20 - H / 2 / f), Math.min(hh - 20 - H / 2 / f, pan.y));
  // Where a point of the place falls on the screen, and how much nearer (larger) it is than the middle.
  const toScreen = R ? window.map3d.town(stage.cache, { x: pan.x, y: pan.y, f, yaw: stage.turn, hw, hh }) : (x, y) => [(x - 500 - pan.x) * f + W / 2, (y - 320 - pan.y) * f + H / 2, 1];
  // What stands over a thing's foot (a flag, a lamp's light, a signpost's arm) rises with the thing.
  const up = (e) => { if (!R || !e.foot) return toScreen(e.x, e.y); const [sx, sy, k] = toScreen(e.foot.x, e.foot.y); return [sx + (e.x - e.foot.x) * f * k, sy + (e.y - e.foot.y) * f * k, k]; };
  // The ground is the map's canvas under this one, which is wiped clear to show it.
  if (R) { ctx.save(); ctx.globalAlpha = 1; ctx.clearRect(0, 0, W, H); ctx.restore(); }
  if (!R) { const [cx0, cy0] = toScreen(500 - hw, 320 - hh); ctx.drawImage(stage.cache.cv, cx0, cy0, 2 * hw * f, 2 * hh * f); }
  stage.lotsOnScreen = Object.values(L.lots).map((l) => [l.kind, ...toScreen(l.x, l.y).slice(0, 2), f]);
  stage.signsOnScreen = (L.signs || []).map((s) => [s.to, ...up({ x: Math.min(s.x1, s.x2), y: s.y - s.h / 2, foot: s.foot }).slice(0, 2), Math.abs(s.x2 - s.x1) * f, s.h * f]);
  // Water glints; flags wave; bees go round their hives.
  if (L.water && !R) {
    const [wx, wy] = toScreen(L.water.x, L.water.y);
    ctx.save(); ctx.beginPath(); ctx.ellipse(wx, wy, L.water.rx * f, L.water.ry * f, 0, 0, 7); ctx.clip();
    ctx.strokeStyle = "rgba(255,255,255,.35)"; ctx.lineWidth = 1.5;
    for (let i = 0; i < 18; i++) {
      const h = hashOf("glint" + i), t = (now / 4000 + h) % 1;
      const gx = wx + (h - 0.5) * L.water.rx * 1.6 * f + t * 30, gy = wy + (hashOf(i + "g") - 0.5) * L.water.ry * 1.6 * f;
      ctx.globalAlpha = Math.sin(t * Math.PI) * 0.8; ctx.beginPath(); ctx.moveTo(gx, gy); ctx.lineTo(gx + 10 * f, gy); ctx.stroke();
    }
    ctx.globalAlpha = 1; ctx.restore();
  }
  for (const sl of L.sails) {
    const [sx, sy] = up(sl), a0 = now / 1600;
    ctx.strokeStyle = "#4a3420"; ctx.lineWidth = 2 * f; ctx.fillStyle = "rgba(236,226,200,.92)";
    for (let i = 0; i < 4; i++) {
      const a = a0 + (i * Math.PI) / 2, c = Math.cos(a), n = Math.sin(a), r = sl.r * f;
      ctx.beginPath(); ctx.moveTo(sx, sy); ctx.lineTo(sx + c * r, sy + n * r); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(sx + c * r * 0.25, sy + n * r * 0.25); ctx.lineTo(sx + c * r, sy + n * r);
      ctx.lineTo(sx + c * r - n * 7 * f, sy + n * r + c * 7 * f); ctx.lineTo(sx + c * r * 0.25 - n * 7 * f, sy + n * r * 0.25 + c * 7 * f); ctx.fill();
    }
    ctx.fillStyle = "#3a2a1a"; ctx.beginPath(); ctx.arc(sx, sy, 2.5 * f, 0, 7); ctx.fill();
  }
  for (const fl of L.flags) { const [x, y] = up(fl); drawFlag(ctx, x, y, fl.col, now + fl.x * 37, f); }
  for (const b of L.bees) {
    const [bx, by] = up(b);
    ctx.fillStyle = "#3a2a10";
    for (let i = 0; i < 6; i++) { const t = now / 500 + i * 1.7; ctx.fillRect(bx + Math.cos(t) * 22 * f + Math.sin(t * 2.3) * 5, by + Math.sin(t * 1.3) * 10 * f, 1.6, 1.6); }
  }
  for (const l of L.lights) { const [x, y] = up(l); stage.lights.push({ x, y, r: l.r * f, col: l.col, k: l.flicker ? 0.75 + 0.25 * Math.sin(now / 90 + l.x) : l.k }); }
  for (const s of L.smoke) { const [x, y] = up(s); stage.smoke.push({ x, y, k: s.k, scale: s.scale * f }); }
  // The open building glows.
  const open = stage.card?.building && L.lots[stage.card.building];
  if (open) {
    const [x, y] = toScreen(open.x, open.y);
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 3;
    ctx.beginPath(); ctx.ellipse(x, y - 2, 48 * f, 16 * f, 0, 0, 7); ctx.stroke();
  }

  // The dead of the last two days lie in graves round the square.
  const graves = stage.graves.filter((g) => g.at === pid && state.tick - g.tick < 48);
  for (const g of graves) {
    const a = hashOf(g.who) * 2 * Math.PI, [gx, gy] = toScreen(SQUARE.x + Math.cos(a) * 168, SQUARE.y + Math.sin(a) * 108);
    ctx.fillStyle = "rgba(90,70,48,.6)"; ctx.beginPath(); ctx.ellipse(gx, gy + 4 * f, 14 * f, 5 * f, 0, 0, 7); ctx.fill();
    grave(ctx, gx, gy, 1.5 * f, 0.8);
    ctx.fillStyle = "#e86a6a"; ctx.beginPath(); ctx.arc(gx - 8 * f, gy + 3 * f, 1.8 * f, 0, 7); ctx.fill();
  }
  ease(stage.near, sceneTargets(L, now), dt);
  // On a phone the one followed is kept in sight.
  const fol = narrow(W) && stage.near[stage.follow];
  if (fol) { pan.x += (fol.x + fol.ox - 500 - pan.x) * 0.05; pan.y += (fol.y - 320 - pan.y) * 0.05; }
  const all = [];
  for (const s of Object.values(stage.near)) {
    let [x, y, k] = toScreen(s.x + s.ox, s.y);
    s.k = k;
    if (s.shake && now - s.shake < 3200) { x += Math.sin(now / 45 + s.step) * 6; y -= Math.abs(Math.cos(now / 60 + s.step)) * 4; }
    s.fx = x; s.fy = y;
    all.push(s);
  }
  all.sort((a, b) => a.fy - b.fy);
  for (const s of all) {
    // One nearer stands larger.
    const fs = 1.3 * f * s.k;
    if (s.inside) {
      // Sleeping indoors: no figure, a drift of z's over the roof.
      s.sx = s.sy = -999; s.feet = undefined;
      ctx.fillStyle = "rgba(246,240,224,.9)";
      for (let i = 0; i < 3; i++) {
        const t = ((now / 2200 + i / 3 + hashOf(s.c.id)) % 1);
        ctx.globalAlpha = Math.sin(t * Math.PI); ctx.font = `bold ${Math.round((9 + i * 3) * f)}px Georgia, serif`;
        ctx.fillText("z", s.fx + (8 + t * 14) * f, s.fy - (44 + t * 26) * f);
      }
      ctx.globalAlpha = 1;
      continue;
    }
    if (s.c) {
      person(ctx, s, s.fx, s.fy, now, fs);
      if (s.shake && now - s.shake < 3200 && Math.sin(now / 110 + s.step) > 0.6) { ctx.fillStyle = "rgba(220,40,30,.35)"; ctx.beginPath(); ctx.arc(s.sx, s.sy + 10 * fs, 16 * fs, 0, 7); ctx.fill(); }
      continue;
    }
    creature(ctx, s, s.fx, s.fy, fs, now);
    s.sx = s.fx; s.sy = s.fy - (isBeast(s.m.kind) ? 8 : 18) * fs;
  }

  stage.view = { ox: toScreen(0, 0)[0], oy: toScreen(0, 0)[1], k: f };
  return () => {
    // The signposts' arms, pointed planks over the dark.
    for (const s of L.signs || []) {
      const [x1, y] = up({ x: s.x1, y: s.y, foot: s.foot }), [x2] = up({ x: s.x2, y: s.y, foot: s.foot }), hh = (s.h / 2) * f, tip = 6 * f;
      ctx.fillStyle = s.bold ? "#8a5a30" : "#6b4a2a"; ctx.strokeStyle = "#3a2614"; ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(x1, y - hh); ctx.lineTo(x2 - s.dir * tip, y - hh); ctx.lineTo(x2, y); ctx.lineTo(x2 - s.dir * tip, y + hh); ctx.lineTo(x1, y + hh); ctx.closePath(); ctx.fill(); ctx.stroke();
      ctx.font = `${s.bold ? "bold " : ""}${Math.round(10 * f)}px Georgia, serif`; ctx.fillStyle = "#f6ead0";
      ctx.fillText(s.text, (x1 + x2 - s.dir * 4 * f) / 2, y + 0.5);
    }
    // Each building's name on a plaque at its foot, over the dark, so it reads by night too.
    ctx.font = "bold 11px Georgia, serif";
    for (const l of Object.values(L.lots)) {
      if (l.extra) continue;
      const owner = l.home && state.characters[l.home];
      const fresh = l.ids?.some((id) => stage.newIds.has(id));
      const label = (fresh ? "✨ " : "") + (owner ? `${owner.name.split(" ")[0]}'s home${owner.alive && owner.asleep && owner.place === pid ? " 💤" : ""}`
        : (wiki?.buildings?.[l.kind]?.name || l.kind.replace(/_/g, " ")) + (l.n > 1 ? ` ×${l.n}` : "") + (l.site ? (l.n ? ", one more going up" : " going up") : ""));
      const [lx, ly] = toScreen(l.x, l.y + 16), tw = ctx.measureText(label).width + 12;
      ctx.fillStyle = "rgba(30,22,12,.82)"; ctx.beginPath(); ctx.roundRect(lx - tw / 2, ly - 8, tw, 16, 8); ctx.fill();
      if (owner || fresh) { ctx.strokeStyle = fresh ? "#e8c060" : factionColor[owner.faction] || "#ccc"; ctx.lineWidth = 1.5; ctx.stroke(); }
      ctx.fillStyle = "#f6ead0"; ctx.fillText(label, lx, ly + 0.5);
      // A building finished in the last two days glints; one going up shows how far it has come.
      if (fresh) for (let i = 0; i < 3; i++) {
        const t = (now / 1400 + i / 3) % 1, [sx, sy] = toScreen(l.x - 20 + i * 20, l.y - 46 - 10 * i);
        ctx.globalAlpha = Math.sin(t * Math.PI); ctx.fillStyle = "#ffe8a0"; ctx.beginPath();
        for (let k = 0; k < 8; k++) { const r = k % 2 ? 1.5 : 5 * f, a = (k * Math.PI) / 4; ctx.lineTo(sx + Math.cos(a) * r, sy + Math.sin(a) * r); }
        ctx.fill(); ctx.globalAlpha = 1;
      }
      if (l.site) {
        ctx.fillStyle = "rgba(30,22,12,.82)"; ctx.fillRect(lx - 26, ly + 10, 52, 6);
        ctx.fillStyle = "#d9a441"; ctx.fillRect(lx - 25, ly + 11, 50 * Math.min(1, l.progress), 4);
      }
    }
    ctx.font = "italic 10px Georgia, serif"; ctx.fillStyle = "#f0e2be";
    for (const g of graves) {
      const a = hashOf(g.who) * 2 * Math.PI, [gx, gy] = toScreen(SQUARE.x + Math.cos(a) * 168, SQUARE.y + Math.sin(a) * 108);
      outlined(ctx, "† " + (state.characters[g.who]?.name || g.who), gx, gy + 14 * f);
    }
    const boxes = [];
    for (const s of [...all].reverse()) if (s.c) nameTag(ctx, s, s.feet + 10, boxes);
    fxLayer(ctx, W, now, (fx) => {
      if (fx.kind === "built") { const l = Object.values(L.lots).find((l) => l.ids.includes(fx.id)); if (l) return toScreen(l.x, l.y); }
      if (fx.place) return toScreen(SQUARE.x, SQUARE.y);
      const s = stage.near[fx.who];
      return s && [s.sx, s.sy - 10];
    }, (fx) => fx.at === pid, 6);
    talkPanel(ctx, W, H, pid);
    // The name of the place, the way back, and what happened here lately.
    // On a phone the bar is two rows: the way back and the name, then the hour.
    const small = narrow(W), barH = small ? 56 : 40;
    ctx.fillStyle = "rgba(30,22,12,.78)"; ctx.fillRect(0, 0, W, barH);
    ctx.fillStyle = "#f0e2be"; ctx.font = `bold ${small ? 15 : 18}px Georgia, serif`;
    const owner = homeOf(pid);
    // Its plots by the name: how full a settlement is shows at a glance.
    const lots = p.plots_total ? ` · plots ${p.plots_used}/${p.plots_total}` : "";
    let title = `${placeIcon(p.kind)} ${p.name}${lots}${owner && !small ? " · " + sig(owner) + (state.factions[owner]?.name || "") : ""}  ⓘ`;
    while (small && ctx.measureText(title).width > W - 60 && title.length > 8) title = title.slice(0, -4) + "…ⓘ";
    const tx = small ? (W + 44) / 2 : W / 2;
    ctx.fillText(title, tx, 21);
    const tw = ctx.measureText(title).width;
    stage.titleBox = [tx - tw / 2, 4, tw, 32];
    ctx.textAlign = "left"; ctx.font = "13px Georgia, serif";
    stage.backBox = small ? [8, 7, 34, 28] : [8, 7, 92, 26];
    ctx.strokeStyle = "#f0e2be"; ctx.lineWidth = 1; ctx.strokeRect(...stage.backBox);
    ctx.fillText(small ? " ←" : "← The valley", 15, 21);
    const playedTo = events.length - stage.queue.length;
    const lines = [];
    for (let i = playedTo - 1; i >= 0 && lines.length < 6; i--) {
      const e = events[i];
      if (e.place === pid && e.kind !== "failed") lines.push(`${EVENT_ICONS[e.kind] || "·"} ${clock(e.tick).slice(-5)} ${e.text}`);
    }
    // Top right under the bar (left of an open card, so both can be read), clear of the question line below.
    if (lines.length && !narrow(W)) {
      const lw = Math.min(420, W * 0.4), lh = 18;
      const bx = W - lw - 10 - ($("#stage-card").hidden ? 0 : Math.min(W - lw - 20, 390)), by = barH + 10;
      if (!stage.folded.log) { ctx.fillStyle = "rgba(30,22,12,.78)"; ctx.beginPath(); ctx.roundRect(bx, by, lw, lines.length * lh + 30, 8); ctx.fill(); }
      const fx = stage.folded.log ? bx + lw - (ctx.measureText("📜 Here lately").width + 52) : bx;
      if (panelHead(ctx, fx, by, stage.folded.log ? 0 : lw, "📜 Here lately", "log")) {
        ctx.textAlign = "left"; ctx.fillStyle = "#f0e2be"; ctx.font = "12px Georgia, serif";
        lines.forEach((l, i) => {
          let t = l;
          while (ctx.measureText(t).width > lw - 14 && t.length > 4) t = t.slice(0, -2);
          ctx.fillText(t === l ? l : t + "…", bx + 7, by + 34 + (lines.length - 1 - i) * lh);
        });
      }
    }
    ctx.textAlign = "center";
  };
}

// What was said here lately, oldest above, in a panel down the left: the bubbles come and go, this keeps it.
function talkPanel(ctx, W, H, pid) {
  const heard = stage.heard[pid];
  if (!heard?.length) return;
  const small = narrow(W), pw = small ? W - 20 : Math.min(330, W * 0.3), maxH = small ? H * 0.25 : H * 0.5, x0 = 10, y0 = small ? 64 : 50;
  ctx.font = "12px Georgia, serif"; ctx.textAlign = "left";
  const wrap = (t) => {
    const out = []; let line = "";
    for (const w of t.split(" ")) { if (ctx.measureText(line + " " + w).width > pw - 18 && line) { out.push(line); line = w; } else line = line ? line + " " + w : w; }
    return [...out, line];
  };
  // Newest first until the panel is full, then drawn oldest at the top.
  const blocks = [];
  let h = 22;
  for (let i = heard.length - 1; i >= 0; i--) {
    const l = heard[i], body = wrap(l.text), bh = 16 + body.length * 15 + 4;
    if (h + bh > maxH && blocks.length) break;
    blocks.unshift({ l, body }); h += bh;
  }
  if (!stage.folded.talk) { ctx.fillStyle = "rgba(30,22,12,.8)"; ctx.beginPath(); ctx.roundRect(x0, y0, pw, h, 8); ctx.fill(); }
  if (!panelHead(ctx, x0, y0, pw, "💬 Said here", "talk")) { ctx.textAlign = "center"; return; }
  ctx.textAlign = "left";
  let y = y0 + 28;
  for (const { l, body } of blocks) {
    const c = state.characters[l.who], to = state.characters[l.to];
    ctx.font = "bold 11px Georgia, serif"; ctx.fillStyle = factionColor[c?.faction] || "#ccc";
    ctx.fillText(`${c?.name || l.who}${to ? " → " + to.name : ""}`, x0 + 9, y);
    ctx.font = "12px Georgia, serif"; ctx.fillStyle = "#f0e2be";
    body.forEach((b, i) => ctx.fillText(b, x0 + 9, y + 15 + i * 15));
    y += 16 + body.length * 15 + 4;
  }
  ctx.textAlign = "center";
}

// A person as a figure standing at (x, y), working, walking or asleep; s.sx/s.sy become their head, for clicks and bubbles.
function person(ctx, s, x, y, now, fs) {
  const c = s.c, verb = c.activity?.action?.verb;
  if (c.species === "dragon") return wyrm(ctx, s, x, y, now, 2.3 * fs);
  // A lich stands twice as tall, wreathed in a cold green glow, crowned.
  if (c.lich) {
    fs *= 2;
    const pulse = 0.5 + 0.25 * Math.sin(now / 400);
    const g = ctx.createRadialGradient(x, y - 16 * fs, 2 * fs, x, y - 16 * fs, 26 * fs);
    g.addColorStop(0, `rgba(120,255,170,${0.75 * pulse})`); g.addColorStop(1, "rgba(40,90,60,0)");
    ctx.fillStyle = g; ctx.beginPath(); ctx.arc(x, y - 16 * fs, 26 * fs, 0, 7); ctx.fill();
    // Its glow lights the dark round it, as a brazier does.
    stage.lights.push({ x, y: y - 16 * fs, r: 30 * fs, col: [130, 255, 180], k: 0.8 + 0.2 * Math.sin(now / 400) });
  }
  // A relic carried glows gold about its bearer, brighter for each more, with motes rising off it
  // (Raivo in Nagash's armour, Oct 30 2026).
  if (c.relics?.length && !c.lich) {
    const n = Math.min(c.relics.length, 3), pulse = 0.7 + 0.3 * Math.sin(now / 450), r = (15 + 4 * n) * fs, cy = y - 12 * fs;
    ctx.save(); ctx.globalCompositeOperation = "lighter";
    const g = ctx.createRadialGradient(x, cy, 2 * fs, x, cy, r);
    g.addColorStop(0, `rgba(255,200,80,${0.55 * pulse})`); g.addColorStop(0.6, `rgba(255,170,40,${0.25 * pulse})`); g.addColorStop(1, "rgba(255,150,30,0)");
    ctx.fillStyle = g; ctx.beginPath(); ctx.arc(x, cy, r, 0, 7); ctx.fill();
    for (let i = 0; i < 3 + 2 * n; i++) {
      const t = ((now / 1600 + i / (3 + 2 * n)) % 1), ang = i * 2.4;
      ctx.fillStyle = `rgba(255,225,130,${0.9 * (1 - t)})`;
      ctx.beginPath(); ctx.arc(x + Math.cos(ang) * 8 * fs, y - (4 + 30 * t) * fs, 1.3 * fs, 0, 7); ctx.fill();
    }
    ctx.restore();
    ctx.strokeStyle = `rgba(255,205,90,${0.55 + 0.35 * pulse})`; ctx.lineWidth = 1.8;
    ctx.beginPath(); ctx.ellipse(x, y, 11 * fs, 3.8 * fs, 0, 0, 7); ctx.stroke();
    stage.lights.push({ x, y: cy, r: r * 1.2, col: [255, 205, 110], k: 0.7 + 0.2 * Math.sin(now / 450) });
  }
  // A lich goes in its black armour.
  const col = c.lich ? [34, 32, 42] : hexRgb(factionColor[c.faction]) || [180, 180, 180];
  if (c.id === stage.card?.person || c.id === stage.follow) {
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 2.5;
    ctx.beginPath(); ctx.ellipse(x, y, 13 * fs, 4.5 * fs, 0, 0, 7); ctx.stroke();
  }
  const hd = figure(ctx, x, y, { s: fs, col, dead: c.species === "undead", img: portraits[c.id] && portraitImage(c.id), walk: s.walking ? s.step : null, work: !s.walking && !c.asleep && WORKING.has(verb), sleep: c.asleep, seed: c.id, now, wear: c.wear });
  s.sx = hd.hx; s.sy = hd.hy; s.feet = y;
  if (c.lich && !c.asleep) {
    // A crown of black iron points, and eyes that burn green.
    const r = 7.5 * fs, cy = hd.hy - r * 0.7;
    ctx.fillStyle = "#1c1a22"; ctx.strokeStyle = "rgba(140,255,180,.8)"; ctx.lineWidth = 1;
    ctx.beginPath(); ctx.moveTo(hd.hx - r * 0.8, cy);
    for (let i = 0; i <= 4; i++) ctx.lineTo(hd.hx - r * 0.8 + i * r * 0.4, cy - (i % 2 ? r * 0.35 : r * 0.9));
    ctx.lineTo(hd.hx + r * 0.8, cy); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = `rgba(150,255,190,${0.7 + 0.3 * Math.sin(now / 300)})`;
    for (const ex of [-0.3, 0.3]) { ctx.beginPath(); ctx.arc(hd.hx + ex * r, hd.hy, r * 0.13, 0, 7); ctx.fill(); }
  }
  const icon = c.asleep ? "💤" : s.walking ? null : VERB_ICONS[verb];
  if (icon) {
    const bx = hd.hx + 9 * fs, by = hd.hy - 8 * fs + Math.sin(now / 300 + s.step) * 1.5;
    ctx.fillStyle = "rgba(30,22,12,.6)"; ctx.beginPath(); ctx.arc(bx, by, 5.5 * fs, 0, 7); ctx.fill();
    ctx.font = `${Math.round(7 * fs)}px serif`; ctx.fillText(icon, bx, by + 0.5);
  }
}

// ---------- shared ----------

function stagePlay(e, now) {
  const placeOf = (id) => state.characters[id]?.place;
  if (e.kind === "say" && e.actors?.[0]) {
    // The lines of one exchange (same hour, same two people) wait their turn.
    const key = e.tick + "|" + [...e.actors].sort().join("|");
    const t = (stage.talks[key] ||= { at: e.place || e.at || placeOf(e.actors[0]), lines: [] });
    // Words in a tongue the hearer does not know: the map shows what was meant.
    const said = e.data?.meant || e.text;
    t.lines.push({ who: e.actors[0], to: e.actors[1], tick: e.tick, text: (e.data?.meant ? "🜏 " : "") + said.replace(/^[^:]*:\s*/, "").replace(/^"|"$/g, "") });
  } else if (FIGHTS.has(e.kind)) {
    // A brawl: those in it scuffle in a cloud of dust and sparks.
    const actors = e.actors || [], at = e.place || e.at || placeOf(actors[0]);
    for (const id of actors) for (const store of [stage.actors, stage.near]) if (store[id]) store[id].shake = now;
    stage.fx.push({ kind: "brawl", who: actors, at, place: at, t0: now, life: 3200 });
  } else if (HANDED[e.kind] && e.actors?.length > 1) {
    // Goods and coins fly from hand to hand; a trade both ways.
    const at = e.place || e.at || placeOf(e.actors[0]);
    stage.fx.push({ kind: "arc", from: e.actors[0], to: e.actors[1], at, icon: HANDED[e.kind], t0: now, life: 1500 });
    if (e.kind === "trade") stage.fx.push({ kind: "arc", from: e.actors[1], to: e.actors[0], at, icon: "🪙", t0: now + 200, life: 1500 });
  } else if (e.kind === "steal" && e.actors?.[0]) {
    // Unseen, a thief melts into shadow; seen, a red mark over them.
    stage.fx.push({ kind: /unseen/.test(e.text) ? "sneak" : "caught", who: e.actors[0], at: e.place || e.at || placeOf(e.actors[0]), t0: now, life: 3000 });
  } else if (e.kind === "theft" && e.actors?.[0]) {
    stage.fx.push({ kind: "pop", who: e.actors[0], at: e.place || e.at || placeOf(e.actors[0]), icon: "❓", t0: now, life: 3000 });
  } else if (e.kind === "death" && e.place) {
    remember(e);
    stage.fx.push({ kind: "pop", place: e.place, at: e.place, icon: "☠️", t0: now, life: 4000 });
  } else if (e.kind === "built") {
    remember(e);
    stage.fx.push({ kind: "built", id: +(/#(\d+)/.exec(e.text)?.[1]), place: e.place, at: e.place, t0: now, life: 4000 });
  } else if (POPS.has(e.kind) && e.actors?.[0]) {
    stage.fx.push({ kind: "pop", who: e.actors[0], at: e.place || placeOf(e.actors[0]), icon: EVENT_ICONS[e.kind] || "✦", t0: now, life: 2200 });
  }
  if (e.kind !== "say" && e.kind !== "failed") stage.caption = { text: e.text, t0: now };
}

// Each conversation says its next line when the last has been read long enough (by its length);
// when lines pile up faster than they can be read, all go quicker. A line said is kept in its place's talk.
function talkStep(now) {
  const waiting = Object.values(stage.talks).reduce((n, t) => n + t.lines.length, 0);
  for (const [key, t] of Object.entries(stage.talks)) {
    if (t.cur && now - t.t0 < t.dur) continue;
    if (!t.lines.length) { delete stage.talks[key]; continue; }
    t.cur = t.lines.shift(); t.t0 = now;
    t.dur = Math.min(8000, Math.max(2500, 1500 + 45 * t.cur.text.length)) * (waiting > 30 ? 0.4 : waiting > 12 ? 0.65 : 1);
    const heard = (stage.heard[t.at] ||= []);
    heard.push(t.cur);
    if (heard.length > 40) heard.shift();
  }
}

// Bubbles, bursts and little signs over what happened; the newest few conversations speak.
function fxLayer(ctx, W, now, posOf, keep, voices) {
  const taken = [];
  // The panels over the map (the user, Nov 10 2026: speech was left under the side panel).
  const base = $("#stage").getBoundingClientRect();
  stage.cover = [...document.querySelectorAll("#m3-side .m3-panel, #rail, #alerts button, #legend")].map((el) => el.getBoundingClientRect()).filter((r) => r.width && r.height).map((r) => [r.left - base.left - 6, r.top - base.top - 6, r.right - base.left + 6, r.bottom - base.top + 6]);
  const talking = Object.values(stage.talks).filter((t) => t.cur && keep({ at: t.at })).slice(-voices);
  for (const t of talking) {
    const pos = posOf({ who: t.cur.who });
    if (!pos) continue;
    const age = (now - t.t0) / t.dur;
    ctx.globalAlpha = age > 0.9 ? Math.max(0, (1 - age) * 10) : 1;
    bubble(ctx, pos[0], pos[1] - 20, t.cur.text, W, taken, state.characters[t.cur.to]?.name);
    ctx.globalAlpha = 1;
  }
  for (const f of stage.fx.filter(keep)) {
    const age = (now - f.t0) / f.life;
    if (age < 0) continue;
    let pos;
    if (f.kind === "arc") {
      const a = posOf({ who: f.from }), b = posOf({ who: f.to });
      if (!a || !b) continue;
      ctx.globalAlpha = Math.min(1, (1 - age) * 4);
      ctx.font = "16px serif"; ctx.fillText(f.icon, a[0] + (b[0] - a[0]) * age, a[1] + (b[1] - a[1]) * age - Math.sin(age * Math.PI) * 40);
      ctx.globalAlpha = 1;
      continue;
    }
    if (f.kind === "brawl") {
      // Where the fighters stand, or the place itself when beasts or raiders came.
      const ps = f.who.map((id) => posOf({ who: id })).filter(Boolean);
      pos = ps.length ? [ps.reduce((s, p) => s + p[0], 0) / ps.length, ps.reduce((s, p) => s + p[1], 0) / ps.length] : posOf({ place: f.place });
    } else pos = posOf(f);
    if (!pos) continue;
    const [x, y] = pos;
    ctx.globalAlpha = Math.max(0, age > 0.8 ? (1 - age) * 5 : 1);
    if (f.kind === "brawl") {
      for (let i = 0; i < 8; i++) {
        const a = i * 0.8 + now / 300, r = 14 + 10 * Math.sin(now / 170 + i);
        ctx.fillStyle = "rgba(160,138,104,.35)"; ctx.beginPath(); ctx.arc(x + Math.cos(a) * r * 1.5, y + Math.sin(a) * r * 0.8, 18 + (i % 3) * 6, 0, 7); ctx.fill();
      }
      ctx.strokeStyle = "rgba(255,220,120,.9)"; ctx.lineWidth = 1.5;
      for (let i = 0; i < 5; i++) {
        const a = Math.random() * 7, r0 = 6 + Math.random() * 10;
        ctx.beginPath(); ctx.moveTo(x + Math.cos(a) * r0, y - 8 + Math.sin(a) * r0); ctx.lineTo(x + Math.cos(a) * (r0 + 8), y - 8 + Math.sin(a) * (r0 + 8)); ctx.stroke();
      }
      ctx.font = `${22 + 6 * Math.abs(Math.sin(now / 150))}px serif`; ctx.fillText("⚔️", x, y - 28);
    } else if (f.kind === "sneak") {
      for (let i = 0; i < 6; i++) { const a = i * 1.05, r = 6 + 22 * age; ctx.fillStyle = `rgba(30,24,36,${0.5 * (1 - age)})`; ctx.beginPath(); ctx.arc(x + Math.cos(a) * r, y + 10 + Math.sin(a) * r * 0.5, 9, 0, 7); ctx.fill(); }
      ctx.font = "16px serif"; ctx.fillText("🫳", x + 14, y - 18 - 16 * age);
    } else if (f.kind === "caught") {
      ctx.font = "bold 28px Georgia, serif"; ctx.fillStyle = "#e0402a"; ctx.lineWidth = 3; ctx.strokeStyle = "rgba(30,20,12,.8)";
      const by = y - 30 - Math.abs(Math.sin(now / 160)) * 6; ctx.strokeText("!", x, by); ctx.fillText("!", x, by);
    } else if (f.kind === "built") {
      ctx.strokeStyle = "rgba(255,214,120,.8)"; ctx.lineWidth = 2;
      for (let i = 0; i < 12; i++) { const a = (i / 12) * 2 * Math.PI + now / 900, r0 = 22 + 20 * age; ctx.beginPath(); ctx.moveTo(x + Math.cos(a) * r0, y - 20 + Math.sin(a) * r0); ctx.lineTo(x + Math.cos(a) * (r0 + 14), y - 20 + Math.sin(a) * (r0 + 14)); ctx.stroke(); }
      ctx.font = "22px serif"; ctx.fillText("✨", x, y - 50 - 10 * age);
    } else { ctx.font = "18px serif"; ctx.fillText(f.icon, x + 12, y - 22 - 30 * age); }
    ctx.globalAlpha = 1;
  }
}

function stageFrame(now) {
  if (!$("#tab-map").classList.contains("active")) { stage.on = false; return; }
  requestAnimationFrame(stageFrame);
  // Left alone with the camera at rest, the map is drawn 20 times a second, not 60: the water, the clouds
  // and those walking need no more, and a phone runs cooler (Nov 10 2026).
  const still = now - (stage.touched || 0) > 1500 && Math.abs(stage.aim.x - stage.cam.x) + Math.abs(stage.aim.y - stage.cam.y) < 0.5 && Math.abs(stage.aim.s - stage.cam.s) < 0.002 && Math.abs((stage.scene ? 1 : 0) - stage.fade) < 0.01 && !stage.fx.length;
  if (still && now - stage.last < 48) return;
  const dt = Math.min(100, now - stage.last) / 1000;
  stage.last = now;
  const cv = $("#stage"), ctx = cv.getContext("2d");
  const dpr = window.devicePixelRatio || 1;
  const W = cv.clientWidth, H = cv.clientHeight;
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.textAlign = "center"; ctx.textBaseline = "middle";
  if (!stage.framed) { stage.framed = true; Object.assign(stage.cam, homeView(W, H)); Object.assign(stage.aim, homeView(W, H)); }

  // The camera glides where it is asked; stepping into a place, the valley fades behind it.
  const k = 1 - Math.exp(-dt * 5);
  for (const q of ["x", "y", "s"]) stage.cam[q] += (stage.aim[q] - stage.cam[q]) * k;
  stage.fade += ((stage.scene ? 1 : 0) - stage.fade) * (1 - Math.exp(-dt * 4));
  if (!stage.scene && stage.fade < 0.01) stage.shown = null;
  followStep();
  stage.fx = stage.fx.filter((f) => now - f.t0 < f.life);
  while (stage.queue.length && stage.queue[0][0] <= now) stagePlay(stage.queue.shift()[1], now);
  talkStep(now);

  // The address says what is shown, so it can be sent on: #follow=<id> or #place=<id>.
  const hash = stage.follow ? `#follow=${stage.follow}` : stage.scene ? `#place=${stage.scene}` : "";
  if (hash !== stage.hash) {
    if (hash || /^#(follow|place)=/.test(location.hash)) history.replaceState(null, "", hash || "#map");
    stage.hash = hash;
  }

  // The world, then the weather and the light of the hour over it, then names and words on top.
  const weather = weatherOf(state.tick), hour = (state.tick % 24) + Math.min(1, stage.rate * (now - stage.pollAt));
  const light = lightOf(hour, weather);
  stage.lights = []; stage.smoke = []; stage.tags = []; stage.panelBtns = [];
  const alpha = Math.min(1, stage.fade * 1.4);
  // The relief map's own lists stand back while a place is stepped into.
  window.map3d?.shown(!stage.scene);
  const valley = stage.fade < 0.99 && drawValley(ctx, W, H, now, dt, weather.season);
  let place = null;
  if (stage.shown) { ctx.globalAlpha = alpha; place = drawScene(ctx, W, H, now, dt, weather.season); ctx.globalAlpha = 1; }
  if (stage.show.weather) {
    cloudShadows(ctx, now, weather, stage.scene && stage.view ? stage.view : stage.valleyView);
    skyStep(ctx, W, H, dt, now, weather, light, stage.scene ? stage.smoke : []);
    drawLight(ctx, W, H, dpr, light, stage.lights);
  }
  if (valley) valley();
  if (place) { ctx.globalAlpha = alpha; place(); ctx.globalAlpha = 1; }

  // The latest deed, the hour and the weather, and whoever is under the pointer.
  ctx.textAlign = "left";
  if (!stage.scene && stage.caption && now - stage.caption.t0 < 8000) {
    ctx.font = "13px Georgia, serif";
    const text = stage.caption.text.length > 160 ? stage.caption.text.slice(0, 157) + "…" : stage.caption.text;
    // Along the very bottom, under the chat.
    const cy = H - 26;
    ctx.fillStyle = "rgba(30,22,12,.75)"; ctx.fillRect(0, cy, W, 26);
    ctx.fillStyle = "#f0e2be"; ctx.fillText(text, 10, cy + 13);
  }
  ctx.font = "12px Georgia, serif"; ctx.fillStyle = "#f0e2be"; ctx.textAlign = "right";
  const sky_ = weather.snow ? " · ❄ snow" : weather.rain ? " · 🌧 rain" : light.dark > 0.4 ? "" : " · fair";
  if (stage.scene && narrow(W)) { ctx.textAlign = "center"; ctx.fillText(`${clock(state.tick)}${sky_}`, W / 2, 45); }
  else ctx.fillText(`${calendar(state.tick)} · ${clock(state.tick)}${sky_}`, W - 10, stage.scene ? 21 : 14);
  ctx.textAlign = "center";
  const s = (stage.scene ? stage.near : stage.actors)[stage.hover];
  if (s) {
    const label = s.c ? `${s.c.name} — ${s.c.asleep ? "asleep" : s.c.activity?.label || "idle"}` : s.m.herd ? `${state.factions[s.m.faction]?.name}'s ${iname(s.m.kind)} (${s.m.herd} in the store)` : `${s.m.kind.replace(/_/g, " ")}${s.m.faction ? " of " + (state.factions[s.m.faction]?.name || s.m.faction) : " (wild)"}`;
    ctx.font = "12px Georgia, serif";
    const w = ctx.measureText(label).width + 12;
    ctx.fillStyle = "rgba(30,22,12,.9)"; ctx.fillRect(s.sx - w / 2, s.sy - 34, w, 18);
    ctx.fillStyle = "#f0e2be"; ctx.fillText(label, s.sx, s.sy - 25);
  }
}

// A creature, its feet at (x, y): one that walks upright as a little figure (the risen grey and hollow-eyed, orcs and
// trolls green and large), a shade or a beast drawn by its kind.
const SHADES = /wight|ashen|wraith|unbound/, GREEN = /orc|troll/;
function creature(ctx, s, x, y, fs, now) {
  const m = s.m, col = m.faction ? hexRgb(factionColor[m.faction]) || [150, 150, 150] : /bandit|highwayman|reaver|wrecker/.test(m.kind) ? [58, 50, 46] : [96, 84, 70];
  if (!SHADES.test(m.kind) && !isBeast(m.kind)) {
    const big = /troll|colossus/.test(m.kind) ? 1.5 : 1;
    figure(ctx, x, y, { s: fs * 0.9 * big, col: RISEN.has(m.kind) ? [120, 116, 110] : col, dead: RISEN.has(m.kind), skin: GREEN.test(m.kind) ? [118, 150, 92] : null, walk: s.walking ? s.step : null, seed: "m" + m.id, now });
  } else beast(ctx, x, y, m.kind, { s: fs * 1.4 * ({ hen: 0.8, hare: 0.9 }[m.kind] || 1), walk: s.walking ? s.step : null, seed: "m" + m.id, now });
}

// A person: their portrait (or initial) in a ring of their people's colour, a sign of what they are at.
function token(ctx, s, now, r) {
  const c = s.c, x = s.sx, y = s.sy, col = factionColor[c.faction] || "#ccc";
  ctx.beginPath(); ctx.ellipse(x, y + r + 1, r * 0.8, r * 0.22, 0, 0, 7); ctx.fillStyle = "rgba(0,0,0,.25)"; ctx.fill();
  ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.fillStyle = col; ctx.fill();
  const img = portraits[c.id] && portraitImage(c.id);
  const inner = r - Math.max(3, r * 0.2);
  ctx.save(); ctx.beginPath(); ctx.arc(x, y, inner, 0, 7); ctx.clip();
  if (img?.complete && img.naturalWidth) ctx.drawImage(img, x - inner, y - inner, 2 * inner, 2 * inner);
  else {
    ctx.fillStyle = "#efe2c0"; ctx.fillRect(x - inner, y - inner, 2 * inner, 2 * inner);
    ctx.font = `bold ${Math.round(inner * 1.2)}px Georgia, serif`; ctx.fillStyle = "#3c2a19"; ctx.fillText(c.name[0], x, y + 1);
  }
  ctx.restore();
  ctx.lineWidth = 1.5; ctx.strokeStyle = "#2a1c0f";
  ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.stroke();
  // The one whose card is open, or who is followed, glows.
  if (c.id === stage.card?.person || c.id === stage.follow) {
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 3;
    ctx.beginPath(); ctx.arc(x, y, r + 4, 0, 7); ctx.stroke();
  }
  const verb = c.asleep ? "rest" : s.walking ? null : c.activity?.action?.verb;
  const icon = verb && VERB_ICONS[verb];
  if (icon) { ctx.font = `${Math.round(r * 0.9)}px serif`; ctx.fillText(icon, x + r * 0.9, y - r * 0.9 + Math.sin(now / 180 + s.step) * 2); }
}

// Where the Old Wyrm is on the valley map: over the home it will fall on, wheeling round it
// while it circles, else a little above the place it stands, too big for the ring of folk.
function wyrmSpot(c, proj, ring, now) {
  const [x, y] = proj(state.places[c.place].x, state.places[c.place].y), st = state.wyrm?.strike;
  if (st && state.factions[st.people]?.home === c.place) {
    const a = now / 2600;
    return { x, y, ox: Math.cos(a) * ring * 1.3, oy: Math.sin(a) * ring * 0.7 - ring * 0.4, c, circling: a };
  }
  return { x, y, ox: ring * 0.9, oy: -ring * 0.5, c };
}

// A ship under one who sails: a hull rocking on the swell, a mast and a square sail. (x, y) is the waterline.
function boat(ctx, x, y, col, now, k) {
  const rock = Math.sin(now / 500 + x) * 0.06;
  ctx.save(); ctx.translate(x, y + Math.sin(now / 380 + x) * 1.5); ctx.rotate(rock); ctx.scale(k, k);
  ctx.strokeStyle = "rgba(255,255,255,.5)"; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(-26, 3); ctx.quadraticCurveTo(-34, 5, -42, 3); ctx.moveTo(-24, 6); ctx.quadraticCurveTo(-31, 9, -38, 8); ctx.stroke();
  ctx.fillStyle = "#6b4a2c"; ctx.strokeStyle = "#3a2408"; ctx.lineWidth = 1.2 / k;
  ctx.beginPath(); ctx.moveTo(-22, -4); ctx.lineTo(24, -4); ctx.quadraticCurveTo(20, 6, 10, 6); ctx.lineTo(-14, 6); ctx.quadraticCurveTo(-21, 4, -22, -4); ctx.closePath(); ctx.fill(); ctx.stroke();
  ctx.beginPath(); ctx.moveTo(-1, -4); ctx.lineTo(-1, -40); ctx.stroke();
  ctx.fillStyle = col; ctx.beginPath(); ctx.moveTo(-1, -38); ctx.quadraticCurveTo(14, -27, -1, -12); ctx.lineTo(-17, -12); ctx.quadraticCurveTo(-8, -27, -17, -38); ctx.closePath(); ctx.fill(); ctx.stroke();
  ctx.restore();
}

// The Old Wyrm, drawn large: gold scales, a crest of horns, wings that beat on the wing and fold
// at rest; asleep it lies curled with its tail round it, only on its hoard: awake it waits over a
// village with a rest too, and was drawn asleep in other peoples' lands (the user, Nov 16 2026).
// (x, y) is where its feet (or shadow) are.
function wyrm(ctx, s, x, y, now, k) {
  const c = s.c, verb = c.activity?.action?.verb, flying = verb === "move" || s.circling !== undefined;
  const asleep = c.asleep || (verb === "rest" && !flying && c.place === state.factions[c.faction]?.home);
  const face = s.circling !== undefined ? (Math.sin(s.circling) > 0 ? -1 : 1) : verb === "move" && state.places[c.activity.action.to] && state.places[c.activity.action.to].x < state.places[c.place].x ? -1 : (s.face || 1);
  s.face = face;
  const u = k, lift = flying ? (30 + 4 * Math.sin(now / 260)) * u : 0;
  // Its shadow on the ground, smaller and fainter the higher it flies.
  ctx.fillStyle = `rgba(0,0,0,${flying ? 0.18 : 0.3})`;
  ctx.beginPath(); ctx.ellipse(x, y, (flying ? 26 : 30) * u, (flying ? 6 : 7) * u, 0, 0, 7); ctx.fill();
  ctx.save(); ctx.translate(x, y - lift); ctx.scale(face * u, u);
  const gold = "#c99a2e", dark = "#6e4a14", belly = "#e8cf7a", web = "#8a3324", line = "#3a2408";
  ctx.lineJoin = "round"; ctx.lineCap = "round"; ctx.lineWidth = 1.2 / u; ctx.strokeStyle = line;
  // A bat's wing at the shoulder: arm to the wrist, three fingers, a scalloped web between; it
  // beats by squashing up and down about the shoulder, and folds small at rest.
  const wing = (sx, sy, col, ph) => {
    ctx.save(); ctx.translate(sx, sy);
    if (flying) ctx.scale(1, 0.2 + 0.8 * Math.sin(now / 140 + ph)); else ctx.scale(0.55, 0.55);
    ctx.fillStyle = col; ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(-6, -24); ctx.lineTo(-40, -32);
    ctx.quadraticCurveTo(-32, -22, -33, -13); ctx.quadraticCurveTo(-27, -9, -25, -1); ctx.quadraticCurveTo(-16, -4, -10, 3); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(-6, -24); ctx.lineTo(-33, -13); ctx.moveTo(-6, -24); ctx.lineTo(-25, -1); ctx.stroke();
    ctx.fillStyle = dark; ctx.beginPath(); ctx.moveTo(-6, -24); ctx.lineTo(-3, -29); ctx.lineTo(-4, -23); ctx.fill();
    ctx.restore();
  };
  if (asleep) {
    // Curled on its hoard: a heap of coin glinting under it, the tail wrapped round to its snout,
    // wings folded over its back, eyes shut.
    ctx.fillStyle = "#b8862a"; ctx.beginPath(); ctx.ellipse(0, 3, 48, 13, 0, Math.PI, 0); ctx.ellipse(0, 3, 48, 4, 0, 0, Math.PI); ctx.fill();
    for (let i = 0; i < 22; i++) {
      const gx = -45 + i * 4.3, gy = 3 - 11 * Math.sin((i / 21) * Math.PI) * (0.6 + 0.4 * ((i * 7) % 3) / 2), tw = 0.5 + 0.5 * Math.sin(now / 500 + i * 1.7);
      ctx.fillStyle = tw > 0.9 ? "#fff3c0" : "#e8c050"; ctx.beginPath(); ctx.ellipse(gx, gy, 2.2, 1.1, 0, 0, 7); ctx.fill();
    }
    ctx.fillStyle = gold;
    ctx.beginPath(); ctx.moveTo(-16, -6); ctx.quadraticCurveTo(-34, -2, -24, 4); ctx.quadraticCurveTo(0, 9, 26, 3); ctx.quadraticCurveTo(10, 5, -2, 3); ctx.quadraticCurveTo(-20, 1, -14, -3); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.beginPath(); ctx.ellipse(-2, -9, 19, 10, 0, 0, 7); ctx.fill(); ctx.stroke();
    ctx.fillStyle = dark; for (let i = 0; i < 6; i++) { const sx = -16 + i * 5; ctx.beginPath(); ctx.moveTo(sx, -17 + Math.abs(i - 2.5)); ctx.lineTo(sx + 2, -22 + Math.abs(i - 2.5)); ctx.lineTo(sx + 4, -17 + Math.abs(i - 2.5)); ctx.fill(); }
    ctx.fillStyle = web; ctx.beginPath(); ctx.moveTo(10, -14); ctx.quadraticCurveTo(-2, -26, -20, -13); ctx.quadraticCurveTo(-12, -16, -8, -11); ctx.quadraticCurveTo(0, -15, 10, -14); ctx.fill(); ctx.stroke();
    ctx.fillStyle = gold; ctx.beginPath(); ctx.moveTo(12, -12); ctx.quadraticCurveTo(22, -10, 24, -5); ctx.lineTo(34, -4); ctx.lineTo(34, 0); ctx.lineTo(20, 1); ctx.quadraticCurveTo(13, -2, 10, -5); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.strokeStyle = dark; ctx.lineWidth = 1.4; ctx.beginPath(); ctx.moveTo(19, -8); ctx.quadraticCurveTo(14, -12, 10, -13); ctx.stroke();
    ctx.strokeStyle = line; ctx.lineWidth = 1.2 / u; ctx.beginPath(); ctx.moveTo(23, -3.5); ctx.lineTo(27, -3.5); ctx.stroke();
    const breath = 0.5 + 0.5 * Math.sin(now / 900);
    ctx.fillStyle = `rgba(255,210,120,${0.25 + 0.2 * breath})`; ctx.beginPath(); ctx.arc(37 + 3 * breath, -2, 2 + breath, 0, 7); ctx.fill();
  } else {
    wing(-2, -20, "#5e2016", 0.6);
    // Tail: thick at the haunch, a barbed tip that sways.
    const sway = flying ? 4 * Math.sin(now / 300) : 7, tx = -44, ty = -8 + sway;
    ctx.fillStyle = gold; ctx.beginPath(); ctx.moveTo(-12, -19); ctx.quadraticCurveTo(-30, -26, tx, ty); ctx.quadraticCurveTo(-28, -14, -12, -8); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = dark; ctx.beginPath(); ctx.moveTo(tx, ty); ctx.lineTo(tx - 7, ty - 5); ctx.lineTo(tx - 3, ty); ctx.lineTo(tx - 6, ty + 4); ctx.closePath(); ctx.fill();
    // Legs: tucked in flight, planted on the ground, thick-thighed and clawed.
    const leg = (lx, back) => {
      ctx.fillStyle = back ? dark : gold;
      if (flying) { if (back) { ctx.beginPath(); ctx.moveTo(lx, -10); ctx.lineTo(lx - 9, -5); ctx.lineTo(lx - 11, -7); ctx.lineTo(lx - 4, -13); ctx.closePath(); ctx.fill(); ctx.stroke(); } return; }
      ctx.beginPath(); ctx.moveTo(lx - 5, -13); ctx.quadraticCurveTo(lx + 6, -12, lx + 3, -5); ctx.lineTo(lx + 2, -1); ctx.lineTo(lx + 6, 0.5); ctx.lineTo(lx - 3, 0.5); ctx.lineTo(lx - 2, -6); ctx.closePath(); ctx.fill(); ctx.stroke();
    };
    leg(-7, true); leg(11, true);
    // Body, belly plates, a ridge of spines.
    ctx.fillStyle = gold; ctx.beginPath(); ctx.ellipse(0, -15, 18, 9, -0.06, 0, 7); ctx.fill(); ctx.stroke();
    ctx.fillStyle = belly; ctx.beginPath(); ctx.ellipse(2, -11, 13, 3.5, -0.06, 0, Math.PI); ctx.fill();
    ctx.strokeStyle = "rgba(110,74,20,.6)"; for (let i = 0; i < 4; i++) { ctx.beginPath(); ctx.moveTo(-6 + i * 5, -10.5); ctx.lineTo(-6 + i * 5, -8); ctx.stroke(); }
    ctx.strokeStyle = line;
    ctx.fillStyle = dark; for (let i = 0; i < 6; i++) { const sx = -14 + i * 5; ctx.beginPath(); ctx.moveTo(sx, -22.5 - Math.sin(i / 2) * 0.8); ctx.lineTo(sx + 2, -27.5); ctx.lineTo(sx + 4, -23); ctx.fill(); }
    leg(-10, false); leg(8, false);
    // Neck and head raised: a long jaw, swept horns, a frill, an eye of embers.
    ctx.fillStyle = gold; ctx.beginPath(); ctx.moveTo(10, -21); ctx.quadraticCurveTo(14, -40, 26, -42); ctx.lineTo(28, -35); ctx.quadraticCurveTo(21, -33, 19, -10); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = dark; for (let i = 0; i < 3; i++) { ctx.beginPath(); ctx.moveTo(12 + i * 3.5, -27 - i * 5); ctx.lineTo(8 + i * 4, -31 - i * 5); ctx.lineTo(13 + i * 4, -30 - i * 5); ctx.fill(); }
    ctx.fillStyle = gold; ctx.beginPath(); ctx.moveTo(22, -44); ctx.quadraticCurveTo(29, -46, 39, -40); ctx.lineTo(40, -37.5); ctx.lineTo(32, -36); ctx.lineTo(38, -34); ctx.lineTo(36, -32.5); ctx.lineTo(26, -33); ctx.quadraticCurveTo(21, -37, 22, -44); ctx.closePath(); ctx.fill(); ctx.stroke();
    ctx.fillStyle = "#fff6dc"; ctx.beginPath(); ctx.moveTo(33, -36.2); ctx.lineTo(34, -34.6); ctx.lineTo(35, -36); ctx.fill();
    ctx.strokeStyle = dark; ctx.lineWidth = 2.2; ctx.beginPath(); ctx.moveTo(24, -44); ctx.quadraticCurveTo(18, -49, 13, -50); ctx.moveTo(26.5, -45); ctx.quadraticCurveTo(22, -52, 18, -55); ctx.stroke();
    const glow = 0.7 + 0.3 * Math.sin(now / 350);
    ctx.fillStyle = `rgb(255,${120 + 70 * glow},40)`; ctx.beginPath(); ctx.ellipse(29.5, -40.5, 1.8, 1.1, -0.3, 0, 7); ctx.fill();
    ctx.strokeStyle = line; ctx.lineWidth = 1.2 / u;
    wing(4, -21, web, 0);
    // Over a home it will fall on, smoke curls from its jaws.
    if (s.circling !== undefined) for (let i = 0; i < 4; i++) {
      const t = (now / 1400 + i / 4) % 1;
      ctx.fillStyle = `rgba(90,80,70,${0.45 * (1 - t)})`; ctx.beginPath(); ctx.arc(41 + 10 * t, -38 - 8 * t, 1.5 + 3 * t, 0, 7); ctx.fill();
    }
  }
  ctx.restore();
  // Head for clicks and bubbles, feet for the name below.
  s.sx = x + face * (asleep ? 24 : 30) * u; s.sy = y - lift - (asleep ? 4 : 40) * u; s.feet = y;
  if (c.id === stage.card?.person || c.id === stage.follow) {
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 2.5;
    ctx.beginPath(); ctx.ellipse(x, y, 34 * u, 8 * u, 0, 0, 7); ctx.stroke();
  }
  if (!asleep) stage.lights.push({ x: s.sx, y: s.sy, r: 5 * u, col: [255, 160, 60], k: 0.5 });
}

// A name under a person, on their people's colour; skipped where it would cover another.
function nameTag(ctx, s, y, boxes) {
  const c = s.c, name = c.name.length > 18 ? c.name.split(" ")[0] : c.name;
  ctx.font = `${c.player ? "bold " : ""}11px Georgia, serif`;
  const w = ctx.measureText(name).width + 10, box = [s.sx - w / 2, y - 7, w, 14];
  if (boxes.some((b) => b[0] < box[0] + box[2] && box[0] < b[0] + b[2] && b[1] < box[1] + box[3] && box[1] < b[1] + b[3])) return;
  boxes.push(box);
  stage.tags.push([...box, c.id]);
  ctx.fillStyle = "rgba(30,22,12,.82)";
  ctx.beginPath(); ctx.roundRect(...box, 7); ctx.fill();
  ctx.fillStyle = factionColor[c.faction] || "#ccc";
  ctx.beginPath(); ctx.roundRect(box[0], box[1], 4, 14, [7, 0, 0, 7]); ctx.fill();
  ctx.fillStyle = "#f0e2be"; ctx.fillText(name, s.sx + 1, y + 0.5);
}

function outlined(ctx, text, x, y) {
  ctx.lineWidth = 3; ctx.strokeStyle = "rgba(240,226,190,.85)"; ctx.fillStyle = "#2a1c0f";
  ctx.strokeText(text, x, y); ctx.fillText(text, x, y);
}

function portraitImage(id) {
  const key = id + portraits[id];
  if (!stage.images[key]) { stage.images[key] = new Image(); stage.images[key].src = `${BASE}api/portraits/${encodeURIComponent(id)}?v=${portraits[id]}`; }
  return stage.images[key];
}

// A speech bubble over the speaker; one that would cover an earlier one rises above it.
function bubble(ctx, x, y, text, W, taken, to) {
  ctx.font = "12px Georgia, serif"; ctx.textAlign = "left";
  const words = text.split(" "), lines = to ? ["→ " + to] : [];
  let line = "";
  for (const w of words) { if (ctx.measureText(line + " " + w).width > 250 && line) { lines.push(line); line = w; } else line = line ? line + " " + w : w; }
  lines.push(line);
  // A long speech shows its first lines; the place's talk keeps it whole.
  if (lines.length > 8) { lines.length = 8; lines[7] += " …"; }
  const w = Math.max(...lines.map((l) => ctx.measureText(l).width)) + 14, h = lines.length * 15 + 8;
  let bx = Math.min(W - w - 4, Math.max(4, x - w / 2));
  let by = y - h - 8;
  // Not under the panels that lie over the map: it steps out beside one, where there is room.
  for (const [cx0, cy0, cx1, cy1] of stage.cover || []) {
    if (bx < cx1 && cx0 < bx + w && by < cy1 && cy0 < by + h) bx = cx1 + w <= W - 4 ? cx1 : cx0 - w >= 4 ? cx0 - w : bx;
  }
  for (let tries = 0; tries < 6; tries++) {
    const hit = taken.find(([tx, ty, tw, th]) => bx < tx + tw && tx < bx + w && by < ty + th && ty < by + h);
    if (!hit) break;
    by = hit[1] - h - 6;
  }
  by = Math.max(44, by);
  taken.push([bx, by, w, h]);
  ctx.fillStyle = "rgba(252,246,228,.96)"; ctx.strokeStyle = "#3c2a19"; ctx.lineWidth = 1;
  const tx = Math.min(bx + w - 10, Math.max(bx + 10, x));
  ctx.beginPath(); ctx.moveTo(tx - 4, by + h - 1); ctx.lineTo(x, y + 2); ctx.lineTo(tx + 4, by + h - 1); ctx.fill(); ctx.stroke();
  ctx.beginPath(); ctx.roundRect(bx, by, w, h, 7); ctx.fill(); ctx.stroke();
  ctx.fillStyle = "#2a1c0f";
  lines.forEach((l, i) => { ctx.fillStyle = to && !i ? "#7a6448" : "#2a1c0f"; ctx.fillText(l, bx + 7, by + 12 + i * 15); });
  ctx.textAlign = "center";
}

function enterPlace(pid) {
  // While a wagon's route is picked (realm.js), a place clicked is its next stop.
  if (window.realmPick?.(pid)) return;
  hideHint();
  const pl = stage.places?.find((p) => p.pid === pid);
  if (pl) { const [wx, wy] = stage.toWorld(pl.x, pl.y); stage.back = { ...stage.aim }; Object.assign(stage.aim, { x: wx, y: wy, s: 5 }); }
  stage.scene = stage.shown = pid;
  $("#legend-open").hidden = true; $("#legend").hidden = true;
  stage.near = {};
  stage.pan = { x: 0, y: 0 };
  Object.assign(stage, { zoom: 1, yaw: 0, turn: 0 });
  stage.hover = null;
}
function leavePlace() {
  if (!stage.scene) return;
  stage.follow = null;
  stage.scene = null;
  $("#legend-open").hidden = false;
  Object.assign(stage.aim, stage.back || homeView($("#stage").clientWidth, $("#stage").clientHeight));
  stage.hover = null;
}

// Click a place to step in, a person to open them; drag to pan, wheel to zoom,
// double-click (or Esc, or the wheel back out of a place) for the whole valley.
{
  const cv = $("#stage");
  const at = (e) => { const r = cv.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  // How far a point is from a person: from the line between their head and feet, so the whole figure is theirs.
  const reach = (s, x, y) => {
    const fy = s.feet ?? s.sy, t = fy > s.sy ? Math.min(1, Math.max(0, (y - s.sy) / (fy - s.sy))) : 0;
    return Math.hypot(s.sx - x, s.sy + t * (fy - s.sy) - y);
  };
  const who = (x, y) => {
    // A name tag counts as its person.
    const tag = stage.tags?.find(([tx, ty, tw, th]) => x >= tx - 2 && x <= tx + tw + 2 && y >= ty - 2 && y <= ty + th + 2);
    if (tag) return tag[4];
    const store = Object.entries(stage.scene ? stage.near : stage.actors), r = stage.scene ? 24 : 18;
    const best = (list, r) => list.map(([id, s]) => [id, reach(s, x, y)]).filter(([, d]) => d < r).sort((a, b) => a[1] - b[1])[0]?.[0];
    return best(store.filter(([, s]) => s.c), r) || best(store.filter(([, s]) => s.m), r * 0.6);
  };
  // A panel's fold button.
  const foldAt = (x, y) => stage.panelBtns?.find(([bx, by, bw, bh]) => x >= bx && x <= bx + bw && y >= by && y <= by + bh)?.[4];
  // An arm of a signpost leads to the place it names.
  const signAt = (x, y) => stage.scene && stage.signsOnScreen?.find(([, sx, sy, sw, sh]) => x >= sx && x <= sx + sw && y >= sy && y <= sy + sh)?.[0];
  // A pin of the last day's deeds opens its place's card, with what happened there.
  const markAt = (x, y) => !stage.scene && stage.markBoxes?.find(([bx, by, bw, bh]) => x >= bx && x <= bx + bw && y >= by && y <= by + bh)?.[4];
  // A people's home is easy to hit, the more so the nearer one is; a small place between homes takes a truer aim
  // (the user, Nov 10 2026), and the nearest of them wins.
  const placeAt = (x, y) => {
    if (stage.scene) return null;
    let best = null, near = 1e9;
    for (const p of stage.places || []) {
      const d = Math.hypot(p.x - x, p.y - y), r = homeOf(p.pid) ? 30 + 9 * stage.cam.s : p.p.buildings.length ? 15 : 10;
      if (d < r && d / r < near) { near = d / r; best = p; }
    }
    return best;
  };
  // A place's name opens it even when people crowd its middle.
  const nameAt = (x, y) => !stage.scene && (window.map3d?.on ? map3d.nameAt(x, y) : stage.placeNames?.find(([, bx, by, bw, bh]) => x > bx && x < bx + bw && y > by && y < by + bh)?.[0]);
  // A building and its plaque; those working or sleeping there stand below it.
  const lotAt = (x, y) => stage.scene && stage.lotsOnScreen?.find(([, lx, ly, f]) => Math.abs(lx - x) < 46 * f && y > ly - 64 * f && y < ly + 25 * f)?.[0];
  // Two fingers pinch the valley nearer or farther.
  const touches = new Map();
  let pinch = 0;
  cv.addEventListener("pointerdown", (e) => {
    touches.set(e.pointerId, at(e));
    stage.drag = touches.size > 1 ? null : { p: at(e), moved: false, aim: { ...stage.aim } };
    cv.setPointerCapture(e.pointerId);
  });
  cv.addEventListener("pointercancel", (e) => touches.delete(e.pointerId));
  cv.addEventListener("pointermove", (e) => {
    const [x, y] = at(e);
    if (touches.has(e.pointerId)) touches.set(e.pointerId, [x, y]);
    if (touches.size === 2 && (!stage.scene || relief())) {
      const [a, b] = [...touches.values()], d = Math.hypot(a[0] - b[0], a[1] - b[1]);
      // In a place two fingers bring one nearer, and out of it from the farthest; on the valley, into the land under them from the nearest.
      if (pinch && stage.scene) { if (d < pinch * 0.98 && stage.zoom <= 1) { leavePlace(); pinch = 0; touches.clear(); return; } stage.zoom = Math.min(3, Math.max(1, stage.zoom * (d / pinch))); }
      else if (pinch && d > pinch && zoomInto((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)) { pinch = 0; touches.clear(); return; }
      else if (pinch) stage.aim.s = Math.min(6, Math.max(farthest(), stage.aim.s * (d / pinch)));
      pinch = d;
      return;
    }
    if (stage.drag && stage.scene) {
      const [dx, dy] = [x - stage.drag.p[0], y - stage.drag.p[1]];
      if (Math.hypot(dx, dy) > 4) stage.drag.moved = true;
      if (stage.drag.moved) {
        const f = sceneFit(cv.clientWidth, cv.clientHeight) * (relief() ? stage.zoom : 1), c = Math.cos(stage.turn), n = Math.sin(stage.turn);
        stage.drag.pan ||= { ...stage.pan, yaw: stage.yaw };
        // With shift held a drag turns the place; else it moves one along the ground as it now lies.
        if (e.shiftKey && relief()) stage.yaw = stage.drag.pan.yaw - dx * 0.006;
        else { stage.pan.x = stage.drag.pan.x - (dx * c + dy * n / 0.65) / f; stage.pan.y = stage.drag.pan.y - (dy * c - dx * n * 0.65) / f; }
      }
    }
    if (stage.drag && !stage.scene) {
      const [dx, dy] = [x - stage.drag.p[0], y - stage.drag.p[1]];
      if (Math.hypot(dx, dy) > 4) stage.drag.moved = true;
      if (stage.drag.moved) {
        const [fx, fy] = stage.pxPer;
        stage.aim.x = stage.cam.x = stage.drag.aim.x - dx / fx; stage.aim.y = stage.cam.y = stage.drag.aim.y - dy / fy;
      }
    }
    const named = nameAt(x, y);
    stage.hoverMark = markAt(x, y);
    const cb = !stage.scene && stage.caravanBox;
    stage.hoverCaravan = cb && x >= cb[0] && x <= cb[0] + cb[2] && y >= cb[1] && y <= cb[1] + cb[3];
    stage.hover = named || stage.hoverMark || lotAt(x, y) ? null : who(x, y);
    stage.hoverPlace = named || placeAt(x, y)?.pid;
    // The relief map lights the land under the pointer, and names a wagon.
    if (window.map3d?.on && !stage.scene) map3d.hover(...(stage.hover || stage.hoverPlace || stage.hoverMark || stage.hoverCaravan ? [-1e4, -1e4] : [x, y]));
    const b = stage.backBox;
    const t = stage.titleBox, onTitle = stage.scene && t && x > t[0] && x < t[0] + t[2] && y < t[1] + t[3];
    cv.style.cursor = stage.hover || stage.hoverPlace || stage.hoverMark || stage.hoverCaravan || signAt(x, y) || foldAt(x, y) || lotAt(x, y) || onTitle || (stage.scene && b && x < b[0] + b[2] && y < b[1] + b[3]) ? "pointer" : stage.scene ? "default" : "grab";
  });
  // The pointer gone onto a panel over the map forgets what it was over (the user, Nov 22 2026: a place's
  // name stayed over the side menu till the pointer came back to the map).
  cv.addEventListener("pointerleave", () => {
    stage.hover = stage.hoverPlace = stage.hoverMark = stage.hoverCaravan = null;
    if (window.map3d?.on) map3d.hover(-1e4, -1e4);
  });
  cv.addEventListener("pointerup", (e) => {
    touches.delete(e.pointerId);
    if (touches.size < 2) pinch = 0;
    const d = stage.drag; stage.drag = null;
    if (!d || d.moved || !state) return;
    const [x, y] = at(e);
    const b = stage.backBox;
    if (stage.scene && b && x < b[0] + b[2] && y < b[1] + b[3]) return leavePlace();
    const t = stage.titleBox;
    if (stage.scene && t && x > t[0] && x < t[0] + t[2] && y < t[1] + t[3]) return cardOpen({ place: stage.scene });
    const fold = foldAt(x, y);
    if (fold) { stage.folded[fold] = !stage.folded[fold]; try { localStorage.setItem("hollowmark-panels", JSON.stringify(stage.folded)); } catch {} return; }
    const mark = markAt(x, y);
    if (mark) return cardOpen({ place: mark });
    const sign = signAt(x, y);
    if (sign) { leavePlace(); return setTimeout(() => enterPlace(sign), 400); }
    const named = nameAt(x, y);
    if (named) return enterPlace(named);
    const lot = lotAt(x, y);
    if (lot) return cardOpen({ building: lot });
    const id = who(x, y);
    const hit = id && (stage.scene ? stage.near : stage.actors)[id];
    if (hit?.c) return cardOpen({ person: id });
    // A creature (a beast, the dead, a sellsword) opens its own card.
    if (hit?.m?.herd) return infoOpen("item", hit.m.kind, { x: e.clientX, y: e.clientY });
    if (hit?.m) return cardOpen({ creature: hit.m.id });
    const crowd = !stage.scene && stage.crowdBoxes?.find(([bx, by, bw, bh]) => x >= bx && x <= bx + bw && y >= by && y <= by + bh);
    if (crowd) return enterPlace(crowd[4]);
    const pl = placeAt(x, y);
    if (pl) enterPlace(pl.pid);
    // On the relief map a click on open land chooses it (its card, with its market), or a wagon.
    else if (window.map3d?.on && !stage.scene) map3d.pick(x, y);
  });
  cv.addEventListener("dblclick", (e) => { const land = !stage.scene && window.map3d?.on && map3d.land(...at(e)); if (land) enterPlace(land); else if (stage.scene) leavePlace(); else Object.assign(stage.aim, homeView(cv.clientWidth, cv.clientHeight)); });
  document.addEventListener("keydown", (e) => {
    if (document.querySelector(".tab.open") || e.target.matches("input, textarea, select")) return;
    const mine = myIds.filter((id) => state?.characters[id]?.alive);
    if (/^[1-9]$/.test(e.key) && mine[+e.key - 1]) { followPerson(mine[+e.key - 1]); drawMine_(); return; }
    if (e.key === " " && stage.follow) { e.preventDefault(); stage.follow = null; cardRefresh(true); drawMine_(); return; }
    if (e.key === "/") { e.preventDefault(); $("#stage-find").focus(); return; }
    // P: painted buildings or drawn ones.
    if (e.key === "p" || e.key === "P") { art.off = !art.off; try { localStorage.setItem("hollowmark-art", art.off ? "off" : "on"); } catch {} return; }
    // Q and E turn a place on the relief map.
    if (stage.scene && relief() && /^[qe]$/i.test(e.key)) { stage.yaw += (e.key.toLowerCase() === "q" ? 1 : -1) * Math.PI / 8; return; }
    if (e.key !== "Escape") return;
    if (stage.card) cardClose(); else leavePlace();
  });
  // Nearer than the valley's nearest is into the place whose land lies there (the user, Nov 10 2026: let one zoom in).
  // The relief draws back far enough to see the whole valley and the sea about it (the user, Nov 17 2026: zoom out further).
  const farthest = () => (relief() ? 0.5 : 1);
  const zoomInto = (x, y) => { const land = relief() && stage.cam.s > 5.7 && map3d.land(x, y); if (land) enterPlace(land); return !!land; };
  cv.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (stage.scene && relief() && (e.deltaY < 0 || stage.zoom > 1)) { stage.zoom = Math.min(3, Math.max(1, stage.zoom * Math.exp(-e.deltaY * 0.0015))); return; }
    if (stage.scene) { if (e.deltaY > 0) leavePlace(); return; }
    const [x, y] = at(e);
    if (e.deltaY < 0 && zoomInto(x, y)) return;
    const [wx, wy] = stage.toWorld(x, y);
    const s = Math.min(6, Math.max(farthest(), stage.aim.s * Math.exp(-e.deltaY * 0.0015)));
    // Keep the point under the pointer where it is.
    const r = stage.cam.s / s;
    Object.assign(stage.aim, { s, x: wx - (wx - stage.cam.x) * r, y: wy - (wy - stage.cam.y) * r });
  }, { passive: false });
}

// The map's key: what the pins, lines and signs mean, and the kinds of place in this valley.
const MARK_MEANS = { "⚔️": "people fought", "🔥": "a raid", "☠️": "a death", "🫳": "a theft", "⛓️": "an arrest", "🧪": "a poisoning", "🏗️": "a building finished", "🍖": "a feast", "🤝": "an oath sworn", "🏳️": "someone changed sides", "🏚️": "a building fell to ruin", "⚡": "a world event", "📜": "war or peace voted" };
$("#legend-open").addEventListener("click", () => {
  const l = $("#legend");
  l.hidden = !l.hidden;
  if (l.hidden) return;
  const kinds = {};
  for (const p of Object.values(state.places)) if (!p.buildings.length) kinds[placeIcon(p.kind)] = [...(kinds[placeIcon(p.kind)] || []), p.kind];
  l.innerHTML = `<b>Pins</b> <span class="muted">what happened in the last session; hover or click one</span>
    <div class="grid">${Object.entries(MARK_MEANS).map(([i, t]) => `<span>${i}</span><span>${t}</span>`).join("")}</div>
    <b>Lines</b><div class="grid"><span>┄</span><span>someone on the road, to where they are bound</span><span>➔</span><span>a people's band on the march; bold, a raid on another people's home</span><span style="color:#b0413e">▬</span><span>a people's border; its land faintly in its colour</span><span>━</span><span>a road; bolder the more it is walked</span></div>
    <b>Places</b><div class="grid">${Object.entries(kinds).map(([i, ks]) => `<span>${i}</span><span>${[...new Set(ks)].join(", ")}</span>`).join("")}<span>🏠</span><span>houses: a settlement; a people's home is named with its sign</span><span>🐪</span><span>the caravan, at a stop or on the road to the next; hover it</span><span>⛵</span><span>its boats at the cove while it is in the valley</span></div>`;
});

// A touch on the key puts it away (a phone opens it from a list, with no button beside it).
$("#legend").addEventListener("click", () => ($("#legend").hidden = true));

for (const ev of ["pointermove", "pointerdown", "wheel", "keydown", "touchmove"]) addEventListener(ev, () => (stage.touched = performance.now()), { passive: true, capture: true });
