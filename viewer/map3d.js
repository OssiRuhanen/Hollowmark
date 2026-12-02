// The valley as a relief map: a height field guessed from place kinds, each place's province around
// it, and the peoples' lands and borders drawn by the shader from a small palette, so a change of
// owner repaints nothing but a few pixels. A page of its own (map3d.html) until it replaces the Map tab.
// makeNoise and distance come from terrain.js.
import * as THREE from "./vendor/three.module.min.js";

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const query = new URLSearchParams(location.search);

// As app.js has them.
const FACTION_COLORS = ["#d9a441", "#9b7fd6", "#5b9bd5", "#d1345b", "#3fb0a0", "#d27fb0"];
const FIXED_COLORS = { old_wyrm: "#8f3a3a" };
const PLACE_ICONS = { village: "🏘️", town: "🏘️", fields: "🌾", forest: "🌲", quarry: "⛏️", lake: "🌊", crossroads: "✦", barrow: "⚱️", necropolis: "💀", coast: "⚓", wilds: "🌫️", abbey: "⛪", crater: "☄️", altar: "🕯️", deepwood: "🌳", mine: "⚒️", ruin: "🏚️", warcamp: "⛺",
  grove: "🌳", weir: "🐟", strongroom: "🔐", strand: "🐚", reef: "🪸", pasture: "🐑", mint: "🪙", grave: "✝️", ford: "💧", burn: "🔥", bog: "🐸", battlefield: "⚔️", archive: "📜", pipe: "💎", marsh: "🐸", lair: "🐉", wreck: "⚓", sawmill: "🪚", crag: "⛰️", isle: "🏝️" };
const placeIcon = (kind) => PLACE_ICONS[kind] || Object.entries(PLACE_ICONS).find(([k]) => kind.includes(k))?.[1] || "◆";
const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));

// The land a kind of place stands in: [height, ruggedness, r, g, b, trees 0..1].
const LANDS = {
  mountain: [40, 34, 126, 118, 104, 0.12],
  hill: [20, 16, 132, 128, 92, 0.2],
  forest: [9, 7, 82, 108, 58, 0.85],
  deepwood: [11, 9, 58, 86, 50, 1],
  fields: [4, 2, 176, 160, 86, 0.04],
  plain: [5, 3, 148, 150, 88, 0.1],
  heath: [11, 7, 122, 126, 82, 0.28],
  marsh: [1.2, 1, 98, 112, 78, 0.12],
  dead: [7, 6, 118, 108, 104, 0.05],
  burn: [8, 7, 84, 74, 64, 0.03],
  shore: [2, 1.5, 186, 174, 132, 0.03],
};
const WILD = [17, 13, 100, 112, 72, 0.5];
const KIND_LAND = {
  mine: "mountain", quarry: "mountain", crag: "mountain", pipe: "mountain", lair: "mountain", crater: "hill",
  forest: "forest", grove: "forest", sawmill: "forest", deepwood: "deepwood",
  fields: "fields", pasture: "fields",
  wilds: "heath", bog: "marsh", marsh: "marsh", lowwater: "marsh", weir: "marsh", ford: "plain",
  barrow: "dead", necropolis: "dead", grave: "dead", battlefield: "dead", ruin: "dead", archive: "dead", altar: "dead",
  burn: "burn", lake: "shore", coast: "shore", strand: "shore", reef: "shore", wreck: "shore", isle: "shore",
};
const landOf = (kind) => LANDS[KIND_LAND[kind] || Object.entries(KIND_LAND).find(([k]) => kind.includes(k))?.[1] || "plain"];
const SEASIDE = new Set(["coast", "strand", "reef", "wreck", "port", "isle"]);
// Running water joins these, each to the nearest one further toward the sea, and the last runs out to it.
const WATERS = new Set(["lake", "weir", "ford"]), BOGS = new Set(["bog", "marsh"]);

// The map is 1000x640 as the old one; the land runs on past its edges into haze.
const DOM = { x0: -300, y0: -250, w: 1600, h: 1140 }, C = 2, GW = DOM.w / C, GH = DOM.h / C;
const HAZE = [0.725, 0.72, 0.66];
const smooth = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };

let state = null, lives, field = null, scene, camera, renderer, terrain, water, things = new THREE.Group();
let pal, palTex, distTex, labels = [], picked = null, hovered = -1, mode = 1;
const factionColor = {};
// Under fog of war (a people's code, or a visitor on the mirror) the valley is shown as that people knows it.
let fogged = false;
// On the viewer's Map tab this is the valley of the stage (stage.js), which keeps the scenes inside places;
// on map3d.html it stands alone and reads the world itself.
const host = $("#stage"), wrap = host ? host.parentElement : document.body, view = { w: 1, h: 1, left: 0, top: 0 };
let on = true;
// What is shown: the stage's list on the Map tab (its folk, names, pins and words obey it too), all of it here alone.
const SHOWS = { folk: "People", names: "Their names", beasts: "Creatures", wagons: "Wagons and the caravan", places: "Place names", deeds: "Lately: pins and graves", talk: "Words and deeds as they happen", ways: "Where travellers are bound", borders: "Borders", woods: "Woods", houses: "Houses", weather: "Weather and the night" };
const show = host ? stage.show : Object.fromEntries(Object.keys(SHOWS).map((k) => [k, true]));
try { on = !host || localStorage.getItem("hollowmark-map3d") !== "off"; } catch {}

// ---- The land: heights, provinces and colours, computed once per set of places.

function projector(ps) {
  const xs = ps.map((p) => p.x), ys = ps.map((p) => p.y);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const sx = 820 / Math.max(1, x1 - x0), sy = 460 / Math.max(1, y1 - y0);
  return (x, y) => [90 + (x - x0) * sx, 550 - (y - y0) * sy];
}

