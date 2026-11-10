// The stage's art, all drawn in code: ground, buildings by what they are for,
// trees and stones, people as small figures, and the weather, smoke and light
// over them. A place's drawings are in its 1000x640 units. What a building looks
// like comes from what its content says it does, so ones Logos adds look right too.

const rgb = (c, k = 1, a = 1) => `rgba(${Math.min(255, c[0] * k) | 0},${Math.min(255, c[1] * k) | 0},${Math.min(255, c[2] * k) | 0},${a})`;
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);

// ---------- seasons, weather, light ----------

// Spring, summer, autumn, winter (the viewer's calendar: four seasons from Day 1).
const seasonOf = (tick) => Math.floor(((Math.floor(tick / 24) % 365) * 4) / 365);
// Each day's weather, the same for everyone who looks: rain (snow in winter) by the season's odds, and a wind.
function weatherOf(tick) {
  const day = Math.floor(tick / 24), season = seasonOf(tick);
  const wet = hashOf(state.name + day) < [0.3, 0.15, 0.45, 0.5][season];
  return { season, rain: wet && season !== 3, snow: wet && season === 3, wind: (hashOf("wind" + day) - 0.5) * 2 };
}
// How dark the hour is and of what colour: dawn pink, dusk amber, night blue.
function lightOf(hour, w) {
  const blend = (a, b, t) => mix(a, b, Math.min(1, Math.max(0, t)));
  const night = [14, 18, 46], dusk = [70, 36, 40], dawn = [80, 50, 70];
  let dark = 0, tint = night;
  if (hour >= 17 && hour < 20) { const t = (hour - 17) / 3; dark = 0.12 + 0.28 * t; tint = blend([90, 50, 20], dusk, t); }
  else if (hour >= 20 && hour < 22) { const t = (hour - 20) / 2; dark = 0.4 + 0.18 * t; tint = blend(dusk, night, t); }
  else if (hour >= 22 || hour < 4) dark = 0.58;
  else if (hour < 7) { const t = (hour - 4) / 3; dark = 0.58 * (1 - t); tint = blend(night, dawn, t); }
  if (w.rain || w.snow) dark = Math.max(dark, 0.14);
  return { dark, tint };
}

// Darkness over the whole picture, with holes where lights are, then their glow on top.
function drawLight(ctx, W, H, dpr, light, lights) {
  if (light.dark < 0.02) return;
  const cv = (stage.darkCv ||= document.createElement("canvas"));
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) { cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr); }
  const d = cv.getContext("2d");
  d.setTransform(dpr, 0, 0, dpr, 0, 0);
  d.globalCompositeOperation = "source-over";
  d.clearRect(0, 0, W, H);
  d.fillStyle = rgb(light.tint, 1, light.dark);
  d.fillRect(0, 0, W, H);
  const lit = light.dark > 0.2;
  if (lit) {
    d.globalCompositeOperation = "destination-out";
    for (const l of lights) {
      const g = d.createRadialGradient(l.x, l.y, 0, l.x, l.y, l.r);
      g.addColorStop(0, `rgba(0,0,0,${0.85 * l.k})`); g.addColorStop(1, "rgba(0,0,0,0)");
      d.fillStyle = g; d.fillRect(l.x - l.r, l.y - l.r, 2 * l.r, 2 * l.r);
    }
  }
  ctx.drawImage(cv, 0, 0, W, H);
  if (!lit) return;
  ctx.save();
  ctx.globalCompositeOperation = "lighter";
  const k = Math.min(1, (light.dark - 0.2) * 3);
  for (const l of lights) {
    const r = l.r * 0.35, g = ctx.createRadialGradient(l.x, l.y, 0, l.x, l.y, r);
    g.addColorStop(0, rgb(l.col, 1, 0.45 * k * l.k)); g.addColorStop(1, rgb(l.col, 1, 0));
    ctx.fillStyle = g; ctx.fillRect(l.x - r, l.y - r, r * 2, r * 2);
  }
  ctx.restore();
}

// ---------- particles: smoke, rain, snow, leaves, fireflies ----------

const sky = { parts: [] };

function skyStep(ctx, W, H, dt, now, w, light, smoke) {
  const P = sky.parts, wind = w.wind;
  // Chimneys breathe out a puff now and then, more in the cold.
  for (const s of smoke) if (Math.random() < dt * (w.season === 3 ? 3 : 1.6) * s.k) P.push({ kind: "smoke", x: s.x, y: s.y, vx: wind * 6, vy: -10 - Math.random() * 6, r: 2 * s.scale, g: 5 * s.scale, age: 0, life: 4 + Math.random() * 2 });
  const want = (kind, n, make) => { let have = 0; for (const p of P) if (p.kind === kind) have++; for (; have < n; have++) P.push(make()); };
  if (w.rain) want("rain", 220, () => ({ kind: "rain", x: Math.random() * (W + 200) - 100, y: Math.random() * H, vx: wind * 60 - 30, vy: 520 + Math.random() * 160, age: 0, life: 99 }));
  if (w.snow) want("snow", 160, () => ({ kind: "snow", x: Math.random() * W, y: Math.random() * H, vx: wind * 20, vy: 22 + Math.random() * 22, r: 1 + Math.random() * 2, ph: Math.random() * 6, age: 0, life: 99 }));
  if (w.season === 2 && !w.rain) want("leaf", 18, () => ({ kind: "leaf", x: Math.random() * W, y: -10, vx: 20 + wind * 25, vy: 18 + Math.random() * 14, ph: Math.random() * 6, col: [[190, 110, 40], [170, 70, 30], [210, 160, 60]][Math.floor(Math.random() * 3)], age: 0, life: 99 }));
  if (w.season === 1 && light.dark > 0.3) want("fly", 26, () => ({ kind: "fly", x: Math.random() * W, y: H * 0.3 + Math.random() * H * 0.7, ph: Math.random() * 6, age: 0, life: 6 + Math.random() * 8 }));
  for (let i = P.length - 1; i >= 0; i--) {
    const p = P[i];
    p.age += dt;
    const gone = p.age > p.life || p.y > H + 20 || p.x < -120 || p.x > W + 120 || (p.kind === "rain" && !w.rain) || (p.kind === "snow" && !w.snow) || (p.kind === "fly" && light.dark < 0.25);
    if (gone) {
      if ((p.kind === "rain" && w.rain) || (p.kind === "snow" && w.snow)) { p.y = -10; p.x = Math.random() * (W + 200) - 100; p.age = 0; continue; }
      P.splice(i, 1); continue;
    }
    if (p.kind === "leaf") { p.x += (p.vx + Math.sin(now / 600 + p.ph) * 30) * dt; p.y += p.vy * dt; }
    else if (p.kind === "snow") { p.x += (p.vx + Math.sin(now / 900 + p.ph) * 10) * dt; p.y += p.vy * dt; }
    else if (p.kind === "fly") { p.x += Math.sin(now / 1300 + p.ph * 3) * 12 * dt; p.y += Math.cos(now / 1100 + p.ph) * 10 * dt; }
    else { p.x += p.vx * dt; p.y += p.vy * dt; }
    if (p.kind === "smoke") { p.vy *= 1 - dt * 0.15; p.vx += wind * dt * 4; }
  }
  for (const p of P) {
    const t = p.age / p.life;
    if (p.kind === "smoke") {
      const r = p.r + p.g * t * 3;
      ctx.fillStyle = `rgba(${light.dark > 0.3 ? "90,90,100" : "200,198,192"},${0.38 * (1 - t)})`;
      ctx.beginPath(); ctx.arc(p.x, p.y, r, 0, 7); ctx.fill();
    } else if (p.kind === "rain") {
      ctx.strokeStyle = "rgba(190,205,225,.45)"; ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(p.x + p.vx * 0.025, p.y + p.vy * 0.025); ctx.stroke();
    } else if (p.kind === "snow") {
      ctx.fillStyle = "rgba(250,252,255,.9)"; ctx.beginPath(); ctx.arc(p.x, p.y, p.r, 0, 7); ctx.fill();
    } else if (p.kind === "leaf") {
      ctx.save(); ctx.translate(p.x, p.y); ctx.rotate(now / 400 + p.ph); ctx.fillStyle = rgb(p.col);
      ctx.beginPath(); ctx.ellipse(0, 0, 4, 2, 0, 0, 7); ctx.fill(); ctx.restore();
    } else if (p.kind === "fly") {
      const a = 0.5 + 0.5 * Math.sin(now / 300 + p.ph * 5);
      ctx.fillStyle = `rgba(230,255,140,${a * Math.min(1, (1 - t) * 3)})`; ctx.beginPath(); ctx.arc(p.x, p.y, 1.6, 0, 7); ctx.fill();
      ctx.fillStyle = `rgba(230,255,140,${a * 0.15})`; ctx.beginPath(); ctx.arc(p.x, p.y, 6, 0, 7); ctx.fill();
    }
  }
}

// Shadows of clouds drifting over the land, fixed to it: v is where the land's 1000x640 lies on screen ({ ox, oy, k }).
function cloudShadows(ctx, now, w, v) {
  const n = w.rain || w.snow ? 5 : 3, dir = w.wind >= 0 ? 1 : -1;
  for (let i = 0; i < n; i++) {
    const sp = 8 + i * 3, r = (160 + i * 60) * v.k;
    const wx = ((((now / 1000) * sp * dir + i * 517) % 1600) + 1600) % 1600 - 300, wy = ((i * 331) % 640) + Math.sin(now / 20000 + i) * 40;
    const cx = v.ox + wx * v.k, cy = v.oy + wy * v.k;
    const g = ctx.createRadialGradient(cx, cy, 0, cx, cy, r);
    g.addColorStop(0, `rgba(20,24,40,${w.rain || w.snow ? 0.12 : 0.08})`); g.addColorStop(1, "rgba(20,24,40,0)");
    ctx.fillStyle = g; ctx.fillRect(cx - r, cy - r, 2 * r, 2 * r);
  }
}

// ---------- ground ----------

// [grass, darker grass, earth] for a place of each kind; others take the plain.
const GROUND = {
  forest: [[92, 128, 62], [58, 88, 44], [110, 90, 60]], deepwood: [[70, 108, 56], [44, 70, 40], [96, 80, 56]], grove: [[104, 140, 70], [70, 102, 52], [120, 98, 64]],
  fields: [[150, 162, 84], [112, 132, 62], [150, 120, 76]], village: [[124, 150, 78], [92, 118, 60], [150, 124, 88]], crossroads: [[130, 148, 80], [98, 116, 62], [156, 128, 90]],
  quarry: [[150, 146, 130], [112, 108, 96], [140, 124, 100]], mine: [[132, 124, 110], [96, 90, 80], [120, 104, 86]], crater: [[120, 110, 100], [80, 72, 66], [100, 86, 74]],
  necropolis: [[112, 110, 104], [78, 74, 78], [104, 92, 86]], barrow: [[118, 126, 92], [84, 92, 70], [110, 96, 76]], grave: [[110, 114, 96], [78, 80, 72], [100, 90, 78]],
  queensbarrow: [[118, 126, 92], [84, 92, 70], [110, 96, 76]], battlefield: [[126, 120, 86], [90, 84, 64], [120, 98, 72]], wilds: [[128, 132, 80], [92, 98, 60], [120, 104, 72]],
  lake: [[110, 140, 80], [76, 108, 62], [130, 116, 84]], coast: [[196, 182, 140], [160, 148, 110], [180, 162, 120]], reef: [[190, 178, 140], [150, 140, 110], [170, 156, 120]],
  weir: [[110, 140, 84], [78, 106, 64], [130, 116, 84]], burn: [[96, 92, 80], [64, 60, 54], [90, 80, 70]], ruin: [[126, 134, 90], [92, 100, 70], [130, 116, 92]],
};
const PLAIN_GROUND = [[124, 146, 78], [90, 112, 60], [146, 122, 86]];
const WATERY = new Set(["lake", "coast", "reef", "weir"]);
const SNOW = [236, 240, 246];

// The ground's colours this season.
function groundOf(kind, season) {
  let [g1, g2, e] = GROUND[kind] || PLAIN_GROUND;
  if (season === 0) { g1 = mix(g1, [112, 168, 72], 0.2); g2 = mix(g2, [80, 130, 56], 0.2); }
  if (season === 1) { g1 = mix(g1, [170, 168, 90], 0.2); }
  if (season === 2) { g1 = mix(g1, [176, 136, 72], 0.35); g2 = mix(g2, [130, 96, 54], 0.3); }
  return [g1, g2, e];
}

// Grass and earth blotched by noise, snow lying in winter; painted small and drawn up smooth.
function paintGround(ctx, kind, season, seed, x0, y0, w, h) {
  const { fbm } = makeNoise(seed);
  const [g1, g2, e] = groundOf(kind, season);
  const S = 4, cw = Math.ceil(w / S), ch = Math.ceil(h / S);
  const cv = document.createElement("canvas");
  cv.width = cw; cv.height = ch;
  const c = cv.getContext("2d"), img = c.createImageData(cw, ch);
  for (let j = 0; j < ch; j++) for (let i = 0; i < cw; i++) {
    const x = (x0 + i * S) / 90, y = (y0 + j * S) / 90;
    const n = fbm(x, y), m = fbm(x * 2.7 + 40, y * 2.7 + 9), dirt = fbm(x * 0.6 + 90, y * 0.6 + 30);
    let col = mix(g2, g1, Math.min(1, Math.max(0, (n - 0.3) * 2.2)));
    col = mix(col, e, Math.max(0, (dirt - 0.6) * 2.5));
    col = col.map((v) => v * (0.94 + m * 0.12));
    if (season === 3) col = mix(col, SNOW, Math.min(0.92, Math.max(0, (n - 0.22) * 3)));
    const k = (j * cw + i) * 4;
    img.data[k] = col[0]; img.data[k + 1] = col[1]; img.data[k + 2] = col[2]; img.data[k + 3] = 255;
  }
  c.putImageData(img, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.drawImage(cv, x0, y0, cw * S, ch * S);
  // Little strokes of grass, lighter and darker.
  const rnd = (i, k) => hashOf(seed + ":" + i + "," + k);
  ctx.lineWidth = 1;
  for (let i = 0; i < 1400; i++) {
    const x = x0 + rnd(i, 0) * w, y = y0 + rnd(i, 1) * h;
    ctx.strokeStyle = rnd(i, 2) < 0.5 ? rgb(g2, 0.8, 0.55) : rgb(g1, 1.15, 0.5);
    if (season === 3 && rnd(i, 3) < 0.6) continue;
    ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + (rnd(i, 4) - 0.5) * 3, y - 3 - rnd(i, 5) * 3); ctx.stroke();
  }
  if (season === 0) for (let i = 0; i < 70; i++) {
    ctx.fillStyle = ["#f4f0e0", "#f0d860", "#d890c8", "#a8c0f0"][Math.floor(rnd(i, 7) * 4)];
    ctx.beginPath(); ctx.arc(x0 + rnd(i, 8) * w, y0 + rnd(i, 9) * h, 1.3, 0, 7); ctx.fill();
  }
}

