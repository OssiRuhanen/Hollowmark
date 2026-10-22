// The map: the valley drawn live on a canvas. People walk the roads between
// polls, speak in bubbles and fight in bursts, from the same state and log the
// map reads. Click a place to step into it: its buildings stand round a square
// and its people work by the building their task needs. Positions inside a
// place are only for show. Uses app.js's and terrain.js's globals.

const stage = {
  on: false, last: 0, seen: -1, pollAt: 0, pollTick: 0, rate: 0,
  cam: { x: 500, y: 320, s: 1 }, aim: { x: 500, y: 320, s: 1 }, back: null,
  actors: {}, near: {}, fx: [], queue: [], images: {}, hover: null, drag: null,
  // The place stepped into (null on the valley), the one still drawn while fading out, and how far in.
  scene: null, shown: null, fade: 0, layout: null, cache: null,
  // The open card ({ person } or { building }), and whom the camera follows.
  card: null, follow: null, cardTab: "now",
  // Conversations playing (one line at a time each), and what was said lately in each place.
  talks: {}, heard: {},
};
const VERB_ICONS = {
  gather: "🧺", craft: "🔨", build: "🪚", work: "🪚", supply: "🪵", repair: "🔧", rest: "💤", talk: "💬", perform: "🎭", stall: "🪙",
  sell: "🪙", buy: "🪙", offer: "📜", give: "🎁", order: "🧾", steal: "🫳", backstab: "🗡️", attack: "⚔️", raid: "⚔️", tend: "🌿",
  explore: "🧭", investigate: "🔎", stash: "📦", deposit: "📦", withdraw: "📤", pickup: "🫴", command: "📯", tame: "🦴", dice: "🎲",
  post: "📌", invent: "💡", poison: "🧪", propose: "📨",
};
const BEAST_ICONS = {
  skeleton: "💀", bone_knight: "💀", wight: "👻", unburied: "🧟", drowned: "🧟", ashen: "👻", wolf: "🐺", boar: "🐗", deer: "🦌",
  hare: "🐇", aurochs: "🐂", honey_bear: "🐻", bear: "🐻", drake: "🐉", troll: "👹", weir_troll: "👹", orc: "👹", plague_rats: "🐀",
  rat_king: "🐀", conger: "🐍", bandit: "🥷", highwayman: "🥷", hound: "🐕",
};
// A building's sign on its roof; one Logos adds later shows a plain house.
const BUILDING_ICONS = {
  storehouse: "📦", ossuary: "🦴", well: "🪣", house: "🏠", oven: "🍞", hearth: "🔥", coppice: "🌳", watchtower: "🗼", cart_shed: "🛒",
  apiary: "🐝", farm: "🌾", forge: "⚒️", stone_pit: "🪨", inn: "🍺", bone_shrine: "💀", charnel_pit: "⚱️", crypt: "⚰️", tannery: "🥾",
  mill: "🥣", hideout: "🕳️", infirmary: "🩹", loom: "🧵", sawpit: "🪚", flax_field: "🌿", war_shrine: "⚔️", quarter: "🏘️",
  still: "🧪", lookout: "👁️", keep: "🏰", stable: "🐎", den: "🐺", gaol: "⛓️", market: "🏪", chandlery: "🕯️", kiln: "🏺", smokehouse: "🍖",
};
// Walls ring the square instead of standing on a lot: [colour, width, dash].
const WALLS = { stone_wall: ["#6e6a62", 7, []], palisade: ["#6b4a2a", 5, [6, 3]], ditch: ["#3c2a19", 3, [2, 4]] };
// Beasts that walk on two legs are drawn as figures, the dead among them pale.
const UPRIGHT = new Set(["skeleton", "bone_knight", "wight", "unburied", "drowned", "ashen", "wraith", "orc", "troll", "weir_troll", "bandit", "highwayman", "sellsword", "oathsworn", "moneyer", "collier", "brazen_warden", "colossus"]);
const RISEN = new Set(["skeleton", "bone_knight", "wight", "unburied", "drowned", "ashen", "wraith", "colossus"]);
const WORKING = new Set(["craft", "build", "work", "repair", "gather", "supply", "upgrade", "demolish", "tend", "perform"]);
const FIGHTS = new Set(["combat", "raid", "beasts", "steal", "poison"]);
const POPS = new Set(["crafted", "gathered", "built", "trade", "give", "market", "invent", "discovered", "feast", "perform", "rite", "raised", "debt_paid", "deposit", "withdraw"]);
const SQUARE = { x: 500, y: 330 };

function stageSync() {
  if (!state) return;
  const now = performance.now();
  // Ticks per millisecond, so walkers keep going between polls.
  if (stage.pollAt && state.tick > stage.pollTick) stage.rate = (state.tick - stage.pollTick) / (now - stage.pollAt);
  if (state.tick !== stage.pollTick) { stage.pollAt = now; stage.pollTick = state.tick; }
  // New lines from the log play out over the time until the next poll.
  if (stage.seen < 0) stage.seen = eventTotal;
  // Back on the tab after a while, only the latest of what was missed plays.
  const fresh = events.slice(Math.max(0, events.length - Math.min(120, eventTotal - stage.seen)));
  stage.seen = eventTotal;
  const span = (BASE ? 15000 : 4000) * 0.9;
  fresh.forEach((e, i) => stage.queue.push([now + (span * i) / fresh.length, e]));
  if (!stage.on) { stage.on = true; stage.last = now; requestAnimationFrame(stageFrame); }
  drawMine_();
  // Buildings and recipes come from the content the wiki reads.
  stage.loading ||= wiki ? Promise.resolve() : loadWiki();
  cardRefresh();
}

// A number in [0, 1) from a string; the last mixing keeps "a1" and "a2" apart (trees stood in lines without it).
const hashOf = (s) => {
  let h = 7;
  for (const ch of String(s)) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b); h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
};
const stageTick = (now) => state.tick + Math.min(2, stage.rate * (now - stage.pollAt));
const progress = (a, tick) => Math.min(1, Math.max(0, (tick - a.started) / Math.max(1, a.ends - a.started)));

// ---------- the valley ----------

// Where each person and beast stands now, in the map's 1000x640 coordinates plus a screen offset.
function valleyTargets(proj, now) {
  const tick = stageTick(now);
  const out = {};
  const ring = Math.min(120, 30 + 24 * (stage.cam.s - 1));
  const at = {};
  for (const c of Object.values(state.characters)) {
    if (!c.alive) continue;
    const a = c.activity;
    if (a?.action?.verb === "move" && state.places[a.action.to]) {
      const [x, y] = proj(state.places[c.place].x, state.places[c.place].y);
      const [tx, ty] = proj(state.places[a.action.to].x, state.places[a.action.to].y);
      const f = progress(a, tick);
      out[c.id] = { x: x + (tx - x) * f, y: y + (ty - y) * f, ox: (hashOf(c.id) - 0.5) * 16, oy: (hashOf(c.id + "y") - 0.5) * 16, c };
    } else (at[c.place] ||= []).push(c);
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
  for (const m of state.creatures) (beasts[m.place] ||= []).push(m);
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
    s.c = t.c; s.m = t.m; s.inside = t.inside;
  }
}

// The valley's land, drawn at three times the map's size so it stays sharp when near.
function landHi(proj) {
  const ids = known().map(([id]) => id);
  const places = known().map(([, p]) => { const [x, y] = proj(p.x, p.y); return { x, y, kind: p.kind }; });
  const roads = state.routes.map(([a, b]) => [ids.indexOf(a), ids.indexOf(b)]).filter(([a, b]) => a >= 0 && b >= 0);
  const key = JSON.stringify([places, roads]);
  if (stage.landKey !== key) {
    stage.land ||= document.createElement("canvas");
    stage.land.width = 3000; stage.land.height = 1920;
    drawTerrain(stage.land, places, roads, state.name);
    stage.landKey = key;
  }
  return stage.land;
}