// lanes: [[a, b]] sea lanes, indexes into places as roads are (roads hold no lane).
function buildField(places, roads, seedText, lanes = []) {
  const { fbm, hash } = noiseOf(seedText);
  const n = places.length, N = GW * GH;
  const land = places.map((p) => landOf(p.kind));

  const coast = places.filter((p) => SEASIDE.has(p.kind)), inland = places.filter((p) => !SEASIDE.has(p.kind));
  const mean = (ps) => [ps.reduce((s, p) => s + p.x, 0) / ps.length, ps.reduce((s, p) => s + p.y, 0) / ps.length];
  // The sea is the parchment map's (terrain.js): land about the places and along the roads, isles their own,
  // straits cut for the lanes; past the map's edge the same rule goes on. Rivers run the way the coasts lie.
  // (One sea beyond the coasts on one side drowned no strait and raised no isle: a player, Nov 17 2026.)
  let sea = null;
  if (coast.length) {
    const [cx, cy] = mean(coast), [ox, oy] = inland.length ? mean(inland) : [500, 320];
    const len = Math.hypot(cx - ox, cy - oy) || 1;
    sea = { dx: (cx - ox) / len, dy: (cy - oy) / len };
  }
  const chart = mapSea(places, roads, seedText, lanes), shore = shoreRule(places, fbm);
  const toRoad = roadDistance(chart.roadPts, DOM.x0, DOM.y0, GW, GH, C), MX = -DOM.x0 / C, MY = -DOM.y0 / C;
  const seaAt = (gx, gy, x, y, i) => {
    const mx = gx - MX, my = gy - MY;
    return mx >= 0 && my >= 0 && mx < 500 && my < 320 ? chart.sea[my * 500 + mx] : !shore(x, y, toRoad[i] * C);
  };

  // A lake beside another is its bay: Mirelake and the barge sunk in its shallows are one water.
  const lakes = places.filter((p) => p.kind === "lake");
  const lakeR = places.map((p) => (p.kind !== "lake" ? 0 : lakes.some((o) => o !== p && lakes.indexOf(o) > lakes.indexOf(p) && Math.hypot(o.x - p.x, o.y - p.y) < 70) ? 20 : 38));

  const id = new Uint8Array(N).fill(255), wet = new Uint8Array(N), height = new Float32Array(N), trees = new Float32Array(N), col = new Float32Array(N * 3), rawNear = new Float32Array(N);
  for (let gy = 0; gy < GH; gy++) for (let gx = 0; gx < GW; gx++) {
    const i = gy * GW + gx, x = DOM.x0 + gx * C + 1, y = DOM.y0 + gy * C + 1;
    const wx = x + (fbm(x / 90, y / 90) - 0.5) * 110, wy = y + (fbm(x / 90 + 40, y / 90 + 40) - 0.5) * 110;
    let best = 1e12, bi = 0, raw = 1e12, ri = 0, dry = 1e12, pool = false, sw = 0, sh = 0, sr = 0, st = 0, cr = 0, cg = 0, cb = 0, lake = false;
    for (let k = 0; k < n; k++) {
      const p = places[k], dx = wx - p.x, dy = wy - p.y, d2 = dx * dx + dy * dy;
      if (d2 < best) { best = d2; bi = k; }
      const rx = x - p.x, ry = y - p.y, r2 = rx * rx + ry * ry;
      if (r2 < raw) { raw = r2; ri = k; }
      const w = 1 / (d2 * d2 + 4e5), L = land[k];
      sw += w; sh += w * L[0]; sr += w * L[1]; cr += w * L[2]; cg += w * L[3]; cb += w * L[4]; st += w * L[5];
      if (lakeR[k]) lake ||= Math.hypot(rx + lakeR[k] * 0.4, ry + lakeR[k] * 0.55) < lakeR[k] * (1 + (fbm(x / 25, y / 25) - 0.5) * 0.8);
      else if (r2 < dry) dry = r2;
      if (BOGS.has(p.kind) && r2 > 144 && r2 < 2000) pool ||= fbm(x / 6 + k, y / 6) > 0.68;
    }
    const near = Math.sqrt(best), far = smooth(120, 260, near);
    const mix = (a, b) => a + (b - a) * far;
    let h = mix(sh / sw, WILD[0]), rug = mix(sr / sw, WILD[1]);
    col.set([mix(cr / sw, WILD[2]), mix(cg / sw, WILD[3]), mix(cb / sw, WILD[4])], i * 3);
    trees[i] = mix(st / sw, WILD[5]);
    const a = fbm(x / 80, y / 80), b = fbm(x / 28 + 7, y / 28 + 3), ridge = 1 - Math.abs(2 * b - 1);
    // Only rough land has ridges: the heath all in wrinkles read as crumpled paper.
    h = h * (0.55 + 0.9 * a) + rug * (a - 0.5) * 0.8 + Math.max(0, rug - 8) * ridge * ridge * 1.3;
    // A place stands on level ground.
    const flat = smooth(8, 38, Math.sqrt(raw));
    h = Math.max(0.6, land[ri][0] * 0.7 + 1 + (h - land[ri][0] * 0.7 - 1) * flat);
    height[i] = h; rawNear[i] = Math.sqrt(raw);
    if (near < 135 + (fbm(x / 40 + 3, y / 40) - 0.5) * 50) id[i] = bi;
    // Lakes and bog pools lie among the places, but not under one.
    wet[i] = ((lake || pool) && dry > 200) || seaAt(gx, gy, x, y, i) ? 1 : 0;
  }
  // Rivers: drawn as lines on a small canvas and read back as water.
  const stream = new Uint8Array(N);
  if (sea) {
    const toSea = (p) => p.x * sea.dx + p.y * sea.dy, waters = places.filter((p) => WATERS.has(p.kind));
    const bank = (p) => [p.x - (lakeR[places.indexOf(p)] ? 0 : 9), p.y - (lakeR[places.indexOf(p)] ? 0 : 6)];
    const rc = document.createElement("canvas");
    rc.width = GW; rc.height = GH;
    const r = rc.getContext("2d", { willReadFrequently: true });
    r.setTransform(1 / C, 0, 0, 1 / C, -DOM.x0 / C, -DOM.y0 / C);
    r.lineCap = r.lineJoin = "round"; r.strokeStyle = "#fff";
    const run = (pts, width) => {
      r.lineWidth = width; r.beginPath(); r.moveTo(...pts[0]);
      for (let k = 1; k < pts.length - 1; k++) r.quadraticCurveTo(...pts[k], (pts[k][0] + pts[k + 1][0]) / 2, (pts[k][1] + pts[k + 1][1]) / 2);
      r.lineTo(...pts[pts.length - 1]); r.stroke();
    };
    for (const p of waters) {
      const next = waters.filter((o) => toSea(o) > toSea(p) + 5 && Math.hypot(o.x - p.x, o.y - p.y) < 150).sort((a, b) => Math.hypot(a.x - p.x, a.y - p.y) - Math.hypot(b.x - p.x, b.y - p.y))[0];
      const [ax, ay] = bank(p), fed = waters.some((o) => o !== p && toSea(o) < toSea(p) - 5);
      if (next) {
        const [bx, by] = bank(next), len = Math.hypot(bx - ax, by - ay), bend = (hash(ax | 0, by | 0) - 0.5) * 0.35 * len;
        run([[ax, ay], [(ax + bx) / 2 - ((by - ay) / len) * bend, (ay + by) / 2 + ((bx - ax) / len) * bend], [bx, by]], fed ? 8 : 6);
        continue;
      }
      // The last of them runs out to the sea, winding, and aside from the places in its way (pushed back from them it stood still).
      const pts = [[ax, ay]];
      let x = ax, y = ay;
      for (let k = 0; k < 90 && x > DOM.x0 && x < DOM.x0 + DOM.w && y > DOM.y0 && y < DOM.y0 + DOM.h; k++) {
        const wind = (fbm(k / 3 + 5, 1.5) - 0.5) * 2.2;
        let vx = sea.dx - sea.dy * wind, vy = sea.dy + sea.dx * wind;
        for (const o of places) { const d = Math.hypot(x - o.x, y - o.y); if (o === p || d > 45) continue; const side = (sea.dx * (y - o.y) - sea.dy * (x - o.x) < 0 ? -1 : 1) * (45 - d) * 0.07; vx -= sea.dy * side; vy += sea.dx * side; }
        const v = Math.hypot(vx, vy);
        x += (vx / v) * 10; y += (vy / v) * 10;
        pts.push([x, y]);
        const gx = Math.floor((x - DOM.x0) / C), gy = Math.floor((y - DOM.y0) / C);
        if (k > 2 && gx >= 0 && gy >= 0 && gx < GW && gy < GH && wet[gy * GW + gx]) break; // into the sea
      }
      run(pts, 9);
    }
    const drawn = r.getImageData(0, 0, GW, GH).data;
    for (let i = 0; i < N; i++) if (drawn[i * 4] > 110 && !wet[i]) wet[i] = stream[i] = 1;
  }
  const toLand = distance(wet.map((w) => 1 - w), GW, GH), toWater = distance(wet, GW, GH);
  for (let i = 0; i < N; i++) height[i] = wet[i] ? -0.3 - Math.min(10, toLand[i] * 0.9) : 0.4 + height[i] * smooth(0, 10, toWater[i]);
  for (let pass = 0; pass < 2; pass++) {
    const src = height.slice();
    for (let gy = 1; gy < GH - 1; gy++) for (let gx = 1; gx < GW - 1; gx++) {
      const i = gy * GW + gx;
      height[i] = (src[i] * 4 + src[i - 1] + src[i + 1] + src[i - GW] + src[i + GW]) / 8;
    }
  }
  // A narrow stream stays under the water after the smoothing.
  for (let i = 0; i < N; i++) if (wet[i]) height[i] = Math.min(height[i], -0.7);

  // Colours and normals from the finished heights.
  const alb = new ImageData(GW, GH), nrm = new Uint8Array(N * 4);
  for (let gy = 0; gy < GH; gy++) for (let gx = 0; gx < GW; gx++) {
    const i = gy * GW + gx, x = DOM.x0 + gx * C, y = DOM.y0 + gy * C;
    const hx = (height[Math.min(N - 1, i + 1)] - height[Math.max(0, i - 1)]) / (2 * C), hy = (height[Math.min(N - 1, i + GW)] - height[Math.max(0, i - GW)]) / (2 * C);
    const len = Math.hypot(hx, 1, hy);
    nrm.set([(-hx / len * 0.5 + 0.5) * 255, (1 / len * 0.5 + 0.5) * 255, (-hy / len * 0.5 + 0.5) * 255, 255], i * 4);
    let [r, g, b] = col.subarray(i * 3, i * 3 + 3);
    const mottle = 0.86 + 0.28 * fbm(x / 18 + 9, y / 18 + 3), slope = Math.hypot(hx, hy);
    const rock = smooth(0.5, 1.05, slope), snow = smooth(50, 62, height[i] + 8 * fbm(x / 30, y / 30));
    const sand = wet[i] ? 1 : 1 - smooth(1, 3.5, toWater[i]);
    const to = (k, R, G, B) => { r += (R - r) * k; g += (G - g) * k; b += (B - b) * k; };
    to(rock, 122, 114, 102); to(snow, 236, 238, 240); to(sand * 0.75, 198, 184, 142);
    if (wet[i]) to(Math.min(1, toLand[i] / 14), 92, 110, 104);
    alb.data.set([r * mottle, g * mottle, b * mottle, 255], i * 4);
  }
  // Roads are drawn into the land's colours, so they lie on the relief.
  const small = document.createElement("canvas"), paint = document.createElement("canvas");
  small.width = GW; small.height = GH; small.getContext("2d").putImageData(alb, 0, 0);
  paint.width = DOM.w; paint.height = DOM.h;
  const ctx = paint.getContext("2d");
  ctx.drawImage(small, 0, 0, DOM.w, DOM.h);
  ctx.translate(-DOM.x0, -DOM.y0);
  ctx.lineCap = "round";
  // Worn roads are drawn bold and the little walked faint (202 alike were a tangle), and where a worn one
  // crosses a river a bridge carries it.
  const WEAR = [[0.6, 0.3], [0.8, 0.5], [1.1, 0.75], [1.6, 0.9]];
  const busy = new Uint8Array(N), deck = new Uint8Array(N), bends = {}, bridges = [];
  for (const [a, b, wear] of roads) {
    const A = places[a], B = places[b], len = Math.hypot(B.x - A.x, B.y - A.y);
    const bend = (hash(a * 31 + b, b * 17 + a) - 0.5) * 0.3 * len;
    const mx = (A.x + B.x) / 2 - ((B.y - A.y) / len) * bend, my = (A.y + B.y) / 2 + ((B.x - A.x) / len) * bend;
    bends[a + "|" + b] = [mx, my];
    ctx.beginPath(); ctx.moveTo(A.x, A.y); ctx.quadraticCurveTo(mx, my, B.x, B.y);
    const [width, alpha] = WEAR[wear];
    ctx.strokeStyle = `rgba(70,50,30,${alpha * 0.4})`; ctx.lineWidth = width + 1.1; ctx.stroke();
    ctx.strokeStyle = `rgba(226,206,160,${alpha})`; ctx.lineWidth = width; ctx.stroke();
    let run = null;
    for (let t = 0; t <= 1; t += 1.5 / len) {
      const u = 1 - t, x = u * u * A.x + 2 * u * t * mx + t * t * B.x, y = u * u * A.y + 2 * u * t * my + t * t * B.y;
      const gx = Math.round((x - DOM.x0) / C), gy = Math.round((y - DOM.y0) / C);
      for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) busy[(gy + dy) * GW + gx + dx] = 1;
      // A stretch of water between two banks, short enough to span.
      if (wet[gy * GW + gx]) { (run ||= []).push([x, y]); run.lake ||= !stream[gy * GW + gx]; }
      else if (run) { if (wear >= 2 && !run.lake && run.length > 1 && Math.hypot(x - run[0][0], y - run[0][1]) < 24) bridges.push(Object.assign(run, { wear })); run = null; }
    }
  }
  // Roads that cross side by side share the busiest one's bridge.
  const mid = (r) => r[r.length >> 1];
  bridges.sort((a, b) => b.wear - a.wear);
  for (let k = bridges.length - 1; k > 0; k--) if (bridges.slice(0, k).some((o) => Math.hypot(mid(o)[0] - mid(bridges[k])[0], mid(o)[1] - mid(bridges[k])[1]) < 30)) bridges.splice(k, 1);
  for (const run of bridges) for (const [x, y] of run) {
    const gx = Math.round((x - DOM.x0) / C), gy = Math.round((y - DOM.y0) / C);
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) deck[(gy + dy) * GW + gx + dx] = 1;
  }

  // Borders between provinces, as a distance the shader turns into a line.
  const edge = new Uint8Array(N);
  for (let gy = 1; gy < GH; gy++) for (let gx = 1; gx < GW; gx++) {
    const i = gy * GW + gx;
    if (wet[i]) continue;
    if ((!wet[i - 1] && id[i - 1] !== id[i]) || (!wet[i - GW] && id[i - GW] !== id[i])) edge[i] = 1;
  }
  const toEdge = softDistance(edge);
  const heightAt = (x, y) => {
    const fx = Math.min(GW - 1.001, Math.max(0, (x - DOM.x0 - 1) / C)), fy = Math.min(GH - 1.001, Math.max(0, (y - DOM.y0 - 1) / C));
    const gx = Math.floor(fx), gy = Math.floor(fy), i = gy * GW + gx, u = fx - gx, v = fy - gy;
    return height[i] * (1 - u) * (1 - v) + height[i + 1] * u * (1 - v) + height[i + GW] * (1 - u) * v + height[i + GW + 1] * u * v;
  };
  const cell = (x, y) => Math.min(GH - 1, Math.max(0, Math.floor((y - DOM.y0) / C))) * GW + Math.min(GW - 1, Math.max(0, Math.floor((x - DOM.x0) / C)));
  // A sea lane's way over the water, as the parchment map sails it.
  const sailed = {};
  lanes.forEach(([a, b], k) => { const pts = chart.ways[k].map((i) => [(i % 500) * 2 + 1, ((i / 500) | 0) * 2 + 1]); sailed[a + "|" + b] = pts; sailed[b + "|" + a] = pts.slice().reverse(); });
  // A point of the way between two places, along their road or lane where there is one.
  const along = (a, b, t) => {
    const way = sailed[a + "|" + b];
    if (way?.length > 1) { const k = Math.min(way.length - 1.001, t * (way.length - 1)), j = Math.floor(k), f = k - j; return [way[j][0] + (way[j + 1][0] - way[j][0]) * f, way[j][1] + (way[j + 1][1] - way[j][1]) * f]; }
    const A = places[a], B = places[b], m = bends[a + "|" + b] || bends[b + "|" + a] || [(A.x + B.x) / 2, (A.y + B.y) / 2], u = 1 - t;
    return [u * u * A.x + 2 * u * t * m[0] + t * t * B.x, u * u * A.y + 2 * u * t * m[1] + t * t * B.y];
  };
  // Where one stands: on the land, the water, or a bridge's deck.
  const standAt = (x, y) => (deck[cell(x, y)] ? 1.7 : Math.max(0, heightAt(x, y)));
  return { places, id, wet, height, trees, busy, rawNear, toLand, toEdge, paint, nrm, heightAt, standAt, cell, hash, along, bridges };
}

// The distance to the nearest marked cell, in map units, softened so a line drawn from it does not step with the cells.
function softDistance(edge) {
  const d = distance(edge, GW, GH);
  for (let pass = 0; pass < 2; pass++) {
    const src = d.slice();
    for (let i = GW + 1; i < GW * GH - GW - 1; i++) d[i] = (src[i] * 4 + src[i - 1] + src[i + 1] + src[i - GW] + src[i + GW]) / 8;
  }
  return d;
}

// ---- Shaders.

const COMMON = `
  uniform vec3 haze; varying vec3 vPos;
  float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
  float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
    return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + vec2(1., 1.)), f.x), f.y); }
  vec3 mist(vec3 col) {
    float m = max(max(-vPos.x, vPos.x - 1000.), max(-vPos.z, vPos.z - 640.));
    float d = length(cameraPosition - vPos);
    return mix(col, haze, max(smoothstep(40., 270., m), smoothstep(900., 2800., d) * .7));
  }`;
const VERT = `varying vec2 vUv; varying vec3 vPos;
  void main() { vUv = uv; vPos = position; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }`;
const LAND_FRAG = `precision highp float;
  uniform sampler2D albedo, normalTex, idTex, distTex, pal;
  uniform vec2 grid; uniform float mode, time, season, lines, wash; uniform vec3 sun;
  varying vec2 vUv;
  ${COMMON}
  vec4 palAt(vec2 uv, float row) { return texture2D(pal, vec2((texture2D(idTex, uv).r * 255. + .5) / 256., (row + .5) / 4.)); }
  // The palette blended between cells, so a province's edge is smooth though its ids are not.
  vec4 palBlend(float row) {
    vec2 p = vUv * grid - .5, f = fract(p), b = (floor(p) + .5) / grid, e = 1. / grid;
    return mix(mix(palAt(b, row), palAt(b + vec2(e.x, 0.), row), f.x), mix(palAt(b + vec2(0., e.y), row), palAt(b + e, row), f.x), f.y);
  }
  void main() {
    vec3 n = normalize(texture2D(normalTex, vUv).xyz * 2. - 1.);
    vec3 alb = texture2D(albedo, vUv).rgb;
    // Autumn russets the land, winter snows it over where it is not steep.
    if (season > 1.5 && season < 2.5) alb *= vec3(1.07, .96, .82);
    if (season > 2.5) alb = mix(alb, vec3(.88, .9, .94), .62 * smoothstep(.75, .95, n.y) * smoothstep(-.2, .6, vPos.y));
    vec3 col = alb * (.5 + .68 * max(dot(n, sun), 0.));
    vec4 own = palBlend(0.), flags = palBlend(1.), occ = palBlend(2.), d = texture2D(distTex, vUv);
    float land = smoothstep(-.4, .3, vPos.y), lum = dot(col, vec3(.3, .59, .11));
    float dProv = d.r * 255. / 12. + (1. - lines) * 99., dOwn = d.g * 255. / 12. + (1. - lines) * 99.;
    // A people's land is washed in its colour, deeper along its border.
    col = mix(col, own.rgb * (.4 + .95 * lum), own.a * mix(.14, .58, mode) * land * wash);
    col = mix(col, occ.rgb * (.4 + .95 * lum), occ.a * step(.5, fract((vPos.x + vPos.z) / 9.)) * .7 * land * wash);
    float band = (1. - smoothstep(1.5, mix(7., 13., mode), dOwn)) * own.a;
    col = mix(col, own.rgb * (.55 + .6 * lum), band * .6 * land * wash);
    col *= 1. - (1. - smoothstep(.7, 1.7, dProv)) * .28 * land;
    col = mix(col, mix(vec3(.13, .09, .06), own.rgb * .42, own.a), (1. - smoothstep(1.1, 2.3, dOwn)) * .92 * land * wash);
    // Scorched land lies black with embers in it.
    col = mix(col, vec3(.06, .05, .04) + vec3(.55, .2, .03) * smoothstep(.7, .9, noise(vPos.xz * .4)), flags.g * .6 * land);
    col += flags.r * (.11 + .03 * sin(time * 3.)) * land * wash;
    // In the land view the lands where the chosen good is found lie gilded.
    col = mix(col, vec3(.95, .78, .3) * (.45 + .8 * lum), flags.r * .5 * (1. - wash) * land);
    // Under fog of war: land the people is not in now is remembered, pale; land it knows nothing of lies under cloud.
    col = mix(col, vec3(lum * .9 + .12) * vec3(1.03, 1., .93), flags.b * .7);
    float drift = noise(vPos.xz * .011 + time * .012) * .6 + noise(vPos.xz * .045 - time * .02) * .4;
    col = mix(col, vec3(.84, .83, .78) * (.82 + .3 * drift), flags.a * .94);
    gl_FragColor = vec4(mist(col), 1.);
  }`;
