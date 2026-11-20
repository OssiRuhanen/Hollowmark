// A hand-drawn fantasy map behind the live SVG, guessed from place kinds:
// every spot of land takes the look of its nearest place, lakes pool around
// lakes, and the sea lies beyond the coast, away from the rest of the land.
// Drawn once per set of places, in the SVG's 1000x640 coordinates.

const INK = "#3c2a19";
// [tint r,g,b, symbol, spacing px, reach px]
const BIOMES = {
  forest: [128, 146, 88, "tree", 11, 170],
  fields: [222, 196, 112, "furrow", 17, 140],
  village: [204, 176, 128, "house", 20, 70],
  quarry: [164, 156, 140, "mountain", 26, 130],
  wilds: [160, 150, 102, "marsh", 18, 150],
  necropolis: [140, 124, 132, "tomb", 18, 110],
  barrow: [150, 134, 120, "mound", 26, 100],
  lake: [168, 178, 140, "reed", 9, 90],
  coast: [206, 192, 150, "tuft", 32, 90],
  isle: [206, 192, 150, "tuft", 32, 90],
  crossroads: [204, 184, 138, "tuft", 34, 80],
};
const PLAIN = [208, 188, 144, "tuft", 36, 90];

function makeNoise(seed) {
  const h = (x, y) => {
    let n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ seed;
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967296;
  };
  const s = (t) => t * t * (3 - 2 * t);
  const v = (x, y) => {
    const xi = Math.floor(x), yi = Math.floor(y), xf = s(x - xi), yf = s(y - yi);
    const a = h(xi, yi), b = h(xi + 1, yi), c = h(xi, yi + 1), d = h(xi + 1, yi + 1);
    return a + (b - a) * xf + (c - a) * yf + (a - b - c + d) * xf * yf;
  };
  const fbm = (x, y) => v(x, y) * 0.55 + v(x * 2 + 17, y * 2 + 5) * 0.3 + v(x * 4 + 3, y * 4 + 29) * 0.15;
  return { fbm, hash: h };
}

// Chamfer distance (in cells) from every cell to the nearest cell where `from` is set.
function distance(from, W, H) {
  const d = new Float32Array(W * H).map((_, i) => (from[i] ? 0 : 1e9));
  const pass = (i, j, w) => { if (d[j] + w < d[i]) d[i] = d[j] + w; };
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const i = y * W + x;
    if (x > 0) pass(i, i - 1, 1);
    if (y > 0) { pass(i, i - W, 1); if (x > 0) pass(i, i - W - 1, 1.4); if (x < W - 1) pass(i, i - W + 1, 1.4); }
  }
  for (let y = H - 1; y >= 0; y--) for (let x = W - 1; x >= 0; x--) {
    const i = y * W + x;
    if (x < W - 1) pass(i, i + 1, 1);
    if (y < H - 1) { pass(i, i + W, 1); if (x < W - 1) pass(i, i + W + 1, 1.4); if (x > 0) pass(i, i + W - 1, 1.4); }
  }
  return d;
}

// The sea lies by these (as on the relief map, and a port and an isle besides).
const SEASIDE = new Set(["coast", "strand", "reef", "wreck", "port", "isle"]);