// The valley: land, settlements, people and beasts. Returns what is drawn over the light (names, bubbles).
function drawValley(ctx, W, H, now, dt, season) {
  const fit = Math.min(W / 1000, H / 640), cam = stage.cam;
  const toScreen = (wx, wy) => [(wx - cam.x) * cam.s * fit + W / 2, (wy - cam.y) * cam.s * fit + H / 2];
  stage.toWorld = (sx, sy) => [(sx - W / 2) / (cam.s * fit) + cam.x, (sy - H / 2) / (cam.s * fit) + cam.y];
  const proj = projector();
  ctx.fillStyle = "#a8946c";
  ctx.fillRect(0, 0, W, H);
  const [lx, ly] = toScreen(0, 0), lw = 1000 * cam.s * fit, lh = 640 * cam.s * fit;
  stage.valleyView = { ox: lx, oy: ly, k: cam.s * fit };
  ctx.drawImage(landHi(proj), lx, ly, lw, lh);
  // Snow lies over winter, a russet over autumn.
  if (season === 3) { ctx.fillStyle = "rgba(242,246,252,.3)"; ctx.fillRect(lx, ly, lw, lh); }
  if (season === 2) { ctx.fillStyle = "rgba(190,110,40,.07)"; ctx.fillRect(lx, ly, lw, lh); }

  const places = known().map(([pid, p]) => { const [wx, wy] = proj(p.x, p.y); const [x, y] = toScreen(wx, wy); return { pid, p, x, y }; });
  stage.places = places;
  for (const { p, x, y } of places) {
    const set = settlement(ctx, x, y, p, cam.s, now);
    if (!set) { ctx.font = `${Math.round(18 + 4 * Math.min(2, cam.s - 1))}px serif`; ctx.fillText(PLACE_ICONS[p.kind] || "◆", x, y); continue; }
    for (const [hx, hy] of set.spots) stage.lights.push({ x: hx, y: hy - 3 * set.s, r: 12 * set.s, col: set.dead ? [170, 255, 210] : [255, 196, 110], k: 0.8 });
  }

  ease(stage.actors, valleyTargets(proj, now), dt);
  // Beasts under people, and only once the map comes closer; near enough, people are figures.
  const near = cam.s > 2.6, people = [];
  for (const s of Object.values(stage.actors)) {
    let [x, y] = toScreen(s.x, s.y);
    x += s.ox; y += s.oy;
    if (s.walking && !near) y -= Math.abs(Math.sin(s.step)) * 3;
    if (s.shake && now - s.shake < 1500) x += Math.sin(now / 25) * 3;
    s.sx = x; s.sy = y;
    if (!s.m) { people.push(s); continue; }
    if (cam.s < 1.5) { s.sx = -99; continue; }
    if (cam.s > 2.2) { ctx.font = "14px serif"; ctx.fillText(BEAST_ICONS[s.m.kind] || "🐾", x, y); }
    else { ctx.beginPath(); ctx.arc(x, y, 3.5, 0, 7); ctx.fillStyle = s.m.faction ? (factionColor[s.m.faction] || "#ddd") : "#5a4632"; ctx.fill(); }
  }
  // Players last, so their faces are on top where many crowd.
  people.sort((a, b) => a.c.player - b.c.player || a.sy - b.sy);
  for (const s of people) if (near) person(ctx, s, s.sx, s.sy + 14, now, 1.1); else { s.feet = undefined; token(ctx, s, now, 12); }
  return () => {
    const boxes = [];
    stage.placeNames = [];
    for (const { pid, p, x, y } of places) {
      if (cam.s > 1.6 || homeOf(pid) || stage.hoverPlace === pid) {
        ctx.font = "bold 13px Georgia, serif";
        outlined(ctx, p.name, x, y + 22);
        const w = ctx.measureText(p.name).width + 8;
        boxes.push([x - w / 2, y + 14, w, 16]);
        stage.placeNames.push([pid, x - w / 2, y + 14, w, 16]);
      }
    }
    for (const s of [...people].reverse()) nameTag(ctx, s, near ? s.feet + 9 : s.sy + 21, boxes);
    fxLayer(ctx, W, now, (f) => {
      if (f.place) { const p = state.places[f.place]; return p && toScreen(...proj(p.x, p.y)); }
      const s = stage.actors[f.who];
      return s && [s.sx, s.sy];
    }, () => true, 4);
  };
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
  for (const b of p.buildings) if (b.owner && homeIdOf(b.owner) === b.id) lots["home:" + b.owner] = { kind: "home:" + b.owner, base: b.kind, home: b.owner, n: 1, f: { [b.faction || ""]: 1 }, site: 0, progress: 0 };
  const add = (kind, b, site) => {
    if (WALLS[kind]) { if (!site && !walls.includes(kind)) walls.push(kind); return; }
    const l = (lots[kind] ||= { kind, n: 0, f: {}, site: 0, progress: 0 });
    if (site) { l.site++; l.progress = Math.max(l.progress, b.work_done / b.work_needed); } else l.n++;
    if (b.faction) l.f[b.faction] = (l.f[b.faction] || 0) + 1;
  };
  for (const b of p.buildings) if (!lots["home:" + b.owner] || homeIdOf(b.owner) !== b.id) add(b.kind, b, false);
  for (const s of p.sites) add(s.kind, s, true);
  const proj = projector();
  const [px, py] = proj(p.x, p.y);
  const roads = state.routes.filter((r) => r.includes(pid)).map(([a, b]) => (a === pid ? b : a))
    .filter((o) => state.places[o] && !state.places[o].hidden)
    .map((o) => { const [ox, oy] = proj(state.places[o].x, state.places[o].y); return { to: o, ang: Math.atan2(oy - py, ox - px) }; });
  // Clear of every road leaving the square by a building's half width.
  const offRoad = (x, y) => roads.every((r) => {
    const along = Math.cos(r.ang) * (x - SQUARE.x) + Math.sin(r.ang) * (y - SQUARE.y);
    return along < 0 || Math.abs(Math.sin(r.ang) * (x - SQUARE.x) - Math.cos(r.ang) * (y - SQUARE.y)) > 38;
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
      // Not on a road, not in the water, and not overlapping a lot already laid (the rings run close at top and bottom).
      if (offRoad(x, y) && dry(x, y) && slots.every((o) => ((o.x - x) / 66) ** 2 + ((o.y - y) / 62) ** 2 > 1)) slots.push({ x, y });
    }
  });
  Object.values(lots).sort((a, b) => !!a.home - !!b.home || b.n + b.site - a.n - a.site || (a.kind < b.kind ? -1 : 1))
    .forEach((l, i) => {
      if (!slots[i]) return delete lots[l.kind];
      Object.assign(l, slots[i], { owner: Object.entries(l.f).sort((a, b) => b[1] - a[1])[0]?.[0] || "" });
    });
  return { pid, lots, roads, walls, water, dry };
}