const WATER_FRAG = `precision highp float;
  uniform sampler2D distTex; uniform float time; uniform vec3 sun;
  varying vec2 vUv;
  ${COMMON}
  void main() {
    float depth = texture2D(distTex, vUv).b * 255. / 8.;
    if (depth <= 0.02) discard;
    vec2 p = vPos.xz;
    float w = noise(p * .09 + vec2(time * .12, time * .07)) + .5 * noise(p * .23 - vec2(time * .1, 0.));
    vec3 col = mix(vec3(.36, .56, .56), vec3(.13, .27, .38), smoothstep(0., 24., depth));
    col += smoothstep(1.02, 1.3, w) * .1;
    float foam = smoothstep(.55, 1., sin(depth * 1.1 - time * 1.2 + w * 2.)) * (1. - smoothstep(0., 7., depth));
    col = mix(col, vec3(.93, .95, .92), foam * .55);
    gl_FragColor = vec4(mist(col), smoothstep(0., 2.2, depth) * .88);
  }`;

// ---- The scene.

function dataTexture(data, w, h, filter) {
  const t = new THREE.DataTexture(data, w, h, THREE.RGBAFormat);
  t.minFilter = t.magFilter = filter; t.needsUpdate = true;
  return t;
}

// Several shapes as one, each in a colour of its own (the instance's colour is laid over it).
function merge(...parts) {
  const pos = [], nor = [], col = [];
  for (const [geo, c] of parts) {
    const g = geo.index ? geo.toNonIndexed() : geo;
    pos.push(...g.attributes.position.array); nor.push(...g.attributes.normal.array);
    for (let i = 0; i < g.attributes.position.count; i++) col.push(...c);
  }
  const out = new THREE.BufferGeometry();
  out.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3)); out.setAttribute("normal", new THREE.Float32BufferAttribute(nor, 3)); out.setAttribute("color", new THREE.Float32BufferAttribute(col, 3));
  return out;
}

function buildScene() {
  const f = field, sun = new THREE.Vector3(-0.5, 0.72, -0.48).normalize(), haze = new THREE.Vector3(...HAZE);
  for (const o of [terrain, water]) if (o) { scene.remove(o); o.geometry.dispose(); }

  // One vertex every other cell.
  const MW = GW / 2, MH = Math.floor(GH / 2), pos = new Float32Array((MW + 1) * (MH + 1) * 3), uv = new Float32Array((MW + 1) * (MH + 1) * 2), index = new Uint32Array(MW * MH * 6);
  for (let j = 0; j <= MH; j++) for (let i = 0; i <= MW; i++) {
    const k = j * (MW + 1) + i, x = DOM.x0 + i * 2 * C + 1, y = DOM.y0 + j * 2 * C + 1;
    pos.set([x, f.heightAt(x, y), y], k * 3);
    uv.set([(x - DOM.x0) / DOM.w, (y - DOM.y0) / DOM.h], k * 2);
  }
  for (let j = 0, q = 0; j < MH; j++) for (let i = 0; i < MW; i++) {
    const a = j * (MW + 1) + i, b = a + 1, c = a + MW + 1, d = c + 1;
    index.set([a, c, b, b, c, d], q); q += 6;
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(uv, 2));
  geo.setIndex(new THREE.BufferAttribute(index, 1));

  const albedo = new THREE.CanvasTexture(f.paint);
  albedo.flipY = false; albedo.anisotropy = 8;
  const idData = new Uint8Array(GW * GH * 4);
  for (let i = 0; i < GW * GH; i++) idData[i * 4] = f.id[i];
  f.dist = new Uint8Array(GW * GH * 4);
  for (let i = 0; i < GW * GH; i++) { f.dist[i * 4] = Math.min(255, f.toEdge[i] * C * 12); f.dist[i * 4 + 2] = f.wet[i] ? Math.min(255, Math.max(1, f.toLand[i] * C * 8)) : 0; }
  distTex = dataTexture(f.dist, GW, GH, THREE.LinearFilter);
  pal = new Uint8Array(256 * 4 * 4);
  palTex = dataTexture(pal, 256, 4, THREE.NearestFilter);
  const uniforms = {
    albedo: { value: albedo }, normalTex: { value: dataTexture(f.nrm, GW, GH, THREE.LinearFilter) }, idTex: { value: dataTexture(idData, GW, GH, THREE.NearestFilter) },
    distTex: { value: distTex }, pal: { value: palTex }, grid: { value: new THREE.Vector2(GW, GH) }, mode: { value: mode }, time: { value: 0 }, season: { value: 0 }, lines: { value: 1 }, wash: { value: 1 }, sun: { value: sun }, haze: { value: haze },
  };
  terrain = new THREE.Mesh(geo, new THREE.ShaderMaterial({ uniforms, vertexShader: VERT, fragmentShader: LAND_FRAG }));
  terrain.frustumCulled = false;
  scene.add(terrain);

  const sea = new THREE.PlaneGeometry(DOM.w, DOM.h).rotateX(-Math.PI / 2).translate(DOM.x0 + DOM.w / 2, 0, DOM.y0 + DOM.h / 2);
  const suv = sea.attributes.uv;
  for (let i = 0; i < suv.count; i++) suv.setY(i, 1 - suv.getY(i));
  water = new THREE.Mesh(sea, new THREE.ShaderMaterial({ uniforms, vertexShader: VERT, fragmentShader: WATER_FRAG, transparent: true, depthWrite: false }));
  scene.add(water);

  // Woods: a tree where the land is wooded, off the roads and out of the villages.
  const spots = [], m = new THREE.Matrix4(), q = new THREE.Quaternion(), tint = new THREE.Color(), up = new THREE.Vector3(0, 1, 0);
  for (let y = -60; y < 700; y += 5.5) for (let x = -60; x < 1060; x += 5.5) {
    const jx = x + (f.hash(x * 7 | 0, y * 13 | 0) - 0.5) * 5.5, jy = y + (f.hash(x * 11 | 0, y * 5 | 0) - 0.5) * 5.5, i = f.cell(jx, jy);
    if (f.wet[i] || f.busy[i] || f.rawNear[i] < 20 || f.height[i] > 46 || (fogged && f.id[i] === 255)) continue;
    if (f.trees[i] > 0.22 && f.hash(i, 77) < Math.pow(f.trees[i], 1.3)) spots.push([jx, jy, f.hash(i, 5), f.height[i] > 16 || f.hash(i, 31) < 0.55]);
  }
  // A fir is a trunk under three skirts of boughs, a broadleaf a trunk under a rough crown; each kind is one mesh.
  const season = +(query.get("season") ?? Math.floor(((Math.floor(state.tick / 24) % 365) * 4) / 365));
  const skirt = (r, h, y) => new THREE.ConeGeometry(r, h, 5, 1, true).translate(0, y + h / 2, 0), trunk = (h) => new THREE.CylinderGeometry(0.22, 0.32, h, 3, 1, true).translate(0, h / 2, 0);
  const fir = merge([skirt(1.9, 2.6, 0.5), [0.86, 0.9, 0.86]], [skirt(1.45, 2.2, 2.2), [1, 1, 1]], [skirt(0.95, 2, 3.6), [1.12, 1.14, 1.08]]);
  const crown = (r, x, y, z) => new THREE.IcosahedronGeometry(r, 0).scale(1, 0.82, 1).translate(x, y, z);
  const leaf = merge([trunk(2.2), [0.5, 0.36, 0.24]], [crown(1.75, 0, 3.2, 0), [1, 1, 1]], [crown(1.15, 0.95, 2.8, 0.5), [0.86, 0.88, 0.84]]);
  const firs = spots.filter((t) => t[3]), leaves = spots.filter((t) => !t[3]);
  const wood = (geo, list, colour) => {
    const mesh = new THREE.InstancedMesh(geo, new THREE.MeshLambertMaterial({ vertexColors: true }), list.length);
    list.forEach(([x, y, h], k) => {
      const s = 0.7 + h * 0.7;
      mesh.setMatrixAt(k, m.compose(new THREE.Vector3(x, f.heightAt(x, y) - 0.2, y), q.setFromAxisAngle(up, h * 40), new THREE.Vector3(s, s * (0.9 + h * 0.5), s)));
      mesh.setColorAt(k, tint.setRGB(...colour(h, f.hash(x * 3 | 0, y * 3 | 0))));
    });
    mesh.frustumCulled = false;
    return mesh;
  };
  // Broadleaves turn in autumn and stand bare and grey in winter; firs keep their green under the snow.
  const woods = new THREE.Group();
  woods.add(wood(fir, firs, (h) => season === 3 ? [0.42 + h * 0.1, 0.52 + h * 0.1, 0.5 + h * 0.08] : [0.13 + h * 0.07, 0.27 + h * 0.1, 0.13 + h * 0.04]),
    wood(leaf, leaves, (h, v) => season === 2 ? [0.42 + v * 0.2, 0.3 + h * 0.12, 0.1] : season === 3 ? [0.36 + h * 0.06, 0.33 + h * 0.05, 0.31] : season === 0 ? [0.3 + h * 0.1, 0.46 + v * 0.1, 0.16] : [0.2 + h * 0.08, 0.38 + v * 0.1, 0.12]));
  if (f.woods) scene.remove(f.woods);
  scene.add((f.woods = woods));

  // Bridges: a plank deck from bank to bank on stone piers.
  const parts = [];
  for (const run of f.bridges) {
    const [ax, ay] = run[0], [bx, by] = run[run.length - 1], len = Math.hypot(bx - ax, by - ay) + 7, turn = -Math.atan2(by - ay, bx - ax), cx = (ax + bx) / 2, cy = (ay + by) / 2;
    parts.push([cx, 1.2, cy, len, 0.5, 3.4, turn, [0.5, 0.36, 0.22]]);
    for (const side of [-1, 1]) parts.push([cx + Math.sin(turn) * 1.6 * side, 1.7, cy + Math.cos(turn) * 1.6 * side, len, 0.6, 0.3, turn, [0.36, 0.25, 0.15]]);
    const piers = Math.max(2, Math.round(len / 7));
    for (let k = 0; k < piers; k++) { const t = (k + 0.5) / piers - 0.5; parts.push([cx + Math.cos(turn) * len * t, -3, cy - Math.sin(turn) * len * t, 1.1, 4.2, 3.8, turn, [0.55, 0.53, 0.5]]); }
  }
  const spans = new THREE.InstancedMesh(new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0), new THREE.MeshLambertMaterial(), parts.length);
  parts.forEach(([x, y, z, w, h, d, turn, col], k) => { spans.setMatrixAt(k, m.compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromAxisAngle(up, turn), new THREE.Vector3(w, h, d))); spans.setColorAt(k, tint.setRGB(...col)); });
  spans.frustumCulled = false;
  if (f.spans) scene.remove(f.spans);
  scene.add((f.spans = spans));
}

// ---- Folk, creatures and wagons: pawns that stand before their place or walk the road between two.

const UPRIGHT = new Set(["skeleton", "bone_knight", "wight", "unburied", "drowned", "ashen", "wraith", "orc", "troll", "weir_troll", "bandit", "highwayman", "sellsword", "oathsworn", "moneyer", "collier", "brazen_warden", "colossus", "wrecker", "reaver", "unbound", "silted_dead", "ghoul", "bog_sleeper"]);
const hashOf = (s) => { let h = 7; for (const ch of String(s)) h = Math.imul(h ^ ch.charCodeAt(0), 16777619); return ((h >>> 0) % 1000) / 1000; };
const clock = { at: 0, tick: 0, rate: 0 }, spots = {};
let tokens = [], pawns = null, chosen = null;
let landGood = null;