// The cheapest way from cell a to cell b, water cheap and land dear: a sea lane keeps to the sea
// and cuts a strait only where none goes round (a player, Nov 15 2026: ships sailed over the land).
// Land dearer and cheaper by noise, so a strait winds as a river does (on an even price it ran ruler-straight).
function seaway(water, W, H, a, b, dear) {
  const cost = new Float64Array(W * H).fill(1e9), from = new Int32Array(W * H).fill(-1), heap = [[0, a]];
  cost[a] = 0;
  const push = (e) => { heap.push(e); let i = heap.length - 1; while (i) { const j = (i - 1) >> 1; if (heap[j][0] <= heap[i][0]) break; [heap[i], heap[j]] = [heap[j], heap[i]]; i = j; } };
  const pop = () => { const top = heap[0], last = heap.pop(); if (heap.length) { heap[0] = last; let i = 0; for (;;) { const l = 2 * i + 1, r = l + 1; let m = i; if (l < heap.length && heap[l][0] < heap[m][0]) m = l; if (r < heap.length && heap[r][0] < heap[m][0]) m = r; if (m === i) break; [heap[i], heap[m]] = [heap[m], heap[i]]; i = m; } } return top; };
  while (heap.length) {
    const [c, i] = pop();
    if (i === b) break;
    if (c > cost[i]) continue;
    const x = i % W, y = (i / W) | 0;
    for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const nx = x + dx, ny = y + dy;
      if ((!dx && !dy) || nx < 0 || ny < 0 || nx >= W || ny >= H) continue;
      // Off the map's frame too, so a lane does not run along its edge.
      const rim = Math.max(0, 24 - Math.min(nx, ny, W - 1 - nx, H - 1 - ny)) / 8;
      const j = ny * W + nx, nc = c + (dx && dy ? 1.41 : 1) * ((water[j] ? 1 : dear[j]) + rim);
      if (nc < cost[j]) { cost[j] = nc; from[j] = i; push([nc, j]); }
    }
  }
  const path = [];
  for (let i = b; i >= 0; i = from[i]) { path.push(i); if (i === a) break; }
  return path.reverse();
}

// A way winds: each point pushed aside by noise along it (not at its ends), then read back as cells.
function meander(way, W, fbm) {
  const pts = way.map((i) => [i % W, (i / W) | 0]), last = pts.length - 1, out = [];
  pts.forEach(([x, y], k) => {
    const [ax, ay] = pts[Math.max(0, k - 5)], [bx, by] = pts[Math.min(last, k + 5)], len = Math.hypot(bx - ax, by - ay) || 1;
    const push = (fbm(k / 18 + way[0] % 97, 3.5) - 0.5) * 22 * Math.min(1, k / 12, (last - k) / 12);
    out.push([x - ((by - ay) / len) * push, y + ((bx - ax) / len) * push]);
  });
  const cells = [];
  out.forEach(([x, y], k) => {
    const [px, py] = out[k - 1] || [x, y], n = Math.ceil(Math.hypot(x - px, y - py) * 2) || 1;
    for (let t = 1; t <= n; t++) { const c = Math.round(py + ((y - py) * t) / n) * W + Math.round(px + ((x - px) * t) / n); if (c !== cells[cells.length - 1]) cells.push(c); }
  });
  return cells;
}

// Land lies about the places and along the roads between them; past it is the sea (one sea past all
// the coasts flooded nothing where they lay on two sides of the valley, and the lanes ran over land).
// The relief map (map3d.js) asks the same, so its isles and coasts are these.
const landReach = (p) => (p.kind === "isle" ? 22 : SEASIDE.has(p.kind) ? 48 : p.kind === "lake" ? 0 : 100);
function noiseOf(seedText) {
  let seed = 7;
  for (const ch of seedText) seed = Math.imul(seed ^ ch.charCodeAt(0), 16777619);
  return makeNoise(seed);
}
// Is (x, y) land, `road` map pixels from the nearest road?
function shoreRule(places, fbm) {
  return (x, y, road) => {
    const wob = (fbm(x / 40, y / 40) - 0.5) * 60;
    return road < 16 + wob * 0.25 || places.some((p) => Math.hypot(x - p.x, y - p.y) < landReach(p) * (1 + wob / 100) + (p.kind === "isle" ? 0 : wob * 0.4));
  };
}
// Roads wander a little; their points keep symbols off them.
function roadPoints(places, roads, hash) {
  return roads.map(([a, b]) => {
    const A = places[a], B = places[b], len = Math.hypot(B.x - A.x, B.y - A.y);
    const bend = (hash(a * 31 + b, b * 17 + a) - 0.5) * 0.3 * len;
    const mx = (A.x + B.x) / 2 - ((B.y - A.y) / len) * bend, my = (A.y + B.y) / 2 + ((B.x - A.x) / len) * bend;
    const pts = [];
    for (let t = 0; t <= 1.0001; t += 6 / len) {
      const u = 1 - t;
      pts.push([u * u * A.x + 2 * u * t * mx + t * t * B.x, u * u * A.y + 2 * u * t * my + t * t * B.y]);
    }
    return pts;
  });
}
// Distance in cells from each cell of a grid (x0, y0, W, H, C in map pixels) to the nearest road.
function roadDistance(roadPts, x0, y0, W, H, C) {
  const onRoad = new Uint8Array(W * H);
  for (const pts of roadPts) for (const [x, y] of pts) { const gx = Math.round((x - x0) / C), gy = Math.round((y - y0) / C); if (gx >= 0 && gy >= 0 && gx < W && gy < H) onRoad[gy * W + gx] = 1; }
  return distance(onRoad, W, H);
}