// The still part of a place, drawn once into an offscreen canvas: ground, water, roads, the square,
// trees and stones, walls and buildings, nearest last. What lights up, smokes or waves is kept on L.
function paintScene(L, W, H, dpr, season) {
  const p = state.places[L.pid];
  const cv = document.createElement("canvas");
  cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr);
  const ctx = cv.getContext("2d");
  const f = Math.min(W / 1000, H / 640);
  ctx.setTransform(dpr * f, 0, 0, dpr * f, dpr * (W / 2 - 500 * f), dpr * (H / 2 - 320 * f));
  ctx.textAlign = "center"; ctx.textBaseline = "middle";
  const x0 = 500 - W / 2 / f - 10, y0 = 320 - H / 2 / f - 10, w = W / f + 20, h = H / f + 20;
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
  for (const rd of L.roads) {
    const to = { x: SQUARE.x + Math.cos(rd.ang) * 900, y: SQUARE.y + Math.sin(rd.ang) * 900 }, b = (hashOf(rd.to) - 0.5) * 160;
    paintRoad(ctx, SQUARE, to, { x: -Math.sin(rd.ang) * b, y: Math.cos(rd.ang) * b }, earth, season);
  }
  paintSquare(ctx, SQUARE.x, SQUARE.y, p.buildings.length >= 6, earth, season, L.pid);
  // Walls ring everything: a stone wall with its coping, a palisade of stakes, a ditch.
  for (const kind of L.walls) {
    const [rx, ry] = [470, 292];
    if (kind === "ditch") { ctx.strokeStyle = "rgba(60,44,28,.55)"; ctx.lineWidth = 7; ctx.beginPath(); ctx.ellipse(SQUARE.x, SQUARE.y, rx + 16, ry + 12, 0, 0, 7); ctx.stroke(); continue; }
    if (kind === "stone_wall") {
      ctx.strokeStyle = "#7a766c"; ctx.lineWidth = 9; ctx.beginPath(); ctx.ellipse(SQUARE.x, SQUARE.y, rx, ry, 0, 0, 7); ctx.stroke();
      ctx.strokeStyle = "#a8a296"; ctx.lineWidth = 3; ctx.beginPath(); ctx.ellipse(SQUARE.x, SQUARE.y - 4, rx, ry, 0, 0, 7); ctx.stroke();
      continue;
    }
    ctx.fillStyle = "#6b4a2a";
    for (let a = 0; a < 2 * Math.PI; a += 0.022) ctx.fillRect(SQUARE.x + Math.cos(a) * (rx - 8) - 1.5, SQUARE.y + Math.sin(a) * (ry - 6) - 12, 3, 12);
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
    if (L.roads.some((rd) => Math.abs(Math.sin(rd.ang) * (x - SQUARE.x) - Math.cos(rd.ang) * (y - SQUARE.y)) < 34 && Math.cos(rd.ang) * (x - SQUARE.x) + Math.sin(rd.ang) * (y - SQUARE.y) > 0)) continue;
    const h_ = hashOf(seed + "k" + i);
    things.push({ y, draw: () => prop(ctx, kinds[Math.floor(h_ * kinds.length)], x, y, 0.9 + h_ * 0.5, season, h_) });
    put++;
  }
  if (L.water) for (let i = 0; i < 24; i++) {
    const a = hashOf(seed + "r" + i) * 2 * Math.PI, x = L.water.x + Math.cos(a) * (L.water.rx + 10), y = L.water.y + Math.sin(a) * (L.water.ry + 8);
    things.push({ y, draw: () => reeds(ctx, x, y, 1) });
  }
  if (p.buildings.length >= 4) for (const a of [0.8, 2.35, 3.9, 5.45]) {
    const x = SQUARE.x + Math.cos(a) * 138, y = SQUARE.y + Math.sin(a) * 88;
    things.push({ y, draw: () => {
      shadow(ctx, x, y, 4, 1.5);
      ctx.strokeStyle = "#3a2c20"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 24); ctx.stroke();
      ctx.fillStyle = "#e8c070"; ctx.fillRect(x - 3, y - 30, 6, 6);
      L.lights.push({ x, y: y - 27, r: 50, col: [255, 190, 110], k: 1, flicker: true });
    } });
  }
  for (const l of lots) things.push({ y: l.y, draw: () => l.home ? drawHome(ctx, l, wiki?.buildings?.[l.base] || {}, L, season) : drawBuilding(ctx, l, wiki?.buildings?.[l.kind] || {}, L, season, l.progress) });
  things.sort((a, b) => a.y - b.y).forEach((t) => t.draw());
  // A sign where each road leaves the picture; one that would cover another steps in along its road.
  ctx.font = "11px Georgia, serif";
  const hx = W / 2 / f - 14, top = SQUARE.y - (320 - H / 2 / f + 54 / f), bottom = 320 + H / 2 / f - 14 / f - SQUARE.y;
  const signs = [];
  for (const rd of L.roads) {
    const name = state.places[rd.to].name, sw = ctx.measureText(name).width + 10;
    const c = Math.cos(rd.ang), sn = Math.sin(rd.ang);
    let t = Math.min((hx - sw / 2) / Math.abs(c || 1e-9), (sn < 0 ? top : bottom) / Math.abs(sn || 1e-9)), x, y;
    for (let tries = 0; tries < 10; tries++, t -= 22) {
      x = SQUARE.x + c * t; y = SQUARE.y + sn * t;
      if (!signs.some(([sx, sy, w2]) => Math.abs(sx - x) < (w2 + sw) / 2 + 4 && Math.abs(sy - y) < 20)) break;
    }
    signs.push([x, y, sw]);
    ctx.fillStyle = "rgba(107,74,42,.92)"; ctx.beginPath(); ctx.roundRect(x - sw / 2, y - 8, sw, 16, 3); ctx.fill();
    ctx.fillStyle = "#f0e2be"; ctx.fillText(name, x, y + 1);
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
      const ang = roadTo(out_ ? act.to : c.place), d = out_ ? 40 + f * 900 : 40 + (1 - f) * 1400;
      if (d < 700) out[c.id] = { x: SQUARE.x + Math.cos(ang) * d, y: SQUARE.y + Math.sin(ang) * d, ox: (hashOf(c.id) - 0.5) * 20, c, walking: true };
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
  return out;
}