function tokenTargets(now) {
  const t = state.tick + Math.min(2, clock.rate * (now - clock.at)), index = field.index, out = [], stand = {};
  const walk = (s, from, to, f) => { const [x, y] = field.along(index[from], index[to], Math.min(1, Math.max(0, f))); s.at = [x + (hashOf(s.id) - 0.5) * 5, y + (hashOf(s.id + "y") - 0.5) * 5]; s.to = to; s.sea = (state.lanes || []).some(([a, b]) => (a === from && b === to) || (a === to && b === from)); out.push(s); };
  // A creature or wagon on its way walks from where it was to where it heads (half an hour a map unit).
  const roam = (s, m) => {
    if (!(m.place in index)) return;
    const stops = [m.place, ...(m.way || [])].filter((pid) => pid in index);
    if (stops.length > 1 && m.busy_until > state.tick) {
      // Along the roads it takes, each stretch as long as it lies on the map.
      const xy = stops.map((pid) => field.places[index[pid]]), legs = xy.slice(1).map((b, k) => Math.hypot(b.x - xy[k].x, b.y - xy[k].y) + 0.01);
      let d = Math.min(1, Math.max(0, (t - m.set_out) / Math.max(1, m.busy_until - m.set_out))) * legs.reduce((a, b) => a + b, 0), k = 0;
      while (k < legs.length - 1 && d > legs[k]) d -= legs[k++];
      return walk(s, stops[k], stops[k + 1], d / legs[k]);
    }
    const a = state.places[m.place], b = state.places[m.heading];
    if (b && m.heading in index && m.busy_until > state.tick) walk(s, m.place, m.heading, 1 - (m.busy_until - t) / Math.max(1, Math.hypot(a.x - b.x, a.y - b.y) * 0.5));
    else (stand[m.place] ||= []).push(s);
  };
  // On the stage folk and creatures are its own (faces, names, cards); the wagons are the map's.
  for (const c of host ? [] : Object.values(state.characters)) {
    if (!c.alive || !(c.place in index)) continue;
    const a = c.activity, s = { id: c.id, c, rank: c.player ? 0 : 1 };
    if (a?.action?.verb === "move" && a.action.to in index) walk(s, c.place, a.action.to, (t - a.started) / Math.max(1, a.ends - a.started));
    else (stand[c.place] ||= []).push(s);
  }
  for (const [fid, f] of Object.entries(state.factions)) for (const w of show.wagons ? f.wagons || [] : []) roam({ id: "w" + fid + w.id, w, fid, rank: 2 }, w);
  for (const m of host ? [] : state.creatures) roam({ id: "m" + m.id, m, rank: m.faction ? 3 : 4 }, m);
  for (const [pid, list] of Object.entries(stand)) {
    const pl = field.places[index[pid]];
    list.sort((a, b) => a.rank - b.rank || (a.id < b.id ? -1 : 1)).forEach((s, i) => {
      const per = 9, row = Math.floor(i / per), n = Math.min(per, list.length - row * per);
      const ang = Math.PI / 2 + ((i % per) - (n - 1) / 2) * 0.36 + (row % 2) * 0.18, r = 19 + row * 6;
      s.at = [pl.x + Math.cos(ang) * r, pl.y + Math.sin(ang) * r * 0.85];
      out.push(s);
    });
  }
  return out;
}

function drawTokens(now, dt) {
  if (!pawns) {
    const mesh = (geo, vertexColors = false, side = THREE.FrontSide) => { const m = new THREE.InstancedMesh(geo, new THREE.MeshLambertMaterial({ vertexColors, side }), 900); m.frustumCulled = false; scene.add(m); return m; };
    pawns = { cone: mesh(new THREE.ConeGeometry(1.15, 3.4, 8).translate(0, 1.7, 0)), ball: mesh(new THREE.SphereGeometry(0.85, 10, 8).translate(0, 3.7, 0)), box: mesh(new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0)),
      wheel: mesh(merge([new THREE.CylinderGeometry(0.5, 0.5, 0.14, 12).rotateX(Math.PI / 2), [1, 1, 1]], [new THREE.CylinderGeometry(0.16, 0.16, 0.22, 6).rotateX(Math.PI / 2), [1.7, 1.5, 1.2]]), true),
      hoop: mesh(new THREE.CylinderGeometry(1, 1, 1, 10, 1, false, 0, Math.PI).rotateZ(Math.PI / 2), false, THREE.DoubleSide) };
  }
  tokens = tokenTargets(now);
  const k = 1 - Math.exp(-dt / 350), size = Math.min(3.4, Math.max(1.5, cam.dist / 240));
  const m = new THREE.Matrix4(), q = new THREE.Quaternion(), c = new THREE.Color(), n = { cone: 0, ball: 0, box: 0, wheel: 0, hoop: 0 }, up = new THREE.Vector3(0, 1, 0), turned = new THREE.Quaternion(), off = new THREE.Vector3();
  // A piece of a thing that faces its road: set out from its middle along the way it heads.
  const part = (kind, s, u, lx, ly, lz, sx, sy, sz, col) => {
    if (n[kind] >= 900) return;
    off.set(lx * u, ly * u, lz * u).applyQuaternion(turned);
    pawns[kind].setMatrixAt(n[kind], m.compose(new THREE.Vector3(s.x + off.x, s.h + off.y, s.y + off.z), turned, new THREE.Vector3(sx * u, sy * u, sz * u))); pawns[kind].setColorAt(n[kind]++, c.set(col));
  };
  const put = (kind, x, y, z, sx, sy, sz, col) => { if (n[kind] >= 900) return; pawns[kind].setMatrixAt(n[kind], m.compose(new THREE.Vector3(x, y, z), q, new THREE.Vector3(sx, sy, sz))); pawns[kind].setColorAt(n[kind]++, c.set(col)); };
  for (const s of tokens) {
    const at = (spots[s.id] ||= { x: s.at[0], y: s.at[1] });
    const mx = (s.at[0] - at.x) * k, my = (s.at[1] - at.y) * k;
    if (Math.hypot(mx, my) > 0.002) at.dir = Math.atan2(my, mx);
    at.x += mx; at.y += my; at.seen = now;
    s.x = at.x; s.y = at.y; s.h = field.standAt(at.x, at.y);
    const big = (s.id === chosen ? 1.35 : 1) * size, people = s.c?.faction || s.m?.faction || s.fid, col = people ? factionColor[people] || "#888" : "#6a5a48";
    if (s.c) { put("cone", s.x, s.h, s.y, big, big, big, col); put("ball", s.x, s.h, s.y, big, big, big, s.id === chosen ? "#ffffff" : s.c.player ? "#f2c84b" : "#dcb893"); }
    else if (s.w && s.sea) {
      // A wagon's goods crossing a sea lane go in its people's ship: a hull, a mast, a sail in their colour.
      const u = 0.95 * big, bob = Math.sin(now / 420 + hashOf(s.id) * 6) * 0.15;
      turned.setFromAxisAngle(up, -(at.dir ?? hashOf(s.id) * 6));
      part("box", s, u, 0, 0.3 + bob, 0, 4.2, 0.7, 1.5, "#6b4a2c");
      part("box", s, u, 2.4, 0.45 + bob, 0, 0.9, 0.5, 0.9, "#6b4a2c");
      part("box", s, u, 0, 2.2 + bob, 0, 0.12, 3.4, 0.12, "#4a3422");
      part("box", s, u, 0, 2.6 + bob, 0, 0.08, 2.0, 2.2, col);
    }
    else if (s.w) {
      // A wagon: a bed on four wheels under a hooped cover with a band in its people's colour, an ox in the shafts.
      const u = 0.95 * big, going = s.to ? Math.sin(now / 130 + hashOf(s.id) * 6) : 0;
      turned.setFromAxisAngle(up, -(at.dir ?? hashOf(s.id) * 6));
      part("box", s, u, -0.2, 0.5, 0, 3.3, 0.22, 1.6, "#6b4a2c");
      for (const z of [-0.8, 0.8]) part("box", s, u, -0.2, 0.7, z, 3.3, 0.5, 0.1, col);
      for (const x of [-1.85, 1.45]) part("box", s, u, x, 0.7, 0, 0.1, 0.5, 1.6, "#7a5634");
      part("hoop", s, u, -0.2, 1.15, 0, 2.9, 1.2, 0.84, "#ece2c6");
      part("hoop", s, u, -0.2, 1.15, 0, 0.5, 1.24, 0.88, col);
      for (const x of [-1.25, 0.85]) for (const z of [-0.95, 0.95]) part("wheel", s, u, x, 0.5, z, 1, 1, 1, "#4a3422");
      for (const z of [-0.36, 0.36]) part("box", s, u, 2.3, 0.72, z, 1.9, 0.07, 0.07, "#5a3e26");
      part("box", s, u, 2.75, 0.55, 0, 1.5, 0.72, 0.62, "#7d5b3a");
      part("box", s, u, 3.62, 0.86 + going * 0.03, 0, 0.5, 0.46, 0.42, "#6e4f32");
      for (const z of [-0.2, 0.2]) part("box", s, u, 3.75, 1.3, z, 0.06, 0.2, 0.06, "#e8e0cc");
      [[2.2, -0.2, 1], [2.2, 0.2, -1], [3.25, -0.2, -1], [3.25, 0.2, 1]].forEach(([x, z, ph]) => part("box", s, u, x + going * ph * 0.12, 0, z, 0.17, 0.58, 0.17, "#5e442b"));
    }
    else if (s.m.faction || UPRIGHT.has(s.m.kind)) { put("cone", s.x, s.h, s.y, 0.7 * big, 0.7 * big, 0.7 * big, col); put("ball", s.x, s.h, s.y, 0.7 * big, 0.7 * big, 0.7 * big, s.m.faction ? "#9a968c" : "#b9c4a8"); }
    else put("box", s.x, s.h, s.y, 2.2 * big, 1.1 * big, 1.1 * big, "#5c4630");
  }
  for (const key in n) { pawns[key].count = n[key]; pawns[key].instanceMatrix.needsUpdate = true; if (pawns[key].instanceColor) pawns[key].instanceColor.needsUpdate = true; }
  for (const id in spots) if (spots[id].seen !== now) delete spots[id];
}

// The pawn under a point of the screen.
function tokenAt(sx, sy) {
  const v = new THREE.Vector3(), size = Math.min(3.4, Math.max(1.5, cam.dist / 240));
  let best = null, near = 16;
  for (const s of tokens) {
    v.set(s.x, s.h + 2 * size, s.y).project(camera);
    const d = Math.hypot((v.x * 0.5 + 0.5) * view.w - sx, (-v.y * 0.5 + 0.5) * view.h - sy);
    if (v.z < 1 && d < near) { near = d; best = s; }
  }
  return best;
}
const words = (s) => String(s).replace(/_/g, " ");
const tokenName = (s) => (s.c ? s.c.name : s.w ? `Wagon of ${state.factions[s.fid]?.name}` : words(s.m.kind) + (s.m.faction ? ` of ${state.factions[s.m.faction]?.name}` : ""));

// Wagons' ways in the trade view: a band in its people's colour from where each is to where it heads, and on round the stops its voice set.
const ways = new THREE.Group();
function drawWays() {
  for (const o of ways.children) o.geometry.dispose();
  ways.clear();
  const index = field.index, band = (pts, lift, col) => {
    const pos = [], idx = [];
    pts.forEach(([x, y], k) => {
      const [ax, ay] = pts[Math.max(0, k - 1)], [bx, by] = pts[Math.min(pts.length - 1, k + 1)], len = Math.hypot(bx - ax, by - ay) || 1, nx = (-(by - ay) / len) * 1.3, ny = ((bx - ax) / len) * 1.3;
      const h = Math.max(0, field.heightAt(x, y)) + lift(k / (pts.length - 1));
      pos.push(x + nx, h, y + ny, x - nx, h, y - ny);
      if (k) idx.push(2 * k - 2, 2 * k - 1, 2 * k, 2 * k, 2 * k - 1, 2 * k + 1);
    });
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    geo.setIndex(idx);
    ways.add(new THREE.Mesh(geo, new THREE.MeshBasicMaterial({ color: col, side: THREE.DoubleSide, transparent: true, opacity: 0.9, fog: false })));
  };
  // The war view: a red arc between the homes of two peoples at war.
  if (mode === 3) for (const [fid, f] of Object.entries(state.factions)) for (const foe of f.hostile || []) {
    const a = field.places[index[f.home]], b = field.places[index[state.factions[foe]?.home]];
    if (!a || !b || fid > foe) continue;
    const n = Math.ceil(Math.hypot(b.x - a.x, b.y - a.y) / 6);
    band(Array.from({ length: n + 1 }, (_, j) => [a.x + ((b.x - a.x) * j) / n, a.y + ((b.y - a.y) * j) / n]), (t) => 14 + 45 * Math.sin(Math.PI * t), "#c8281e");
  }
  if (mode !== 2) return;
  for (const [fid, f] of Object.entries(state.factions)) for (const w of f.wagons || []) {
    const stops = [w.place, ...(w.way?.length && w.heading ? w.way : [w.heading]), ...(w.route || [])].filter((pid, k, all) => pid in index && pid !== all[k - 1]), pts = [];
    for (let k = 0; k + 1 < stops.length; k++) {
      // A point every few units, so the band keeps to the ground over hills.
      const A = field.places[index[stops[k]]], B = field.places[index[stops[k + 1]]], n = Math.ceil(Math.hypot(B.x - A.x, B.y - A.y) / 5);
      for (let j = 0; j <= n; j++) pts.push(field.along(index[stops[k]], index[stops[k + 1]], j / n));
    }
    if (pts.length > 1) band(pts, () => 1.2, factionColor[fid]);
  }
}