// A road from the square out of the picture: worn earth with soft edges and two ruts.
function paintRoad(ctx, from, to, bend, earth, season) {
  const mx = (from.x + to.x) / 2 + bend.x, my = (from.y + to.y) / 2 + bend.y;
  const path = () => { ctx.beginPath(); ctx.moveTo(from.x, from.y); ctx.quadraticCurveTo(mx, my, to.x, to.y); };
  ctx.lineCap = "round";
  const top = season === 3 ? mix(earth, SNOW, 0.35) : earth;
  for (const [w, col, a] of [[30, earth, 0.18], [22, earth, 0.55], [16, top, 0.9]]) { ctx.strokeStyle = rgb(col, 1, a); ctx.lineWidth = w; path(); ctx.stroke(); }
  ctx.setLineDash([10, 7]); ctx.strokeStyle = rgb(earth, 0.75, 0.5); ctx.lineWidth = 1.5;
  for (const off of [-4, 4]) { ctx.save(); ctx.translate(off * 0.5, off); path(); ctx.stroke(); ctx.restore(); }
  ctx.setLineDash([]);
}

// The square: cobbles where people have built much, trodden earth elsewhere.
function paintSquare(ctx, x, y, cobbled, earth, season, seed) {
  ctx.save();
  ctx.beginPath(); ctx.ellipse(x, y, 125, 78, 0, 0, 7);
  ctx.fillStyle = rgb(cobbled ? [150, 140, 124] : earth, 1, 1); ctx.fill();
  ctx.clip();
  if (cobbled) {
    for (let j = -80; j < 80; j += 9) for (let i = -130; i < 130; i += 11) {
      const h = hashOf(seed + i + "," + j);
      ctx.fillStyle = rgb([170, 160, 144], 0.85 + h * 0.3);
      ctx.beginPath(); ctx.ellipse(x + i + (j % 18 ? 5 : 0) + h * 2, y + j, 4.6, 3.6, 0, 0, 7); ctx.fill();
    }
  }
  if (season === 3) { ctx.fillStyle = "rgba(240,244,248,.45)"; ctx.fillRect(x - 130, y - 80, 260, 160); }
  ctx.restore();
  ctx.strokeStyle = "rgba(60,44,28,.35)"; ctx.lineWidth = 3;
  ctx.beginPath(); ctx.ellipse(x, y, 125, 78, 0, 0, 7); ctx.stroke();
}

// ---------- trees, stones and the like ----------

function shadow(ctx, x, y, rx, ry = rx * 0.35) {
  ctx.fillStyle = "rgba(20,16,10,.22)";
  ctx.beginPath(); ctx.ellipse(x + rx * 0.35, y + 1, rx, ry, 0, 0, 7); ctx.fill();
}
function conifer(ctx, x, y, s, season) {
  shadow(ctx, x, y, 10 * s);
  ctx.fillStyle = "#5a3e26"; ctx.fillRect(x - 1.5 * s, y - 6 * s, 3 * s, 6 * s);
  const green = [44, 86, 52];
  for (let i = 0; i < 3; i++) {
    const w = (12 - i * 3) * s, b = y - 4 * s - i * 8 * s, t = b - 14 * s;
    ctx.fillStyle = rgb(green, 0.9 + i * 0.12);
    ctx.beginPath(); ctx.moveTo(x - w, b); ctx.lineTo(x, t); ctx.lineTo(x + w, b); ctx.closePath(); ctx.fill();
    if (season === 3) { ctx.fillStyle = "rgba(244,248,252,.85)"; ctx.beginPath(); ctx.moveTo(x - w * 0.5, b - 7 * s); ctx.lineTo(x, t); ctx.lineTo(x + w * 0.5, b - 7 * s); ctx.closePath(); ctx.fill(); }
  }
}
function broadleaf(ctx, x, y, s, season, h) {
  shadow(ctx, x, y, 12 * s);
  ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 3 * s;
  ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 14 * s); ctx.stroke();
  if (season === 3) {
    ctx.lineWidth = 1.4 * s;
    for (const a of [-0.9, -0.3, 0.4, 1]) { ctx.beginPath(); ctx.moveTo(x, y - 12 * s); ctx.lineTo(x + Math.sin(a) * 12 * s, y - 12 * s - Math.cos(a) * 12 * s); ctx.stroke(); }
    return;
  }
  const leaf = season === 2 ? [[196, 120, 48], [176, 84, 36], [210, 168, 70]][Math.floor(h * 3)] : season === 0 ? [96, 150, 70] : [70, 124, 58];
  for (const [dx, dy, r, k] of [[-6, -16, 9, 0.85], [6, -17, 9, 0.9], [0, -24, 10, 1.05], [0, -18, 8, 1.15]]) {
    ctx.fillStyle = rgb(leaf, k); ctx.beginPath(); ctx.arc(x + dx * s, y + dy * s, r * s, 0, 7); ctx.fill();
  }
  if (season === 0 && h > 0.6) for (let i = 0; i < 5; i++) { ctx.fillStyle = "#f6d8e6"; ctx.beginPath(); ctx.arc(x + (hashOf(h + "b" + i) - 0.5) * 18 * s, y - 14 * s - hashOf(h + "c" + i) * 16 * s, 1.5 * s, 0, 7); ctx.fill(); }
}
function deadTree(ctx, x, y, s) {
  shadow(ctx, x, y, 8 * s);
  ctx.strokeStyle = "#3e3430"; ctx.lineWidth = 2.5 * s; ctx.lineCap = "round";
  ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 20 * s); ctx.moveTo(x, y - 12 * s); ctx.lineTo(x - 8 * s, y - 20 * s); ctx.moveTo(x, y - 16 * s); ctx.lineTo(x + 7 * s, y - 25 * s); ctx.stroke();
}
function rock(ctx, x, y, s, h) {
  shadow(ctx, x, y, 8 * s);
  const c = [140 + h * 30, 136 + h * 26, 128 + h * 20];
  ctx.fillStyle = rgb(c); ctx.beginPath();
  ctx.moveTo(x - 9 * s, y); ctx.lineTo(x - 6 * s, y - 7 * s); ctx.lineTo(x + 1 * s, y - 10 * s); ctx.lineTo(x + 8 * s, y - 5 * s); ctx.lineTo(x + 9 * s, y); ctx.closePath(); ctx.fill();
  ctx.fillStyle = rgb(c, 1.15); ctx.beginPath(); ctx.moveTo(x - 6 * s, y - 7 * s); ctx.lineTo(x + 1 * s, y - 10 * s); ctx.lineTo(x + 1 * s, y - 4 * s); ctx.closePath(); ctx.fill();
}
function grave(ctx, x, y, s, h) {
  shadow(ctx, x, y, 6 * s);
  ctx.fillStyle = rgb([130, 128, 124], 0.9 + h * 0.2);
  if (h < 0.5) { ctx.beginPath(); ctx.moveTo(x - 4 * s, y); ctx.lineTo(x - 4 * s, y - 8 * s); ctx.arc(x, y - 8 * s, 4 * s, Math.PI, 0); ctx.lineTo(x + 4 * s, y); ctx.fill(); }
  else { ctx.fillRect(x - 1.2 * s, y - 13 * s, 2.4 * s, 13 * s); ctx.fillRect(x - 5 * s, y - 10 * s, 10 * s, 2.4 * s); }
}
function bush(ctx, x, y, s, season) {
  shadow(ctx, x, y, 7 * s);
  const c = season === 2 ? [150, 110, 50] : season === 3 ? [200, 206, 210] : [78, 120, 58];
  for (const [dx, dy, r] of [[-4, -4, 5], [4, -4, 5], [0, -7, 5]]) { ctx.fillStyle = rgb(c, 0.9 + dy * -0.02); ctx.beginPath(); ctx.arc(x + dx * s, y + dy * s, r * s, 0, 7); ctx.fill(); }
}
function reeds(ctx, x, y, s) {
  ctx.strokeStyle = "#6a7a3a"; ctx.lineWidth = 1.2;
  for (let i = -2; i <= 2; i++) { ctx.beginPath(); ctx.moveTo(x + i * 2 * s, y); ctx.quadraticCurveTo(x + i * 3 * s, y - 8 * s, x + i * 4 * s, y - 14 * s); ctx.stroke(); }
  ctx.fillStyle = "#5a3e26"; ctx.fillRect(x + 3 * s, y - 15 * s, 2 * s, 5 * s);
}
function tent(ctx, x, y, s, col) {
  shadow(ctx, x, y, 14 * s);
  ctx.fillStyle = rgb(col); ctx.beginPath(); ctx.moveTo(x - 14 * s, y); ctx.lineTo(x, y - 18 * s); ctx.lineTo(x + 14 * s, y); ctx.closePath(); ctx.fill();
  ctx.fillStyle = rgb(col, 0.6); ctx.beginPath(); ctx.moveTo(x - 3 * s, y); ctx.lineTo(x, y - 10 * s); ctx.lineTo(x + 3 * s, y); ctx.fill();
}
function mound(ctx, x, y, s, season) {
  ctx.fillStyle = season === 3 ? "#e6eaee" : "#7a8a58"; ctx.beginPath(); ctx.ellipse(x, y, 22 * s, 11 * s, 0, Math.PI, 0); ctx.fill();
  ctx.fillStyle = "#8a8478"; ctx.fillRect(x - 3 * s, y - 13 * s, 6 * s, 8 * s);
}

// What grows or lies about a place of each kind, and how much of it.
function propsFor(kind) {
  const T = (f, n) => ({ f, n });
  return ({
    forest: T("conifer broadleaf conifer", 90), deepwood: T("broadleaf conifer broadleaf", 110), grove: T("broadleaf broadleaf bush", 60),
    fields: T("bush broadleaf", 18), village: T("broadleaf bush", 18), crossroads: T("broadleaf bush rock", 16), abbey: T("broadleaf bush grave", 18),
    quarry: T("rock rock bush", 40), mine: T("rock rock deadTree", 36), crater: T("rock rock", 40), burn: T("deadTree rock", 26),
    necropolis: T("grave grave deadTree", 50), barrow: T("mound grave deadTree", 26), queensbarrow: T("mound grave deadTree", 26), grave: T("grave grave deadTree", 40),
    battlefield: T("grave deadTree rock", 30), wilds: T("bush deadTree broadleaf", 40), lake: T("reeds broadleaf bush", 30), weir: T("reeds broadleaf", 26),
    coast: T("rock bush", 18), reef: T("rock", 22), ruin: T("rock bush deadTree", 26), warcamp: T("tent tent bush", 16), altar: T("grave rock deadTree", 22),
  })[kind] || T("broadleaf bush rock", 24);
}
function prop(ctx, f, x, y, s, season, h) {
  if (f === "conifer") conifer(ctx, x, y, s, season);
  else if (f === "broadleaf") broadleaf(ctx, x, y, s, season, h);
  else if (f === "deadTree") deadTree(ctx, x, y, s);
  else if (f === "rock") rock(ctx, x, y, s, h);
  else if (f === "grave") grave(ctx, x, y, s, h);
  else if (f === "bush") bush(ctx, x, y, s, season);
  else if (f === "reeds") reeds(ctx, x, y, s);
  else if (f === "tent") tent(ctx, x, y, s, h < 0.5 ? [180, 160, 120] : [150, 70, 50]);
  else if (f === "mound") mound(ctx, x, y, s, season);
}

// ---------- buildings ----------