// A place: its painted ground and buildings, what moves on them, and its people.
// Returns what is drawn over the light (names, bubbles, the bar along the top, what happened here).
function drawScene(ctx, W, H, now, dt, season) {
  const pid = stage.shown, p = state.places[pid];
  if (!p) { stage.shown = stage.scene = null; return null; }
  const dpr = window.devicePixelRatio || 1;
  const key = JSON.stringify([pid, p.buildings.map((b) => [b.kind, b.faction, b.owner]), p.sites.map((s) => [s.kind, Math.round(10 * s.work_done / s.work_needed)]), W, H, dpr, season, Object.keys(factionColor).length, !!wiki]);
  if (stage.cache?.key !== key) { stage.layout = layoutOf(pid); stage.cache = { key, cv: paintScene(stage.layout, W, H, dpr, season) }; }
  const L = stage.layout;
  ctx.drawImage(stage.cache.cv, 0, 0, W, H);
  const f = Math.min(W / 1000, H / 640);
  const toScreen = (x, y) => [(x - 500) * f + W / 2, (y - 320) * f + H / 2];
  stage.lotsOnScreen = Object.values(L.lots).map((l) => [l.kind, ...toScreen(l.x, l.y), f]);
  // Water glints; flags wave; bees go round their hives.
  if (L.water) {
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
    const [sx, sy] = toScreen(sl.x, sl.y), a0 = now / 1600;
    ctx.strokeStyle = "#4a3420"; ctx.lineWidth = 2 * f; ctx.fillStyle = "rgba(236,226,200,.92)";
    for (let i = 0; i < 4; i++) {
      const a = a0 + (i * Math.PI) / 2, c = Math.cos(a), n = Math.sin(a), r = sl.r * f;
      ctx.beginPath(); ctx.moveTo(sx, sy); ctx.lineTo(sx + c * r, sy + n * r); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(sx + c * r * 0.25, sy + n * r * 0.25); ctx.lineTo(sx + c * r, sy + n * r);
      ctx.lineTo(sx + c * r - n * 7 * f, sy + n * r + c * 7 * f); ctx.lineTo(sx + c * r * 0.25 - n * 7 * f, sy + n * r * 0.25 + c * 7 * f); ctx.fill();
    }
    ctx.fillStyle = "#3a2a1a"; ctx.beginPath(); ctx.arc(sx, sy, 2.5 * f, 0, 7); ctx.fill();
  }
  for (const fl of L.flags) { const [x, y] = toScreen(fl.x, fl.y); drawFlag(ctx, x, y, fl.col, now + fl.x * 37, f); }
  for (const b of L.bees) {
    const [bx, by] = toScreen(b.x, b.y);
    ctx.fillStyle = "#3a2a10";
    for (let i = 0; i < 6; i++) { const t = now / 500 + i * 1.7; ctx.fillRect(bx + Math.cos(t) * 22 * f + Math.sin(t * 2.3) * 5, by + Math.sin(t * 1.3) * 10 * f, 1.6, 1.6); }
  }
  for (const l of L.lights) { const [x, y] = toScreen(l.x, l.y); stage.lights.push({ x, y, r: l.r * f, col: l.col, k: l.flicker ? 0.75 + 0.25 * Math.sin(now / 90 + l.x) : l.k }); }
  for (const s of L.smoke) { const [x, y] = toScreen(s.x, s.y); stage.smoke.push({ x, y, k: s.k, scale: s.scale * f }); }
  // The open building glows.
  const open = stage.card?.building && L.lots[stage.card.building];
  if (open) {
    const [x, y] = toScreen(open.x, open.y);
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 3;
    ctx.beginPath(); ctx.ellipse(x, y - 2, 48 * f, 16 * f, 0, 0, 7); ctx.stroke();
  }

  ease(stage.near, sceneTargets(L, now), dt);
  const all = [];
  for (const s of Object.values(stage.near)) {
    let [x, y] = toScreen(s.x + s.ox, s.y);
    if (s.shake && now - s.shake < 1500) x += Math.sin(now / 25) * 4;
    s.fx = x; s.fy = y;
    all.push(s);
  }
  all.sort((a, b) => a.fy - b.fy);
  const fs = 1.3 * f;
  for (const s of all) {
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
    if (s.c) { person(ctx, s, s.fx, s.fy, now, fs); continue; }
    const m = s.m, col = m.faction ? hexRgb(factionColor[m.faction]) || [150, 150, 150] : [96, 84, 70];
    if (UPRIGHT.has(m.kind)) {
      const big = /troll|colossus/.test(m.kind) ? 1.5 : 1;
      figure(ctx, s.fx, s.fy, { s: fs * 0.9 * big, col: RISEN.has(m.kind) ? [120, 116, 110] : col, dead: RISEN.has(m.kind), walk: s.walking ? s.step : null, seed: "m" + m.id, now });
      s.sx = s.fx; s.sy = s.fy - 18 * fs * big;
    } else {
      shadow(ctx, s.fx, s.fy, 9 * f, 2.5 * f);
      ctx.font = `${Math.round(22 * f)}px serif`; ctx.fillText(BEAST_ICONS[m.kind] || "🐾", s.fx, s.fy - 10 * f + Math.sin(now / 400 + m.id) * 1.5);
      s.sx = s.fx; s.sy = s.fy - 10 * f;
    }
  }

  stage.view = { ox: W / 2 - 500 * f, oy: H / 2 - 320 * f, k: f };
  return () => {
    // Each building's name on a plaque at its foot, over the dark, so it reads by night too.
    ctx.font = "bold 11px Georgia, serif";
    for (const l of Object.values(L.lots)) {
      const owner = l.home && state.characters[l.home];
      const label = owner ? `${owner.name.split(" ")[0]}'s home${owner.alive && owner.asleep && owner.place === pid ? " 💤" : ""}`
        : (wiki?.buildings?.[l.kind]?.name || l.kind.replace(/_/g, " ")) + (l.n > 1 ? ` ×${l.n}` : "") + (l.site ? (l.n ? ", one more going up" : " going up") : "");
      const [lx, ly] = toScreen(l.x, l.y + 16), tw = ctx.measureText(label).width + 12;
      ctx.fillStyle = "rgba(30,22,12,.82)"; ctx.beginPath(); ctx.roundRect(lx - tw / 2, ly - 8, tw, 16, 8); ctx.fill();
      if (owner) { ctx.strokeStyle = factionColor[owner.faction] || "#ccc"; ctx.lineWidth = 1.5; ctx.stroke(); }
      ctx.fillStyle = "#f6ead0"; ctx.fillText(label, lx, ly + 0.5);
    }
    const boxes = [];
    for (const s of [...all].reverse()) if (s.c) nameTag(ctx, s, s.feet + 10, boxes);
    fxLayer(ctx, W, now, (fx) => {
      if (fx.place) return toScreen(SQUARE.x, SQUARE.y);
      const s = stage.near[fx.who];
      return s && [s.sx, s.sy - 10];
    }, (fx) => fx.at === pid, 6);
    talkPanel(ctx, W, H, pid);
    // The name of the place, the way back, and what happened here lately.
    ctx.fillStyle = "rgba(30,22,12,.78)"; ctx.fillRect(0, 0, W, 40);
    ctx.fillStyle = "#f0e2be"; ctx.font = "bold 18px Georgia, serif";
    const owner = homeOf(pid);
    const title = `${PLACE_ICONS[p.kind] || ""} ${p.name}${owner ? " · " + sig(owner) + (state.factions[owner]?.name || "") : ""}  ⓘ`;
    ctx.fillText(title, W / 2, 21);
    const tw = ctx.measureText(title).width;
    stage.titleBox = [W / 2 - tw / 2, 4, tw, 32];
    ctx.textAlign = "left"; ctx.font = "13px Georgia, serif";
    stage.backBox = [8, 7, 92, 26];
    ctx.strokeStyle = "#f0e2be"; ctx.lineWidth = 1; ctx.strokeRect(...stage.backBox);
    ctx.fillText("← The valley", 15, 21);
    const playedTo = events.length - stage.queue.length;
    const lines = [];
    for (let i = playedTo - 1; i >= 0 && lines.length < 6; i--) {
      const e = events[i];
      if (e.place === pid && e.kind !== "failed") lines.push(`${EVENT_ICONS[e.kind] || "·"} ${clock(e.tick).slice(-5)} ${e.text}`);
    }
    if (lines.length) {
      const lw = Math.min(420, W * 0.4), lh = 18;
      // Left of an open card, so both can be read.
      const bx = W - lw - 10 - ($("#stage-card").hidden ? 0 : Math.min(W - lw - 20, 390)), by = H - lines.length * lh - 18;
      ctx.fillStyle = "rgba(30,22,12,.72)"; ctx.fillRect(bx, by, lw, lines.length * lh + 10);
      ctx.fillStyle = "#f0e2be"; ctx.font = "12px Georgia, serif";
      lines.forEach((l, i) => {
        let t = l;
        while (ctx.measureText(t).width > lw - 14 && t.length > 4) t = t.slice(0, -2);
        ctx.fillText(t === l ? l : t + "…", bx + 7, by + 14 + (lines.length - 1 - i) * lh);
      });
    }
    ctx.textAlign = "center";
  };
}

// What was said here lately, oldest above, in a panel down the left: the bubbles come and go, this keeps it.
function talkPanel(ctx, W, H, pid) {
  const heard = stage.heard[pid];
  if (!heard?.length) return;
  const pw = Math.min(330, W * 0.3), maxH = H * 0.5, x0 = 10, y0 = 50;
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
  ctx.fillStyle = "rgba(30,22,12,.8)"; ctx.beginPath(); ctx.roundRect(x0, y0, pw, h, 8); ctx.fill();
  ctx.fillStyle = "#d9a441"; ctx.font = "bold 12px Georgia, serif"; ctx.fillText("💬 Said here", x0 + 9, y0 + 12);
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
  const col = hexRgb(factionColor[c.faction]) || [180, 180, 180];
  if (c.id === stage.card?.person || c.id === stage.follow) {
    ctx.strokeStyle = `rgba(240,200,90,${0.6 + 0.3 * Math.sin(now / 250)})`; ctx.lineWidth = 2.5;
    ctx.beginPath(); ctx.ellipse(x, y, 13 * fs, 4.5 * fs, 0, 0, 7); ctx.stroke();
  }
  const hd = figure(ctx, x, y, { s: fs, col, dead: c.species === "undead", img: portraits[c.id] && portraitImage(c.id), walk: s.walking ? s.step : null, work: !s.walking && !c.asleep && WORKING.has(verb), sleep: c.asleep, seed: c.id, now });
  s.sx = hd.hx; s.sy = hd.hy; s.feet = y;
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
    const t = (stage.talks[key] ||= { at: e.place || placeOf(e.actors[0]), lines: [] });
    t.lines.push({ who: e.actors[0], to: e.actors[1], tick: e.tick, text: e.text.replace(/^[^:]*:\s*/, "").replace(/^"|"$/g, "") });
  } else if (FIGHTS.has(e.kind)) {
    for (const id of e.actors || []) for (const store of [stage.actors, stage.near]) if (store[id]) store[id].shake = now;
    if (e.place) stage.fx.push({ kind: "burst", place: e.place, at: e.place, icon: EVENT_ICONS[e.kind] || "⚔️", t0: now, life: 2200 });
  } else if (e.kind === "death" && e.place) {
    stage.fx.push({ kind: "pop", place: e.place, at: e.place, icon: "☠️", t0: now, life: 4000 });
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
    const pos = posOf(f);
    if (!pos) continue;
    const [x, y] = pos, age = (now - f.t0) / f.life;
    ctx.globalAlpha = Math.max(0, age > 0.8 ? (1 - age) * 5 : 1);
    if (f.kind === "burst") {
      const r = 20 + 40 * age;
      ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.strokeStyle = "rgba(200,40,30,.8)"; ctx.lineWidth = 4 * (1 - age); ctx.stroke();
      ctx.font = `${26 + 10 * Math.sin(age * Math.PI)}px serif`; ctx.fillText(f.icon, x, y - 8);
    } else { ctx.font = "18px serif"; ctx.fillText(f.icon, x + 12, y - 22 - 30 * age); }
    ctx.globalAlpha = 1;
  }
}