// Houses stand for a place's buildings; a people's home has its keep.
// What a building is on the map, by its kind: a tower, a house of prayer, a hall, a works or a cottage.
const SHAPES = [[/tower|watch|lookout|beacon|lighthouse/, "tower"], [/church|chapel|shrine|temple|cathedral|abbey|sanct|ossuary|crypt/, "chapel"], [/hall|tavern|inn|barracks|storehouse|guild|market|library|court|gaol|brothel|lantern/, "hall"], [/mine|pit|quarry|kiln|forge|smith|mill|saw|cutting|burn|tannery|brew/, "works"]];
const shapeOf = (kind) => SHAPES.find(([re]) => re.test(kind))?.[1] || "cottage";
let shapes = null;

function buildSettlements() {
  things.clear();
  const box = (w, h, d, x, y, z) => new THREE.BoxGeometry(w, h, d).translate(x, y, z);
  if (!shapes) {
    // A roof with a ridge: two slopes and two gable ends over a unit of ground.
    const g = new THREE.BufferGeometry(), A = [-0.56, 0, -0.6], B = [0.56, 0, -0.6], C = [0.56, 0, 0.6], D = [-0.56, 0, 0.6], E = [-0.56, 1, 0], F = [0.56, 1, 0];
    g.setAttribute("position", new THREE.Float32BufferAttribute([D, C, F, D, F, E, B, A, E, B, E, F, A, D, E, C, B, F].flat(), 3)); g.computeVertexNormals();
    const dark = [0.34, 0.25, 0.18], pane = [0.3, 0.32, 0.4];
    shapes = {
      // Walls with a door and windows front and back, and a chimney that stands through the roof.
      body: merge([box(1, 1, 1, 0, 0.5, 0), [1, 1, 1]], [box(0.2, 0.55, 0.04, 0.12, 0.275, 0.51), dark], [box(0.16, 0.2, 0.04, -0.26, 0.58, 0.51), pane], [box(0.16, 0.2, 0.04, 0.26, 0.58, -0.51), pane], [box(0.16, 0.2, 0.04, -0.2, 0.58, -0.51), pane],
        [box(1.04, 0.12, 1.04, 0, 0.06, 0), [0.7, 0.68, 0.66]], [box(0.13, 0.75, 0.16, 0.3, 1.3, 0.12), [0.62, 0.58, 0.55]]),
      box: new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0),
      gable: g,
      spire: new THREE.ConeGeometry(0.75, 1, 4).rotateY(Math.PI / 4).translate(0, 0.5, 0),
    };
  }
  const list = { body: [], box: [], gable: [], spire: [] }, STONE = [0.72, 0.68, 0.6], PLASTER = [0.82, 0.75, 0.62], TIMBER = [0.5, 0.36, 0.24];
  const put = (kind, x, y, z, w, h, d, turn, col) => list[kind].push([x, y, z, w, h, d, turn, col]);
  field.places.forEach((pl) => {
    const p = pl.p, home = Object.entries(state.factions).find(([, f]) => f.home === pl.pid)?.[0];
    const count = Math.min(16, Math.ceil(Math.sqrt(p.buildings.length) * 1.7));
    if (home) {
      // A people's home: a keep with a turret at each corner, roofed in its colour, and its banner over all.
      const y = field.heightAt(pl.x, pl.y), col = new THREE.Color(factionColor[home]).toArray(), dim = col.map((v) => v * 0.75);
      put("box", pl.x, y, pl.y, 5, 7.5, 5, 0.3, STONE);
      put("box", pl.x, y + 7.5, pl.y, 5.5, 0.7, 5.5, 0.3, STONE.map((v) => v * 0.9));
      put("spire", pl.x, y + 8.2, pl.y, 4.2, 3.6, 4.2, 0.3, dim);
      for (const [dx, dz] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
        const tx = pl.x + (dx * Math.cos(0.3) + dz * Math.sin(0.3)) * 2.7, tz = pl.y + (dz * Math.cos(0.3) - dx * Math.sin(0.3)) * 2.7;
        put("box", tx, y, tz, 1.7, 9, 1.7, 0.3, STONE.map((v) => v * 0.94));
        put("spire", tx, y + 9, tz, 1.9, 2.6, 1.9, 0.3, col);
      }
      put("box", pl.x, y + 11.6, pl.y, 0.22, 4.4, 0.22, 0, TIMBER);
      put("box", pl.x + 1.3, y + 14.2, pl.y, 2.5, 1.6, 0.12, 0, col);
    }
    for (let k = 0; k < count; k++) {
      const b = p.buildings[Math.floor((k * p.buildings.length) / count)], r = (home ? 9 : 2.5) + 3.3 * Math.sqrt(k), a = k * 2.4 + field.hash(pl.x | 0, k) * 0.6;
      const x = pl.x + Math.cos(a) * r, z = pl.y + Math.sin(a) * r * 0.85;
      if (field.wet[field.cell(x, z)]) continue;
      const y = field.heightAt(x, z) - 0.3, s = 0.8 + field.hash(k, pl.y | 0) * 0.5, turn = field.hash(k, 9) * 3;
      const owner = b.faction || p.owner, roof = owner ? new THREE.Color(factionColor[owner]).multiplyScalar(0.75).toArray() : [0.36, 0.25, 0.16];
      const shape = shapeOf(b.kind), wall = field.hash(k, 21) < 0.4 ? STONE : PLASTER;
      if (shape === "tower") {
        put("box", x, y, z, 1.7 * s, 5.4 * s, 1.7 * s, turn, STONE);
        put("box", x, y + 5.4 * s, z, 2.1 * s, 0.5 * s, 2.1 * s, turn, TIMBER);
        put("spire", x, y + 5.9 * s, z, 1.9 * s, 1.8 * s, 1.9 * s, turn, roof);
        continue;
      }
      const [w, h, d] = shape === "hall" ? [4.6, 2.5, 2.8] : shape === "chapel" ? [3.8, 2.6, 2.3] : shape === "works" ? [3.2, 1.7, 2.6] : [3, 2, 2.3];
      put("body", x, y, z, w * s, h * s, d * s, turn, shape === "works" ? TIMBER.map((v) => v * 1.25) : shape === "chapel" ? STONE : wall);
      put("gable", x, y + h * s, z, w * s, (shape === "chapel" ? 2.3 : shape === "works" ? 1.1 : 1.6) * s, d * s, turn, shape === "works" ? roof.map((v) => v * 0.6 + 0.08) : roof);
      if (shape === "chapel") {
        const tx = x - Math.cos(turn) * (w / 2 + 0.6) * s, tz = z + Math.sin(turn) * (w / 2 + 0.6) * s;
        put("box", tx, y, tz, 1.5 * s, 4.6 * s, 1.5 * s, turn, STONE);
        put("spire", tx, y + 4.6 * s, tz, 1.6 * s, 3 * s, 1.6 * s, turn, roof);
      }
    }
  });
  const m = new THREE.Matrix4(), q = new THREE.Quaternion(), up = new THREE.Vector3(0, 1, 0), c = new THREE.Color();
  for (const [kind, rows] of Object.entries(list)) {
    const mesh = new THREE.InstancedMesh(shapes[kind], new THREE.MeshLambertMaterial({ vertexColors: kind === "body", side: kind === "gable" ? THREE.DoubleSide : THREE.FrontSide }), rows.length);
    rows.forEach(([x, y, z, w, h, d, turn, col], k) => { mesh.setMatrixAt(k, m.compose(new THREE.Vector3(x, y, z), q.setFromAxisAngle(up, turn), new THREE.Vector3(w, h, d))); mesh.setColorAt(k, c.setRGB(...col)); });
    mesh.frustumCulled = false;
    things.add(mesh);
  }
}

// One's own people: on the Map tab the one the code speaks for, alone the one named in the address.
const mine = () => (host ? [...myPeoples.keys()].find((f) => state.factions[f]) : query.get("code")) || "";
const standWith = (a, b) => state.relations?.[a < b ? `${a}|${b}` : `${b}|${a}`] || 0;
const mix = (a, b, t) => "#" + hexRgb(a).map((v, i) => Math.round(v + (hexRgb(b)[i] - v) * t).toString(16).padStart(2, "0")).join("");
// A people's colour on the land: its own, or in the Diplomacy view how it stands with one's own people
// (red to green through grey; dark red at war, blue allied).
function landColor(fid) {
  const me = mine();
  if (mode !== 4 || !me || fid === me) return factionColor[fid] || "#888888";
  const f = state.factions[me] || {};
  if (f.hostile?.includes(fid)) return "#8a1f1a";
  if (f.allies?.includes(fid)) return "#4a8fd0";
  const r = standWith(me, fid);
  return r < 0 ? mix("#8f8a80", "#d0553a", Math.min(1, -r / 60)) : mix("#8f8a80", "#6fb04f", Math.min(1, r / 60));
}

// Whose land each province is: the palette's rows are owner, marks (r: pointed at or chosen), occupier.
function paintPeoples() {
  const f = field, owners = f.places.map((pl) => pl.p.owner || "");
  pal.fill(0);
  f.places.forEach((pl, k) => {
    const o = pl.p.owner && hexRgb(landColor(pl.p.owner)), occ = pl.p.occupier && hexRgb(landColor(pl.p.occupier));
    if (o) pal.set([...o, 255], k * 4);
    pal[(256 + k) * 4] = k === picked || (mode === 0 && landGood && (pl.p.resources || []).some((r) => r.item === landGood)) ? 255 : k === hovered ? 150 : 0;
    pal[(256 + k) * 4 + 1] = pl.p.scorched > state.tick ? 255 : 0;
    // The fogged state marks a place its people is away from with when they last saw it.
    pal[(256 + k) * 4 + 2] = "seen" in pl.p ? (pl.p.seen == null ? 255 : 150) : 0;
    if (occ) pal.set([...occ, 255], (512 + k) * 4);
  });
  pal[(256 + 255) * 4 + 3] = fogged ? 255 : 0;
  palTex.needsUpdate = true;
  const key = owners.join();
  if (key === f.ownersKey) return;
  f.ownersKey = key;
  // The sea is everyone's, so a coast is not lined.
  const of = (i) => (f.id[i] === 255 ? "" : owners[f.id[i]]), edge = new Uint8Array(GW * GH);
  for (let gy = 1; gy < GH; gy++) for (let gx = 1; gx < GW; gx++) {
    const i = gy * GW + gx;
    if (f.wet[i]) continue;
    if ((!f.wet[i - 1] && of(i - 1) !== of(i)) || (!f.wet[i - GW] && of(i - GW) !== of(i))) edge[i] = 1;
  }
  const d = softDistance(edge);
  for (let i = 0; i < GW * GH; i++) f.dist[i * 4 + 1] = Math.min(255, d[i] * C * 12);
  distTex.needsUpdate = true;
}

// What a place's works yield: the goods of its resources that a building works.
const worksOf = (p) => [...new Set((p.resources || []).filter((r) => r.building != null).map((r) => words(r.item)))];

function buildLabels() {
  const box = $("#m3-labels");
  box.innerHTML = "";
  // How many places yield each good: a label names a place's rarest goods first (49 ossuaries made every
  // other place read "bones" in the lab, Nov 10 2026).
  const common = {};
  for (const pl of field.places) for (const g of worksOf(pl.p)) common[g] = (common[g] || 0) + 1;

  labels = field.places.map((pl, k) => {
    const home = Object.entries(state.factions).find(([, f]) => f.home === pl.pid)?.[1];
    const el = document.createElement("div");
    el.className = "lbl" + (home ? " home" : "");
    const folk = Object.values(state.characters).filter((c) => c.alive && c.place === pl.pid).length;
    const market = state.markets?.[pl.pid], works = worksOf(pl.p).sort((a, b) => common[a] - common[b]);
    // The trade view names markets with their purses and works with what they yield; the rest stand back.
    if (mode === 2) {
      el.textContent = `${home?.sigil || placeIcon(pl.p.kind)} ${pl.p.name}${market ? ` · ⚖ ${market.purse}c` : ""}${works.length ? " · " + works.slice(0, 3).join(", ") + (works.length > 3 ? " …" : "") : ""}`;
      if (!market && !works.length) el.style.opacity = 0.45;
    } else if (mode === 3) {
      // The war view names where troops stand and what war has done there.
      const troops = state.creatures.filter((m) => m.faction && m.place === pl.pid).length, p = pl.p, of = (fid) => state.factions[fid]?.name || fid;
      const marks = [troops && `🛡 ${troops}`, p.occupier && `held by ${of(p.occupier)}`, p.taking && `⚔ ${of(p.taking[0])} taking it, day ${p.taking[1]}`, p.scorched > state.tick && "🔥 scorched", home?.besieged && "⛓ besieged", state.claims?.[pl.pid] && `⚑ ${state.claims[pl.pid] === mine() ? "your" : of(state.claims[pl.pid]) + "'s"} claim`].filter(Boolean);
      el.textContent = `${home?.sigil || placeIcon(p.kind)} ${p.name}${marks.length ? " · " + marks.join(" · ") : ""}`;
      if (!marks.length) el.style.opacity = 0.45;
    } else if (mode === 0) {
      // The land view names places plainly; with a good chosen in its list, only where it is found, and how much lies there.
      const r = landGood && (pl.p.resources || []).filter((r) => r.item === landGood);
      el.textContent = `${placeIcon(pl.p.kind)} ${pl.p.name}${r?.length ? ` · ${Math.floor(r.reduce((t, x) => t + x.stock, 0))} of ${Math.floor(r.reduce((t, x) => t + x.max, 0))}` : ""}`;
      if (r?.length) el.dataset.marked = 1; else if (landGood) el.dataset.out = 1;
    } else el.textContent = `${home?.sigil || placeIcon(pl.p.kind)} ${pl.p.name}${folk ? " · " + folk : ""}`;
    box.append(el);
    // From afar only the homes are named; the larger places come as one nears, the rest nearer still.
    const marked = (mode === 2 || mode === 3) && !el.style.opacity, yielding = !!el.dataset.marked;
    if (yielding) el.classList.add("found");
    if (home) el.style.borderColor = factionColor[Object.keys(state.factions).find((f) => state.factions[f] === home)] || "";
    else if (pl.p.buildings.length < 6 && !marked && !yielding) el.classList.add("minor");
    return { el, k, min: el.dataset.out ? 99 : yielding ? 0 : home ? 0 : marked ? 0 : pl.p.buildings.length >= 6 ? 1.35 : 2.1, rank: home ? 1e6 : mode === 2 ? works.length * 100 : mode === 3 ? (el.style.opacity ? 0 : 1000) + pl.p.buildings.length : pl.p.buildings.length, at: new THREE.Vector3(pl.x, field.heightAt(pl.x, pl.y) + 6, pl.y), dy: home ? 22 : 0, w: 0 };
  }).sort((a, b) => b.rank - a.rank);
}