// What a building looks like, from what it is for.
function archetype(kind, d) {
  const k = kind;
  if (/well/.test(k)) return "well";
  if (/sawpit|saw_pit|sawmill/.test(k)) return "sawyard";
  if (/mill/.test(k)) return "mill";
  if (/oven|kiln/.test(k)) return "oven";
  if (/hearth/.test(k)) return "hearth";
  if (/forge|smith/.test(k)) return "forge";
  if (/tann|dye/.test(k)) return "racks";
  if (/still/.test(k)) return "still";
  if (/sty|kennel|pen|fold|coop|byre/.test(k)) return "pen";
  if (/landing|dock|pier|wharf|jetty/.test(k)) return "dock";
  if (/^den$|hideout|lair|cave/.test(k)) return "cave";
  if (/field|farm|orchard|vineyard|garden|paddy/.test(k)) return "field";
  if (/apiary|hive|skep/.test(k)) return "hives";
  if (/pit|quarry|mine|delving|dig/.test(k)) return "pit";
  if (/coppice|grove|wood/.test(k) || d.resource?.item === "wood") return "grove";
  if (/charnel/.test(k)) return "pit";
  if (/crypt|tomb|mausoleum|ossuary/.test(k)) return "crypt";
  if (/shrine|altar|idol|totem/.test(k)) return "shrine";
  if (/chapel|temple|church/.test(k)) return "chapel";
  if (/keep|castle|hall|fort/.test(k) || (d.defense && d.housing)) return "keep";
  if (/tower|lookout/.test(k) || d.defense) return "tower";
  if (/market|stall/.test(k)) return "stall";
  if (d.storage || /store|barn|granary|shed|stable/.test(k)) return "barn";
  if (/inn|tavern/.test(k)) return "inn";
  if (d.station) return "workshop";
  if (d.housing) return "house";
  if (d.resource) return "yard";
  return "house";
}
// Fires that smoke: hearths, ovens, forges, kilns, stills and homes.
const FIRE = /forge|oven|hearth|kiln|still|smoke|brew|smelt|bake|inn|house|keep|lab/;
// How a people builds: walls and roofs to draw with, the light in its windows, and how its painted
// buildings are tinted. content/looks.json gives each people one; one without gets one by its name.
const LOOKS = {
  // Plaster, timber and thatch.
  timber: { wall: [[226, 214, 186], [196, 170, 128], [214, 196, 160]], roof: [[192, 154, 84], [166, 84, 56], [128, 88, 56]], light: [255, 196, 110], paint: "" , detail: "frame" },
  // Grey dressed stone and slate: a garrison's.
  stone: { wall: [[170, 168, 160], [150, 148, 142], [186, 182, 172]], roof: [[84, 90, 102], [96, 102, 112], [72, 78, 90]], light: [255, 214, 150], paint: "saturate(0.4) contrast(1.08) brightness(0.95)" , detail: "courses" },
  // Dark stone and ghost lights: the dead's.
  gothic: { dead: true, wall: [[92, 88, 98]], roof: [[50, 46, 58]], light: [160, 255, 200], paint: "saturate(0.25) brightness(0.62) hue-rotate(200deg)" , detail: "courses" },
  // Weathered, tarred wood and lantern light: smugglers'.
  smuggler: { wall: [[112, 98, 82], [96, 84, 72], [126, 110, 90]], roof: [[56, 50, 46], [70, 60, 52]], light: [255, 170, 90], paint: "sepia(0.35) saturate(0.6) brightness(0.68)" , detail: "planks" },
  // Pale limestone under red tile: a cloister's.
  monastic: { wall: [[238, 230, 210], [226, 218, 196]], roof: [[178, 92, 64], [160, 80, 56]], light: [255, 226, 160], paint: "sepia(0.15) saturate(0.75) brightness(1.12)" , detail: "courses" },
  // Red-stained timber under black roofs.
  // Soot-black stone under lead, lit by candles: a library's.
  library: { wall: [[70, 70, 82], [58, 60, 72], [84, 82, 90]], roof: [[40, 44, 54], [52, 56, 66]], light: [255, 200, 120], paint: "saturate(0.55) brightness(0.8)" , detail: "courses" },
  blood: { wall: [[150, 92, 80], [132, 78, 70], [166, 112, 98]], roof: [[58, 36, 36], [76, 44, 40]], light: [255, 150, 110], paint: "hue-rotate(-18deg) saturate(1.25) brightness(0.78)" , detail: "frame" },
};
const lookOf = (fid) => LOOKS[wiki?.looks?.[fid]] || (fid ? [LOOKS.timber, LOOKS.stone, LOOKS.smuggler, LOOKS.monastic, LOOKS.blood][Math.floor(hashOf(fid) * 5)] : LOOKS.timber);

// A building's colours, by how its people builds (the dead's, or anything only the undead raise, in their dark stone).
function styleOf(kind, d, owner) {
  const look = d.species?.length && d.species.every((s) => s === "undead") ? LOOKS.gothic : lookOf(owner);
  const pick = (list, salt) => list[Math.floor(hashOf(kind + owner + salt) * list.length)];
  return { dead: !!look.dead, wall: pick(look.wall, ""), roof: pick(look.roof, "r"), light: look.light, paint: look.paint, detail: look.detail, look, trim: factionColor[owner] };
}

// A house in three-quarter view: front gable, one side and roof slope back to the right.
// Returns its windows (lights) and chimney top (smoke), in the same units.
function box(ctx, x, y, o) {
  const { w, h, d = 22, rh = w * 0.5, st, season, door = true, chimney = false, slope } = o;
  const dx = d * 0.6, dy = -d * 0.38, out = { lights: [], smoke: [] };
  shadow(ctx, x + w * 0.2, y, w * 0.75, 7);
  // Side, then front.
  ctx.fillStyle = rgb(st.wall, 0.72);
  ctx.beginPath(); ctx.moveTo(x + w / 2, y); ctx.lineTo(x + w / 2 + dx, y + dy); ctx.lineTo(x + w / 2 + dx, y + dy - h); ctx.lineTo(x + w / 2, y - h); ctx.closePath(); ctx.fill();
  const g = ctx.createLinearGradient(0, y - h, 0, y);
  g.addColorStop(0, rgb(st.wall, 1.04)); g.addColorStop(1, rgb(st.wall, 0.86));
  ctx.fillStyle = g; ctx.fillRect(x - w / 2, y - h, w, h);
  if (st.detail === "frame") {
    // Timber framing on plaster.
    ctx.strokeStyle = "rgba(90,60,36,.8)"; ctx.lineWidth = 1.6;
    ctx.strokeRect(x - w / 2 + 1, y - h + 1, w - 2, h - 2);
    ctx.beginPath(); ctx.moveTo(x - w / 2, y - h * 0.5); ctx.lineTo(x + w / 2, y - h * 0.5); ctx.stroke();
  }
  if (st.detail === "courses") {
    ctx.strokeStyle = "rgba(0,0,0,.12)"; ctx.lineWidth = 1;
    for (let r = y - 5; r > y - h; r -= 5) { ctx.beginPath(); ctx.moveTo(x - w / 2, r); ctx.lineTo(x + w / 2, r); ctx.stroke(); }
  }
  if (st.detail === "planks") {
    ctx.strokeStyle = "rgba(0,0,0,.22)"; ctx.lineWidth = 1;
    for (let c = x - w / 2 + 4; c < x + w / 2; c += 4) { ctx.beginPath(); ctx.moveTo(c, y - h); ctx.lineTo(c, y); ctx.stroke(); }
  }
  // Roof: gable over the front, the slope going back.
  const ridgeF = [x, y - h - rh], ridgeB = [x + dx, y + dy - h - rh];
  ctx.fillStyle = rgb(st.wall, 0.95);
  ctx.beginPath(); ctx.moveTo(x - w / 2, y - h); ctx.lineTo(...ridgeF); ctx.lineTo(x + w / 2, y - h); ctx.closePath(); ctx.fill();
  const roof = [[ridgeF[0], ridgeF[1]], [ridgeB[0], ridgeB[1]], [x + w / 2 + dx + 3, y + dy - h + 2], [x + w / 2 + 3, y - h + 2]];
  ctx.fillStyle = rgb(st.roof);
  ctx.beginPath(); roof.forEach(([a, b], i) => (i ? ctx.lineTo(a, b) : ctx.moveTo(a, b))); ctx.closePath(); ctx.fill();
  // Its courses, thatch or tiles.
  ctx.strokeStyle = rgb(st.roof, 0.75, 0.7); ctx.lineWidth = 1;
  for (let t = 0.2; t < 1; t += 0.2) {
    ctx.beginPath(); ctx.moveTo(ridgeF[0] + (roof[3][0] - ridgeF[0]) * t, ridgeF[1] + (roof[3][1] - ridgeF[1]) * t);
    ctx.lineTo(ridgeB[0] + (roof[2][0] - ridgeB[0]) * t, ridgeB[1] + (roof[2][1] - ridgeB[1]) * t); ctx.stroke();
  }
  // The gable's left eave and the ridge.
  ctx.strokeStyle = rgb(st.roof, 0.6); ctx.lineWidth = 3;
  ctx.beginPath(); ctx.moveTo(x - w / 2 - 3, y - h + 2); ctx.lineTo(...ridgeF); ctx.lineTo(...ridgeB); ctx.stroke();
  if (season === 3) {
    ctx.fillStyle = "rgba(244,247,250,.92)";
    ctx.beginPath(); ctx.moveTo(...ridgeF); ctx.lineTo(...ridgeB);
    ctx.lineTo(ridgeB[0] + (roof[2][0] - ridgeB[0]) * 0.55, ridgeB[1] + (roof[2][1] - ridgeB[1]) * 0.55);
    ctx.lineTo(ridgeF[0] + (roof[3][0] - ridgeF[0]) * 0.55, ridgeF[1] + (roof[3][1] - ridgeF[1]) * 0.55); ctx.closePath(); ctx.fill();
  }
  if (chimney) {
    const cx = ridgeF[0] + (roof[3][0] - ridgeF[0]) * 0.3 + dx * 0.55, cy = ridgeF[1] + (roof[3][1] - ridgeF[1]) * 0.3 + dy * 0.55;
    ctx.fillStyle = rgb([120, 100, 90], st.dead ? 0.7 : 1); ctx.fillRect(cx - 3, cy - 12, 6, 12);
    ctx.fillStyle = "rgba(0,0,0,.4)"; ctx.fillRect(cx - 3, cy - 12, 6, 2);
    out.smoke.push({ x: cx, y: cy - 13 });
  }
  if (door) {
    ctx.fillStyle = st.dead ? "#1c1820" : "#5a3a22";
    ctx.beginPath(); ctx.moveTo(x - 4.5, y); ctx.lineTo(x - 4.5, y - 10); ctx.arc(x, y - 10, 4.5, Math.PI, 0); ctx.lineTo(x + 4.5, y); ctx.fill();
  }
  // Windows, which light up at night.
  const wins = w > 30 ? [x - w * 0.3, x + w * 0.3] : [x + w * 0.28];
  const wy = y - Math.min(h * 0.55, 16);
  for (const wx of wins) {
    ctx.fillStyle = st.dead ? "#2a2830" : "#3a3028"; ctx.fillRect(wx - 3.5, wy - 3.5, 7, 7);
    ctx.strokeStyle = rgb(st.wall, 0.6); ctx.lineWidth = 1; ctx.strokeRect(wx - 3.5, wy - 3.5, 7, 7);
    out.lights.push({ x: wx, y: wy, r: 34, col: st.light, k: 0.9 });
  }
  if (h > 34) for (const wx of wins) { ctx.fillStyle = "#3a3028"; ctx.fillRect(wx - 3.5, y - h + 8, 7, 7); out.lights.push({ x: wx, y: y - h + 11, r: 26, col: st.light, k: 0.7 }); }
  const sw = [x + w / 2 + dx * 0.5, y + dy * 0.5 - h * 0.5];
  ctx.fillStyle = "#3a3028"; ctx.beginPath(); ctx.moveTo(sw[0] - 2, sw[1] - 3); ctx.lineTo(sw[0] + 3, sw[1] - 5); ctx.lineTo(sw[0] + 3, sw[1] + 2); ctx.lineTo(sw[0] - 2, sw[1] + 4); ctx.fill();
  out.ridge = ridgeF;
  return out;
}