function stageFrame(now) {
  if (!$("#tab-map").classList.contains("active")) { stage.on = false; return; }
  requestAnimationFrame(stageFrame);
  const dt = Math.min(100, now - stage.last) / 1000;
  stage.last = now;
  const cv = $("#stage"), ctx = cv.getContext("2d");
  const dpr = window.devicePixelRatio || 1;
  const W = cv.clientWidth, H = cv.clientHeight;
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.textAlign = "center"; ctx.textBaseline = "middle";

  // The camera glides where it is asked; stepping into a place, the valley fades behind it.
  const k = 1 - Math.exp(-dt * 5);
  for (const q of ["x", "y", "s"]) stage.cam[q] += (stage.aim[q] - stage.cam[q]) * k;
  stage.fade += ((stage.scene ? 1 : 0) - stage.fade) * (1 - Math.exp(-dt * 4));
  if (!stage.scene && stage.fade < 0.01) stage.shown = null;
  followStep();
  stage.fx = stage.fx.filter((f) => now - f.t0 < f.life);
  while (stage.queue.length && stage.queue[0][0] <= now) stagePlay(stage.queue.shift()[1], now);
  talkStep(now);

  // The world, then the weather and the light of the hour over it, then names and words on top.
  const weather = weatherOf(state.tick), hour = (state.tick % 24) + Math.min(1, stage.rate * (now - stage.pollAt));
  const light = lightOf(hour, weather);
  stage.lights = []; stage.smoke = []; stage.tags = [];
  const alpha = Math.min(1, stage.fade * 1.4);
  const valley = stage.fade < 0.99 && drawValley(ctx, W, H, now, dt, weather.season);
  let place = null;
  if (stage.shown) { ctx.globalAlpha = alpha; place = drawScene(ctx, W, H, now, dt, weather.season); ctx.globalAlpha = 1; }
  cloudShadows(ctx, now, weather, stage.scene && stage.view ? stage.view : stage.valleyView);
  skyStep(ctx, W, H, dt, now, weather, light, stage.scene ? stage.smoke : []);
  drawLight(ctx, W, H, dpr, light, stage.lights);
  if (valley) valley();
  if (place) { ctx.globalAlpha = alpha; place(); ctx.globalAlpha = 1; }

  // The latest deed, the hour and the weather, and whoever is under the pointer.
  ctx.textAlign = "left";
  if (!stage.scene && stage.caption && now - stage.caption.t0 < 8000) {
    ctx.font = "13px Georgia, serif";
    const text = stage.caption.text.length > 160 ? stage.caption.text.slice(0, 157) + "…" : stage.caption.text;
    ctx.fillStyle = "rgba(30,22,12,.75)"; ctx.fillRect(0, H - 26, W, 26);
    ctx.fillStyle = "#f0e2be"; ctx.fillText(text, 10, H - 13);
  }
  ctx.font = "12px Georgia, serif"; ctx.fillStyle = "#f0e2be"; ctx.textAlign = "right";
  const sky_ = weather.snow ? " · ❄ snow" : weather.rain ? " · 🌧 rain" : light.dark > 0.4 ? "" : " · fair";
  ctx.fillText(`${calendar(state.tick)} · ${clock(state.tick)}${sky_}`, W - 10, stage.scene ? 21 : 14);
  ctx.textAlign = "center";
  const s = (stage.scene ? stage.near : stage.actors)[stage.hover];
  if (s) {
    const label = s.c ? `${s.c.name} — ${s.c.asleep ? "asleep" : s.c.activity?.label || "idle"}` : `${s.m.kind.replace(/_/g, " ")}${s.m.faction ? " of " + (state.factions[s.m.faction]?.name || s.m.faction) : " (wild)"}`;
    ctx.font = "12px Georgia, serif";
    const w = ctx.measureText(label).width + 12;
    ctx.fillStyle = "rgba(30,22,12,.9)"; ctx.fillRect(s.sx - w / 2, s.sy - 34, w, 18);
    ctx.fillStyle = "#f0e2be"; ctx.fillText(label, s.sx, s.sy - 25);
  }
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
  const bx = Math.min(W - w - 4, Math.max(4, x - w / 2));
  let by = y - h - 8;
  for (let tries = 0; tries < 6; tries++) {
    const hit = taken.find(([tx, ty, tw, th]) => bx < tx + tw && tx < bx + w && by < ty + th && ty < by + h);
    if (!hit) break;
    by = hit[1] - h - 6;
  }
  by = Math.max(44, by);
  taken.push([bx, by, w, h]);
  ctx.fillStyle = "rgba(252,246,228,.96)"; ctx.strokeStyle = "#3c2a19"; ctx.lineWidth = 1;
  ctx.beginPath(); ctx.moveTo(x - 4, by + h - 1); ctx.lineTo(x, y + 2); ctx.lineTo(x + 4, by + h - 1); ctx.fill(); ctx.stroke();
  ctx.beginPath(); ctx.roundRect(bx, by, w, h, 7); ctx.fill(); ctx.stroke();
  ctx.fillStyle = "#2a1c0f";
  lines.forEach((l, i) => { ctx.fillStyle = to && !i ? "#7a6448" : "#2a1c0f"; ctx.fillText(l, bx + 7, by + 12 + i * 15); });
  ctx.textAlign = "center";
}

function enterPlace(pid) {
  const pl = stage.places?.find((p) => p.pid === pid);
  if (pl) { const [wx, wy] = stage.toWorld(pl.x, pl.y); stage.back = { ...stage.aim }; Object.assign(stage.aim, { x: wx, y: wy, s: 5 }); }
  stage.scene = stage.shown = pid;
  stage.near = {};
  stage.hover = null;
}
function leavePlace() {
  if (!stage.scene) return;
  stage.follow = null;
  stage.scene = null;
  Object.assign(stage.aim, stage.back || { x: 500, y: 320, s: 1 });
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
  const placeAt = (x, y) => !stage.scene && stage.places?.find((p) => Math.hypot(p.x - x, p.y - y) < 28);
  // A place's name opens it even when people crowd its middle.
  const nameAt = (x, y) => !stage.scene && stage.placeNames?.find(([, bx, by, bw, bh]) => x > bx && x < bx + bw && y > by && y < by + bh)?.[0];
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
    if (touches.size === 2 && !stage.scene) {
      const [a, b] = [...touches.values()], d = Math.hypot(a[0] - b[0], a[1] - b[1]);
      if (pinch) stage.aim.s = Math.min(6, Math.max(1, stage.aim.s * (d / pinch)));
      pinch = d;
      return;
    }
    if (stage.drag && !stage.scene) {
      const [dx, dy] = [x - stage.drag.p[0], y - stage.drag.p[1]];
      if (Math.hypot(dx, dy) > 4) stage.drag.moved = true;
      if (stage.drag.moved) {
        const f = Math.min(cv.clientWidth / 1000, cv.clientHeight / 640) * stage.cam.s;
        stage.aim.x = stage.cam.x = stage.drag.aim.x - dx / f; stage.aim.y = stage.cam.y = stage.drag.aim.y - dy / f;
      }
    }
    const named = nameAt(x, y);
    stage.hover = named || lotAt(x, y) ? null : who(x, y);
    stage.hoverPlace = named || placeAt(x, y)?.pid;
    const b = stage.backBox;
    const t = stage.titleBox, onTitle = stage.scene && t && x > t[0] && x < t[0] + t[2] && y < t[1] + t[3];
    cv.style.cursor = stage.hover || stage.hoverPlace || lotAt(x, y) || onTitle || (stage.scene && b && x < b[0] + b[2] && y < b[1] + b[3]) ? "pointer" : stage.scene ? "default" : "grab";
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
    const named = nameAt(x, y);
    if (named) return enterPlace(named);
    const lot = lotAt(x, y);
    if (lot) return cardOpen({ building: lot });
    const id = who(x, y);
    if (id && (stage.scene ? stage.near : stage.actors)[id].c) return cardOpen({ person: id });
    const pl = placeAt(x, y);
    if (pl) enterPlace(pl.pid);
  });
  cv.addEventListener("dblclick", () => { if (stage.scene) leavePlace(); else Object.assign(stage.aim, { x: 500, y: 320, s: 1 }); });
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !$("#tab-map").classList.contains("active") || e.target.matches("input, textarea")) return;
    if (stage.card) cardClose(); else leavePlace();
  });
  cv.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (stage.scene) { if (e.deltaY > 0) leavePlace(); return; }
    const [x, y] = at(e);
    const [wx, wy] = stage.toWorld(x, y);
    const s = Math.min(6, Math.max(1, stage.aim.s * Math.exp(-e.deltaY * 0.0015)));
    // Keep the point under the pointer where it is.
    const r = stage.cam.s / s;
    Object.assign(stage.aim, { s, x: wx - (wx - stage.cam.x) * r, y: wy - (wy - stage.cam.y) * r });
  }, { passive: false });
}

// ---------- finding people ----------