// The map's water in 2px cells over its 1000x640: sea (with straits cut for the lanes) and lakes.
// Returns { water, sea, roadPts, ways } (ways: each lane's cells, in order).
function mapSea(places, roads, seedText, lanes = []) {
  const { fbm, hash } = noiseOf(seedText);
  const C = 2, W = 500, H = 320;
  const roadPts = roadPoints(places, roads, hash), toRoad = roadDistance(roadPts, 0, 0, W, H, C), shore = shoreRule(places, fbm);
  const water = new Uint8Array(W * H), sea = new Uint8Array(W * H);
  for (let gy = 0; gy < H; gy++) for (let gx = 0; gx < W; gx++) {
    const i = gy * W + gx, x = gx * C + 1, y = gy * C + 1;
    let guard = 0, lake = false;
    for (const p of places) {
      const r = Math.hypot(x - p.x, y - p.y);
      if (p.kind === "lake") lake ||= Math.hypot(x - p.x + 14, y - p.y - 8) < 62 + (fbm(x / 25, y / 25) - 0.5) * 40;
      else guard += Math.max(0, 110 - r) * 1.6;
    }
    sea[i] = shore(x, y, toRoad[i] * C) ? 0 : 1;
    water[i] = (lake && guard < 100) || sea[i] ? 1 : 0;
  }
  // Each sea lane keeps to the water, a strait cut where it must cross land (a place itself stays dry).
  const cell = (p) => Math.min(H - 1, Math.max(0, Math.round(p.y / C))) * W + Math.min(W - 1, Math.max(0, Math.round(p.x / C)));
  const dear = new Float32Array(W * H).map((_, i) => 2 + 30 * fbm((i % W) / 40 + 50, ((i / W) | 0) / 40) ** 3);
  const ways = lanes.map(([a, b]) => meander(seaway(water, W, H, cell(places[a]), cell(places[b]), dear), W, fbm));
  // Its banks narrow and widen along it.
  for (const way of ways) for (const i of way) {
    const x = i % W, y = (i / W) | 0, r = 1.6 + 3 * fbm(x / 9 + 80, y / 9);
    for (let dy = -5; dy <= 5; dy++) for (let dx = -5; dx <= 5; dx++) {
      const nx = x + dx, ny = y + dy, j = ny * W + nx;
      if (nx < 0 || ny < 0 || nx >= W || ny >= H || dx * dx + dy * dy > r * r) continue;
      if (!places.some((p) => Math.hypot(nx * C - p.x, ny * C - p.y) < 9)) water[j] = sea[j] = 1;
    }
  }
  return { water, sea, roadPts, ways };
}