// One kind of building on its lot, drawn as what it is for. `l` is the lot ({kind, n, site, x, y, owner});
// the lights, smoke and flag it leaves are added to `L`.
function drawBuilding(ctx, l, d, L, season, progress) {
  const st = styleOf(l.kind, d, l.owner), kind = archetype(l.kind, d), { x, y } = l;
  // Only buildings proper are painted; fields, pits, shrines, ovens and the like keep their drawings.
  const art = l.n && (PAINTED.has(kind) || l.landmark) && paintedArt(l.kind);
  if (art) return drawPainted(ctx, l, d, L, art, st);
  const fire = FIRE.test(l.kind) || !!d.housing;
  const keep = (o, scale = 1) => {
    for (const li of o.lights) L.lights.push(li);
    if (fire) for (const s of o.smoke) L.smoke.push({ ...s, k: 1, scale });
  };
  const flag = (px, py) => l.owner && factionColor[l.owner] && L.flags.push({ x: px, y: py, col: factionColor[l.owner] });
  const many = Math.min(l.n, 3);
  if (!l.n) { site(ctx, x, y, st, progress); return; }
  if (kind === "house" || kind === "workshop" || kind === "barn") {
    const spots = [[0, 0], [-26, -16], [26, -14]].slice(0, many).sort((a, b) => a[1] - b[1]);
    for (const [ox, oy] of spots) {
      const s = many > 1 ? 0.78 : 1;
      const o = kind === "barn" ? box(ctx, x + ox, y + oy, { w: 56 * s, h: 24 * s, d: 30 * s, rh: 18 * s, st, season, door: true })
        : box(ctx, x + ox, y + oy, { w: 38 * s, h: 22 * s, d: 22 * s, rh: 17 * s, st, season, chimney: true });
      keep(o, s);
      if (kind === "barn") { ctx.strokeStyle = "rgba(60,40,24,.8)"; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(x + ox - 6 * s, y + oy); ctx.lineTo(x + ox - 6 * s, y + oy - 14 * s); ctx.lineTo(x + ox + 6 * s, y + oy - 14 * s); ctx.lineTo(x + ox + 6 * s, y + oy); ctx.moveTo(x + ox - 6 * s, y + oy - 14 * s); ctx.lineTo(x + ox + 6 * s, y + oy); ctx.stroke(); }
      if (ox === 0 && oy === 0 && kind === "house") flag(o.ridge[0], o.ridge[1]);
    }
    if (kind === "workshop") {
      // A lean-to and its work: an anvil's glow at a forge, crates and a barrel elsewhere.
      ctx.fillStyle = rgb(st.roof, 0.85); ctx.beginPath(); ctx.moveTo(x - 19, y - 18); ctx.lineTo(x - 38, y - 8); ctx.lineTo(x - 38, y - 6); ctx.lineTo(x - 19, y - 14); ctx.fill();
      ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x - 36, y - 7); ctx.lineTo(x - 36, y + 2); ctx.stroke();
      if (/forge|smith|kiln|smelt/.test(l.kind)) { L.lights.push({ x: x - 28, y: y - 2, r: 46, col: [255, 140, 60], k: 1, flicker: true }); ctx.fillStyle = "#e0702a"; ctx.beginPath(); ctx.arc(x - 28, y - 2, 3, 0, 7); ctx.fill(); }
      else { crate(ctx, x - 30, y + 2); barrel(ctx, x - 22, y + 4); }
      flag(x, y - 40);
    }
    return;
  }
  if (kind === "inn") {
    const o = box(ctx, x, y, { w: 50, h: 38, d: 30, rh: 20, st, season, chimney: true });
    keep(o, 1.2);
    ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x - 25, y - 26); ctx.lineTo(x - 34, y - 26); ctx.stroke();
    ctx.fillStyle = st.trim || "#a0703a"; ctx.fillRect(x - 36, y - 25, 8, 9);
    L.lights.push({ x: x - 20, y: y - 6, r: 40, col: st.light, k: 1 });
    return;
  }
  if (kind === "tower") {
    shadow(ctx, x + 4, y, 16, 6);
    ctx.fillStyle = rgb(st.dead ? st.wall : [150, 146, 138]); ctx.fillRect(x - 9, y - 58, 18, 58);
    ctx.fillStyle = rgb(st.dead ? st.wall : [150, 146, 138], 0.72); ctx.beginPath(); ctx.moveTo(x + 9, y); ctx.lineTo(x + 15, y - 4); ctx.lineTo(x + 15, y - 62); ctx.lineTo(x + 9, y - 58); ctx.fill();
    ctx.fillStyle = rgb(st.roof); ctx.beginPath(); ctx.moveTo(x - 13, y - 58); ctx.lineTo(x + 2, y - 82); ctx.lineTo(x + 19, y - 61); ctx.closePath(); ctx.fill();
    ctx.fillStyle = "#3a3028"; ctx.fillRect(x - 2, y - 46, 4, 7);
    L.lights.push({ x, y: y - 42, r: 34, col: st.light, k: 0.9 });
    flag(x + 2, y - 82);
    return;
  }
  if (kind === "keep") {
    for (const [ox, oy, tw, th] of [[-30, -6, 18, 64], [32, -10, 18, 64], [0, 0, 56, 44]]) {
      ctx.fillStyle = rgb(st.dead ? st.wall : [146, 142, 134], ox ? 0.92 : 1); ctx.fillRect(x + ox - tw / 2, y + oy - th, tw, th);
      for (let i = 0; i < tw; i += 6) ctx.fillRect(x + ox - tw / 2 + i, y + oy - th - 5, 3.5, 5);
    }
    shadow(ctx, x + 6, y, 44, 8);
    ctx.fillStyle = "#2e2620"; ctx.beginPath(); ctx.moveTo(x - 7, y); ctx.lineTo(x - 7, y - 16); ctx.arc(x, y - 16, 7, Math.PI, 0); ctx.lineTo(x + 7, y); ctx.fill();
    for (const [lx, ly] of [[-30, -48], [32, -52], [-14, -30], [14, -30]]) { ctx.fillStyle = "#2e2620"; ctx.fillRect(x + lx - 2, y + ly - 4, 4, 7); L.lights.push({ x: x + lx, y: y + ly, r: 30, col: st.light, k: 0.8 }); }
    flag(x - 30, y - 76); flag(x + 32, y - 80);
    return;
  }
  if (kind === "crypt" || kind === "chapel") {
    const o = box(ctx, x, y, { w: kind === "crypt" ? 40 : 30, h: kind === "crypt" ? 22 : 26, d: 20, rh: kind === "crypt" ? 10 : 22, st: { ...st, wall: st.dead ? [110, 104, 112] : [176, 170, 160], roof: st.dead ? [60, 54, 66] : [120, 116, 110] }, season, door: true });
    o.lights.forEach((li) => L.lights.push({ ...li, col: st.dead ? [180, 140, 255] : [255, 210, 140] }));
    if (kind === "crypt") for (const cx of [-14, 14]) { ctx.fillStyle = "rgba(230,226,220,.8)"; ctx.fillRect(x + cx - 2, y - 20, 4, 20); }
    for (const cx of [-24, 26]) { ctx.fillStyle = "#f0e6c8"; ctx.fillRect(x + cx - 1, y - 6, 2, 6); L.lights.push({ x: x + cx, y: y - 7, r: 16, col: st.dead ? [170, 255, 210] : [255, 200, 120], k: 1, flicker: true }); }
    return;
  }
  const fireLight = (fx, fy, r = 44) => L.lights.push({ x: fx, y: fy, r, col: st.dead ? [160, 255, 200] : [255, 150, 60], k: 1, flicker: true });
  const smoke = (sx, sy) => L.smoke.push({ x: sx, y: sy, k: 1, scale: 1 });
  const snowCap = (f) => { if (season === 3) { ctx.fillStyle = "rgba(244,247,250,.9)"; f(); } };
  if (kind === "shrine") {
    shadow(ctx, x + 4, y, 30, 7);
    if (st.dead) {
      // A heap of bones, a totem of them, skulls on top, a ghost-light.
      ctx.fillStyle = "#cfc8b8"; ctx.beginPath(); ctx.ellipse(x, y - 2, 26, 9, 0, Math.PI, 0); ctx.fill();
      ctx.strokeStyle = "#e8e2d4"; ctx.lineWidth = 1.6;
      for (let i = 0; i < 14; i++) { const bx = x - 20 + hashOf(l.kind + "b" + i) * 40, by = y - 3 - hashOf("c" + i) * 7; ctx.beginPath(); ctx.moveTo(bx - 3, by); ctx.lineTo(bx + 3, by - 1); ctx.stroke(); }
      ctx.strokeStyle = "#d8d0c0"; ctx.lineWidth = 4; ctx.beginPath(); ctx.moveTo(x, y - 6); ctx.lineTo(x, y - 52); ctx.stroke();
      ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(x - 12, y - 40); ctx.lineTo(x + 12, y - 40); ctx.stroke();
      for (const [sx, sy, r] of [[x, y - 58, 6], [x - 13, y - 44, 4], [x + 13, y - 44, 4]]) {
        ctx.fillStyle = "#ece6d8"; ctx.beginPath(); ctx.arc(sx, sy, r, 0, 7); ctx.fill();
        ctx.fillStyle = "#1a1418"; ctx.fillRect(sx - r * 0.5, sy - r * 0.2, r * 0.35, r * 0.35); ctx.fillRect(sx + r * 0.15, sy - r * 0.2, r * 0.35, r * 0.35);
      }
      L.lights.push({ x, y: y - 58, r: 50, col: [170, 255, 200], k: 1, flicker: true });
      return;
    }
    // Steps of stone, a standing stone carved with the people's sign, braziers either side.
    ctx.fillStyle = "#9a948a"; ctx.fillRect(x - 24, y - 6, 48, 6);
    ctx.fillStyle = "#aaa498"; ctx.fillRect(x - 17, y - 11, 34, 5);
    ctx.fillStyle = "#b8b2a6"; ctx.beginPath(); ctx.moveTo(x - 7, y - 11); ctx.lineTo(x - 5, y - 54); ctx.lineTo(x, y - 62); ctx.lineTo(x + 5, y - 54); ctx.lineTo(x + 7, y - 11); ctx.closePath(); ctx.fill();
    ctx.fillStyle = "rgba(0,0,0,.18)"; ctx.beginPath(); ctx.moveTo(x + 1, y - 11); ctx.lineTo(x + 2, y - 58); ctx.lineTo(x + 5, y - 54); ctx.lineTo(x + 7, y - 11); ctx.fill();
    if (st.trim) { ctx.fillStyle = st.trim; ctx.beginPath(); ctx.arc(x, y - 38, 3.5, 0, 7); ctx.fill(); }
    for (const bx of [x - 20, x + 20]) {
      ctx.strokeStyle = "#3a2c20"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(bx - 3, y - 6); ctx.lineTo(bx, y - 18); ctx.lineTo(bx + 3, y - 6); ctx.stroke();
      ctx.fillStyle = "#4a3a2a"; ctx.beginPath(); ctx.ellipse(bx, y - 19, 5, 2.2, 0, 0, 7); ctx.fill();
      ctx.fillStyle = "#f0a040"; ctx.beginPath(); ctx.moveTo(bx - 3, y - 20); ctx.lineTo(bx, y - 28); ctx.lineTo(bx + 3, y - 20); ctx.fill();
      fireLight(bx, y - 22, 36);
    }
    flag(x + 28, y - 6);
    return;
  }
  if (kind === "oven") {
    // A clay dome (a bottle-shaped one for a kiln), its mouth aglow, a stack of wood by it.
    const kiln = /kiln/.test(l.kind), w = kiln ? 18 : 24, h = kiln ? 40 : 22, clay = st.dead ? [110, 104, 112] : [196, 140, 96];
    shadow(ctx, x + 4, y, w + 4, 6);
    ctx.fillStyle = rgb(clay); ctx.beginPath(); ctx.ellipse(x, y, w, h, 0, Math.PI, 0); ctx.fill();
    ctx.fillStyle = rgb(clay, 0.8); ctx.beginPath(); ctx.ellipse(x + w * 0.35, y, w * 0.65, h * 0.95, 0, Math.PI * 1.5, 0); ctx.lineTo(x + w * 0.35, y); ctx.fill();
    snowCap(() => { ctx.beginPath(); ctx.ellipse(x, y - h + 4, w * 0.6, 5, 0, Math.PI, 0); ctx.fill(); });
    ctx.fillStyle = "#2a1810"; ctx.beginPath(); ctx.moveTo(x - 6, y); ctx.lineTo(x - 6, y - 7); ctx.arc(x, y - 7, 6, Math.PI, 0); ctx.lineTo(x + 6, y); ctx.fill();
    ctx.fillStyle = "#e07a2a"; ctx.beginPath(); ctx.ellipse(x, y - 2, 4, 2.5, 0, 0, 7); ctx.fill();
    fireLight(x, y - 6);
    ctx.fillStyle = rgb(clay, 0.7); ctx.fillRect(x + w * 0.3, y - h - 4, 6, 8); smoke(x + w * 0.3 + 3, y - h - 6);
    ctx.fillStyle = "#7a5634"; for (let i = 0; i < 3; i++) { ctx.beginPath(); ctx.ellipse(x - w - 8, y - 1 - i * 3.5, 7, 2, 0, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === "hearth") {
    // An open fire in a ring of stones under a little roof, a pot on a crossbar.
    shadow(ctx, x + 4, y, 26, 6);
    for (const px of [x - 20, x + 20]) { ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(px, y); ctx.lineTo(px, y - 30); ctx.stroke(); }
    ctx.fillStyle = rgb(st.roof); ctx.beginPath(); ctx.moveTo(x - 27, y - 28); ctx.lineTo(x, y - 44); ctx.lineTo(x + 27, y - 28); ctx.closePath(); ctx.fill();
    snowCap(() => { ctx.beginPath(); ctx.moveTo(x - 20, y - 32); ctx.lineTo(x, y - 44); ctx.lineTo(x + 20, y - 32); ctx.fill(); });
    for (let i = 0; i < 10; i++) { const a = (i / 10) * 2 * Math.PI; ctx.fillStyle = "#8a847a"; ctx.beginPath(); ctx.ellipse(x + Math.cos(a) * 11, y - 2 + Math.sin(a) * 4, 3, 2, 0, 0, 7); ctx.fill(); }
    ctx.fillStyle = "#f08a30"; ctx.beginPath(); ctx.moveTo(x - 6, y - 2); ctx.quadraticCurveTo(x - 4, y - 12, x, y - 16); ctx.quadraticCurveTo(x + 4, y - 12, x + 6, y - 2); ctx.fill();
    ctx.fillStyle = "#ffd070"; ctx.beginPath(); ctx.moveTo(x - 3, y - 2); ctx.quadraticCurveTo(x, y - 9, x + 3, y - 2); ctx.fill();
    ctx.strokeStyle = "#3a2c20"; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(x - 14, y - 22); ctx.lineTo(x + 14, y - 22); ctx.moveTo(x, y - 22); ctx.lineTo(x, y - 19); ctx.stroke();
    ctx.fillStyle = "#2a2420"; ctx.beginPath(); ctx.arc(x, y - 16, 4, 0, Math.PI); ctx.fill();
    fireLight(x, y - 8, 50); smoke(x, y - 26);
    return;
  }
  if (kind === "forge") {
    // An open smithy: a roof on posts, the forge glowing at the back, an anvil and a quenching tub.
    shadow(ctx, x + 6, y, 34, 7);
    ctx.fillStyle = rgb(st.dead ? st.wall : [140, 132, 122]); ctx.fillRect(x - 24, y - 26, 48, 18);
    ctx.fillStyle = "#6a625a"; ctx.fillRect(x - 18, y - 16, 16, 12);
    ctx.fillStyle = "#ff8a30"; ctx.fillRect(x - 15, y - 12, 10, 4);
    ctx.fillStyle = "#7a726a"; ctx.fillRect(x - 13, y - 44, 7, 22); smoke(x - 9.5, y - 46);
    for (const px of [x - 26, x + 26]) { ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(px, y); ctx.lineTo(px, y - 30); ctx.stroke(); }
    ctx.fillStyle = rgb(st.roof); ctx.beginPath(); ctx.moveTo(x - 32, y - 28); ctx.lineTo(x + 32, y - 28); ctx.lineTo(x + 40, y - 38); ctx.lineTo(x - 22, y - 38); ctx.closePath(); ctx.fill();
    snowCap(() => ctx.fillRect(x - 22, y - 38, 60, 4));
    ctx.fillStyle = "#2e2a28"; ctx.fillRect(x + 6, y - 9, 14, 4); ctx.fillRect(x + 10, y - 5, 6, 5); ctx.beginPath(); ctx.moveTo(x + 20, y - 9); ctx.lineTo(x + 25, y - 7); ctx.lineTo(x + 20, y - 5); ctx.fill();
    barrel(ctx, x + 30, y + 2);
    fireLight(x - 10, y - 10, 56);
    flag(x + 40, y - 38);
    return;
  }
  if (kind === "mill") {
    // A windmill whose sails the stage turns.
    shadow(ctx, x + 6, y, 22, 6);
    ctx.fillStyle = rgb(st.wall); ctx.beginPath(); ctx.moveTo(x - 15, y); ctx.lineTo(x - 9, y - 48); ctx.lineTo(x + 9, y - 48); ctx.lineTo(x + 15, y); ctx.closePath(); ctx.fill();
    ctx.fillStyle = rgb(st.wall, 0.75); ctx.beginPath(); ctx.moveTo(x + 4, y); ctx.lineTo(x + 3, y - 48); ctx.lineTo(x + 9, y - 48); ctx.lineTo(x + 15, y); ctx.fill();
    ctx.fillStyle = rgb(st.roof); ctx.beginPath(); ctx.moveTo(x - 12, y - 47); ctx.lineTo(x, y - 62); ctx.lineTo(x + 12, y - 47); ctx.fill();
    ctx.fillStyle = "#5a3a22"; ctx.fillRect(x - 3.5, y - 10, 7, 10); ctx.fillStyle = "#3a3028"; ctx.fillRect(x - 2.5, y - 32, 5, 6);
    L.lights.push({ x, y: y - 29, r: 26, col: st.light, k: 0.8 });
    L.sails.push({ x, y: y - 48, r: 30 });
    return;
  }
  if (kind === "racks") {
    // Frames hung with hides, and the vats they soak in.
    for (const fx of [x - 20, x + 6]) {
      ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(fx - 10, y); ctx.lineTo(fx - 10, y - 28); ctx.moveTo(fx + 10, y); ctx.lineTo(fx + 10, y - 28); ctx.moveTo(fx - 12, y - 27); ctx.lineTo(fx + 12, y - 27); ctx.stroke();
      ctx.fillStyle = /dye/.test(l.kind) ? ["#7a3a8a", "#3a6a9a"][fx > x ? 1 : 0] : "#a07448"; ctx.fillRect(fx - 8, y - 26, 16, 18);
    }
    for (const [vx, vy] of [[x + 24, y + 4], [x + 34, y - 2]]) { shadow(ctx, vx, vy, 7, 2); ctx.fillStyle = "#6a4a2a"; ctx.fillRect(vx - 6, vy - 8, 12, 8); ctx.fillStyle = "#4a3a20"; ctx.beginPath(); ctx.ellipse(vx, vy - 8, 6, 2.2, 0, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === "still") {
    // A copper pot over a fire, its coil running to a barrel.
    shadow(ctx, x + 4, y, 20, 5);
    ctx.fillStyle = "#3a3028"; ctx.fillRect(x - 12, y - 6, 24, 6);
    ctx.fillStyle = "#c07838"; ctx.beginPath(); ctx.ellipse(x, y - 16, 12, 11, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#e0a060"; ctx.beginPath(); ctx.ellipse(x - 4, y - 20, 4, 5, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#b06a30"; ctx.beginPath(); ctx.moveTo(x - 4, y - 26); ctx.lineTo(x, y - 34); ctx.lineTo(x + 4, y - 26); ctx.fill();
    ctx.strokeStyle = "#b06a30"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x, y - 33); ctx.quadraticCurveTo(x + 18, y - 34, x + 20, y - 12); ctx.stroke();
    barrel(ctx, x + 22, y + 2);
    fireLight(x, y - 3, 36);
    return;
  }
  if (kind === "pen") {
    // A fenced yard, a little shed, and what is kept in it.
    const w = 64, h = 30;
    ctx.fillStyle = "rgba(120,96,60,.35)"; ctx.beginPath(); ctx.moveTo(x - w / 2, y); ctx.lineTo(x - w / 2 + 14, y - h); ctx.lineTo(x + w / 2 + 14, y - h); ctx.lineTo(x + w / 2, y); ctx.fill();
    box(ctx, x + w / 2 - 4, y - h + 8, { w: 18, h: 12, d: 10, rh: 8, st, season, door: false });
    // Livestock walks its pen in the scene (stage.js sceneTargets); only a kennel's dogs are painted.
    const beast = [140, 100, 64];
    for (let i = 0; i < 3 && /kennel/.test(l.kind); i++) { const bx = x - 18 + i * 14, by = y - 8 - (i % 2) * 8; shadow(ctx, bx, by, 5, 1.5); ctx.fillStyle = rgb(beast); ctx.beginPath(); ctx.ellipse(bx, by - 3, 5, 3, 0, 0, 7); ctx.fill(); ctx.beginPath(); ctx.arc(bx + 5, by - 4, 2, 0, 7); ctx.fill(); }
    ctx.strokeStyle = "#6a4a2a"; ctx.lineWidth = 1.5;
    ctx.beginPath(); ctx.moveTo(x - w / 2, y); ctx.lineTo(x + w / 2, y); ctx.lineTo(x + w / 2 + 14, y - h); ctx.moveTo(x - w / 2, y); ctx.lineTo(x - w / 2 + 14, y - h); ctx.lineTo(x + w / 2 + 14, y - h); ctx.stroke();
    for (let i = -w / 2; i <= w / 2; i += 8) { ctx.beginPath(); ctx.moveTo(x + i, y + 2); ctx.lineTo(x + i, y - 6); ctx.stroke(); }
    return;
  }
  if (kind === "dock") {
    // Planks on posts, a boat tied up, casks waiting.
    ctx.fillStyle = "#8a6a44"; ctx.beginPath(); ctx.moveTo(x - 34, y); ctx.lineTo(x - 22, y - 16); ctx.lineTo(x + 34, y - 16); ctx.lineTo(x + 22, y); ctx.fill();
    ctx.strokeStyle = "#6a4a2a"; ctx.lineWidth = 1; for (let i = -30; i < 30; i += 6) { ctx.beginPath(); ctx.moveTo(x + i, y); ctx.lineTo(x + i + 12, y - 16); ctx.stroke(); }
    for (const px of [x - 32, x + 24]) { ctx.fillStyle = "#4a3420"; ctx.fillRect(px, y - 2, 3, 8); }
    ctx.fillStyle = "#6a4a2a"; ctx.beginPath(); ctx.moveTo(x - 30, y + 10); ctx.quadraticCurveTo(x - 10, y + 20, x + 10, y + 10); ctx.closePath(); ctx.fill();
    barrel(ctx, x + 8, y - 8); barrel(ctx, x + 18, y - 10);
    return;
  }
  if (kind === "cave") {
    // A hump of rock with a dark mouth, a lantern hung inside.
    shadow(ctx, x + 4, y, 34, 8);
    ctx.fillStyle = "#8a847a"; ctx.beginPath(); ctx.moveTo(x - 34, y); ctx.quadraticCurveTo(x - 30, y - 34, x - 4, y - 38); ctx.quadraticCurveTo(x + 26, y - 40, x + 34, y); ctx.closePath(); ctx.fill();
    ctx.fillStyle = "#a49e92"; ctx.beginPath(); ctx.moveTo(x - 26, y - 20); ctx.quadraticCurveTo(x - 14, y - 36, x + 6, y - 36); ctx.quadraticCurveTo(x - 6, y - 28, x - 26, y - 20); ctx.fill();
    snowCap(() => { ctx.beginPath(); ctx.ellipse(x - 2, y - 34, 18, 5, 0, Math.PI, 0); ctx.fill(); });
    ctx.fillStyle = "#16120e"; ctx.beginPath(); ctx.moveTo(x - 10, y); ctx.lineTo(x - 10, y - 12); ctx.arc(x, y - 12, 10, Math.PI, 0); ctx.lineTo(x + 10, y); ctx.fill();
    ctx.fillStyle = "#e8b060"; ctx.fillRect(x - 2, y - 14, 4, 4);
    L.lights.push({ x, y: y - 12, r: 30, col: [255, 190, 110], k: 0.8 });
    crate(ctx, x + 22, y + 4);
    return;
  }
  if (kind === "sawyard") {
    // A log across two trestles, a saw in it, sawdust and planks.
    ctx.fillStyle = "rgba(230,200,140,.6)"; ctx.beginPath(); ctx.ellipse(x, y + 2, 26, 6, 0, 0, 7); ctx.fill();
    ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2;
    for (const tx of [x - 18, x + 14]) { ctx.beginPath(); ctx.moveTo(tx - 5, y); ctx.lineTo(tx, y - 12); ctx.lineTo(tx + 5, y); ctx.stroke(); }
    ctx.fillStyle = "#8a6034"; ctx.fillRect(x - 28, y - 18, 54, 7); ctx.fillStyle = "#c09a68"; ctx.beginPath(); ctx.ellipse(x + 26, y - 14.5, 2.5, 3.5, 0, 0, 7); ctx.fill();
    ctx.strokeStyle = "#9aa0a6"; ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(x - 2, y - 30); ctx.lineTo(x + 4, y - 8); ctx.stroke();
    ctx.fillStyle = "#b08858"; for (let i = 0; i < 4; i++) ctx.fillRect(x - 30, y + 6 - i * 3, 22, 2.5);
    return;
  }
  if (kind === "well") {
    shadow(ctx, x + 3, y, 16, 5);
    ctx.fillStyle = "#9a958c"; ctx.fillRect(x - 13, y - 12, 26, 12);
    ctx.fillStyle = "#b4aea2"; ctx.beginPath(); ctx.ellipse(x, y - 12, 13, 5, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#2e3a44"; ctx.beginPath(); ctx.ellipse(x, y - 12, 9, 3.2, 0, 0, 7); ctx.fill();
    ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2.5; ctx.beginPath(); ctx.moveTo(x - 11, y - 12); ctx.lineTo(x - 11, y - 34); ctx.moveTo(x + 11, y - 12); ctx.lineTo(x + 11, y - 34); ctx.moveTo(x - 13, y - 34); ctx.lineTo(x + 13, y - 34); ctx.stroke();
    ctx.fillStyle = rgb(st.roof); ctx.beginPath(); ctx.moveTo(x - 17, y - 32); ctx.lineTo(x, y - 44); ctx.lineTo(x + 17, y - 32); ctx.fill();
    ctx.fillStyle = "#6a4a2a"; ctx.fillRect(x - 3, y - 26, 6, 6);
    if (l.n > 1) { ctx.fillStyle = "#9a958c"; ctx.beginPath(); ctx.ellipse(x + 24, y + 6, 8, 3, 0, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === "field") {
    const w = 70 + many * 10, h = 34;
    ctx.save(); ctx.translate(x, y - 10);
    const crop = season === 3 ? [226, 230, 234] : season === 2 ? [170, 130, 70] : season === 1 ? [212, 180, 80] : [120, 168, 70];
    ctx.fillStyle = rgb([126, 96, 62]); ctx.beginPath(); ctx.moveTo(-w / 2, h / 2); ctx.lineTo(-w / 2 + 16, -h / 2); ctx.lineTo(w / 2 + 16, -h / 2); ctx.lineTo(w / 2, h / 2); ctx.closePath(); ctx.fill();
    ctx.strokeStyle = rgb(crop); ctx.lineWidth = 3.4;
    for (let i = 1; i < 7; i++) { const t = i / 7; ctx.beginPath(); ctx.moveTo(-w / 2 + 16 * (1 - t) + 3, -h / 2 + h * t); ctx.lineTo(w / 2 + 16 * (1 - t) - 3, -h / 2 + h * t); ctx.stroke(); }
    // A fence along the front.
    ctx.strokeStyle = "#6a4a2a"; ctx.lineWidth = 1.5;
    ctx.beginPath(); ctx.moveTo(-w / 2, h / 2 + 2); ctx.lineTo(w / 2, h / 2 + 2); ctx.moveTo(-w / 2, h / 2 - 2); ctx.lineTo(w / 2, h / 2 - 2); ctx.stroke();
    for (let i = -w / 2; i <= w / 2; i += 10) { ctx.beginPath(); ctx.moveTo(i, h / 2 + 4); ctx.lineTo(i, h / 2 - 5); ctx.stroke(); }
    ctx.restore();
    if (/flax/.test(l.kind) && season < 2) for (let i = 0; i < 14; i++) { ctx.fillStyle = "#8aa8e0"; ctx.beginPath(); ctx.arc(x - w / 2 + 12 + hashOf(l.kind + i) * w, y - 20 + hashOf(i + l.kind) * 26, 1.4, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === "hives") {
    for (let i = 0; i < Math.min(5, 2 + l.n); i++) {
      const hx = x - 24 + i * 12 + (i % 2) * 2, hy = y - (i % 2) * 8;
      shadow(ctx, hx, hy, 6, 2.5);
      ctx.fillStyle = "#d8a84a"; ctx.beginPath(); ctx.ellipse(hx, hy - 6, 6, 8, 0, Math.PI, 0); ctx.lineTo(hx + 6, hy); ctx.lineTo(hx - 6, hy); ctx.fill();
      ctx.strokeStyle = "#a07a30"; ctx.lineWidth = 1; for (let r = 1; r < 4; r++) { ctx.beginPath(); ctx.moveTo(hx - 6, hy - r * 3); ctx.lineTo(hx + 6, hy - r * 3); ctx.stroke(); }
      ctx.fillStyle = "#3a2a18"; ctx.fillRect(hx - 1.5, hy - 3, 3, 3);
    }
    if (season < 3) L.bees.push({ x, y: y - 14 });
    return;
  }
  if (kind === "pit") {
    const bones = /bone|charnel|ossuary/.test(l.kind);
    ctx.fillStyle = "#6a5a48"; ctx.beginPath(); ctx.ellipse(x, y - 6, 34, 15, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#4a3e32"; ctx.beginPath(); ctx.ellipse(x, y - 4, 26, 10, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#2a221c"; ctx.beginPath(); ctx.ellipse(x, y - 2, 16, 6, 0, 0, 7); ctx.fill();
    for (let i = 0; i < 6; i++) rock(ctx, x - 36 + hashOf(l.kind + i) * 72, y + 6 + hashOf(i + "p") * 8, 0.6, hashOf(i + l.kind));
    if (bones) for (let i = 0; i < 10; i++) { ctx.strokeStyle = "#e6dfd0"; ctx.lineWidth = 1.6; const bx = x - 20 + hashOf("b" + i) * 40, by = y - 8 + hashOf("c" + i) * 10; ctx.beginPath(); ctx.moveTo(bx - 3, by); ctx.lineTo(bx + 3, by - 1); ctx.stroke(); }
    else { ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 2; ctx.beginPath(); ctx.moveTo(x + 26, y - 4); ctx.lineTo(x + 30, y - 32); ctx.lineTo(x + 10, y - 26); ctx.stroke(); ctx.beginPath(); ctx.moveTo(x + 10, y - 26); ctx.lineTo(x + 10, y - 14); ctx.stroke(); }
    return;
  }
  if (kind === "grove") {
    for (let i = 0; i < 4 + many; i++) broadleaf(ctx, x - 28 + hashOf(l.kind + i) * 56, y - 10 + hashOf(i + l.kind) * 16, 0.85, season, hashOf("g" + i));
    ctx.fillStyle = "#7a5634"; for (let i = 0; i < 3; i++) { ctx.beginPath(); ctx.ellipse(x + 18, y + 8 - i * 3.5, 9, 2.2, 0, 0, 7); ctx.fill(); }
    return;
  }
  if (kind === "stall") {
    shadow(ctx, x, y, 22, 5);
    ctx.fillStyle = "#8a6a44"; ctx.fillRect(x - 20, y - 12, 40, 12);
    ctx.fillStyle = st.trim || "#b04a3a"; ctx.beginPath(); ctx.moveTo(x - 24, y - 24); ctx.lineTo(x + 24, y - 24); ctx.lineTo(x + 20, y - 16); ctx.lineTo(x - 20, y - 16); ctx.fill();
    for (let i = -20; i < 20; i += 8) { ctx.fillStyle = "rgba(255,255,255,.5)"; ctx.fillRect(x + i, y - 24, 4, 8); }
    return;
  }
  // A yard: stakes, crates and barrels for what is gathered there.
  crate(ctx, x - 10, y); crate(ctx, x + 2, y - 4); barrel(ctx, x + 14, y + 2);
  ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 1.5;
  for (let i = -24; i <= 24; i += 8) { ctx.beginPath(); ctx.moveTo(x + i, y + 10); ctx.lineTo(x + i, y + 2); ctx.stroke(); }
}

// Someone's own home: a single cottage (or crypt) of their own colours, a little fenced garden before it.
function drawHome(ctx, l, d, L, season) {
  const st = styleOf(l.base + l.home, d, Object.keys(l.f)[0]), { x, y } = l;
  const owner = state.characters[l.home];
  // Each home its own roof and walls, chosen by its owner.
  st.roof = st.look.roof[Math.floor(hashOf(l.home + "roof") * st.look.roof.length)]; st.wall = st.look.wall[Math.floor(hashOf(l.home + "wall") * st.look.wall.length)];
  ctx.fillStyle = season === 3 ? "rgba(236,240,246,.6)" : st.dead ? "rgba(90,84,80,.35)" : "rgba(96,140,64,.45)";
  ctx.beginPath(); ctx.moveTo(x - 30, y + 8); ctx.lineTo(x - 22, y - 4); ctx.lineTo(x + 34, y - 4); ctx.lineTo(x + 26, y + 8); ctx.fill();
  const o = box(ctx, x, y - 2, { w: 32, h: 20, d: 18, rh: 15, st, season, chimney: !st.dead });
  for (const li of o.lights) L.lights.push(li);
  for (const sm of o.smoke) L.smoke.push({ ...sm, k: 0.7, scale: 0.8 });
  // A low fence and, among the living, a few flowers by the door.
  ctx.strokeStyle = st.dead ? "#4a4448" : "#7a5a3a"; ctx.lineWidth = 1.3;
  ctx.beginPath(); ctx.moveTo(x - 30, y + 8); ctx.lineTo(x - 8, y + 8); ctx.moveTo(x + 8, y + 8); ctx.lineTo(x + 26, y + 8); ctx.stroke();
  for (let i = -30; i <= 26; i += 6) if (Math.abs(i) > 7) { ctx.beginPath(); ctx.moveTo(i + x, y + 10); ctx.lineTo(i + x, y + 4); ctx.stroke(); }
  if (!st.dead && season < 3) for (let i = 0; i < 4; i++) { ctx.fillStyle = ["#e86a6a", "#f0d050", "#d890e0"][i % 3]; ctx.beginPath(); ctx.arc(x - 16 + i * 4 + (i > 1 ? 20 : 0), y + 3, 1.6, 0, 7); ctx.fill(); }
  if (owner && factionColor[owner.faction]) L.flags.push({ x: o.ridge[0], y: o.ridge[1], col: factionColor[owner.faction] });
}

function crate(ctx, x, y) {
  shadow(ctx, x, y, 5, 2);
  ctx.fillStyle = "#9a7448"; ctx.fillRect(x - 5, y - 9, 10, 9);
  ctx.strokeStyle = "#6a4a2a"; ctx.lineWidth = 1; ctx.strokeRect(x - 5, y - 9, 10, 9);
  ctx.beginPath(); ctx.moveTo(x - 5, y - 9); ctx.lineTo(x + 5, y); ctx.stroke();
}
function barrel(ctx, x, y) {
  shadow(ctx, x, y, 5, 2);
  ctx.fillStyle = "#7a5634"; ctx.beginPath(); ctx.ellipse(x, y - 5, 4.5, 6, 0, 0, 7); ctx.fill();
  ctx.strokeStyle = "#3a3028"; ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(x - 4.5, y - 7); ctx.lineTo(x + 4.5, y - 7); ctx.moveTo(x - 4.5, y - 3); ctx.lineTo(x + 4.5, y - 3); ctx.stroke();
}

// A building going up: its frame, as much wall as the work done, and the stuff laid by.
function site(ctx, x, y, st, progress) {
  const w = 40, h = 26;
  shadow(ctx, x + 6, y, 26, 5);
  ctx.fillStyle = rgb(st.wall, 0.95); ctx.fillRect(x - w / 2, y - h * progress, w, h * progress);
  ctx.strokeStyle = "#7a5632"; ctx.lineWidth = 2.5;
  ctx.beginPath();
  for (const px of [-w / 2, 0, w / 2]) { ctx.moveTo(x + px, y); ctx.lineTo(x + px, y - h - 4); }
  ctx.moveTo(x - w / 2, y - h); ctx.lineTo(x + w / 2, y - h); ctx.moveTo(x - w / 2, y); ctx.lineTo(x, y - h); ctx.moveTo(x - w / 2 - 4, y - h - 4); ctx.lineTo(x, y - h - 20); ctx.lineTo(x + w / 2 + 4, y - h - 4);
  ctx.stroke();
  ctx.fillStyle = "#b08858"; for (let i = 0; i < 4; i++) ctx.fillRect(x + w / 2 + 6, y - 2 - i * 3, 18, 2.5);
  for (let i = 0; i < 3; i++) rock(ctx, x - w / 2 - 10 + i * 5, y + 4, 0.5, hashOf("s" + i));
}

// ---------- painted buildings ----------

// Paintings of building kinds (worker /api/art), cut out of their white ground; the map uses them
// in place of its drawings unless the viewer turned them off (key P).
const art = { list: {}, ready: {}, loading: {}, v: 0, at: 0, off: (() => { try { return localStorage.getItem("hollowmark-art") === "off"; } catch { return false; } })() };
const paintedArt = (kind) => !art.off && art.ready[kind];
const PAINTED = new Set(["house", "workshop", "barn", "inn", "keep", "tower", "crypt", "chapel"]);

function loadArt() {
  if (!BASE || Date.now() - art.at < 300000) return;
  art.at = Date.now();
  fetch(`${BASE}api/art`).then((r) => (r.ok ? r.json() : {})).then((list) => {
    art.list = list;
    for (const [kind, v] of Object.entries(list)) {
      if (art.loading[kind] === v) continue;
      art.loading[kind] = v;
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => { art.ready[kind] = cutOut(img); art.v++; };
      img.src = `${BASE}api/art/${encodeURIComponent(kind)}?v=${v}`;
    }
  }).catch(() => {});
}

// The white ground taken away by filling in from the edges (white inside the building stays),
// softened at its rim, and the picture cropped to what is left.
function cutOut(img) {
  const W = img.naturalWidth, H = img.naturalHeight, cv = document.createElement("canvas");
  cv.width = W; cv.height = H;
  const c = cv.getContext("2d");
  c.drawImage(img, 0, 0);
  const d = c.getImageData(0, 0, W, H), px = d.data, seen = new Uint8Array(W * H), stack = [];
  const light = (i) => Math.min(px[i * 4], px[i * 4 + 1], px[i * 4 + 2]);
  for (let x = 0; x < W; x++) stack.push(x, (H - 1) * W + x);
  for (let y = 0; y < H; y++) stack.push(y * W, y * W + W - 1);
  while (stack.length) {
    const i = stack.pop();
    if (seen[i] || light(i) < 200) continue;
    seen[i] = 1;
    px[i * 4 + 3] = light(i) > 232 ? 0 : Math.round((232 - light(i)) * 8);
    const x = i % W;
    if (x > 0) stack.push(i - 1); if (x < W - 1) stack.push(i + 1);
    if (i >= W) stack.push(i - W); if (i < W * (H - 1)) stack.push(i + W);
  }
  c.putImageData(d, 0, 0);
  let x0 = W, y0 = H, x1 = 0, y1 = 0;
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (px[(y * W + x) * 4 + 3] > 40) { x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  if (x1 <= x0 || y1 <= y0) return null;
  const out = document.createElement("canvas");
  out.width = x1 - x0 + 1; out.height = y1 - y0 + 1;
  out.getContext("2d").drawImage(cv, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
  return out;
}

// A painting standing on its lot, its foot at the lot's line; lights in its windows and smoke as drawn ones have.
function drawPainted(ctx, l, d, L, img, st) {
  const { x, y } = l, wide = l.landmark ? 170 : /keep|inn/.test(l.kind) ? 84 : 72;
  const w = Math.min(wide, (wide * 1.1 * img.width) / img.height), h = (w * img.height) / img.width;
  shadow(ctx, x + w * 0.1, y, w * 0.45, 7);
  // Tinted to its people's look, as drawn ones are coloured: the dead's cold dark stone, a garrison's grey.
  if (st.paint) ctx.filter = st.paint;
  ctx.drawImage(img, x - w / 2, y - h + 6, w, h);
  ctx.filter = "none";
  for (const dx of [-0.18, 0.18]) L.lights.push({ x: x + dx * w, y: y - h * 0.35, r: 30, col: st.light, k: 0.7 });
  // A landmark's windows burn on every floor.
  if (l.landmark) for (const [dx, dy] of [[-0.3, 0.2], [0.3, 0.2], [0, 0.55], [-0.12, 0.7], [0.12, 0.7]]) L.lights.push({ x: x + dx * w, y: y - h * dy, r: 36, col: st.light, k: 0.8, flicker: true });
  if (FIRE.test(l.kind) || d.housing) L.smoke.push({ x: x + w * 0.18, y: y - h * 0.9, k: 1, scale: 1 });
  if (l.owner && factionColor[l.owner]) L.flags.push({ x: x + w * 0.3, y: y - h * 0.75, col: factionColor[l.owner] });
}

// A flag on its pole, waving.
function drawFlag(ctx, x, y, col, now, s) {
  ctx.strokeStyle = "#3a2a1a"; ctx.lineWidth = 1.5 * s;
  ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, y - 16 * s); ctx.stroke();
  ctx.fillStyle = col; ctx.beginPath(); ctx.moveTo(x, y - 16 * s);
  for (let i = 0; i <= 4; i++) ctx.lineTo(x + i * 3 * s, y - 16 * s + Math.sin(now / 200 + i) * 1.5 * s);
  for (let i = 4; i >= 0; i--) ctx.lineTo(x + i * 3 * s, y - 9 * s + Math.sin(now / 200 + i) * 1.5 * s);
  ctx.fill();
}

// ---------- people ----------

const SKINS = [[236, 200, 170], [214, 172, 136], [176, 128, 92], [128, 88, 62]];
const HAIRS = [[50, 36, 26], [110, 72, 40], [196, 160, 90], [140, 60, 36], [90, 90, 96]];

// A person (or a walking dead, or a man-shaped beast) as a little figure; `y` is where their feet are.
// o: { s: size, col, dead, img, walk (a step phase or null), work (bool), sleep (bool), seed, now }
function figure(ctx, x, y, o) {
  const s = o.s, now = o.now, h = hashOf(o.seed);
  const skin = o.skin || (o.dead ? [214, 210, 196] : SKINS[Math.floor(h * 4)]), hair = HAIRS[Math.floor(hashOf(o.seed + "h") * 5)];
  const body = o.col;
  if (o.sleep) {
    // Lying down, a blanket over them.
    shadow(ctx, x, y, 14 * s, 3 * s);
    ctx.fillStyle = rgb(body, 0.8); ctx.beginPath(); ctx.ellipse(x + 3 * s, y - 3 * s, 12 * s, 4.5 * s, 0, 0, 7); ctx.fill();
    head(ctx, x - 11 * s, y - 5 * s, 5.5 * s, skin, hair, o);
    return { hx: x - 11 * s, hy: y - 5 * s };
  }
  const sw = o.walk != null ? Math.sin(o.walk) : 0;
  const bob = o.walk != null ? Math.abs(Math.cos(o.walk)) * 1.5 * s : 0;
  shadow(ctx, x, y, 7 * s, 2.2 * s);
  // Legs.
  ctx.strokeStyle = rgb(body, 0.45); ctx.lineWidth = 2.6 * s; ctx.lineCap = "round";
  ctx.beginPath(); ctx.moveTo(x - 2 * s, y - 10 * s - bob); ctx.lineTo(x - 2 * s + sw * 4 * s, y - 0.5 * s);
  ctx.moveTo(x + 2 * s, y - 10 * s - bob); ctx.lineTo(x + 2 * s - sw * 4 * s, y - 0.5 * s); ctx.stroke();
  // Body: a tunic, the dead's ragged and grey.
  const top = y - 22 * s - bob, hip = y - 9 * s - bob;
  ctx.fillStyle = rgb(body);
  ctx.beginPath(); ctx.moveTo(x - 4.5 * s, top); ctx.lineTo(x + 4.5 * s, top); ctx.lineTo(x + 6.5 * s, hip); ctx.lineTo(x - 6.5 * s, hip); ctx.closePath(); ctx.fill();
  ctx.fillStyle = rgb(body, 0.6); ctx.fillRect(x - 6 * s, hip - 4 * s, 12 * s, 1.6 * s);
  // What they wear over it (the engine's wear: an armour's look, "plate #18151b #8a1c1c").
  const [style, c1, c2] = (o.wear?.armor || "").split(" ");
  const ac = hexRgb(c1), trim = hexRgb(c2) || (ac && ac.map((v) => v * 0.6));
  if (ac) {
    const low = style === "cloth" ? y - 4 * s - bob : hip + 1 * s;
    ctx.fillStyle = rgb(ac);
    ctx.beginPath(); ctx.moveTo(x - 4.8 * s, top); ctx.lineTo(x + 4.8 * s, top); ctx.lineTo(x + 7 * s, low); ctx.lineTo(x - 7 * s, low); ctx.closePath(); ctx.fill();
    if (style === "mail" || style === "scale") {
      ctx.strokeStyle = rgb(ac, 0.7); ctx.lineWidth = 0.7 * s;
      for (let r = top + 2.5 * s; r < low; r += 2.2 * s) { ctx.beginPath(); ctx.moveTo(x - 5.5 * s, r); ctx.lineTo(x + 5.5 * s, r); ctx.stroke(); }
    }
    if (style === "plate") {
      ctx.fillStyle = rgb(ac, 1.6, 0.35); ctx.fillRect(x - 1 * s, top + 1 * s, 2 * s, (low - top) * 0.7);
      ctx.fillStyle = rgb(trim); for (const sd of [-1, 1]) { ctx.beginPath(); ctx.arc(x + sd * 5 * s, top + 1.5 * s, 2.6 * s, 0, 7); ctx.fill(); }
    }
    ctx.fillStyle = rgb(trim); ctx.fillRect(x - 6.2 * s, hip - 4 * s, 12.4 * s, 1.6 * s);
  }
  // Sleeves of mail, scale or plate go down the arms.
  const sleeve = ac && style !== "cloth" && style !== "leather" ? ac : body;
  // Arms: swinging, or working a tool.
  const arm = (side, ang) => {
    const ax = x + side * 5 * s, ay = top + 2 * s;
    ctx.strokeStyle = rgb(sleeve, 0.85); ctx.lineWidth = 2.4 * s;
    ctx.beginPath(); ctx.moveTo(ax, ay); ctx.lineTo(ax + Math.sin(ang) * 9 * s, ay + Math.cos(ang) * 9 * s); ctx.stroke();
    ctx.fillStyle = rgb(skin); ctx.beginPath(); ctx.arc(ax + Math.sin(ang) * 9 * s, ay + Math.cos(ang) * 9 * s, 1.5 * s, 0, 7); ctx.fill();
  };
  if (o.work) {
    const t = now / 260 + h * 6, a = -2.2 + (Math.sin(t) > 0 ? Math.sin(t) * 1.6 : 0);
    arm(-1, -0.4); arm(1, -a);
    const hx = x + 5 * s + Math.sin(-a) * 9 * s, hy = top + 2 * s + Math.cos(-a) * 9 * s;
    ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 1.6 * s; ctx.beginPath(); ctx.moveTo(hx, hy); ctx.lineTo(hx + Math.sin(-a + 1.5) * 6 * s, hy + Math.cos(-a + 1.5) * 6 * s); ctx.stroke();
  } else {
    arm(-1, -sw * 0.6 + 0.15); arm(1, sw * 0.6 - 0.15);
    // The weapon in the right hand, a shield on the left.
    const hx = x + 5 * s + Math.sin(sw * 0.6 - 0.15) * 9 * s, hy = top + 2 * s + Math.cos(sw * 0.6 - 0.15) * 9 * s;
    const wc = rgb(hexRgb(o.wear?.weapon_look) || [200, 204, 210]);
    ctx.lineCap = "round";
    switch (o.wear?.weapon) {
      case "blades": ctx.strokeStyle = wc; ctx.lineWidth = 1.3 * s; ctx.beginPath(); ctx.moveTo(hx, hy); ctx.lineTo(hx + 2 * s, hy + 9 * s); ctx.stroke(); break;
      case "axes": ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 1.2 * s; ctx.beginPath(); ctx.moveTo(hx, hy - 2 * s); ctx.lineTo(hx + 1 * s, hy + 8 * s); ctx.stroke();
        ctx.fillStyle = wc; ctx.beginPath(); ctx.moveTo(hx + 1 * s, hy + 5 * s); ctx.lineTo(hx + 4.5 * s, hy + 3.5 * s); ctx.lineTo(hx + 4.5 * s, hy + 9 * s); ctx.closePath(); ctx.fill(); break;
      case "spears": ctx.strokeStyle = "#5a3e26"; ctx.lineWidth = 1.1 * s; ctx.beginPath(); ctx.moveTo(hx, hy + 4 * s); ctx.lineTo(hx, hy - 20 * s); ctx.stroke();
        ctx.fillStyle = wc; ctx.beginPath(); ctx.moveTo(hx - 1.3 * s, hy - 20 * s); ctx.lineTo(hx, hy - 25 * s); ctx.lineTo(hx + 1.3 * s, hy - 20 * s); ctx.closePath(); ctx.fill(); break;
      case "archery": { const bx = x - 5 * s + Math.sin(-sw * 0.6 + 0.15) * 9 * s, by = top + 2 * s + Math.cos(-sw * 0.6 + 0.15) * 9 * s;
        ctx.strokeStyle = o.wear.weapon_look ? wc : "#6b4a2a"; ctx.lineWidth = 1.2 * s; ctx.beginPath(); ctx.arc(bx + 2 * s, by, 7 * s, Math.PI * 0.6, Math.PI * 1.4); ctx.stroke(); break; }
      case "throwing": ctx.strokeStyle = wc; ctx.lineWidth = 1 * s; ctx.beginPath(); ctx.moveTo(hx, hy); ctx.lineTo(hx + 1 * s, hy + 4.5 * s); ctx.stroke(); break;
    }
    if (o.wear?.shield) {
      const bx = x - 5 * s + Math.sin(-sw * 0.6 + 0.15) * 7 * s, by = top + 2 * s + Math.cos(-sw * 0.6 + 0.15) * 7 * s;
      ctx.fillStyle = "#6b4a2a"; ctx.beginPath(); ctx.arc(bx - 1 * s, by, 4 * s, 0, 7); ctx.fill();
      ctx.strokeStyle = "#c8ccd2"; ctx.lineWidth = 0.8 * s; ctx.stroke();
    }
  }
  return head(ctx, x, top - 5.5 * s, 7.5 * s, skin, hair, o);
}

// ---------- beasts ----------

// A beast drawn small, its feet at `y`: four-footed kinds by their build, and the few that are not.
// o: { s: size, walk (a step phase or null), seed, now }
const BEASTS = {
  wolf: { c: [112, 112, 120], len: 10, tall: 4.6, leg: 4.6, ear: "point", tail: "brush", snout: 3.4 },
  hound: { c: [150, 108, 66], len: 8, tall: 4, leg: 4, ear: "flop", tail: "up", snout: 3 },
  boar: { c: [72, 58, 50], len: 9, tall: 5, leg: 3, ear: "point", tail: "curl", snout: 3.6, tusk: 1, mane: 1 },
  deer: { c: [172, 124, 76], len: 10, tall: 5, leg: 6.5, ear: "point", tail: "scut", snout: 2.6, neck: 5, antlers: 1 },
  hare: { c: [176, 154, 124], len: 4.2, tall: 2.6, leg: 2, ear: "long", tail: "scut", snout: 1.2 },
  aurochs: { c: [62, 46, 36], len: 13, tall: 6.6, leg: 5.5, ear: "none", tail: "rope", snout: 3.6, horns: 2, hump: 1 },
  cow: { c: [224, 214, 196], len: 11.5, tall: 5.6, leg: 5, ear: "none", tail: "rope", snout: 3.2, horns: 1, patch: [96, 64, 42], udder: 1 },
  bear: { c: [86, 60, 40], len: 12, tall: 7.4, leg: 4.2, ear: "round", tail: "none", snout: 3.2, thick: 1 },
  honey_bear: { c: [120, 84, 46], len: 10, tall: 6.4, leg: 3.8, ear: "round", tail: "none", snout: 3, thick: 1 },
  sheep: { c: [236, 230, 214], len: 7.5, tall: 5, leg: 3.2, ear: "none", tail: "none", snout: 2, wool: 1, face: [60, 52, 48] },
  fell_sheep: { c: [200, 196, 186], len: 8, tall: 5.2, leg: 3.4, ear: "none", tail: "none", snout: 2, wool: 1, face: [44, 40, 40], horns: 1 },
  pig: { c: [226, 166, 156], len: 7.5, tall: 4.6, leg: 2.4, ear: "flop", tail: "curl", snout: 2.6 },
  drake: { c: [74, 122, 86], len: 12, tall: 4.6, leg: 3.6, ear: "none", tail: "long", snout: 4.4, wings: 1, neck: 4 },
};
BEASTS.basilisk = { ...BEASTS.drake, c: [96, 120, 60], wings: 0, leg: 2.4 };
// A creature's build by its kind's name (a tamed boar is a boar); what is none of these walks upright.
const beastOf = (kind) => BEASTS[kind] || BEASTS[Object.keys(BEASTS).find((k) => kind.includes(k))];
const isBeast = (kind) => !!beastOf(kind) || /hen|rat|conger|eel|spider|bat|snake|crow$|raven|stag|ox$|goat|horse|mule/.test(kind);
function beast(ctx, x, y, kind, o) {
  const s = o.s, now = o.now, h = hashOf(o.seed), walk = o.walk != null, ph = walk ? o.walk : now / 900 + h * 6;
  const dark = "rgba(30,20,12,.55)";
  ctx.save(); ctx.translate(x, y); if (h < 0.5) ctx.scale(-1, 1); ctx.lineCap = "round"; ctx.lineJoin = "round";
  if (kind === "hen") {
    shadow(ctx, 0, 0, 4 * s, 1.3 * s);
    const peck = walk ? 0 : Math.max(0, Math.sin(now / 300 + h * 9)) * 2 * s;
    ctx.strokeStyle = "#c98a2a"; ctx.lineWidth = 0.8 * s; ctx.beginPath(); ctx.moveTo(-0.8 * s, -2 * s); ctx.lineTo(-0.8 * s, 0); ctx.moveTo(0.8 * s, -2 * s); ctx.lineTo(0.8 * s, 0); ctx.stroke();
    ctx.fillStyle = rgb([236, 226, 204]); ctx.beginPath(); ctx.ellipse(0, -4 * s, 3.4 * s, 2.6 * s, -0.2, 0, 7); ctx.fill();
    ctx.beginPath(); ctx.moveTo(-2.4 * s, -4.5 * s); ctx.lineTo(-5 * s, -7 * s); ctx.lineTo(-2 * s, -6 * s); ctx.fill();
    ctx.beginPath(); ctx.arc(3 * s, -6.6 * s + peck, 1.5 * s, 0, 7); ctx.fill();
    ctx.fillStyle = "#c8322a"; ctx.beginPath(); ctx.arc(3 * s, -8.2 * s + peck, 0.8 * s, 0, 7); ctx.fill();
    ctx.fillStyle = "#d9a02a"; ctx.beginPath(); ctx.moveTo(4.3 * s, -6.8 * s + peck); ctx.lineTo(5.8 * s, -6.2 * s + peck); ctx.lineTo(4.3 * s, -5.8 * s + peck); ctx.fill();
    ctx.restore(); return;
  }
  if (/rat/.test(kind)) {
    // A run of rats, the king larger among them.
    const n = kind === "rat_king" ? 5 : 4;
    for (let i = 0; i < n; i++) {
      const big = kind === "rat_king" && i === 0 ? 1.7 : 1, rx = (hashOf(o.seed + i) - 0.5) * 16 * s + Math.sin(now / 350 + i * 2) * 1.5 * s, ry = (hashOf(i + o.seed) - 0.5) * 6 * s, k = s * big;
      ctx.strokeStyle = "#b48c84"; ctx.lineWidth = 0.6 * k; ctx.beginPath(); ctx.moveTo(rx - 2.4 * k, ry - 1 * k); ctx.quadraticCurveTo(rx - 5 * k, ry - 3 * k, rx - 6.5 * k, ry - 0.6 * k); ctx.stroke();
      ctx.fillStyle = rgb([92, 84, 80]); ctx.beginPath(); ctx.ellipse(rx, ry - 1.3 * k, 2.8 * k, 1.5 * k, 0, 0, 7); ctx.fill();
      ctx.beginPath(); ctx.moveTo(rx + 2 * k, ry - 2.3 * k); ctx.lineTo(rx + 4.6 * k, ry - 1.1 * k); ctx.lineTo(rx + 2 * k, ry - 0.4 * k); ctx.fill();
      ctx.beginPath(); ctx.arc(rx + 1.8 * k, ry - 2.6 * k, 0.8 * k, 0, 7); ctx.fill();
    }
    ctx.restore(); return;
  }
  if (kind === "conger") {
    // An eel: a dark coil sliding, pale under the jaw.
    ctx.strokeStyle = rgb([52, 70, 84]); ctx.lineWidth = 2.6 * s; ctx.beginPath();
    for (let i = 0; i <= 12; i++) { const px = (i - 6) * 1.7 * s, py = -2 * s + Math.sin(i * 0.9 + now / 280 + h * 6) * 1.8 * s; i ? ctx.lineTo(px, py) : ctx.moveTo(px, py); }
    ctx.stroke();
    const hy = -2 * s + Math.sin(12 * 0.9 + now / 280 + h * 6) * 1.8 * s;
    ctx.fillStyle = rgb([52, 70, 84]); ctx.beginPath(); ctx.ellipse(11 * s, hy, 2.4 * s, 1.7 * s, 0, 0, 7); ctx.fill();
    ctx.fillStyle = "#e8e4d0"; ctx.beginPath(); ctx.arc(11.8 * s, hy - 0.5 * s, 0.5 * s, 0, 7); ctx.fill();
    ctx.restore(); return;
  }
  if (/wight|ashen|wraith|unbound/.test(kind)) {
    // A shade: a hooded pale shape that drifts off the ground, its hem torn, two lights for eyes.
    const lift = 3 * s + Math.sin(now / 500 + h * 6) * 1.5 * s, pale = kind === "ashen" ? [150, 140, 132] : [196, 214, 226];
    shadow(ctx, 0, 0, 5 * s, 1.5 * s);
    ctx.globalAlpha = 0.82; ctx.fillStyle = rgb(pale);
    ctx.beginPath(); ctx.moveTo(-5 * s, -lift);
    for (let i = 0; i <= 4; i++) ctx.lineTo((-5 + i * 2.5) * s, -lift + (i % 2 ? -2 : 0) * s + Math.sin(now / 240 + i) * 0.6 * s);
    ctx.quadraticCurveTo(5.5 * s, -lift - 10 * s, 3 * s, -lift - 15 * s); ctx.quadraticCurveTo(0, -lift - 19 * s, -3 * s, -lift - 15 * s); ctx.quadraticCurveTo(-5.5 * s, -lift - 10 * s, -5 * s, -lift); ctx.fill();
    ctx.fillStyle = "rgba(20,24,34,.85)"; ctx.beginPath(); ctx.ellipse(0, -lift - 13.5 * s, 2.3 * s, 2.8 * s, 0, 0, 7); ctx.fill();
    ctx.globalAlpha = 1; ctx.fillStyle = kind === "ashen" ? "#ffb060" : "#bfeaff";
    for (const ex of [-0.9, 0.9]) { ctx.beginPath(); ctx.arc(ex * s, -lift - 13.8 * s, 0.55 * s, 0, 7); ctx.fill(); }
    ctx.restore(); return;
  }
  const b = beastOf(kind) || { c: [110, 88, 64], len: 8, tall: 4, leg: 4, ear: "point", tail: "brush", snout: 2.8 };
  const L = b.len * s, T = b.tall * s, G = b.leg * s, top = -G - T, mid = -G - T / 2, fx = L / 2, sw = walk ? Math.sin(ph) : 0;
  const bob = walk ? Math.abs(Math.cos(ph)) * 0.8 * s : Math.sin(ph) * 0.25 * s;
  shadow(ctx, 0, 0, (L / 2 + 3 * s), 1.6 * s + T * 0.12);
  ctx.translate(0, -bob);
  // The far legs darker, then the near.
  const leg = (lx, swing, k) => { ctx.strokeStyle = rgb(b.face || b.c, k); ctx.lineWidth = (b.thick ? 2.6 : 1.7) * s; ctx.beginPath(); ctx.moveTo(lx, -G - 0.5 * s); ctx.lineTo(lx + swing * G * 0.45, bob); ctx.stroke(); };
  leg(-fx * 0.6, sw, 0.5); leg(fx * 0.7, -sw, 0.5);
  // The tail behind.
  ctx.strokeStyle = rgb(b.c, 0.8); ctx.lineWidth = 1.4 * s;
  const tx = -fx - 0.3 * s, ty = mid - T * 0.2, wag = Math.sin(now / 260 + h * 9);
  ctx.beginPath();
  if (b.tail === "brush") { ctx.lineWidth = 2.4 * s; ctx.moveTo(tx, ty); ctx.quadraticCurveTo(tx - 3 * s, ty + 1 * s, tx - 4.5 * s, ty + (3 + wag * 0.6) * s); }
  else if (b.tail === "up") { ctx.moveTo(tx, ty); ctx.quadraticCurveTo(tx - 2 * s, ty - 2 * s, tx - 1.5 * s + wag * s, ty - 4.5 * s); }
  else if (b.tail === "curl") { ctx.lineWidth = 0.9 * s; ctx.arc(tx - 1 * s, ty, 1.1 * s, 0, 5); }
  else if (b.tail === "rope") { ctx.lineWidth = 1 * s; ctx.moveTo(tx, ty); ctx.lineTo(tx - 1.2 * s + wag * s, ty + T * 0.9); }
  else if (b.tail === "long") { ctx.lineWidth = 2.6 * s; ctx.moveTo(tx + s, ty + T * 0.2); ctx.quadraticCurveTo(tx - 5 * s, ty + T * 0.5, tx - 9 * s, ty + (wag - 1) * s); }
  ctx.stroke();
  if (b.tail === "scut") { ctx.fillStyle = "#f2ece0"; ctx.beginPath(); ctx.arc(tx, ty, 1.1 * s, 0, 7); ctx.fill(); }
  // Wings folded back along a drake.
  if (b.wings) { ctx.fillStyle = rgb(b.c, 0.7); ctx.beginPath(); ctx.moveTo(-1 * s, top + 1 * s); ctx.lineTo(-7 * s, top - (6 + wag) * s); ctx.lineTo(-3 * s, top - 2 * s); ctx.lineTo(1 * s, top - (7 + wag) * s); ctx.lineTo(3 * s, top + 1 * s); ctx.fill(); }
  // The body, lit along the back.
  ctx.fillStyle = rgb(b.c);
  if (b.wool) { for (let i = 0; i < 6; i++) { ctx.beginPath(); ctx.arc((-0.42 + i * 0.17) * L, mid + (i % 2 ? -0.18 : 0.12) * T, T * 0.52, 0, 7); ctx.fill(); } }
  else { ctx.beginPath(); ctx.ellipse(0, mid, L / 2, T / 2, 0, 0, 7); ctx.fill(); if (b.hump) { ctx.beginPath(); ctx.ellipse(fx * 0.45, top + T * 0.2, L * 0.22, T * 0.35, 0, 0, 7); ctx.fill(); } }
  ctx.fillStyle = rgb(b.c, 1.25, 0.5); ctx.beginPath(); ctx.ellipse(-0.05 * L, mid - T * 0.22, L * 0.36, T * 0.18, 0, 0, 7); ctx.fill();
  ctx.fillStyle = rgb(b.c, 0.62, 0.55); ctx.beginPath(); ctx.ellipse(0, mid + T * 0.3, L * 0.38, T * 0.16, 0, 0, 7); ctx.fill();
  if (b.patch) { ctx.fillStyle = rgb(b.patch); ctx.beginPath(); ctx.ellipse(-L * 0.18, mid - T * 0.05, L * 0.16, T * 0.28, 0.4, 0, 7); ctx.fill(); ctx.beginPath(); ctx.ellipse(L * 0.2, mid + T * 0.1, L * 0.1, T * 0.2, -0.3, 0, 7); ctx.fill(); }
  if (b.udder) { ctx.fillStyle = "#e6a8a0"; ctx.beginPath(); ctx.arc(-L * 0.2, -G + 0.2 * s, 1.2 * s, 0, 7); ctx.fill(); }
  if (b.mane) { ctx.strokeStyle = rgb(b.c, 0.6); ctx.lineWidth = 0.9 * s; ctx.beginPath(); for (let i = 0; i < 6; i++) { const mx = (-0.25 + i * 0.12) * L; ctx.moveTo(mx, top + 0.6 * s); ctx.lineTo(mx - 0.6 * s, top - 1.2 * s); } ctx.stroke(); }
  leg(-fx * 0.75, -sw, 0.72); leg(fx * 0.55, sw, 0.72);
  // Neck and head: grazing now and then when it stands.
  const graze = !walk && (b.neck || b.wool || b.udder || b.horns) && Math.sin(now / 1700 + h * 20) > 0.55 ? 1 : 0;
  const nk = (b.neck || 0) * s, hx = fx + nk * 0.45 + b.snout * 0.3 * s, hy = graze ? -G * 0.35 : top - nk * 0.8 + T * 0.25, hr = Math.max(1.5 * s, T * (b.thick ? 0.42 : 0.4));
  const fc = b.face || b.c;
  ctx.strokeStyle = rgb(fc, 0.95); ctx.lineWidth = hr * 1.25; ctx.beginPath(); ctx.moveTo(fx * 0.72, mid - T * 0.1); ctx.lineTo(hx, hy); ctx.stroke();
  ctx.fillStyle = rgb(fc); ctx.beginPath(); ctx.arc(hx, hy, hr, 0, 7); ctx.fill();
  ctx.beginPath(); ctx.moveTo(hx, hy - hr * 0.75); ctx.lineTo(hx + b.snout * s, hy + hr * 0.15); ctx.lineTo(hx, hy + hr * 0.8); ctx.fill();
  ctx.fillStyle = rgb(fc, 0.5); ctx.beginPath(); ctx.arc(hx + b.snout * s - 0.2 * s, hy + hr * 0.15, 0.6 * s, 0, 7); ctx.fill();
  ctx.fillStyle = rgb(fc, 0.8);
  if (b.ear === "point") { ctx.beginPath(); ctx.moveTo(hx - hr * 0.7, hy - hr * 0.5); ctx.lineTo(hx - hr * 0.5, hy - hr * 1.9); ctx.lineTo(hx + hr * 0.3, hy - hr * 0.8); ctx.fill(); }
  else if (b.ear === "round") { ctx.beginPath(); ctx.arc(hx - hr * 0.5, hy - hr * 0.85, hr * 0.42, 0, 7); ctx.fill(); }
  else if (b.ear === "flop") { ctx.beginPath(); ctx.ellipse(hx - hr * 0.5, hy + hr * 0.1, hr * 0.4, hr * 0.8, 0.3, 0, 7); ctx.fill(); }
  else if (b.ear === "long") { ctx.beginPath(); ctx.ellipse(hx - hr * 0.5, hy - hr * 1.7, hr * 0.32, hr * 1.3, -0.25, 0, 7); ctx.fill(); ctx.beginPath(); ctx.ellipse(hx + hr * 0.1, hy - hr * 1.8, hr * 0.3, hr * 1.3, 0.1, 0, 7); ctx.fill(); }
  ctx.fillStyle = "#1c130c"; ctx.beginPath(); ctx.arc(hx + hr * 0.25, hy - hr * 0.2, Math.max(0.5, 0.42 * s), 0, 7); ctx.fill();
  if (b.tusk) { ctx.strokeStyle = "#f0e8d4"; ctx.lineWidth = 0.8 * s; ctx.beginPath(); ctx.moveTo(hx + b.snout * 0.6 * s, hy + hr * 0.5); ctx.lineTo(hx + b.snout * 0.75 * s, hy - hr * 0.4); ctx.stroke(); }
  if (b.horns) { ctx.strokeStyle = "#e9e0c8"; ctx.lineWidth = (b.horns > 1 ? 1.2 : 0.9) * s; ctx.beginPath(); ctx.moveTo(hx - hr * 0.3, hy - hr * 0.8); ctx.quadraticCurveTo(hx + hr * 0.2, hy - hr * (1.6 + b.horns * 0.5), hx + hr * (0.9 + b.horns * 0.3), hy - hr * (1.5 + b.horns * 0.4)); ctx.stroke(); }
  if (b.antlers) { ctx.strokeStyle = "#d8c8a4"; ctx.lineWidth = 0.8 * s; ctx.beginPath(); for (const d of [-1, 1]) { const ax = hx - hr * 0.2 + d * 0.5 * s, ay = hy - hr * 0.8; ctx.moveTo(ax, ay); ctx.lineTo(ax + d * 1.2 * s - 0.8 * s, ay - 4.6 * s); ctx.moveTo(ax + d * 0.5 * s - 0.3 * s, ay - 2 * s); ctx.lineTo(ax + d * 0.6 * s + 1.4 * s, ay - 3.4 * s); ctx.moveTo(ax + d * 0.9 * s - 0.6 * s, ay - 3.4 * s); ctx.lineTo(ax + d * 0.9 * s - 2 * s, ay - 4.4 * s); } ctx.stroke(); }
  ctx.restore();
}

// A head: their portrait in a ring of their people's colour, or a face drawn plainly.
function head(ctx, x, y, r, skin, hair, o) {
  const img = o.img;
  if (img?.complete && img.naturalWidth) {
    ctx.save(); ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.clip();
    ctx.drawImage(img, x - r, y - r, 2 * r, 2 * r); ctx.restore();
    ctx.strokeStyle = rgb(o.col); ctx.lineWidth = Math.max(1.5, r * 0.22); ctx.beginPath(); ctx.arc(x, y, r, 0, 7); ctx.stroke();
    return { hx: x, hy: y };
  }
  ctx.fillStyle = rgb(skin); ctx.beginPath(); ctx.arc(x, y, r * 0.78, 0, 7); ctx.fill();
  if (o.dead) {
    ctx.fillStyle = "#1a1418"; for (const ex of [-0.3, 0.3]) { ctx.beginPath(); ctx.arc(x + ex * r, y - 0.05 * r, r * 0.17, 0, 7); ctx.fill(); }
  } else {
    ctx.fillStyle = rgb(hair); ctx.beginPath(); ctx.arc(x, y - r * 0.12, r * 0.8, Math.PI * 1.05, Math.PI * 1.95); ctx.fill();
    ctx.fillStyle = "#2a1c12"; for (const ex of [-0.28, 0.28]) { ctx.beginPath(); ctx.arc(x + ex * r, y + 0.05 * r, r * 0.08, 0, 7); ctx.fill(); }
  }
  ctx.strokeStyle = "rgba(30,20,12,.5)"; ctx.lineWidth = 1; ctx.beginPath(); ctx.arc(x, y, r * 0.78, 0, 7); ctx.stroke();
  return { hx: x, hy: y };
}

// ---------- the valley's settlements ----------

// Little roofs round a place where buildings stand, in the colour of whoever holds most of them.
function settlement(ctx, x, y, p, zoom, now) {
  const n = p.buildings.length;
  if (!n) return false;
  const own = {};
  for (const b of p.buildings) if (b.faction) own[b.faction] = (own[b.faction] || 0) + 1;
  const owner = Object.entries(own).sort((a, b) => b[1] - a[1])[0]?.[0];
  const dead = deadPeople(owner);
  const k = Math.min(9, 1 + Math.floor(n / 5)), s = Math.min(3, 0.9 + zoom * 0.5);
  const spots = [];
  for (let i = 0; i < k; i++) {
    const a = hashOf(p.name + i) * 2 * Math.PI, r = (i ? 8 + hashOf(i + p.name) * 14 : 0) * s;
    spots.push([x + Math.cos(a) * r, y + Math.sin(a) * r * 0.6]);
  }
  spots.sort((a, b) => a[1] - b[1]);
  const roof = dead ? [60, 54, 70] : owner ? hexRgb(factionColor[owner]) || [166, 84, 56] : [166, 84, 56];
  for (const [hx, hy] of spots) {
    const w = 7 * s, h = 5 * s;
    ctx.fillStyle = "rgba(20,16,10,.25)"; ctx.beginPath(); ctx.ellipse(hx + 2 * s, hy + 1, w * 0.8, 1.8 * s, 0, 0, 7); ctx.fill();
    ctx.fillStyle = dead ? "#6a6470" : rgb(lookOf(owner).wall[0]); ctx.fillRect(hx - w / 2, hy - h, w, h);
    ctx.fillStyle = rgb(roof, 0.9); ctx.beginPath(); ctx.moveTo(hx - w / 2 - 1, hy - h); ctx.lineTo(hx, hy - h - 4.5 * s); ctx.lineTo(hx + w / 2 + 1, hy - h); ctx.fill();
  }
  return { spots, s, dead };
}
const hexRgb = (h) => /^#[0-9a-f]{6}$/i.test(h || "") ? [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) : null;