// A small round face: the portrait, or the initial on their people's colour.
const faceOf = (c) => portraits[c.id] ? `<img class="face" alt="" src="${BASE}api/portraits/${encodeURIComponent(c.id)}?v=${portraits[c.id]}" style="border-color:${factionColor[c.faction] || "var(--line)"}">` : `<span class="face" style="border-color:${factionColor[c.faction] || "var(--line)"}">${esc(c.name[0])}</span>`;

// Open someone's card and keep the camera with them.
function followPerson(id) {
  cardOpen({ person: id });
  stage.follow = id;
  cardRefresh(true);
}

// One's own characters (by the code on the Players tab), a click from being followed.
function drawMine_() {
  const mine = myIds.map((id) => state.characters[id]).filter((c) => c?.alive);
  const html = mine.map((c) => `<button class="${stage.follow === c.id ? "on" : ""}" onclick="followPerson('${esc(c.id)}')" title="Follow ${esc(c.name)}">${faceOf(c)}${esc(c.name.split(" ")[0])}</button>`).join("");
  if (stage.mineHtml !== html) $("#stage-mine").innerHTML = stage.mineHtml = html;
}

// Search by name, people or place as one types; Enter or a click follows the first.
{
  const input = $("#stage-find"), out = $("#stage-found");
  const found = () => {
    const q = input.value.trim().toLowerCase();
    if (!q || !state) return [];
    const mine = new Set(myIds);
    return Object.values(state.characters).filter((c) => c.alive && [c.name, state.factions[c.faction]?.name, state.places[c.place]?.name].some((t) => t?.toLowerCase().includes(q)))
      .sort((a, b) => mine.has(b.id) - mine.has(a.id) || b.player - a.player || (a.name.toLowerCase().startsWith(q) ? -1 : 1)).slice(0, 8);
  };
  const show = () => {
    const list = found();
    out.innerHTML = list.map((c, i) => `<li class="${i ? "" : "on"}" data-id="${esc(c.id)}">${faceOf(c)}<div>${esc(c.name)}<div class="muted">${esc(state.factions[c.faction]?.name || "")} · ${esc(state.places[c.place]?.name || "")}</div></div></li>`).join("");
    out.hidden = !list.length;
  };
  const pick = (id) => { followPerson(id); input.value = ""; out.hidden = true; input.blur(); drawMine_(); };
  input.addEventListener("input", show);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { const id = found()[0]?.id; if (id) pick(id); }
    if (e.key === "Escape") { input.value = ""; out.hidden = true; e.stopPropagation(); }
  });
  out.addEventListener("pointerdown", (e) => { const li = e.target.closest("li"); if (li) { e.preventDefault(); pick(li.dataset.id); } });
  input.addEventListener("blur", () => setTimeout(() => (out.hidden = true), 150));
}

// ---------- cards ----------

// The camera keeps with the one followed: into each place they stop at, along the road between.
function followStep() {
  const c = state.characters[stage.follow];
  if (!c) return;
  if (!c.alive) { stage.follow = null; return; }
  if (c.activity?.action?.verb === "move") {
    if (stage.scene) { stage.scene = null; stage.near = {}; }
    const s = stage.actors[c.id];
    if (s) Object.assign(stage.aim, { x: s.x, y: s.y, s: 3 });
  } else if (stage.scene !== c.place) enterPlace(c.place);
}

function cardOpen(what) {
  stage.card = what;
  if (what.person !== stage.follow) stage.follow = null;
  cardRefresh(true);
}
function cardClose() {
  stage.card = stage.follow = null;
  $("#stage-card").hidden = true;
  drawMine_();
}
function cardFollow() {
  stage.follow = stage.follow ? null : stage.card?.person;
  cardRefresh(true);
  drawMine_();
}

// Rebuilt with each poll; the same text leaves the card (and where it is scrolled) alone.
function cardRefresh(force) {
  const el = $("#stage-card");
  if (!stage.card || !state) return;
  const html = stage.card.person ? personCard(state.characters[stage.card.person]) : stage.card.place ? placeCard(stage.card.place) : buildingCard(stage.card.building);
  if (!html) return cardClose();
  if (force || stage.cardHtml !== html) el.innerHTML = stage.cardHtml = html;
  el.hidden = false;
}