function placeLabels() {
  const W = view.w, H = view.h, taken = [], v = new THREE.Vector3();
  for (const l of labels) {
    v.copy(l.at).project(camera);
    l.w ||= l.el.offsetWidth;
    // A home's name stands below it, where the crowd's pill and the stall above leave it be (at half a
    // screen they covered Bloodbriar and Ashford), and a name near the edge is drawn whole ("eum · 9", Nov 30 2026).
    const x0 = (v.x * 0.5 + 0.5) * W, y = (-v.y * 0.5 + 0.5) * H + l.dy, w = l.w, x = Math.min(Math.max(x0, w / 2 + 14), W - w / 2 - 6), box = [x - w / 2 - 4, y - 10, x + w / 2 + 4, y + 10];
    const seen = show.places && 760 / cam.dist >= l.min && v.z < 1 && x0 > -50 && x0 < W + 50 && y > -20 && y < H + 20 && !taken.some((t) => box[0] < t[2] && box[2] > t[0] && box[1] < t[3] && box[3] > t[1]);
    l.el.style.display = seen ? "" : "none";
    l.box = seen && box;
    if (!seen) continue;
    taken.push(box);
    l.el.style.transform = `translate(${Math.round(x - w / 2)}px,${Math.round(y - 8)}px)`;
  }
}

function drawPeoples() {
  const me = mine(), of = (o) => esc(state.factions[o]?.name || o);
  // What the list says of each people in this view: its troops and wars with their tallies, or how it stands with one's own.
  const says = (fid, f) => {
    if (mode === 3) {
      const wars = (f.hostile || []).map((o) => { const k = fid < o ? `${fid}|${o}` : `${o}|${fid}`, w = state.wars?.[k], n = w ? (fid < o ? 1 : -1) * (w.standing || 0) : 0; return `${of(o)}${w ? ` (${n > 0 ? "+" : ""}${n}, day ${w.days})` : ""}`; });
      return `🛡 ${state.creatures.filter((m) => m.faction === fid).length}${wars.length ? " · at war with " + wars.join(", ") : ""}`;
    }
    if (mode === 4 && me) return fid === me ? "your people" : `${(state.factions[me].hostile || []).includes(fid) ? "at war · " : (state.factions[me].allies || []).includes(fid) ? "allies · " : ""}stands ${standWith(me, fid) > 0 ? "+" : ""}${standWith(me, fid)}`;
    return "";
  };
  // The list's head says what its numbers are, and folds the list away (realm.js: data-fold).
  const head = (title, short) => `<div class="m3-head"><span class="muted">${title}</span>${short ? `<button data-fold="peoples" data-label="${short} ▸" title="Fold away, or open"></button>` : ""}</div>`;
  if (mode === 0) {
    // The land view's list is what the land yields: a good chosen shows where it is found.
    const found = {};
    for (const pl of field.places) for (const g of new Set((pl.p.resources || []).map((r) => r.item))) found[g] = (found[g] || 0) + 1;
    if (landGood && !found[landGood]) landGood = null;
    const html = `${head("What the land yields · pick one to see where")}<div class="goods">${Object.keys(found).sort((a, b) => words(a).localeCompare(words(b))).map((g) => `<span data-good="${esc(g)}" class="${g === landGood ? "on" : ""}">${esc(words(g))} <span class="muted">${found[g]}</span></span>`).join("")}</div>`;
    $("#m3-peoples").classList.add("yields");
    if ($("#m3-peoples").dataset.html !== html) $("#m3-peoples").innerHTML = $("#m3-peoples").dataset.html = html;
    return;
  }
  $("#m3-peoples").classList.remove("yields");
  $("#m3-peoples").dataset.html = "";
  $("#m3-peoples").innerHTML = head(mode === 3 ? "Peoples · their troops and wars" : mode === 4 ? "Peoples · how each stands with yours" : "Peoples · click one to go to its home", "Peoples") + peopleEntries().map(([fid, f]) => `<div data-home="${esc(f.home || "")}" style="cursor:pointer"><i style="background:${landColor(fid)}"></i>${esc(f.sigil || "")} ${esc(f.name)} <span class="muted">· ${says(fid, f)}</span></div>`).join("") + (mode === 4 && !me ? '<div class="muted">Enter your code (Players) to see how each people stands with yours.</div>' : "");
}

// A home's market: its purse, what it pays most for and what it holds most of.
function marketHtml(pid) {
  const m = state.markets?.[pid];
  if (!m) return "";
  const rows = Object.entries(m.stock).map(([item, n]) => ({ item, n, pays: m.prices?.[item]?.[0] || 0, asks: m.prices?.[item]?.[1] || 0 }));
  const list = (rs) => rs.map((r) => `<tr><td>${esc(words(r.item))}</td><td>${r.n}</td><td>${r.pays || "–"}</td><td>${r.asks || "–"}</td></tr>`).join("");
  return `<p><span class="muted">Market</span> ⚖ ${m.purse} coins, ${rows.length} goods</p>
    <table class="market"><tr><th></th><th>holds</th><th>pays</th><th>asks</th></tr>
    <tr><th colspan="4">Pays most for</th></tr>${list([...rows].sort((a, b) => b.pays - a.pays).slice(0, 6))}
    <tr><th colspan="4">Holds most of</th></tr>${list([...rows].sort((a, b) => b.n - a.n).slice(0, 6))}</table>`;
}

// What one's own people would weigh of a place that is another's: how they stand, what was seen to guard it,
// whether a road joins it to their land, their claim to it, and the claim forged from here.
// Where one's people's land grows (the expand lever): the place made for and the next free place on the
// way, a road from its land, as the engine counts it (World::expand_step).
function growOf(me) {
  const to = me && state.factions[me]?.expand;
  if (!to || !state.places[to]) return {};
  const ours = (pid) => state.places[pid]?.owner === me || state.factions[me].home === pid, homes = new Set(Object.values(state.factions).map((f) => f.home));
  const roads = (pid) => (state.routes || []).flatMap(([a, b]) => (a === pid ? [b] : b === pid ? [a] : []));
  const seen = new Set([to]), open = [to];
  while (open.length) {
    const cur = open.shift();
    for (const n of roads(cur)) {
      if (ours(n)) return { to, step: cur };
      if (!seen.has(n) && state.places[n] && !state.places[n].owner && !homes.has(n)) seen.add(n), open.push(n);
    }
  }
  return { to };
}
// Moving one's seat here (the seat lever): one's own land with a roof of one's people's; the engine says no otherwise.
function seatHtml(pl) {
  const me = host && mine(), f = me && state.factions[me];
  if (!f || !myPeoples.has(me) || f.home === pl.pid) return "";
  if (f.seat?.[0] === pl.pid) return `<p class="good">🏰 Your seat moves here on Day ${Math.floor(f.seat[1] / 24) + 1} <button data-seat="${esc(pl.pid)}=off">Stay</button></p>`;
  if (pl.p.owner !== me) return "";
  return `<p><button data-seat="${esc(pl.pid)}=on" title="In 3 days the council, store and market move here; needs a house or hall of your people's here">🏰 Move our seat here</button></p>`;
}
// What to build here (the build lever with a place, "kind@place=want"; the user, Dec 2 2026: the player picks
// what is built and where, so not all rises at the capital): on one's own land, what its best builder could lay.
function buildHereHtml(pl) {
  const me = host && mine(), f = me && state.factions[me], bv = f?.build_view;
  if (!bv || !myPeoples.has(me) || ((pl.p.occupier || pl.p.owner) !== me && f.home !== pl.pid)) return "";
  const name = (k) => (bv.kinds || []).find((x) => x.kind === k)?.name || k;
  const wished = (bv.wished || []).filter((w) => w.place === pl.pid).map((w) => `<p class="good">🏗 ${esc(w.name)}: <span class="small">${esc(w.rising || (w.why ? `not yet: ${w.why}` : "your builders are drawn here"))}</span> <button data-buildhere="${esc(w.wish)}=off">Let go</button></p>`).join("");
  const can = (bv.here?.[pl.pid] || []).map((k) => [k, name(k)]).sort((a, b) => a[1].localeCompare(b[1]));
  if (!can.length) return wished;
  return `${wished}<p><select data-buildpick>${can.map(([k, n]) => `<option value="${esc(k)}">${esc(n)}</option>`).join("")}</select> <button data-buildhere="${esc(pl.pid)}" title="Your builders go here to lay it; its goods come from your store at home (by wagon). At most 3 wishes, the oldest drops">🏗 Build here</button></p>`;
}
function growHtml(pl) {
  const me = host && mine(), p = pl.p;
  if (!me || !myPeoples.has(me)) return "";
  const g = growOf(me), at = (pid) => esc(state.places[pid]?.name || pid);
  if (g.to === pl.pid) return `<p class="good">🧭 Your land grows toward here${g.step === pl.pid ? ": a watch post here takes it" : g.step ? `: next ${at(g.step)}` : ", but other peoples' land shuts the way"} <button data-grow="${esc(pl.pid)}=off">Let go</button></p>`;
  if (g.step === pl.pid) return `<p class="good">🧭 The next land on your way to ${at(g.to)}: a watch post here takes it.</p>`;
  if (p.owner || Object.values(state.factions).some((f) => f.home === pl.pid)) return "";
  return `<p><button data-grow="${esc(pl.pid)}=on" title="Your folk are told each night the next free place on the way; a watch post takes each">🧭 Grow our land toward here</button>${g.to ? ` <span class="muted">instead of ${at(g.to)}</span>` : ""}</p>`;
}

function warHtml(pl, here) {
  const me = host && mine(), p = pl.p, o = p.owner;
  if (!me || !o || !state.factions[o]) return "";
  const of = (fid) => esc(state.factions[fid]?.name || fid), taking = p.taking ? `<p class="bad">⚔ ${of(p.taking[0])} is taking it: day ${p.taking[1]} of 10</p>` : "";
  if (o === me) return taking + (p.occupier && p.occupier !== me ? `<p class="bad">🏴 ${of(p.occupier)} holds it</p>` : "");
  const f = state.factions[me], war = f.hostile?.includes(o), web = state.spies?.[`${me}>${o}`]?.[0] || 0, home = state.factions[o].home === pl.pid;
  const guards = state.creatures.filter((m) => m.place === pl.pid && m.faction === o).length, folk = here.filter((c) => c.faction === o).length, posts = p.buildings.filter((b) => b.faction === o && /watch|tower|lookout/.test(b.kind)).length;
  const near = (state.routes || []).some(([a, b]) => (a === pl.pid && state.places[b]?.owner === me) || (b === pl.pid && state.places[a]?.owner === me));
  const claim = state.claims?.[pl.pid] === me ? `<p class="good">⚑ Your claim: yours at the end of a war you lead, held or not.</p>`
    : home ? `<p class="muted">A people's home is not claimed and falls last: only when none of its folk live and it has no other land left.</p>`
    : web >= 60 ? `<p><button data-claim="${esc(o)}=claim ${esc(pl.pid)}" title="spends 40 of your web of ${web}">⚑ Forge a claim</button> <span class="muted">a cause for war, and the land at its end</span></p>`
    : `<p class="muted">⚑ A claim wants a web of 60 among them (yours ${web}).</p>`;
  return `<p><span class="muted">${war ? '<b class="bad">At war</b>' : `Stands ${standWith(me, o) > 0 ? "+" : ""}${standWith(me, o)} with you`} · seen here</span> ${guards} guards, ${folk} folk${posts ? `, ${posts} watch post${posts > 1 ? "s" : ""}` : ""} <span class="muted">· ${near ? "a road from your land" : "no road from your land"}</span></p>${taking}${p.occupier === me ? '<p class="good">🏴 You hold it</p>' : ""}${claim}`;
}