// places: [{x, y, kind, fid, col, occ}] in map pixels (fid and col: the people whose land it is; occ: its occupier's colour); roads: [[a, b, wear]] indexes into places, wear 0 (unused) to 3 (a main road); lanes: [[a, b]] sea lanes, likewise.
// Returns each lane's way over the water, as points in map pixels.
function drawTerrain(canvas, places, roads, seedText, lanes = []) {
  const { fbm, hash } = noiseOf(seedText);
  const C = 2, W = 500, H = 320; // the field is computed in 2px cells
  const biome = (p) => BIOMES[p.kind] || PLAIN;
  const { water, roadPts, ways } = mapSea(places, roads, seedText, lanes);

  const owner = new Int16Array(W * H), near = new Float32Array(W * H);
  for (let gy = 0; gy < H; gy++) for (let gx = 0; gx < W; gx++) {
    const i = gy * W + gx, x = gx * C + 1, y = gy * C + 1;
    const wx = x + (fbm(x / 90, y / 90) - 0.5) * 110, wy = y + (fbm(x / 90 + 40, y / 90 + 40) - 0.5) * 110;
    let best = 1e9, bi = 0;
    places.forEach((p, k) => {
      const d = Math.hypot(wx - p.x, wy - p.y);
      if (d < best) { best = d; bi = k; }
    });
    owner[i] = bi; near[i] = best;
  }
  const lanePts = ways.map((way) => way.filter((_, k) => k % 3 === 0 || k === way.length - 1).map((i) => [(i % W) * C + 1, ((i / W) | 0) * C + 1]));
  const toLand = distance(water.map((w) => 1 - w), W, H), toWater = distance(water, W, H);

  // Paint: parchment tinted by biome, mottled, with an engraved sea.
  const img = new ImageData(W, H);
  for (let i = 0; i < W * H; i++) {
    const x = (i % W) * C, y = Math.floor(i / W) * C;
    const mottle = 0.86 + 0.14 * fbm(x / 35 + 9, y / 35 + 3);
    const edge = Math.min(x, y, 1000 - x, 640 - y);
    const vignette = 0.62 + 0.38 * Math.min(1, edge / 90);
    let r, g, b;
    if (water[i]) {
      const deep = Math.min(1, toLand[i] / 30);
      [r, g, b] = [146 - 40 * deep, 166 - 36 * deep, 158 - 22 * deep];
      const d = toLand[i];
      if (d < 1.5 || Math.abs(d - 4) < 0.6 || Math.abs(d - 8) < 0.6) {
        const a = d < 1.5 ? 0.9 : d < 6 ? 0.45 : 0.25;
        [r, g, b] = [r + (60 - r) * a, g + (42 - g) * a, b + (25 - b) * a];
      }
    } else {
      const t = biome(places[owner[i]]), k = 0.7 * Math.max(0, 1 - near[i] / 260);
      [r, g, b] = [214 + (t[0] - 214) * k, 196 + (t[1] - 196) * k, 152 + (t[2] - 152) * k];
      if (toWater[i] < 3 && hash(i, 3) < 0.35) [r, g, b] = [r * 0.7, g * 0.7, b * 0.7]; // sand stipple
      // A people's land is washed lightly in its colour; its border is drawn sharp below.
      const own = places[owner[i]];
      if (own.col) [r, g, b] = [r + (own.col[0] - r) * 0.13, g + (own.col[1] - g) * 0.13, b + (own.col[2] - b) * 0.13];
      // Land occupied in war is hatched in its occupier's colour.
      if (own.occ && (x + y) % 12 < 3) [r, g, b] = [r + (own.occ[0] - r) * 0.5, g + (own.occ[1] - g) * 0.5, b + (own.occ[2] - b) * 0.5];
    }
    const m = mottle * vignette;
    img.data.set([r * m, g * m, b * m, 255], i * 4);
  }
  const field = document.createElement("canvas");
  field.width = W; field.height = H;
  field.getContext("2d").putImageData(img, 0, 0);

  const ctx = canvas.getContext("2d");
  ctx.setTransform(canvas.width / 1000, 0, 0, canvas.height / 640, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.drawImage(field, 0, 0, 1000, 640);

  // Keep symbols off places, their labels, roads and water.
  const busy = new Uint8Array(W * H);
  const mark = (x, y, rad) => {
    for (let gy = Math.max(0, Math.floor((y - rad) / C)); gy <= Math.min(H - 1, (y + rad) / C); gy++)
      for (let gx = Math.max(0, Math.floor((x - rad) / C)); gx <= Math.min(W - 1, (x + rad) / C); gx++)
        if (Math.hypot(gx * C - x, gy * C - y) <= rad) busy[gy * W + gx] = 1;
  };
  for (const p of places) { mark(p.x, p.y, 62); for (let dx = -60; dx <= 60; dx += 12) mark(p.x + dx, p.y + 55, 16); }
  for (const pts of roadPts) for (const [x, y] of pts) mark(x, y, 9);
  for (let i = 0; i < W * H; i++) if (Math.min(i % W, Math.floor(i / W), W - 1 - (i % W), H - 1 - Math.floor(i / W)) < 12) busy[i] = 1;

  const marks = [];
  for (const kind of new Set(places.map((p) => p.kind))) {
    const [, , , sym, step, reach] = BIOMES[kind] || PLAIN;
    for (let y = step / 2; y < 640; y += step) for (let x = step / 2; x < 1000; x += step) {
      const jx = x + (hash(x * 7, y * 13) - 0.5) * step, jy = y + (hash(x * 11, y * 5) - 0.5) * step;
      const gx = Math.floor(jx / C), gy = Math.floor(jy / C);
      if (gx < 0 || gy < 0 || gx >= W || gy >= H) continue;
      const i = gy * W + gx, owned = places[owner[i]];
      if (water[i] || busy[i] || owned.kind !== kind) continue;
      if (sym === "reed" && toWater[i] > 6) continue;
      if (hash(gx, gy + 99) > Math.pow(Math.max(0, 1 - near[i] / reach), 0.6)) continue;
      marks.push([jy, jx, sym, hash(gx + 5, gy)]);
    }
  }
  for (let y = 15; y < 640; y += 30) for (let x = 15; x < 1000; x += 30) {
    const jx = x + (hash(x, y * 3) - 0.5) * 30, jy = y + (hash(x * 3, y) - 0.5) * 30;
    const i = Math.floor(jy / C) * W + Math.floor(jx / C);
    if (!water[i] && !busy[i] && hash(x + 1, y + 1) < 0.25) marks.push([jy, jx, "grass", 0]);
  }
  marks.sort((a, b) => a[0] - b[0]);
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.strokeStyle = INK;
  for (const [y, x, sym, h] of marks) symbol(ctx, sym, x, y, h);

  // Each people's border, as on an old map: a crisp line in its colour with a band of it inside. Drawn from
  // its land blurred and cut at the middle, so it runs smooth where the 2px field went in steps. The sea
  // counts as everyone's, so a coast is not lined twice.
  const mask = document.createElement("canvas"), soft = document.createElement("canvas");
  // At twice the map's units, blurred over several cells, so the line holds up close.
  const R = 2;
  mask.width = W; mask.height = H; soft.width = 1000 * R; soft.height = 640 * R;
  const mctx = mask.getContext("2d"), sctx = soft.getContext("2d", { willReadFrequently: true });
  for (const fid of new Set(places.map((p) => p.fid).filter(Boolean))) {
    const m = new ImageData(W, H), col = places.find((p) => p.fid === fid).col;
    for (let i = 0; i < W * H; i++) if (water[i] || places[owner[i]].fid === fid) m.data[i * 4 + 3] = 255;
    mctx.putImageData(m, 0, 0);
    sctx.clearRect(0, 0, 1000 * R, 640 * R); sctx.filter = "blur(7px)"; sctx.drawImage(mask, 0, 0, 1000 * R, 640 * R); sctx.filter = "none";
    const a = sctx.getImageData(0, 0, 1000 * R, 640 * R).data;
    const line = `rgb(${col.map((v) => (v * 0.62) | 0)})`, band = `rgba(${col.join(",")},.32)`;
    for (let y = 0; y < 640 * R; y++) for (let x = 0; x < 1000 * R; x++) {
      const v = a[(y * 1000 * R + x) * 4 + 3];
      if (v > 118 && v < 150) { ctx.fillStyle = line; ctx.fillRect(x / R, y / R, 1 / R, 1 / R); }
      else if (v >= 150 && v < 225) { ctx.fillStyle = band; ctx.fillRect(x / R, y / R, 1 / R, 1 / R); }
    }
  }

  // Worn roads bold and solid, the little walked ones faint: 112 roads alike were a tangle.
  const WEAR = [[0.8, 0.18, [2, 5]], [1.2, 0.45, [5, 4]], [1.8, 0.7, [7, 3]], [2.8, 0.85, []]];
  for (const [k, pts] of roadPts.entries()) {
    const [width, alpha, dash] = WEAR[roads[k][2] ?? 2];
    ctx.setLineDash(dash);
    ctx.lineWidth = width;
    ctx.strokeStyle = `rgba(60,42,25,${alpha})`;
    ctx.beginPath();
    pts.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    ctx.stroke();
  }
  // Sea lanes, dotted over the water as a chart has them.
  ctx.setLineDash([1.5, 4]); ctx.lineWidth = 1.4; ctx.strokeStyle = "rgba(40,52,70,.55)";
  for (const pts of lanePts) { ctx.beginPath(); pts.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.stroke(); }
  ctx.setLineDash([]);
  ctx.strokeStyle = INK;
  ctx.lineWidth = 2; ctx.strokeRect(8, 8, 984, 624);
  ctx.lineWidth = 0.8; ctx.strokeRect(14, 14, 972, 612);
  return lanePts;
}

function symbol(ctx, sym, x, y, h) {
  const path = (pts, fill) => {
    ctx.beginPath();
    pts.forEach(([a, b], k) => (k ? ctx.lineTo(x + a, y + b) : ctx.moveTo(x + a, y + b)));
    if (fill) { ctx.fillStyle = fill; ctx.fill(); }
    ctx.stroke();
  };
  ctx.lineWidth = 1;
  if (sym === "tree") {
    const s = 5 + h * 3;
    path([[0, 0], [0, s * 0.5]]);
    if (h < 0.5) path([[0, -s * 1.5], [s * 0.7, 0], [-s * 0.7, 0], [0, -s * 1.5]], "#6f7f4a");
    else { ctx.beginPath(); ctx.arc(x, y - s * 0.55, s * 0.65, 0, 7); ctx.fillStyle = "#7d8a52"; ctx.fill(); ctx.stroke(); }
  } else if (sym === "mountain") {
    const s = 10 + h * 9;
    path([[-s, 0], [-s * 0.1, -s * 1.1], [s, 0]], "#cbbf9f");
    path([[-s * 0.1, -s * 1.1], [s, 0], [s * 0.15, 0]], "#9c8f74");
    path([[-s, 0], [-s * 0.1, -s * 1.1], [s, 0]]);
  } else if (sym === "tuft") {
    path([[-4, -4], [-1, 0]]); path([[0, -6], [0, 0]]); path([[4, -4], [1, 0]]);
  } else if (sym === "grass") {
    ctx.lineWidth = 0.7; path([[-3, -1], [-1, 0], [1, -2]]); path([[2, 0], [4, -1.5]]);
  } else if (sym === "marsh") {
    path([[-6, 0], [6, 0]]); path([[-3, 0], [-4, -5]]); path([[0, 0], [0, -6]]); path([[3, 0], [4, -5]]);
  } else if (sym === "furrow") {
    for (let k = -1; k <= 1; k++) path([[-6 + k * 2, k * 3], [6 + k * 2, k * 3 - 2]]);
  } else if (sym === "house") {
    path([[-4, 0], [-4, -5], [4, -5], [4, 0], [-4, 0]], "#c9ad7c");
    path([[-5.5, -5], [0, -9.5], [5.5, -5]], "#8f6a44");
  } else if (sym === "tomb") {
    if (h < 0.4) { path([[0, 0], [0, -8]]); path([[-3, -5.5], [3, -5.5]]); }
    else { ctx.beginPath(); ctx.moveTo(x - 3, y); ctx.lineTo(x - 3, y - 5); ctx.arc(x, y - 5, 3, Math.PI, 0); ctx.lineTo(x + 3, y); ctx.fillStyle = "#a99a8c"; ctx.fill(); ctx.stroke(); }
  } else if (sym === "mound") {
    const s = 7 + h * 5;
    ctx.beginPath(); ctx.arc(x, y, s, Math.PI, 0); ctx.fillStyle = "#a99b80"; ctx.fill(); ctx.stroke();
    path([[-s - 3, 0], [s + 3, 0]]);
  } else if (sym === "reed") {
    path([[0, 0], [-1, -6]]); path([[2, 0], [3, -5]]);
  }
}