const shortAction = (a) => { const t = a.split(/ [({]/)[0]; return t.length > 60 ? t.slice(0, 57) + "…" : t; };

// A person's card: who they are and where, then one of their pages. The open page stays
// open from person to person, so one can go round comparing packs or skills.
const CARD_TABS = [["now", "Now"], ["bag", "Bag"], ["skills", "Skills"], ["people", "People"], ["mind", "Mind"], ["deeds", "Deeds"], ["whispers", "Whispers"], ["life", "Life"]];
function cardTab(t) { stage.cardTab = t; cardRefresh(true); $("#stage-card").scrollTop = 0; }

function personCard(c) {
  if (!c) return "";
  const col = factionColor[c.faction] || "#ccc", a = c.activity;
  const face = portraits[c.id] ? `<img src="${BASE}api/portraits/${encodeURIComponent(c.id)}?v=${portraits[c.id]}" alt="" style="border-color:${col}">` : `<div class="face" style="border-color:${col}">${esc(c.name[0])}</div>`;
  const where = a?.action?.verb === "move" ? `on the road to ${esc(state.places[a.action.to]?.name)}` : `at ${esc(state.places[c.place]?.name)}`;
  const heard = heardBy(c).length;
  const tabs = CARD_TABS.filter(([t]) => t !== "whispers" || heard);
  const page = { now: nowTab, bag: bagTab, skills: skillsTab, people: (c) => `<ul class="plain">${relationLines(c) || "<li class='muted'>none yet</li>"}</ul>`, mind: mindTab, deeds: deedsTab, whispers: (c) => whispersOf(c), life: lifeTab }[tabs.some(([t]) => t === stage.cardTab) ? stage.cardTab : "now"];
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who">${face}<div><b style="color:${col}">${sig(c.faction)}${esc(c.name)}</b>${titleOf(c) ? `<span class="muted">, ${esc(titleOf(c))}</span>` : ""}
      <div class="muted">${esc(state.factions[c.faction]?.name || "")} · ${where}</div></div></div>
    <div class="acts"><button onclick="cardFollow()">${stage.follow === c.id ? "■ Stop following" : "👁 Follow"}</button><button onclick="openPerson('${esc(c.id)}')">Full page →</button></div>
    <div class="tabs">${tabs.map(([t, label]) => `<button class="${t === stage.cardTab ? "on" : ""}" onclick="cardTab('${t}')">${label}${t === "whispers" ? " · " + heard : ""}</button>`).join("")}</div>
    ${page(c)}`;
}

// What they are at and why, their plan, who is about and what they make of them.
function nowTab(c) {
  const a = c.activity, rel = c.mind?.relations || {};
  const about = Object.values(state.characters)
    .filter((o) => o.alive && o.id !== c.id && o.place === c.place && o.activity?.action?.verb !== "move")
    .sort((x, y) => (rel[y.id] ? 1 : 0) - (rel[x.id] ? 1 : 0)).slice(0, 10)
    .map((o) => `<li><b style="color:${factionColor[o.faction] || "#ccc"}">${esc(o.name)}</b> <span class="muted">${esc(o.asleep ? "asleep" : o.activity?.label || "idle")}</span>${rel[o.id] ? `<div>${esc(rel[o.id].feeling)} <span class="muted">· trust ${rel[o.id].trust}</span></div>` : ""}</li>`).join("");
  const memory = c.mind?.memories?.[c.mind.memories.length - 1];
  // A whisper they carry steers what they do, so it stands first.
  const w = c.whisper;
  const carried = w && !w.done ? `<div class="whisper-now">🤫 <b>Whispered to them</b> <span class="muted">${clock(w.tick)}</span><div class="why">“${esc(w.text)}”</div>${w.answer ? `<div>💬 “${esc(w.answer)}”</div>` : ""}</div>` : "";
  return `${carried}${needBars(c)}
    <h3>Now</h3><div>${esc(c.asleep ? "asleep" : a?.label || "idle")}</div>${a?.why ? `<div class="why">“${esc(a.why)}”</div>` : ""}
    ${c.mind?.plan ? `<h3>Plan</h3><div>${esc(c.mind.plan)}</div>` : ""}
    ${c.mind?.goals?.length ? `<h3>Wants</h3><div>${esc(c.mind.goals[0].text)}</div>` : ""}
    ${about ? `<h3>Around them</h3><ul class="plain">${about}</ul>` : ""}
    <h3>Lately</h3>${c.thoughts.slice(-4).reverse().map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick).slice(-5)} · ${esc(shortAction(t.action))}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}${t.failed ? `<div class="muted">✗ ${esc(t.failed)}</div>` : ""}</div>`).join("") || "<div class='muted'>nothing yet</div>"}
    ${memory ? `<h3>Last night they remembered</h3><div class="why">${esc(memory.text)}</div>` : ""}`;
}

// Goods as a small table, by kind, with what they are worth.
function goodsTable(b) {
  const rows = Object.entries(b || {}).filter(([k, n]) => k !== "coins" && n > 0).map(([k, n]) => [k, n, wiki?.items?.[k]])
    .sort(([ka, , a], [kb, , b]) => (a?.kind || "zz").localeCompare(b?.kind || "zz") || ka.localeCompare(kb));
  if (!rows.length) return "<div class='muted'>nothing</div>";
  const worth = rows.reduce((s, [, n, d]) => s + (d?.value || 0) * n, 0);
  return `<table class="mini"><tbody>${rows.map(([k, n, d]) => `<tr><td>${esc(d?.name || k.replace(/_/g, " "))}</td><td class="n">${n}</td><td class="muted">${esc(d?.kind || "")}</td></tr>`).join("")}</tbody></table>
    <div class="muted">worth about ${worth} coins</div>`;
}

// What they carry, keep at home, sell at a stall, ordered and command.
function bagTab(c) {
  const homes = Object.values(state.places).flatMap((p) => p.buildings.filter((b) => b.owner === c.id && b.stash).map((b) => [p, b]));
  const stall = state.stalls?.[c.id];
  const orders = (state.orders || []).filter((o) => o.by === c.id || o.maker === c.id);
  const mine = state.creatures.filter((m) => m.owner === c.id);
  return `<h3>Carrying · ${c.coins} coins</h3>${goodsTable(c.inventory)}
    ${homes.map(([p, b]) => `<h3>Home at ${esc(p.name)} · ${b.stash.coins || 0} coins</h3>${goodsTable(b.stash)}`).join("")}
    ${stall ? `<h3>Stall: ${esc(stall.name || "")} <span class="muted">at ${esc(state.places[stall.place]?.name || "")}</span></h3><table class="mini"><tbody>${Object.entries(stall.goods || {}).map(([k, n]) => `<tr><td>${esc(wiki?.items?.[k]?.name || k.replace(/_/g, " "))}</td><td class="n">${n}</td><td class="muted">${stall.prices?.[k] ?? "?"} each</td></tr>`).join("")}</tbody></table>` : ""}
    ${orders.length ? `<h3>Orders</h3><ul class="plain">${orders.map((o) => `<li>${o.by === c.id ? "wants" : "makes for " + esc(state.characters[o.by]?.name || o.by) + ":"} ${o.count} ${esc(o.item.replace(/_/g, " "))} for ${o.pay} coins at ${esc(state.places[o.place]?.name || o.place)}${o.ready ? " · ready" : ""}</li>`).join("")}</ul>` : ""}
    ${mine.length ? `<h3>Minions · ${mine.length}${upkeepText(mine)}</h3><ul class="plain">${troopLines(mine, false).join("")}</ul>` : ""}`;
}

// Each skill with how far to the next level; their trades marked.
function skillsTab(c) {
  const trade = new Set(c.profession_skills || []);
  const rows = Object.entries(c.skills).filter(([, x]) => x > 0).sort(([ka, a], [kb, b]) => trade.has(kb) - trade.has(ka) || b - a).map(([k, x]) => {
    const l = level(x), f = Math.min(100, (100 * (x - l * l)) / (2 * l + 1)), open = stage.cardSkill === k;
    return `<tr class="skill${open ? " open" : ""}" onclick="cardSkill('${esc(k)}')"><td>${SKILL_ICONS[k] || "·"} ${esc(k)}${trade.has(k) ? " ★" : ""}</td><td class="n">${l}</td><td><div class="bar"><i style="width:${f}%;background:var(--gold)"></i></div></td></tr>
      ${open ? `<tr class="skill-info"><td colspan="3">${skillInfo(k, l)}</td></tr>` : ""}`;
  }).join("");
  return `<div class="muted">${skillTotal(c)} of ${SKILL_CAP} levels a mind holds${c.professions?.length ? ` · trades: ${c.professions.map(esc).join(", ")} (★)` : ""}</div>
    ${c.mind?.study ? `<div>Studying <b>${esc(c.mind.study)}</b></div>` : ""}
    <table class="mini"><tbody>${rows || "<tr><td class='muted'>none yet</td></tr>"}</tbody></table>`;
}

function mindTab(c) {
  const m = c.mind || {};
  const list = (xs) => `<ul class="plain">${xs.map((x) => `<li>${esc(x)}</li>`).join("") || "<li class='muted'>—</li>"}</ul>`;
  return `${m.story ? `<h3>Their story</h3><div class="why">${esc(m.story)}</div>` : ""}
    <h3>Plan</h3><div>${esc(m.plan || "—")}</div>
    <h3>Goals</h3><ul class="plain">${goalLines(c) || "<li class='muted'>—</li>"}</ul>
    ${m.today?.length ? `<h3>Today</h3>${list(m.today)}` : ""}
    <h3>Lessons</h3>${list(m.lessons || [])}
    <h3>Believes</h3>${list(m.knowledge || [])}
    <h3>Memories</h3><ul class="plain">${memoryLines(c) || "<li class='muted'>none yet</li>"}</ul>`;
}

function cardSkill(k) { stage.cardSkill = stage.cardSkill === k ? null : k; cardRefresh(true); }

// Rules the content does not tell: what a skill does beyond its crafts and gathering (from the wiki).
const SKILL_RULES = {
  stealth: "Divides the chance of being caught stealing or dosing by 1 + 0.1 × level; spots a spring trap (10% + 5% a level); lets a backstab strike unseen (it wants stealth 10).",
  stealing: "Each theft carries off 10% more a level (4 items or 10 coins at 0); lockpicks open a lock 40% of the time + 5% a level.",
  investigation: "Traces a theft nobody saw: 35% + 6% a level − 4% a level of the thief's stealth; sees through a rumour whose teller performs worse.",
  performing: "Each awake listener enjoys it 50% + 5% a level, trusts the performer more and tips a coin or two.",
  exploring: "Opens hidden roads: 25% + 10% a level, at most 80%; rare finds want a practised explorer (4 to 10).",
  husbandry: "Tames a wild beast with bait: a wolf or boar easily, a bear at about 4, an ember drake at about 15.",
  poisoning: "A coated weapon's next 3 blows deal 1d6 more, 1 more blow for every 5 levels.",
  building: "Lays and works on buildings; some need a level to start.",
  blades: "A third of the level adds to each blow's roll with a blade, half to its harm.",
  axes: "A third of the level adds to each blow's roll with an axe, half to its harm.",
  spears: "A third of the level adds to each blow's roll with a spear, half to its harm.",
  archery: "A third of the level adds to each shot's roll with a bow, half to its harm.",
  throwing: "A third of the level adds to each throw's roll, half to its harm.",
};

// What a skill is for: its rule, the trades it belongs to, what it makes (open or still locked) and where it gathers.
function skillInfo(k, l) {
  const trades = Object.entries(wiki?.professions || {}).filter(([, p]) => p.skills?.includes(k)).map(([id]) => esc(id));
  const recipes = Object.entries(wiki?.recipes || {}).filter(([, r]) => r.skill === k).sort((a, b) => (a[1].min_skill || 0) - (b[1].min_skill || 0));
  const open = recipes.filter(([, r]) => (r.min_skill || 0) <= l), locked = recipes.filter(([, r]) => (r.min_skill || 0) > l);
  const name = (id) => esc(id.replace(/_/g, " "));
  const where = {};
  for (const p of Object.values(state.places)) if (!p.hidden) for (const r of p.resources) if (r.skill === k) (where[r.item] ||= new Set()).add(p.name);
  for (const [id, b] of Object.entries(wiki?.buildings || {})) if (b.resource?.skill === k) (where[b.resource.item] ||= new Set()).add(`a ${b.name || id}`);
  const gathers = Object.entries(where).map(([item, at]) => `${esc(wiki?.items?.[item]?.name || item.replace(/_/g, " "))} <span class="muted">(${[...at].slice(0, 4).map(esc).join(", ")}${at.size > 4 ? "…" : ""})</span>`);
  return `${SKILL_RULES[k] ? `<div>${SKILL_RULES[k]}</div>` : ""}
    ${trades.length ? `<div><b>Trades:</b> ${trades.join(", ")}</div>` : ""}
    ${open.length ? `<div><b>Can make · ${open.length}:</b> ${open.slice(0, 10).map(([id]) => name(id)).join(", ")}${open.length > 10 ? "…" : ""}</div>` : ""}
    ${locked.length ? `<div class="muted"><b>Next:</b> ${locked.slice(0, 5).map(([id, r]) => `${name(id)} (${r.min_skill})`).join(", ")}${locked.length > 5 ? "…" : ""}</div>` : ""}
    ${gathers.length ? `<div><b>Gathers:</b> ${gathers.join(", ")}</div>` : ""}
    ${!SKILL_RULES[k] && !trades.length && !recipes.length && !gathers.length ? "<div class='muted'>Rises by use; nothing in the valley's content names it yet.</div>" : ""}
    <div class="muted">Level is the square root of practice: ${(l + 1) ** 2} for level ${l + 1}.</div>`;
}

const deedsTab = (c) => `<h3>What they did</h3><ul class="plain">${deedLines(c, 30) || "<li class='muted'>nothing yet</li>"}</ul>
  <h3>Thoughts and decisions</h3>${thoughtLines(c) || "<div class='muted'>none yet</div>"}`;

const lifeTab = (c) => `<div>${esc(c.species)} · ${esc(c.persona)}</div>
  ${c.seed_goal ? `<div class="muted">Came seeking: ${esc(c.seed_goal)}</div>` : ""}
  ${c.secret ? `<p><b>Secret:</b> <i>${esc(c.secret)}</i> <span class="muted">(only they know)</span></p>` : ""}
  ${lifeOf(c)}`;

// A place: what it is, what can be gathered there, its people's stockpile, what is going up and who is here.
function placeCard(pid) {
  const p = state.places[pid];
  if (!p) return "";
  const home = homeOf(pid);
  const people = Object.values(state.characters).filter((c) => c.place === pid && c.alive);
  // A place's wells, fields and pits of one yield count as one.
  const sum = {};
  for (const r of p.resources) { const t = (sum[r.item] ||= [0, 0]); t[0] += r.stock; t[1] += r.max; }
  const res = Object.entries(sum).map(([k, [n, max]]) => `<tr><td>${esc(wiki?.items?.[k]?.name || k.replace(/_/g, " "))}</td><td class="n">${Math.floor(n)} / ${max}</td></tr>`).join("");
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${PLACE_ICONS[p.kind] || "◆"}</div><div><b>${esc(p.name)}</b>
      <div class="muted">${home ? sig(home) + esc(state.factions[home]?.name || "") + "'s home" : esc(p.kind)}</div></div></div>
    <div class="why">${esc(p.description)}</div>
    ${res ? `<h3>To gather</h3><table class="mini"><tbody>${res}</tbody></table>` : ""}
    ${p.sites.map((x) => `<h3>Going up: ${esc(wiki?.buildings?.[x.kind]?.name || x.kind)}</h3><div>${Math.round((100 * x.work_done) / x.work_needed)}% done${Object.keys(x.needed || {}).length ? `; still wants ${wbag(x.needed)}` : ""}</div>`).join("")}
    ${home ? `<h3>Stockpile</h3>${goodsTable(state.factions[home].stockpile)}` : ""}
    <h3>Here · ${people.length}</h3><div>${people.map((c) => `<span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"}">${esc(c.name)}</span>`).join("") || "<span class='muted'>nobody</span>"}</div>`;
}