function drawCard() {
  const card = $("#m3-card"), pl = field.places[picked], s = chosen && tokens.find((t) => t.id === chosen);
  card.hidden = !pl && !s;
  const name = (fid) => `<b style="color:${factionColor[fid]}">${esc(state.factions[fid]?.sigil || "")} ${esc(state.factions[fid]?.name || fid)}</b>`;
  if (s) {
    const at = (pid) => esc(state.places[pid]?.name || "somewhere"), bag = (b) => Object.entries(b || {}).map(([k, n]) => `${n} ${esc(words(k))}`).join(", ");
    const people = s.c?.faction || s.m?.faction || s.fid, where = s.to ? `on the road to ${at(s.to)}` : `at ${at((s.c || s.m || s.w).place)}`;
    card.innerHTML = `<button data-close="1" title="Close">×</button><h3>${esc(tokenName(s))}</h3><div class="muted">${people ? name(people) + " · " : ""}${where}</div>` + (s.c
      ? `<p>${esc(s.c.asleep ? "asleep" : s.c.activity?.label || "idle")}</p>${s.c.professions?.length ? `<p><span class="muted">Trade</span> ${esc(s.c.professions.map(words).join(", "))}</p>` : ""}${s.c.player ? '<p class="muted">A player\'s character</p>' : ""}`
      : s.w ? `${bag(s.w.cargo) ? `<p><span class="muted">Bound home</span> ${bag(s.w.cargo)}</p>` : ""}${bag(s.w.wares) ? `<p><span class="muted">Wares to sell</span> ${bag(s.w.wares)}</p>` : ""}<p><span class="muted">Purse</span> ${s.w.purse} coins</p>`
      : `<p><span class="muted">Orders</span> ${esc(words(s.m.order?.order || "none"))}</p>${bag(s.m.carrying) ? `<p><span class="muted">Carries</span> ${bag(s.m.carrying)}</p>` : ""}`);
    return;
  }
  if (!pl) return;
  const p = pl.p;
  const kinds = {};
  for (const b of p.buildings) kinds[b.kind] = (kinds[b.kind] || 0) + 1;
  const here = Object.values(state.characters).filter((c) => c.alive && c.place === pl.pid);
  card.innerHTML = `<button data-close="1" title="Close">×</button><h3>${placeIcon(p.kind)} ${esc(p.name)}</h3>
    ${host ? `<button class="m3-enter" data-enter="${esc(pl.pid)}" title="Or click the place twice">Step in ›</button>` : ""}
    ${warHtml(pl, here)}${growHtml(pl)}${seatHtml(pl)}${buildHereHtml(pl)}
    <div class="muted">${esc(p.kind)} · ${p.owner ? "land of " + name(p.owner) : "no one's land"}${p.occupier ? " · held by " + name(p.occupier) : ""}</div>
    <p>${esc((p.description || "").split(/(?<=[.;]) /)[0])}</p>
    ${p.resources?.length ? `<p><span class="muted">Yields</span> ${p.resources.map((r) => esc(r.item.replace(/_/g, " "))).join(", ")}</p>` : ""}
    ${p.buildings.length ? `<p><span class="muted">Buildings (${p.buildings.length})</span> ${Object.entries(kinds).sort((a, b) => b[1] - a[1]).slice(0, 10).map(([k, n]) => esc(k.replace(/_/g, " ")) + (n > 1 ? " ×" + n : "")).join(", ")}</p>` : ""}
    ${marketHtml(pl.pid)}${worksOf(p).length ? `<p><span class="muted">Works yield</span> ${esc(worksOf(p).join(", "))}</p>` : ""}
    ${here.length ? `<p><span class="muted">Here (${here.length})</span> ${here.slice(0, 14).map((c) => `<span style="color:${factionColor[c.faction] || "#ccc"}">${esc(c.name)}</span>`).join(", ")}${here.length > 14 ? " …" : ""}</p>` : ""}`;
}

// ---- The camera: drag to move, wheel or pinch to come closer, right drag (or shift) to turn.

const cam = { x: 500, z: 330, dist: 760, yaw: 0 }, goal = { ...cam };
cam.lift = 0;
const FOV = 34;
const tilt = () => ((36 + 30 * smooth(140, 1300, cam.dist)) * Math.PI) / 180;
// The height the camera looks at: the land's lie round the middle of the view, taken slowly, so moving
// over hills does not bob the whole map (the user, Nov 10 2026: it bounces with the height, hard on the eye).
const liftAt = (x, z) => [[0, 0], [60, 0], [-60, 0], [0, 60], [0, -60], [42, 42], [-42, 42], [42, -42], [-42, -42]].reduce((t, [dx, dz]) => t + Math.max(0, field.heightAt(x + dx, z + dz)), 0) / 9;
function placeCamera(dt) {
  const k = 1 - Math.exp(-dt / 90);
  for (const key in goal) cam[key] += (goal[key] - cam[key]) * k;
  const el = (36 + 30 * smooth(140, 1300, cam.dist)) * Math.PI / 180, y = (cam.lift += ((field ? liftAt(cam.x, cam.z) : 0) - cam.lift) * (1 - Math.exp(-dt / 1500)));
  camera.position.set(cam.x + Math.sin(cam.yaw) * Math.cos(el) * cam.dist, y + Math.sin(el) * cam.dist, cam.z + Math.cos(cam.yaw) * Math.cos(el) * cam.dist);
  camera.lookAt(cam.x, y, cam.z);
  // The haze keeps its distance as the camera draws back, so the whole valley seen from far is not washed out.
  const back = Math.max(0, cam.dist - 1000);
  scene.fog.near = 900 + back; scene.fog.far = 3600 + back * 1.5;
}

// Where a point of the screen meets the land.
function groundAt(sx, sy) {
  const ray = new THREE.Raycaster();
  ray.setFromCamera(new THREE.Vector2((sx / view.w) * 2 - 1, -(sy / view.h) * 2 + 1), camera);
  const o = ray.ray.origin, d = ray.ray.direction;
  if (d.y >= -1e-4) return null;
  let t = Math.max(0, (o.y - 80) / -d.y);
  const end = (o.y + 12) / -d.y;
  for (; t < end; t += 2) {
    const x = o.x + d.x * t, y = o.y + d.y * t, z = o.z + d.z * t;
    if (y <= Math.max(0, field.heightAt(x, z))) return { x, z };
  }
  return null;
}

function controls(canvas) {
  const pointers = new Map();
  let moved = 0, pinch = 0;
  const clamp = () => { goal.x = Math.min(1040, Math.max(-40, goal.x)); goal.z = Math.min(680, Math.max(-40, goal.z)); goal.dist = Math.min(1500, Math.max(170, goal.dist)); };
  const pan = (dx, dy) => {
    const per = (2 * cam.dist * Math.tan((FOV * Math.PI) / 360)) / view.h, el = (36 + 30 * smooth(140, 1300, cam.dist)) * Math.PI / 180;
    const rx = -dx * per, rz = (-dy * per) / Math.sin(el), c = Math.cos(cam.yaw), s = Math.sin(cam.yaw);
    goal.x += rx * c + rz * s; goal.z += -rx * s + rz * c;
  };
  const zoom = (factor, sx, sy) => {
    const g = groundAt(sx, sy), before = goal.dist;
    goal.dist *= factor; clamp();
    if (g) { const k = 1 - goal.dist / before; goal.x += (g.x - goal.x) * k; goal.z += (g.z - goal.z) * k; }
    clamp();
  };
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("pointerdown", (e) => { canvas.setPointerCapture(e.pointerId); pointers.set(e.pointerId, e); moved = 0; pinch = 0; });
  canvas.addEventListener("pointermove", (e) => {
    const was = pointers.get(e.pointerId);
    if (!was) return hover((e.clientX - view.left), (e.clientY - view.top));
    const dx = (e.clientX - view.left) - (was.clientX - view.left), dy = (e.clientY - view.top) - (was.clientY - view.top);
    pointers.set(e.pointerId, e);
    moved += Math.abs(dx) + Math.abs(dy);
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()], gap = Math.hypot((a.clientX - view.left) - (b.clientX - view.left), (a.clientY - view.top) - (b.clientY - view.top));
      if (pinch) zoom(pinch / gap, ((a.clientX - view.left) + (b.clientX - view.left)) / 2, ((a.clientY - view.top) + (b.clientY - view.top)) / 2);
      pinch = gap; pan(dx / 2, dy / 2);
    } else if (e.buttons & 2 || e.shiftKey) goal.yaw -= dx * 0.005;
    else pan(dx, dy);
    clamp();
  });
  const up = (e) => {
    if (pointers.delete(e.pointerId) && moved < 6 && e.type === "pointerup") { const s = tokenAt((e.clientX - view.left), (e.clientY - view.top)), g = groundAt((e.clientX - view.left), (e.clientY - view.top)), k = g ? field.id[field.cell(g.x, g.z)] : 255; pick(k === 255 || k === picked ? null : k, s); }
    pinch = 0;
  };
  canvas.addEventListener("pointerup", up); canvas.addEventListener("pointercancel", up);
  canvas.addEventListener("pointerleave", () => hover(-1e4, -1e4));
  canvas.addEventListener("wheel", (e) => { e.preventDefault(); zoom(Math.exp(e.deltaY * 0.0012), (e.clientX - view.left), (e.clientY - view.top)); }, { passive: false });
}

function hover(sx, sy) {
  const s = tokenAt(sx, sy), g = groundAt(sx, sy), k = g ? field.id[field.cell(g.x, g.z)] : 255, tip = $("#m3-tip");
  tip.hidden = !s && k === 255;
  if (!tip.hidden) { tip.textContent = s ? tokenName(s) + (s.c?.activity?.label ? " · " + s.c.activity.label : "") : field.places[k].p.name; tip.style.left = sx + 14 + "px"; tip.style.top = sy + 12 + "px"; }
  $("#map3d").style.cursor = s ? "pointer" : "";
  if (k === hovered) return;
  hovered = k; paintPeoples();
}

function pick(k, token) {
  if (host && !token && k != null && window.realmPick?.(field.places[k].pid)) return;
  picked = token ? null : k; chosen = token?.id || null; paintPeoples(); drawCard();
}

// ---- The world, read every few seconds.

async function poll() {
  try {
    const code = query.get("code");
    const world = await (await fetch(`${globalThis.API_BASE || ""}/api/state${code ? "?code=" + encodeURIComponent(code) : ""}`)).json();
    lives ??= await fetch(`${globalThis.API_BASE || ""}/api/lives`).then((r) => r.json()).catch(() => null) || {};
    Object.keys(world.factions).filter((f) => !FIXED_COLORS[f]).forEach((f, i) => (factionColor[f] = FACTION_COLORS[i % FACTION_COLORS.length]));
    sync(world, lives, FIXED_COLORS);
  } catch {}
}

// The world as it now is: the land is rebuilt only when its places change.
function sync(world, trod, colors) {
  if (!on || !world) return;
  state = world; lives = trod || {};
  Object.assign(factionColor, colors);
  fogged = !!query.get("code") || Object.values(state.places).some((p) => "seen" in p);
  const known = Object.entries(state.places), proj = projector(known.map(([, p]) => p));
  const places = known.map(([pid, p]) => { const [x, y] = proj(p.x, p.y); return { pid, p, x, y, kind: p.kind }; });
  const index = Object.fromEntries(places.map((pl, k) => [pl.pid, k]));
  // Ticks per millisecond, so walkers keep going between polls.
  const now = performance.now();
  if (clock.at && state.tick > clock.tick) clock.rate = (state.tick - clock.tick) / (now - clock.at);
  if (state.tick !== clock.tick) { clock.at = now; clock.tick = state.tick; }
  const key = places.map((pl) => pl.pid + pl.kind + pl.x.toFixed(0) + pl.y.toFixed(0)).join() + JSON.stringify(state.lanes || []);
  if (key !== field?.key) {
    // Trips along each road in the last month, in four steps of wear, as the old map has them.
    const trips = lives.roads, most = Math.max(1, ...Object.values(trips || {}));
    const wear = (a, b) => { if (!trips) return 2; const n = trips[a < b ? `${a}|${b}` : `${b}|${a}`] || 0; return n >= most / 6 ? 3 : n >= most / 25 ? 2 : n ? 1 : 0; };
    // A sea lane is sailed, not walked: no road over the water, as on the parchment map.
    const sea = new Set((state.lanes || []).flatMap(([a, b]) => [`${a}|${b}`, `${b}|${a}`]));
    const roads = (state.routes || []).filter(([a, b]) => a in index && b in index && !sea.has(`${a}|${b}`)).map(([a, b]) => [index[a], index[b], wear(a, b)]);
    const lanes = (state.lanes || []).filter(([a, b]) => a in index && b in index).map(([a, b]) => [index[a], index[b]]);
    const t0 = performance.now();
    field = buildField(places, roads, state.name || "valley", lanes);
    field.key = key;
    buildScene();
    console.log(`land built in ${Math.round(performance.now() - t0)} ms`);
    picked = null; hovered = -1;
  } else field.places = places;
  field.index = index;
  terrain.material.uniforms.season.value = +(query.get("season") ?? Math.floor(((Math.floor(state.tick / 24) % 365) * 4) / 365));
  const at = {};
  for (const c of Object.values(state.characters)) if (c.alive) at[c.place] = (at[c.place] || 0) + 1;
  const houses = places.map((pl) => pl.p.buildings.length + (pl.p.owner || "") + (at[pl.pid] || 0)).join();
  if (houses !== field.houses) { field.houses = houses; buildSettlements(); buildLabels(); }
  paintPeoples(); drawPeoples(); drawCard(); drawWays();
}