// A kind of building in the place: what it is for, what is made in it, whose it is and who works there now.
function buildingCard(kind) {
  const p = state.places[stage.scene];
  if (!p || !wiki) return "";
  if (kind.startsWith("home:")) return homeCard(p, kind.slice(5));
  const d = wiki.buildings?.[kind] || {};
  const bs = p.buildings.filter((b) => b.kind === kind && !(b.owner && homeIdOf(b.owner) === b.id)), sites = p.sites.filter((x) => x.kind === kind);
  if (!bs.length && !sites.length) return "";
  const owners = {};
  for (const b of bs) owners[b.faction || ""] = (owners[b.faction || ""] || 0) + 1;
  const whose = Object.entries(owners).map(([f, n]) => `<span style="color:${factionColor[f] || "inherit"}">${f ? esc(state.factions[f]?.name || f) : "common"}</span>${n > 1 ? ` ×${n}` : ""}`).join(", ");
  const made = Object.entries(wiki.recipes || {}).filter(([, r]) => r.station === kind)
    .map(([id, r]) => `<li><b>${esc(id.replace(/_/g, " "))}</b> <span class="muted">${wbag(r.inputs)} → ${r.creature ? "a " + esc(r.creature) : r.feast ? "a feast" : wbag(r.outputs)} · ${esc(r.skill)}${r.min_skill ? " " + r.min_skill : ""}</span></li>`);
  const levels = [...new Set(bs.map((b) => b.level))].sort((x, y) => x - y);
  // Whose each one is (homes stand on lots of their own).
  const byOwner = {};
  for (const b of bs) if (b.owner) byOwner[b.owner] = (byOwner[b.owner] || 0) + 1;
  const owned = Object.keys(byOwner).length ? `<h3>Owned by</h3><div>${Object.entries(byOwner).map(([o, n]) => esc(state.characters[o]?.name || o) + (n > 1 ? ` ×${n}` : "")).join(", ")}</div>` : "";
  const free = d.stash ? bs.filter((b) => !b.owner).length : 0;
  const working = (stage.atLot?.[kind] || []).map((c) => `<span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"}">${esc(c.name)}</span>`).join("");
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${BUILDING_ICONS[kind] || "🏠"}</div><div><b>${esc(d.name || kind.replace(/_/g, " "))}</b>${bs.length > 1 ? ` ×${bs.length}` : ""}
      <div class="muted">${esc(p.name)}${whose ? " · " + whose : ""}</div></div></div>
    ${buildingEffect(d) ? `<h3>What it does</h3><div>${buildingEffect(d)}</div>` : ""}
    ${d.note ? `<div class="muted" style="margin-top:4px">${esc(d.note)}</div>` : ""}
    ${bs.length ? `<div class="muted" style="margin-top:6px">Level ${levels.join(", ")}${bs[0].wage ? ` · wage ${bs[0].wage}` : ""}</div>` : ""}
    ${sites.map((x) => `<h3>Being built${x.upgrade ? " (a level up)" : ""}</h3><div>${Math.round((100 * x.work_done) / x.work_needed)}% of the work done${Object.keys(x.needed || {}).length ? `; still wants ${wbag(x.needed)}` : ""}</div>`).join("")}
    ${owned}${free ? `<div class="muted" style="margin-top:6px">${free} nobody's home yet</div>` : ""}
    ${working ? `<h3>Here now</h3><div>${working}</div>` : ""}
    ${made.length ? `<h3>Made here · ${made.length}</h3><ul class="plain">${made.slice(0, 12).join("")}${made.length > 12 ? `<li class="muted">and ${made.length - 12} more (see the Wiki)</li>` : ""}</ul>` : ""}`;
}

// One's home: whose it is, whether they are in, and what they keep in it.
function homeCard(p, cid) {
  const c = state.characters[cid], b = p.buildings.find((x) => x.id === homeIdOf(cid));
  if (!c || !b) return "";
  const d = wiki.buildings?.[b.kind] || {};
  const where = !c.alive ? "dead" : c.place !== stage.scene ? `away at ${esc(state.places[c.place]?.name || c.place)}`
    : c.asleep ? "asleep inside" : "here";
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${BUILDING_ICONS[b.kind] || "🏠"}</div><div><b>${esc(c.name)}'s home</b>
      <div class="muted">${esc(d.name || b.kind)} at ${esc(p.name)} · level ${b.level}</div></div></div>
    <div style="margin-top:6px"><span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"};cursor:pointer" onclick="cardOpen({ person: '${esc(cid)}' })">${esc(c.name)}</span> <span class="muted">${where}</span></div>
    <h3>Kept here · ${b.stash?.coins || 0} coins</h3>${goodsTable(b.stash)}
    ${d.stash ? `<div class="muted" style="margin-top:4px">Room for weight ${d.stash * b.level}; only ${esc(c.name.split(" ")[0])} opens it.</div>` : ""}`;
}