// One picture of the valley from where the camera stands.
function render(now) {
  const r = $("#map3d").getBoundingClientRect();
  if (r.width !== view.w || r.height !== view.h) size(r);
  view.left = r.left; view.top = r.top;
  const dt = Math.min(100, now - (render.last || now)); render.last = now;
  placeCamera(dt);
  const u = terrain.material.uniforms;
  u.time.value = now / 1000;
  u.mode.value += ([0, 1, 0.3, 0.85, 1][mode] - u.mode.value) * Math.min(1, dt / 150);
  u.lines.value = show.borders ? 1 : 0;
  // The land view is the land alone: no people's colour or border on it.
  u.wash.value += ((mode === 0 ? 0 : 1) - u.wash.value) * Math.min(1, dt / 150);
  field.woods.visible = show.woods; things.visible = show.houses;
  drawTokens(now, dt);
  renderer.render(scene, camera);
  placeLabels();
}

// A place stepped into, on the same canvas (the user, Nov 10 2026: the places in relief too): its painted
// ground lies flat, and every building, tree and post the stage painted stands up from it as a picture
// turned to the camera, so the place has depth, shifts as one moves over it and can be turned. The
// painting is made for a look down at 40 degrees (its square is an ellipse 0.65 as deep as wide), so the
// ground is stretched back to its true depth and the camera stands at that height. Returns where a point
// of the place's 1000x640 falls on the screen, and how much nearer or farther it is than the middle.
const TOWN = { fov: 26, sin: 0.65, cos: Math.sqrt(1 - 0.65 * 0.65) };
let town = null;
function townFrame(cache, c) {
  const cv = cache.cv;
  if (town?.cv !== cv) {
    town?.scene.traverse((o) => { o.geometry?.dispose(); o.material?.map?.dispose(); o.material?.dispose(); });
    const tex = (canvas) => { const t = new THREE.CanvasTexture(canvas); t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 4; return t; };
    const sc = new THREE.Scene();
    const px = cv.getContext("2d").getImageData(6, 6, 1, 1).data;
    sc.background = new THREE.Color(`rgb(${px[0] >> 1},${px[1] >> 1},${px[2] >> 1})`);
    const ground = new THREE.Mesh(new THREE.PlaneGeometry(2 * c.hw, (2 * c.hh) / TOWN.sin).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ map: tex(cv) }));
    sc.add(ground);
    const mat = new THREE.MeshBasicMaterial({ map: tex(cv.atlas), transparent: true, depthTest: false, depthWrite: false });
    const ups = cv.sprites.map((t) => {
      const w = 2 * t.hw, h = t.up + t.down, g = new THREE.PlaneGeometry(w, h).translate(0, h / 2 - t.down, 0);
      const [u0, u1, v1, v0] = [t.cx / cv.atlas.width, (t.cx + t.cw) / cv.atlas.width, 1 - t.cy / cv.atlas.height, 1 - (t.cy + t.ch) / cv.atlas.height];
      g.setAttribute("uv", new THREE.Float32BufferAttribute([u0, v1, u1, v1, u0, v0, u1, v0], 2));
      const m = new THREE.Mesh(g, mat);
      m.position.set(t.x - 500, 0, (t.y - 320) / TOWN.sin);
      sc.add(m);
      return m;
    });
    town = { cv, scene: sc, ups, cam: new THREE.PerspectiveCamera(TOWN.fov, 1, 20, 30000) };
  }
  const r = $("#map3d").getBoundingClientRect();
  if (r.width !== view.w || r.height !== view.h) size(r);
  view.left = r.left; view.top = r.top;
  const cam = town.cam, d = view.h / (2 * Math.tan((TOWN.fov * Math.PI) / 360) * c.f), tx = c.x, tz = c.y / TOWN.sin;
  cam.aspect = view.w / view.h; cam.updateProjectionMatrix();
  cam.position.set(tx + Math.sin(c.yaw) * TOWN.cos * d, TOWN.sin * d, tz + Math.cos(c.yaw) * TOWN.cos * d);
  cam.lookAt(tx, 0, tz); cam.updateMatrixWorld(); cam.matrixWorldInverse.copy(cam.matrixWorld).invert();
  // Each picture faces the camera squarely, so a tower at the edge stands as straight as it was painted.
  for (const m of town.ups) m.quaternion.copy(cam.quaternion);
  renderer.render(town.scene, cam);
  const v = new THREE.Vector3();
  return (x, y) => {
    v.set(x - 500, 0, (y - 320) / TOWN.sin).applyMatrix4(cam.matrixWorldInverse);
    const depth = Math.max(1, -v.z);
    v.applyMatrix4(cam.projectionMatrix);
    return [(v.x * 0.5 + 0.5) * view.w, (-v.y * 0.5 + 0.5) * view.h, d / depth];
  };
}

// What the stage asks of the map (window.map3d): the land drawn from where the stage's camera stands (its
// zoom is how near), where a point of the map falls on the screen and back, and what lies under the pointer.
const forStage = {
  get on() { return on && !!field; },
  sync,
  town: townFrame,
  frame(now, c) {
    // Its nearest zoom (6) would bring the land closer than it is drawn fine.
    Object.assign(cam, { x: c.x, z: c.y, dist: 760 / Math.pow(c.s, 0.75), yaw: 0 }); Object.assign(goal, cam);
    render(now);
    return true;
  },
  project(wx, wy) { const v = new THREE.Vector3(wx, field.standAt(wx, wy), wy).project(camera); return [(v.x * 0.5 + 0.5) * view.w, (-v.y * 0.5 + 0.5) * view.h]; },
  unproject(sx, sy) { const g = groundAt(sx, sy); return g ? [g.x, g.z] : [cam.x, cam.z]; },
  scale() { const fx = view.h / (2 * cam.dist * Math.tan((FOV * Math.PI) / 360)); return [fx, fx * Math.sin(tilt())]; },
  nameAt: (x, y) => { const l = labels.find((l) => l.box && x > l.box[0] && x < l.box[2] && y > l.box[1] && y < l.box[3]); return l && field.places[l.k].pid; },
  hover, 
  // The place whose land lies there, and the card put away (a second click steps in).
  land(sx, sy) { const g = groundAt(sx, sy), k = g ? field.id[field.cell(g.x, g.z)] : 255; pick(null); return k === 255 ? null : field.places[k].pid; },
  pick(sx, sy) { const s = tokenAt(sx, sy), g = groundAt(sx, sy), k = g ? field.id[field.cell(g.x, g.z)] : 255; pick(k === 255 || k === picked ? null : k, s); },
  // Its lists stand back while a place is stepped into; the old flat valley has no use for the canvas.
  shown(out) { $("#map3d").style.display = on ? "" : "none"; $("#m3-labels").style.display = $("#m3-list").style.display = on && out ? "" : "none"; $("#m3-modes").style.display = out ? "" : "none"; $("#m3-side").classList.toggle("inside", !out); if (!out) $("#m3-show").hidden = true; },
};

function size(r) {
  view.w = Math.max(1, r.width); view.h = Math.max(1, r.height);
  renderer.setPixelRatio(Math.min(matchMedia("(pointer: coarse)").matches ? 1.5 : 2, devicePixelRatio)); renderer.setSize(view.w, view.h, false);
  camera.aspect = view.w / view.h; camera.updateProjectionMatrix();
  for (const l of labels) l.w = 0;
}

function start() {
  // The map's own things: its canvas under the stage's, names over it, and a column of the views, the peoples and the card.
  const make = (tag, id, html = "") => { const el = document.createElement(tag); el.id = id; el.innerHTML = html; return el; };
  const canvas = make("canvas", "map3d"), side = make("div", "m3-side", `<div id="m3-modes" class="m3-panel"><button data-mode="1" class="on">Peoples</button><button data-mode="0" title="The land alone, and what each place yields">Land</button><button data-mode="2">Trade</button><button data-mode="3">War</button><button data-mode="4" title="How each people stands with yours">Diplomacy</button><button id="m3-show-open" title="What the map shows">Show ▾</button><button id="m3-list-open" data-fold="peoples" title="The list of peoples: click one to go to its home">List</button>${host ? '<button id="m3-flat" title="The old flat map, or this one">2D</button><button data-fold="modes" data-label="Views ▸" title="Fold away, or open"></button>' : ""}</div><div id="m3-show" class="m3-panel" hidden>${Object.entries(SHOWS).map(([k, text]) => `<label><input type="checkbox" data-show="${k}"> ${text}</label>`).join("")}</div><div id="m3-list"><div id="m3-peoples" class="m3-panel"></div><div id="m3-card" class="m3-panel" hidden></div></div>`);
  wrap.prepend(canvas);
  // Names lie under the stage's canvas, so its folk, plaques and words are over them.
  canvas.after(make("div", "m3-labels"));
  (host || $("#m3-labels")).after(side, make("div", "m3-tip"));
  // On the stage the views stand in one row at the top, the Legend first.
  if (host) { host.style.position = "relative"; canvas.style.pointerEvents = "none"; side.classList.add("on-stage"); if ($("#legend-open")) $("#m3-modes").prepend($("#legend-open")); }
  $("#m3-tip").hidden = true;
  $("#m3-peoples").onclick = (e) => {
    // A people's name in the list flies to its home.
    const good = e.target.closest("[data-good]")?.dataset.good;
    if (good) { landGood = landGood === good ? null : good; paintPeoples(); buildLabels(); drawPeoples(); return; }
    const pl = field.places.find((p) => p.pid === e.target.closest("[data-home]")?.dataset.home);
    if (pl) Object.assign(goal, { x: pl.x, z: pl.y, dist: 420 });
  };
  $("#m3-card").onclick = (e) => { if (e.target.dataset.buildhere) { const v = e.target.dataset.buildhere, pick = e.target.closest("p")?.querySelector("[data-buildpick]")?.value; realmSend("build", v.includes("=") ? v : `${pick}@${v}=want`); e.target.disabled = true; e.target.textContent = "🏗 Sent: set the next hour played"; return; } if (e.target.dataset.grow) { realmSend("expand", e.target.dataset.grow); e.target.disabled = true; e.target.textContent = "🧭 Sent: set the next hour played"; return; } if (e.target.dataset.seat) { realmSend("seat", e.target.dataset.seat); e.target.disabled = true; e.target.textContent = "🏰 Sent: set the next hour played"; return; } if (e.target.dataset.claim) { realmSend("spy", e.target.dataset.claim); e.target.disabled = true; e.target.textContent = "⚑ Sent: forged the next hour played"; return; } if (e.target.dataset.enter) enterPlace(e.target.dataset.enter); if (e.target.dataset.enter || e.target.dataset.close) pick(null); };
  renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
  scene = new THREE.Scene();
  scene.background = new THREE.Color(...HAZE);
  scene.fog = new THREE.Fog(scene.background, 900, 3600);
  scene.add(things, ways, new THREE.HemisphereLight(0xfff4e0, 0x54503c, 1.5));
  const sun = new THREE.DirectionalLight(0xfff0d8, 2.2);
  sun.position.set(-0.5, 0.72, -0.48);
  scene.add(sun);
  camera = new THREE.PerspectiveCamera(FOV, 1, 5, 6000);
  const at = query.get("cam")?.split(",").map(Number);
  if (at) { [goal.x, goal.z, goal.dist, goal.yaw = 0] = at; Object.assign(cam, goal); }
  if (!host) controls(canvas);
  $("#m3-show-open").onclick = () => ($("#m3-show").hidden = !$("#m3-show").hidden);
  for (const box of document.querySelectorAll("#m3-show input")) {
    box.checked = show[box.dataset.show] !== false;
    box.onchange = () => { box.blur(); show[box.dataset.show] = box.checked; try { localStorage.setItem("hollowmark-show", JSON.stringify(show)); } catch {} };
  }
  for (const b of document.querySelectorAll("#m3-modes button[data-mode]")) b.onclick = () => { mode = +b.dataset.mode; document.querySelectorAll("#m3-modes button[data-mode]").forEach((o) => o.classList.toggle("on", o === b)); if (field) { buildLabels(); drawWays(); paintPeoples(); drawPeoples(); } };
  if (query.get("mode")) document.querySelector(`#m3-modes button[data-mode="${query.get("mode")}"]`)?.click();
  const flat = $("#m3-flat");
  const turn = () => { flat.textContent = on ? "2D" : "3D map"; for (const b of document.querySelectorAll("#m3-modes button[data-mode]")) b.hidden = !on; };
  if (flat) { flat.onclick = () => { on = !on; try { localStorage.setItem("hollowmark-map3d", on ? "on" : "off"); } catch {} turn(); }; turn(); }
  // The stage hands the world over as it reads it and asks for each picture; alone, the map reads and draws by itself.
  if (host) return (window.map3d = forStage);
  let touched = 0;
  for (const ev of ["pointermove", "pointerdown", "wheel", "keydown"]) addEventListener(ev, () => (touched = performance.now()), { passive: true, capture: true });
  // Left alone it draws 20 times a second, as on the stage.
  const loop = (now) => { requestAnimationFrame(loop); if (field && (now - touched < 1500 || now - (render.last || 0) >= 48)) render(now); };
  requestAnimationFrame(loop);
  poll(); setInterval(poll, 5000);
}
start();
