// Hollowmark viewer: polls the world state and event log, draws a map,
// people, a chronicle and settlements. No build step.

const BASE = window.HOLLOWMARK_API || "";
const API = { state: `${BASE}api/state`, events: `${BASE}api/log`, reports: `${BASE}api/reports`, lives: `${BASE}api/lives`, groups: `${BASE}api/groups` };
const FACTION_COLORS = ["#d9a441", "#9b7fd6", "#5b9bd5", "#7fae5b", "#c9573f", "#d27fb0"];
const PLACE_ICONS = { village: "🏘️", fields: "🌾", forest: "🌲", quarry: "⛏️", lake: "🌊", crossroads: "✦", barrow: "⚱️", necropolis: "💀", coast: "⚓", wilds: "🌫️", abbey: "⛪", crater: "☄️", altar: "🕯️", deepwood: "🌳", mine: "⚒️", ruin: "🏚️", warcamp: "⛺" };
const EVENT_ICONS = {
  say: "💬", arrive: "👣", depart: "🚶", gathered: "🧺", crafted: "🔨", build_start: "📐", work: "🪚", built: "🏛️",
  trade: "🤝", offer: "📜", decline: "✋", give: "🎁", notice: "📌", raid: "⚔️", combat: "🗡️", beasts: "🐺", death: "☠️",
  raised: "🦴", command: "📯", invent: "💡", failed: "✗", debt_paid: "🪙", debt_broken: "💔", deposit: "📦",
  withdraw: "📤", council: "🏛️", night: "🌙", dawn: "🌅", logos_wake: "⚙️", logos: "⚙️", explore: "🧭", discovered: "🗺️", whisper: "🤫", proposal: "📨", order: "🧾", deliver: "📦", world_event: "⚡", leave: "🧳", arrival: "🎒", caravan: "🐫", market: "🪙", stall: "🏪", fever: "🤒", tend: "🌿", steal: "🫳", perform: "🎭", investigate: "🔎", raze: "🔥", feast: "🍖", defect: "🏳️", rite: "🕯️", poison: "🧪",
};

// Event kinds that are a person's own deeds, for their "What they did" list.
const DEEDS = new Set(["perform", "investigate", "gathered", "crafted", "built", "build_start", "work", "arrive", "give", "deposit", "withdraw", "trade", "market", "stall", "notice", "invent", "command", "combat", "raid", "steal", "theft", "tend", "raised", "explore", "discovered", "demolished", "debt_paid", "debt_broken"]);

let state = null;
let events = [];
// Every life counted from the whole archive after each session (reports/lives.json), fetched every few minutes.
let lives = null, livesAt = 0;
// What Logos said of proposals, by session: the lines under "**Proposals:**" in logos-N.md.
let logosSaid = {}, logosChange = {};
let eventTotal = 0;
// The log is long: a visit loads the latest events and older ones only when asked.
const RECENT = 3000, OLDER = 3000;
let eventStart = -1;
let feedCount = 60;
let selectedPerson = null;
// Character id -> when their portrait last changed (public mirror only).
let portraits = {};
const factionColor = {};
// A people's sign beside their names: "🗝️ ".
const sig = (fid) => (state?.factions?.[fid]?.sigil ? state.factions[fid].sigil + " " : "");

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const clock = (t) => `Day ${Math.floor(t / 24) + 1} ${String(t % 24).padStart(2, "0")}:00`;
// How one died, said plainly: a player saw only "dead" under Brother Malachias.
const deathOf = (c) => `died of ${esc(c.died_of || "unknown causes")}${c.died ? ` · ${clock(c.died)}` : ""}`;
// The viewer's own calendar (the engine counts days): a 365-day year of four seasons from Day 1, spring.
const YEAR_DAYS = 365;
const SEASONS = [["Spring", "🌱"], ["Summer", "☀️"], ["Autumn", "🍂"], ["Winter", "❄️"]];
const calendar = (t) => {
  const d = Math.floor(t / 24) % YEAR_DAYS;
  const s = Math.floor((d * 4) / YEAR_DAYS);
  const [name, icon] = SEASONS[s];
  return `Year ${Math.floor(t / 24 / YEAR_DAYS) + 1} · ${icon} ${name}`;
};
const level = (xp) => Math.floor(Math.sqrt(Math.max(0, xp)));
// A sign for each skill on a person's page; one Logos adds later shows a plain dot.
const SKILL_ICONS = {
  baking: "🍞", beekeeping: "🐝", brewing: "🍺", building: "🧱", carpentry: "🪚", carving: "🦴", combat: "⚔️", blades: "🗡️", axes: "🪓", spears: "🔱", archery: "🏹", throwing: "💣", cooking: "🍲",
  digging: "🕳️", exploring: "🧭", farming: "🌾", fishing: "🎣", foraging: "🍄", forgery: "📜", herbalism: "🌿", hunting: "🏹",
  husbandry: "🐖", investigation: "🔎", leatherwork: "🥾", milling: "🥣", mining: "⛏️", necromancy: "💀", performing: "🎭",
  poisoning: "🧪", smithing: "⚒️", stealing: "🫳", stealth: "🥷", trading: "🪙", weaving: "🧵", woodcutting: "🪓",
};
// Levels one mind holds in all; past it the skill used longest ago fades (engine SKILL_CAP).
const SKILL_CAP = 700;
const skillTotal = (c) => Object.values(c.skills).reduce((s, x) => s + level(x), 0);
const bag = (b) => Object.entries(b || {}).map(([k, v]) => `${v} ${k.replace(/_/g, " ")}`).join(", ") || "nothing";

// ---------- tabs ----------
document.querySelectorAll("#tabs button").forEach((b) =>
  b.addEventListener("click", () => {
    document.querySelectorAll("#tabs button").forEach((x) => x.classList.toggle("active", x === b));
    document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.id === `tab-${b.dataset.tab}`));
    if (["reports", "logos", "stories"].includes(b.dataset.tab)) loadReports();
    render();
  }),
);

// ---------- data ----------
async function poll() {
  try {
    const s = await fetch(API.state, { cache: "no-store" }).then((r) => r.json());
    if (!s) throw new Error("no world published yet");
    if (eventStart < 0) {
      // Asking past the end tells where the log ends.
      const top = (await fetch(`${API.events}?since=999999999`, { cache: "no-store" }).then((r) => r.json())).total;
      eventStart = eventTotal = Math.max(0, top - RECENT);
    }
    const e = await fetch(`${API.events}?since=${eventTotal}`, { cache: "no-store" }).then((r) => r.json());
    // The mirror now shows another, shorter world: start over.
    if (e.total < eventTotal) {
      events = [];
      eventTotal = 0;
      eventStart = -1;
      return poll();
    }
    state = s;
    if (BASE) portraits = await fetch(`${BASE}api/portraits`).then((r) => r.json()).catch(() => portraits);
    if (Date.now() - livesAt > 300000) {
      livesAt = Date.now();
      lives = await fetch(API.lives, { cache: "no-store" }).then((r) => r.json()).catch(() => lives);
    }
    // A static export ignores ?since= and always sends everything from 0.
    if (e.from === 0) { events = e.events; eventStart = 0; }
    else events.push(...e.events);
    eventTotal = e.total;
    // Logos works between sessions; its wake line stays last until it is done.
    $("#logos-light").hidden = events[events.length - 1]?.kind !== "logos_wake";
    Object.keys(state.factions).forEach((f, i) => (factionColor[f] = FACTION_COLORS[i % FACTION_COLORS.length]));
    $("#live").classList.remove("stale");
    render();
  } catch (err) {
    $("#live").classList.add("stale");
    $("#live").title = `Could not load the world from ${API.state}: ${err}`;
    const home = $("#join-form select[name=home]");
    if (!state && home && !home.options[0]?.value) home.options[0].textContent = `(could not load the valley: ${err})`;
  }
}
let loadingOlder = false;
async function loadOlder() {
  if (eventStart <= 0 || loadingOlder) return;
  loadingOlder = true;
  try {
    const from = Math.max(0, eventStart - OLDER);
    const e = await fetch(`${API.events}?since=${from}`, { cache: "no-store" }).then((r) => r.json());
    events = e.events.slice(0, eventStart - e.from).concat(events);
    eventStart = e.from;
  } finally {
    loadingOlder = false;
  }
  render();
}

// The public mirror refreshes every 30 s at most; no need to ask it often.
// The next poll waits for this one, so a slow reply cannot add events twice.
async function loop() {
  await poll();
  setTimeout(loop, BASE ? 15000 : 4000);
}
loop();

function render() {
  if (!state) return;
  $("#world-name").textContent = state.name;
  $("#clock").textContent = `${calendar(state.tick)} · ${clock(state.tick)}`;
  const active = document.querySelector(".tab.active").id;
  if (active === "tab-map") { drawMap(); drawFeed(); }
  if (active === "tab-people") drawPeople();
  if (active === "tab-chronicle") drawChronicle();
  if (active === "tab-realms") drawRealms();
  if (active === "tab-logos") drawIdeas();
  if (active === "tab-wiki" && !$("#wiki").innerHTML) drawWiki();
}

// ---------- map ----------
// Hidden places stay off the map (and out of the join form) until explored.
const known = () => Object.entries(state.places).filter(([, p]) => !p.hidden);

function projector() {
  const ps = known().map(([, p]) => p);
  const xs = ps.map((p) => p.x), ys = ps.map((p) => p.y);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const W = 1000, H = 640, pad = 90;
  const sx = (W - 2 * pad) / Math.max(1, x1 - x0), sy = (H - 2 * pad) / Math.max(1, y1 - y0);
  return (x, y) => [pad + (x - x0) * sx, H - pad - (y - y0) * sy];
}

function homeOf(pid) {
  return Object.entries(state.factions).find(([, f]) => f.home === pid)?.[0];
}

function charPosition(c, proj) {
  const here = state.places[c.place];
  let [x, y] = proj(here.x, here.y);
  const a = c.activity;
  if (a && a.action.verb === "move") {
    const to = state.places[a.action.to];
    const [tx, ty] = proj(to.x, to.y);
    const f = Math.min(1, Math.max(0, (state.tick - a.started) / Math.max(1, a.ends - a.started)));
    return [x + (tx - x) * f, y + (ty - y) * f, true];
  }
  return [x, y, false];
}

// The land behind the map is redrawn only when places or roads change.
let landKey = "";
function drawLand(proj) {
  const ids = known().map(([id]) => id);
  const places = known().map(([, p]) => { const [x, y] = proj(p.x, p.y); return { x, y, kind: p.kind }; });
  const roads = state.routes.map(([a, b]) => [ids.indexOf(a), ids.indexOf(b)]).filter(([a, b]) => a >= 0 && b >= 0);
  const key = JSON.stringify([places, roads]);
  if (key !== landKey) drawTerrain($("#terrain"), places, roads, state.name);
  landKey = key;
}

// Who holds each place: its people's home, their guards holding it, or most of its buildings.
function territory() {
  const t = {};
  for (const [pid, p] of known()) {
    const home = homeOf(pid);
    if (home) { t[pid] = [home, 1]; continue; }
    const held = state.creatures.find((m) => m.faction && m.place === pid && m.order?.order === "hold" && m.order.place === pid);
    if (held) { t[pid] = [held.faction, 0.8]; continue; }
    const n = {};
    for (const b of p.buildings) if (b.faction) n[b.faction] = (n[b.faction] || 0) + 1;
    const [first, second] = Object.entries(n).sort((a, b) => b[1] - a[1]);
    if (first && first[1] >= 2 && first[1] > (second?.[1] || 0)) t[pid] = [first[0], Math.min(0.6, 0.25 + 0.04 * first[1])];
  }
  return t;
}

// The dead's land is a violet fog that drifts; the living's a soft glow in their colour.
const TERRITORY_FOG = { vel: "#7b4fd6" };
function territoryLayer(places) {
  const t = territory();
  const fids = [...new Set(Object.values(t).map(([f]) => f))];
  let defs = "", glow = "", fog = "";
  for (const fid of fids) {
    const col = TERRITORY_FOG[fid] || factionColor[fid] || "#999";
    defs += `<radialGradient id="terr-${fid}"><stop offset="0" stop-color="${col}" stop-opacity="0.55"/><stop offset="0.6" stop-color="${col}" stop-opacity="0.22"/><stop offset="1" stop-color="${col}" stop-opacity="0"/></radialGradient>`;
  }
  for (const { pid, x, y } of places) {
    if (!t[pid]) continue;
    const [fid, w] = t[pid];
    const circle = `<circle cx="${x}" cy="${y}" r="${60 + 70 * w}" fill="url(#terr-${fid})" opacity="${0.45 + 0.55 * w}"><title>${esc(state.factions[fid]?.name || fid)}'s land</title></circle>`;
    if (TERRITORY_FOG[fid]) fog += circle; else glow += circle;
  }
  defs += `<filter id="fog" x="-30%" y="-30%" width="160%" height="160%"><feTurbulence type="fractalNoise" baseFrequency="0.018" numOctaves="3" seed="7"><animate attributeName="baseFrequency" values="0.018;0.026;0.018" dur="16s" repeatCount="indefinite"/></feTurbulence><feDisplacementMap in="SourceGraphic" scale="55"/><feGaussianBlur stdDeviation="4"/></filter>`;
  return `<defs>${defs}</defs><g class="territory">${glow}</g><g class="territory" filter="url(#fog)">${fog}</g>`;
}

function drawMap() {
  const base = projector();
  const svg = $("#map");
  drawLand(base);
  // Zoomed, places spread apart while names and tokens keep their size.
  const k = 1000 / ($(".map-wrap").clientWidth || 1000);
  const proj = (x, y) => { const [a, b] = base(x, y); return [a * view.s + view.x * k, b * view.s + view.y * k]; };
  let out = "";
  const places = known().map(([pid, p]) => {
    const [x, y] = proj(p.x, p.y);
    const nb = p.buildings.length, ns = p.sites.length;
    const sub = [nb ? `${nb} building${nb > 1 ? "s" : ""}` : "", ns ? `${ns} under construction` : ""].filter(Boolean).join(" · ");
    return { pid, p, x, y, sub };
  });
  // Names go below their place unless that covers another place or name; then
  // right, left, lower or above, whichever covers least (Crossroads' neighbours overlapped).
  // Other places' rings weigh three times what a token does, names twice.
  const boxes = places.map(({ x, y }) => [x - 26, y - 26, 52, 52, 3]);
  for (const { pid, x, y } of places) {
    const n = state.creatures.filter((m) => m.place === pid).length;
    if (n) boxes.push([x + 32, y + 16, n * 11 + 4, 12, 1]);
    if (Object.values(state.characters).some((c) => c.alive && c.place === pid && c.activity?.action?.verb !== "move")) boxes.push([x - 60, y - 60, 120, 68, 1]);
  }
  const overlap = (a, b) => Math.max(0, Math.min(a[0] + a[2], b[0] + b[2]) - Math.max(a[0], b[0])) * Math.max(0, Math.min(a[1] + a[3], b[1] + b[3]) - Math.max(a[1], b[1]));
  const labels = {};
  // The busiest places choose first.
  for (const pl of [...places].sort((a, b) => b.p.buildings.length - a.p.buildings.length)) {
    const nameW = pl.p.name.length * 9.6 + 4, subW = pl.sub.length * 6.2;
    let best = null;
    // A crowded place keeps its name and drops the count of its buildings.
    for (const withSub of pl.sub ? [true, false] : [false]) {
      const w = withSub ? Math.max(nameW, subW) : nameW, h = withSub ? 34 : 18;
      const spots = [
        ["middle", pl.x, pl.y + 34], ["start", pl.x + 38, pl.y - h / 2], ["end", pl.x - 38, pl.y - h / 2],
        ["start", pl.x + 22, pl.y + 28], ["end", pl.x - 22, pl.y + 28], ["middle", pl.x, pl.y + 62], ["middle", pl.x, pl.y - 66 - h],
      ];
      for (const [anchor, lx, ty] of spots) {
        const left = anchor === "middle" ? lx - w / 2 : anchor === "start" ? lx : lx - w;
        const box = [left, ty, w, h, 2];
        // Inside the map's painted frame.
        const out = Math.max(0, 24 - left) + Math.max(0, left + w - 976) + Math.max(0, 24 - ty) + Math.max(0, ty + h - 616);
        const cost = boxes.reduce((s, b) => s + overlap(box, b) * b[4], 0) + out * h * 20 + (withSub ? 0 : 200);
        if (!best || cost < best.cost) best = { cost, anchor, lx, ty, box, withSub };
      }
      if (best.cost === 0) break;
    }
    // Where nothing fits, a lesser place's name waits for a closer zoom (and shows on hover).
    if (best.cost > 1500 && !homeOf(pl.pid)) continue;
    boxes.push(best.box);
    labels[pl.pid] = best;
  }
  out += territoryLayer(places);
  for (const { pid, p, x, y, sub } of places) {
    const home = homeOf(pid);
    const l = labels[pid];
    out += `<g class="place ${home ? "home-" + home : ""}" data-place="${pid}"><title>${esc(p.name)}${sub ? " · " + esc(sub) : ""}</title>
      <circle class="ring" cx="${x}" cy="${y}" r="30"/>
      <text class="icon" x="${x}" y="${y}">${PLACE_ICONS[p.kind] || "◆"}</text>
      ${l ? `<text class="label" x="${l.lx}" y="${l.ty + 14}" style="text-anchor:${l.anchor}">${esc(p.name)}</text>` : ""}
      ${l?.withSub ? `<text class="sub" x="${l.lx}" y="${l.ty + 29}" style="text-anchor:${l.anchor}">${esc(sub)}</text>` : ""}</g>`;
  }
  // minions as small bones around their place
  const minionsAt = {};
  for (const m of state.creatures) (minionsAt[m.place] ||= []).push(m);
  for (const [pid, ms] of Object.entries(minionsAt)) {
    const [x, y] = proj(state.places[pid].x, state.places[pid].y);
    ms.forEach((m, i) => {
      out += `<circle class="${m.faction ? "minion" : "wild"}" cx="${x + 38 + i * 11}" cy="${y + 22}" r="5"><title>${esc(m.kind)} #${m.id}</title></circle>`;
    });
  }
  // characters: spread around their place
  const byPlace = {};
  for (const c of Object.values(state.characters).filter((c) => c.alive)) {
    const [x, y, moving] = charPosition(c, proj);
    const key = moving ? `${x},${y}` : c.place;
    (byPlace[key] ||= []).push([c, x, y]);
  }
  for (const group of Object.values(byPlace)) {
    group.forEach(([c, x, y], i) => {
      // Fan tokens over the top of the place so labels below stay readable.
      const n = group.length;
      const ang = n === 1 ? -Math.PI / 2 : Math.PI * (1.05 + (0.9 * i) / (n - 1));
      const r = 46;
      const cx = x + Math.cos(ang) * r, cy = y + Math.sin(ang) * r;
      const col = factionColor[c.faction] || "#ccc";
      out += `<g class="token ${c.alive ? "" : "dead"}" data-person="${c.id}">
        <circle cx="${cx}" cy="${cy}" r="12" fill="${col}"/>
        <text x="${cx}" y="${cy}">${esc(c.name[0])}</text>
        <title>${esc(c.name)} — ${esc(c.activity?.label || (c.asleep ? "asleep" : "idle"))}</title></g>`;
    });
  }
  svg.innerHTML = out;
  svg.querySelectorAll(".place").forEach((g) => g.addEventListener("click", () => showPlace(g.dataset.place)));
  svg.querySelectorAll(".token").forEach((g) => g.addEventListener("click", () => openPerson(g.dataset.person)));
}

// Zoom with the wheel (or pinch, or the buttons) around the pointer, drag to pan,
// double-click to see the whole valley: the map grew crowded as new places came.
const view = { s: 1, x: 0, y: 0 };
function applyZoom() {
  const wrap = $(".map-wrap"), w = wrap.clientWidth, h = wrap.clientHeight;
  view.s = Math.min(4, Math.max(1, view.s));
  view.x = Math.min(0, Math.max(w - w * view.s, view.x));
  view.y = Math.min(0, Math.max(h - h * view.s, view.y));
  $("#map-zoom").style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.s})`;
  if (state) drawMap();
}
function zoomAt(px, py, f) {
  const s = Math.min(4, Math.max(1, view.s * f));
  view.x = px - (px - view.x) * (s / view.s);
  view.y = py - (py - view.y) * (s / view.s);
  view.s = s;
  applyZoom();
}
function setupZoom() {
  const wrap = $(".map-wrap");
  const at = (e) => { const r = wrap.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  wrap.addEventListener("wheel", (e) => { e.preventDefault(); zoomAt(...at(e), Math.exp(-e.deltaY * 0.0015)); }, { passive: false });
  const down = new Map();
  let moved = 0, pinch = 0;
  wrap.addEventListener("pointerdown", (e) => { if (e.target.closest(".place-card, .zoom-buttons")) return; down.set(e.pointerId, at(e)); moved = 0; });
  wrap.addEventListener("pointermove", (e) => {
    if (!down.has(e.pointerId)) return;
    const [px, py] = at(e), [ox, oy] = down.get(e.pointerId);
    down.set(e.pointerId, [px, py]);
    if (down.size === 2) {
      const [a, b] = [...down.values()];
      const d = Math.hypot(a[0] - b[0], a[1] - b[1]);
      if (pinch) zoomAt((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, d / pinch);
      pinch = d;
      moved = 99;
      return;
    }
    moved += Math.abs(px - ox) + Math.abs(py - oy);
    if (moved > 4) { wrap.setPointerCapture(e.pointerId); view.x += px - ox; view.y += py - oy; applyZoom(); }
  });
  const up = (e) => { down.delete(e.pointerId); if (down.size < 2) pinch = 0; };
  wrap.addEventListener("pointerup", up);
  wrap.addEventListener("pointercancel", up);
  // A drag is not a click on whatever it ended over.
  wrap.addEventListener("click", (e) => { if (moved > 4) { e.stopPropagation(); e.preventDefault(); moved = 0; } }, true);
  wrap.addEventListener("dblclick", () => { Object.assign(view, { s: 1, x: 0, y: 0 }); applyZoom(); });
  wrap.querySelector(".zoom-buttons").addEventListener("click", (e) => {
    const f = { in: 1.5, out: 1 / 1.5 }[e.target.dataset.zoom];
    if (f) zoomAt(wrap.clientWidth / 2, wrap.clientHeight / 2, f);
    else if (e.target.dataset.zoom === "reset") { Object.assign(view, { s: 1, x: 0, y: 0 }); applyZoom(); }
  });
  window.addEventListener("resize", applyZoom);
}

function showPlace(pid) {
  const p = state.places[pid];
  const card = $("#place-card");
  const people = Object.values(state.characters).filter((c) => c.place === pid && c.alive);
  // Nine wells are one "water 360/360", not nine entries.
  const sums = {};
  for (const r of p.resources) {
    const t = (sums[r.item] ||= { stock: 0, max: 0 });
    t.stock += r.stock;
    t.max += r.max;
  }
  const res = Object.entries(sums).map(([k, t]) => `${k.replace(/_/g, " ")} ${Math.floor(t.stock)}/${Math.round(t.max)}`).join(", ") || "none";
  const counts = {};
  for (const b of p.buildings) counts[b.kind] = (counts[b.kind] || 0) + 1;
  const blds = Object.entries(counts).map(([k, n]) => (n > 1 ? `${k} ×${n}` : k)).join(", ") || "none";
  const home = homeOf(pid);
  card.innerHTML = `<button class="close" onclick="this.parentElement.hidden=true">×</button>
    <h4>${PLACE_ICONS[p.kind] || ""} ${esc(p.name)}</h4><div class="muted">${esc(p.description)}</div>
    <div><b>Resources:</b> ${esc(res)}</div><div><b>Buildings:</b> ${esc(blds)}</div>
    ${p.sites.map((s) => `<div><b>Building:</b> ${esc(s.kind)} ${Math.round(s.work_done)}/${s.work_needed}</div>`).join("")}
    ${home ? (() => {
      // A long-lived home's stockpile runs to dozens of goods: folded, largest first.
      const stock = Object.entries(state.factions[home].stockpile).sort((a, b) => b[1] - a[1]);
      return `<details><summary><b>Stockpile</b> (${stock.length} kinds)</summary>${esc(stock.map(([k, v]) => `${v} ${k.replace(/_/g, " ")}`).join(", ") || "nothing")}</details>`;
    })() : ""}
    <div><b>Here:</b> ${people.map((c) => esc(c.name)).join(", ") || "nobody"}</div>`;
  card.hidden = false;
}

function eventRow(e) {
  const who = (e.actors || []).map((a) => state.characters[a]?.name).filter(Boolean);
  return `<li class="ev ${e.kind}"><span class="t">${clock(e.tick)}</span><span class="i">${EVENT_ICONS[e.kind] || "·"}</span><span class="x">${esc(e.text)}</span></li>`;
}

// A death would scroll out of the feed within hours: the last three days' dead stay on top.
function drawDeaths() {
  const recent = Object.values(state.characters).filter((c) => !c.alive && c.died && state.tick - c.died < 72).sort((a, b) => b.died - a.died);
  $("#deaths").innerHTML = recent.map((c) => `<div>☠️ <b>${esc(c.name)}</b> ${deathOf(c)}</div>`).join("");
  $("#deaths").hidden = !recent.length;
}

// Whispers and proposals scrolled out of the feed within minutes: the last day's stay on top.
function drawVoices() {
  const recent = events.filter((e) => (e.kind === "whisper" || (e.kind === "proposal" && !e.place)) && state.tick - e.tick < 24).slice(-6).reverse();
  $("#voices").innerHTML = recent.map((e) => `<div>${EVENT_ICONS[e.kind]} ${esc(e.text)} <span class="muted">· ${clock(e.tick)}</span></div>`).join("");
  $("#voices").hidden = !recent.length;
}

function drawFeed() {
  drawDeaths();
  drawVoices();
  const feed = events.filter((e) => !["night", "dawn", "depart", "work"].includes(e.kind));
  if (feed.length < feedCount && eventStart > 0) loadOlder();
  const shown = feed.slice(-feedCount).reverse();
  $("#feed-more").hidden = feed.length <= feedCount && eventStart <= 0;
  $("#feed").innerHTML = shown.map(eventRow).join("") || `<li class="muted">Nothing yet.</li>`;
}

// ---------- people ----------
function needBars(c) {
  const bar = (label, v, col, invert) => `<span>${label}</span><div class="bar"><i style="width:${invert ? 100 - v : v}%;background:${col}"></i></div>`;
  return `<div class="bars">${bar("health", c.health, "#7fae5b")}${state.species_needs[c.species] ? bar("fed", c.hunger, "#d9a441", true) + bar("water", c.thirst, "#5b9bd5", true) : ""}${bar("rested", Math.min(100, (c.tired || 0) / 0.72), "#9b7fd1", true)}</div>`;
}

const portrait = (id, cls) => portraits[id] ? `<img class="${cls}" alt="" src="${BASE}api/portraits/${encodeURIComponent(id)}?v=${portraits[id]}">` : "";

// A whisper stays with them until another comes.
const hearing = (c) => c.alive && c.whisper;

// A person's whispers, newest first; each keeps what came of it (older ones only what thoughts still hold).
const heardBy = (c) => [c.whisper, ...(c.whispers || []).slice().reverse()].filter(Boolean);
const whisperFor = (c, text) => c && heardBy(c).find((w) => w.text.slice(0, 60) === text.slice(0, 60));

// What came of a whisper: their own word on it that night, and the day's decisions after it.
function cameOf(c, w, n) {
  const did = (w.did?.length ? w.did : c.thoughts.filter((t) => t.tick >= w.tick && t.tick < w.tick + 24)).slice(0, n)
    .map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick)} · ${esc(t.action)}${t.failed ? ` · failed: ${esc(t.failed)}` : ""}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}</div>`).join("");
  const answer = w.answer ? `<div class="answer">💬 ${esc(c.name)}: “${esc(w.answer)}”</div>` : "";
  const waiting = state.tick - w.tick < 24 ? "<div class='muted'>their word on it comes tonight</div>" : "<div class='muted'>what they did next is no longer kept</div>";
  return answer + did || waiting;
}

function whispersOf(c) {
  return heardBy(c).map((w) => {
    const now = w.done ? ` <span class="chip">done ${clock(w.done)}</span>` : w === c.whisper ? ` <span class="chip">carried</span>` : "";
    return `<div class="whisper-block"><div>🤫 <b>“${esc(w.text)}”</b> <span class="muted">${clock(w.tick)}</span>${now}</div>${cameOf(c, w, 6)}</div>`;
  }).join("");
}

// ---------- lives ----------
// A life's deeds, most telling first; a deed never done is left out.
const DEED_NAMES = [
  ["made", "🔨", "made"], ["gathered", "🧺", "gathered"], ["built", "🏛️", "buildings and levels raised"], ["trades", "🤝", "trades"],
  ["delivered", "📦", "orders delivered"], ["gifts", "🎁", "gifts"], ["feasts", "🍖", "feasts laid"], ["performed", "🎭", "performances"],
  ["fights", "🗡️", "fights"], ["slain", "🐺", "foes slain"], ["beaten", "🩸", "people struck down"], ["raids", "⚔️", "raids"], ["razed", "🔥", "buildings burned"],
  ["stole", "🫳", "thefts unseen"], ["caught", "🚨", "times caught stealing"], ["poisoned", "🧪", "poisonings"], ["solved", "🔎", "thefts solved"],
  ["raised", "🦴", "minions raised or hired"], ["rites", "🕯️", "rites"], ["found", "🗺️", "ways found"], ["debts_broken", "💔", "debts broken"],
  ["deaths", "☠️", "deaths"],
];
const num = (x) => x.toLocaleString("en");
const marksList = (marks) => [...marks].reverse().map((m) => {
  const t = m.text.length > 160 ? m.text.slice(0, m.text.lastIndexOf(" ", 157)) + "…" : m.text;
  return `<li title="${esc(m.text)}"><span class="muted">Day ${Math.floor(m.tick / 24) + 1}</span> ${EVENT_ICONS[m.kind] || "•"} ${esc(t)}</li>`;
}).join("");
const titleOf = (c) => lives?.people?.[c.id]?.title || "";
function lifeOf(c) {
  const l = lives?.people?.[c.id];
  if (!l) return "";
  const from = Math.floor(l.first / 24) + 1, to = Math.floor((c.alive ? state.tick : c.died || l.last) / 24) + 1;
  const goods = (list) => list.length ? ` <span class="muted">(${list.map(([k, x]) => `${esc(k)} ${num(x)}`).join(" · ")})</span>` : "";
  const deeds = DEED_NAMES.filter(([k]) => l.deeds[k]).map(([k, icon, name]) =>
    `<span class="chip">${icon} ${num(l.deeds[k])} ${name}${k === "made" ? goods(l.made) : k === "gathered" ? goods(l.gathered) : ""}</span>`).join("");
  return `<div class="life"><h3>Life <span class="muted">· Day ${from}–${to}${c.alive ? "" : " ☠️"}, ${to - from + 1} days</span></h3>
    <div>${deeds || "<span class='muted'>nothing done yet</span>"}</div>
    ${l.marks.length ? `<details class="fold" open><summary>Milestones · ${l.marks.length}</summary><ul class="plain changes">${marksList(l.marks)}</ul></details>` : ""}</div>`;
}

function drawPeople() {
  // Players' peoples (mostly player-made) first, then the valley's own; in each, players' characters first.
  const all = Object.values(state.characters), lean = {};
  for (const c of all) lean[c.faction] = (lean[c.faction] || 0) + (c.player ? 1 : -1);
  const list = all.sort((a, b) => (lean[b.faction] > 0) - (lean[a.faction] > 0) || a.faction.localeCompare(b.faction)
    || b.player - a.player || a.name.localeCompare(b.name));
  const card = (c) => {
    const last = c.thoughts[c.thoughts.length - 1];
    return `<div class="card" data-person="${c.id}" style="border-top-color:${factionColor[c.faction]}">
      ${portrait(c.id, "portrait")}<h4>${sig(c.faction)}${esc(c.name)} ${c.alive ? "" : "☠️"}</h4>
      ${titleOf(c) ? `<div class="epithet">${esc(titleOf(c))}</div>` : ""}
      ${c.professions?.length ? `<div class="meta">⚒ ${c.professions.map(esc).join(" · ")}</div>` : ""}
      <div class="meta">${esc(state.factions[c.faction]?.name || "")} · ${c.alive ? esc(state.places[c.place]?.name) : `died of ${esc(c.died_of || "unknown causes at " + (state.places[c.place]?.name || ""))}${c.died ? ` · ${clock(c.died)}` : ""}`}</div>
      ${c.alive ? needBars(c) : ""}
      <div class="muted" style="font-size:12px">skills ${skillTotal(c)}/${SKILL_CAP}</div>
      <div class="doing">${esc(c.alive ? c.activity?.label || (c.asleep ? "asleep" : "idle") : "dead")}</div>
      ${last?.why ? `<div class="why">“${esc(last.why)}”</div>` : ""}
      ${hearing(c) || c.whisper?.answer && state.tick - c.whisper.tick < 48 ? `<div class="whisper" title="${esc(c.whisper.text)}">🤫 ${esc(c.whisper.text.length > 70 ? c.whisper.text.slice(0, 68) + "…" : c.whisper.text)}${c.whisper.answer ? `<div class="answer">💬 “${esc(c.whisper.answer)}”</div>` : ""}</div>` : ""}
    </div>`;
  };
  // The dead rest in a closed graveyard at the bottom, out of the living's way.
  const dead = list.filter((c) => !c.alive);
  $("#people").innerHTML = list.filter((c) => c.alive).map(card).join("");
  $("#dead").innerHTML = dead.map(card).join("");
  $("#graveyard").hidden = !dead.length;
  $("#graveyard summary").textContent = `🪦 Graveyard (${dead.length})`;
  document.querySelectorAll("#people .card, #dead .card").forEach((el) => el.addEventListener("click", () => openPerson(el.dataset.person)));
  if (selectedPerson) drawPerson();
}

function openPerson(id) {
  selectedPerson = id;
  document.querySelector('#tabs button[data-tab="people"]').click();
  drawPerson();
  $("#person").scrollIntoView({ behavior: "smooth" });
}

// A section of the person card that folds away; long ones start closed.
const fold = (title, body, open) => `<details class="fold"${open ? " open" : ""}><summary>${title}</summary>${body}</details>`;

function drawPerson() {
  const c = state.characters[selectedPerson];
  if (!c) return;
  const el = $("#person");
  el.hidden = false;
  const skills = Object.entries(c.skills).filter(([, x]) => level(x) > 0).sort(([, a], [, b]) => b - a).map(([k, x]) => `<span class="chip">${SKILL_ICONS[k] || "·"} ${esc(k)} ${level(x)}</span>`).join("") || "<span class='muted'>none</span>";
  // Their own people first (with the sigil), the dead last, marked; a week after a death the engine drops them.
  const rank = (k) => (state.characters[k]?.alive === false ? 2 : state.characters[k]?.faction === c.faction ? 0 : 1);
  const rel = Object.entries(c.mind.relations).sort(([a], [b]) => rank(a) - rank(b))
    .map(([k, r]) => `<li${state.characters[k]?.alive === false ? ' class="muted"' : ""}><b>${state.characters[k] ? sig(state.characters[k].faction) : ""}${esc(state.characters[k]?.name || k)}</b>${state.characters[k]?.alive === false ? " ☠️" : ""} — ${esc(r.feeling)} (trust ${r.trust}) <span class="muted">${esc(r.note)}</span></li>`).join("");
  // The living they have formed no view of yet are named too, so the list holds everyone.
  const unknown = Object.values(state.characters).filter((o) => o.alive && o.id !== c.id && !c.mind.relations[o.id]).map((o) => sig(o.faction) + esc(o.name));
  const relCount = Object.keys(c.mind.relations).length;
  const goals = c.mind.goals.map((g) => `<li>${esc(g.text)}${g.targets?.length ? `<div class="muted">${g.targets.map((t) => esc(t.build ? "build " + t.build : t.craft ? "craft " + t.craft : "have " + bag(t.have))).join(" · ")}</div>` : ""}</li>`).join("");
  const mine = state.creatures.filter((m) => m.owner === c.id);
  const thoughts = [...c.thoughts].reverse().map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick)} · ${esc(t.action)}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}${t.failed ? `<div class="muted">✗ ${esc(t.failed)}</div>` : ""}</div>`).join("");
  // Memories are written at night, so the day they belong to says more than the hour.
  const mems = [...c.mind.memories].reverse().map((m) => `<li><span class="muted">Day ${Math.floor(m.tick / 24) + 1}</span> ${esc(m.text)}</li>`).join("");
  // What they did, a short line each, the same deed in a row counted once.
  const deeds = [];
  for (const e of events) {
    if (e.actors?.[0] !== c.id || !DEEDS.has(e.kind)) continue;
    const text = (e.text.startsWith(c.name + " ") ? e.text.slice(c.name.length + 1) : e.text).replace(/\.$/, "");
    const last = deeds[deeds.length - 1];
    if (last?.text === text) last.n++;
    else deeds.push({ tick: e.tick, kind: e.kind, text, n: 1 });
  }
  const done = deeds.slice(-15).reverse().map((d) => {
    const t = d.text.length > 90 ? d.text.slice(0, d.text.lastIndexOf(" ", 87)) + "…" : d.text;
    return `<li title="${esc(d.text)}"><span class="muted">${clock(d.tick)}</span> ${EVENT_ICONS[d.kind] || "•"} ${esc(t)}${d.n > 1 ? ` <span class="muted">×${d.n}</span>` : ""}</li>`;
  }).join("");
  el.innerHTML = `<button class="close" onclick="document.getElementById('person').hidden=true">×</button>
    ${portrait(c.id, "portrait big")}<h2 style="color:${factionColor[c.faction]}">${sig(c.faction)}${esc(c.name)}${titleOf(c) ? `<span class="epithet">, ${esc(titleOf(c))}</span>` : ""}</h2>
    <div class="muted">${esc(state.factions[c.faction]?.name)} · ${esc(c.species)} · at ${esc(state.places[c.place]?.name)} · reputation ${c.reputation}${c.leader ? " · leader" : ""}</div>
    <p>${esc(c.persona)}</p>
    ${c.secret ? `<p><b>Secret:</b> <i>${esc(c.secret)}</i> <span class="muted">(only they know)</span></p>` : ""}
    ${lifeOf(c)}
    ${(() => { const w = whispersOf(c); return w ? fold("Whispers and what came of them", w, true) : ""; })()}
    <div class="cols">
      <div>
        <h3>Now</h3>
        ${needBars(c)}
        <div><b>Doing:</b> ${esc(c.activity?.label || (c.asleep ? "asleep" : "idle"))}</div>
        ${c.professions?.length ? `<div><b>Professions:</b> ${c.professions.map((p) => `<span class="chip">${esc(p)}</span>`).join("")} <span class="muted">since ${clock(c.professed)}</span></div>` : ""}
        <div><b>Carrying:</b> ${esc(bag(c.inventory))}; ${c.coins} coins</div>
        <div><b>Skills</b> <span class="muted">${skillTotal(c)}/${SKILL_CAP}</span><b>:</b> ${skills}</div>
        ${mine.length ? `<h3 style="margin-top:12px">Minions · ${mine.length}${upkeepText(mine)}</h3><ul class="plain">${troopLines(mine, false).join("")}</ul>` : ""}
        ${fold(`Goals · ${c.mind.goals.length}`, `<ul class="plain">${goals}</ul>`, true)}
        ${fold("Plan", `<div class="plan">${esc(c.mind.plan || "—")}</div>`, true)}
      </div>
      <div>
        ${fold("What they did", `<ul class="plain changes">${done || "<li class='muted'>nothing yet</li>"}</ul>`, true)}
        ${fold(`Thoughts & decisions · ${c.thoughts.length}`, thoughts || "<div class='muted'>none yet</div>", false)}
      </div>
      <div>
        ${fold(`Relations · ${relCount}`, `<ul class="plain">${rel || "<li class='muted'>none yet</li>"}</ul>${unknown.length ? `<div class="muted">No view yet of: ${unknown.join(", ")}</div>` : ""}`, false)}
        ${c.mind.story ? fold("Their story", `<p>${esc(c.mind.story)}</p>`, false) : ""}
        ${fold(`Memories · ${c.mind.memories.length}`, `<ul class="plain">${mems || "<li class='muted'>none yet</li>"}</ul>`, false)}
        ${fold(`Lessons · ${c.mind.lessons.length}`, `<ul class="plain">${c.mind.lessons.map((l) => `<li>${esc(l)}</li>`).join("") || "<li class='muted'>none yet</li>"}</ul>`, false)}
        ${fold(`Believes · ${c.mind.knowledge.length}`, `<ul class="plain">${c.mind.knowledge.map((l) => `<li>${esc(l)}</li>`).join("") || "<li class='muted'>—</li>"}</ul>`, false)}
      </div>
    </div>`;
  keepFolds(el);
}

// ---------- chronicle ----------
function drawChronicle() {
  const kindSel = $("#f-kind"), whoSel = $("#f-who");
  const kinds = [...new Set(events.map((e) => e.kind))].sort();
  if (kindSel.options.length !== kinds.length + 1) {
    const v = kindSel.value;
    kindSel.innerHTML = `<option value="">All events</option>` + kinds.map((k) => `<option>${k}</option>`).join("");
    kindSel.value = v;
  }
  const people = Object.values(state.characters).filter((c) => c.alive);
  if (whoSel.options.length !== people.length + 1) {
    const v = whoSel.value;
    whoSel.innerHTML = `<option value="">Everyone</option>` + people.map((c) => `<option value="${c.id}">${esc(c.name)}</option>`).join("");
    whoSel.value = v;
  }
  const kind = kindSel.value, who = whoSel.value, talk = $("#f-talk").checked;
  const shown = events.filter((e) =>
    (!kind || e.kind === kind) && (!who || (e.actors || []).includes(who)) && (talk || e.kind !== "say") &&
    (kind || !["night", "dawn", "work"].includes(e.kind)));
  // Group the lines of one conversation (same tick, same pair) into a dialogue.
  const blocks = [];
  for (const e of shown) {
    const last = blocks[blocks.length - 1];
    const pair = e.kind === "say" ? [...e.actors].sort().join("|") : null;
    if (pair && last?.pair === pair && last.tick === e.tick) last.lines.push(e);
    else blocks.push({ pair, tick: e.tick, lines: [e] });
  }
  let html = "", day = -1;
  for (const b of blocks.reverse()) {
    const d = Math.floor(b.tick / 24) + 1;
    if (d !== day) { html += `<div class="day">Day ${d}</div>`; day = d; }
    if (b.pair && b.lines.length > 1) {
      const names = b.pair.split("|").map((id) => state.characters[id]?.name || id).join(" & ");
      html += `<div class="dialogue"><div class="dh">${clock(b.tick)} · 💬 ${esc(names)}</div>` +
        b.lines.map((e) => {
          const m = e.text.match(/^(.*?) to (.*?): "(.*)"$/s);
          return m ? `<div class="line"><b>${esc(m[1])}:</b> ${esc(m[3])}</div>` : `<div class="line">${esc(e.text)}</div>`;
        }).join("") + `</div>`;
    } else {
      html += `<ol style="list-style:none;margin:0;padding:0">${b.lines.map(eventRow).join("")}</ol>`;
    }
  }
  $("#chronicle").innerHTML = html || "<div class='muted'>No events.</div>";
}
["#f-kind", "#f-who", "#f-talk"].forEach((s) => $(s).addEventListener("change", drawChronicle));

// ---------- settlements ----------
// What minions take each dawn, " · 3 bread a day".
function upkeepText(minions) {
  const sum = {};
  for (const m of minions) for (const [k, v] of Object.entries(state.creature_kinds?.[m.kind]?.upkeep || {})) sum[k] = (sum[k] || 0) + v;
  return Object.keys(sum).length ? ` · ${bag(sum)} a day` : "";
}

// Minions, one line per place and order: "Old Barrow · hold: 5 oathsworn, 2 sellsword (Raivo Marko)".
function troopLines(minions, owners) {
  const groups = {};
  for (const m of minions) {
    const key = `${state.places[m.place]?.name || m.place} · ${m.order.order}`;
    const g = (groups[key] ||= { kinds: {}, owners: new Set() });
    g.kinds[m.kind] = (g.kinds[m.kind] || 0) + 1;
    if (state.characters[m.owner]?.alive) g.owners.add(state.characters[m.owner].name);
  }
  return Object.entries(groups).map(([key, g]) => `<li><b>${esc(key)}:</b> ${Object.entries(g.kinds).map(([k, n]) => `${n} ${esc(k)}`).join(", ")}${owners && g.owners.size ? ` <span class="muted">(${[...g.owners].map(esc).join(", ")})</span>` : ""}</li>`);
}

// Folds keep their open or closed state when a refresh redraws them (they all snapped shut
// while one read); a person's thoughts and decisions start open.
const folds = {};
const foldKey = (box, d, i) => `${box.id}:${i}:${d.querySelector("summary").textContent.split(" · ")[0]}`;
function keepFolds(box) {
  box.querySelectorAll("details.fold").forEach((d, i) => {
    const k = foldKey(box, d, i);
    if (k in folds) d.open = folds[k];
    d.addEventListener("toggle", () => (folds[k] = d.open));
  });
}

function drawRealms() {
  $("#realms").innerHTML = Object.entries(state.factions).map(([fid, f]) => {
    const members = Object.values(state.characters).filter((c) => c.faction === fid && c.alive).sort((a, b) => b.leader - a.leader || a.name.localeCompare(b.name));
    const home = state.places[f.home];
    const minions = state.creatures.filter((m) => m.faction === fid);
    const troops = troopLines(minions, true);
    // The biggest stores first.
    const stock = Object.entries(f.stockpile).sort((a, b) => b[1] - a[1]);
    const stockN = stock.reduce((s, [, n]) => s + n, 0);
    const sites = Object.values(state.places).flatMap((p) => p.sites.filter((s) => s.faction === fid).map((s) => ({ ...s, at: p.name })));
    // One fold per place, its plots in the summary: a long town listed every building in one line.
    const blds = Object.values(state.places).map((p) => {
      const own = p.buildings.filter((b) => b.faction === fid);
      if (!own.length) return "";
      const kinds = {};
      for (const b of own) (kinds[b.kind] ||= []).push(b.level || 1);
      const list = Object.entries(kinds).map(([k, lv]) => `${esc(k.replace(/_/g, " "))}${lv.length > 1 ? ` ×${lv.length}` : ""}${Math.max(...lv) > 1 ? ` <span class="muted">(${lv.length > 1 ? "up to " : ""}lvl ${Math.max(...lv)})</span>` : ""}`);
      const plots = p.plots_total ? ` · place plots ${p.plots_used}/${p.plots_total}${p.plots_used >= p.plots_total ? " full" : ""}` : "";
      // Who owns what privately, and what wants mending.
      const held = own.filter((b) => b.owner).map((b) => `${esc(b.kind.replace(/_/g, " "))} (${esc(state.characters[b.owner]?.name || b.owner)}${b.fee ? `, ${b.fee}c a use` : ""}${b.price ? `, for sale ${b.price}c` : ""})`);
      const worn = own.filter((b) => (b.condition ?? 100) < 50).length;
      const more = (held.length ? `<div><b>Owned:</b> ${held.join(", ")}</div>` : "") + (worn ? `<div class="muted">${worn} worn, working at half until repaired</div>` : "");
      return `<details class="fold"><summary>${esc(p.name)} · ${own.length} building${own.length > 1 ? "s" : ""}${plots}</summary><div>${list.join(", ")}</div>${more}</details>`;
    }).join("");
    return `<div class="realm" style="border-top-color:${factionColor[fid]}">
      <h2>${sig(fid)}${esc(f.name)}</h2>
      <div class="muted">${esc(f.governance)} · home ${esc(home?.name)} · ${esc(f.governance_note)}</div>
      <div class="members">${members.map((c) => `<span class="member" data-person="${esc(c.id)}">${portrait(c.id, "portrait tiny")}${esc(c.name)}${c.leader ? " 👑" : ""}</span>`).join("") || "<span class='muted'>nobody left</span>"}</div>
      ${f.laws?.length ? `<h3>Laws</h3><ol class="laws">${f.laws.map((l) => `<li>${esc(l.text)} <span class="muted">since ${clock(l.since)}</span></li>`).join("")}</ol>` : ""}
      <details class="fold"><summary>Stockpile · ${stockN.toLocaleString("en")} goods · treasury ${f.treasury} coins</summary>
        <div>${stock.map(([k, n]) => `<span class="chip">${n.toLocaleString("en")} ${esc(k.replace(/_/g, " "))}</span>`).join("") || "<span class='muted'>empty</span>"}</div></details>
      <h3>Buildings</h3>${blds || "<div class='muted'>none</div>"}
      ${lives?.peoples?.[fid]?.length ? `<details class="fold"><summary>History · ${lives.peoples[fid].length}</summary><ul class="plain changes">${marksList(lives.peoples[fid])}</ul></details>` : ""}
      ${sites.map((s) => `<div class="site">🚧 ${esc(s.kind)} at ${esc(s.at)} <span class="muted">${Math.round(s.work_done)}/${s.work_needed} work</span><div class="bar"><i style="width:${(100 * s.work_done) / s.work_needed}%;background:var(--gold)"></i></div></div>`).join("")}
      ${troops.length ? `<h3>Minions · ${minions.length}${upkeepText(minions)}</h3><ul class="plain">${troops.join("")}</ul>` : ""}
      ${home?.notices?.length ? `<h3 style="margin-top:10px">Notice board</h3>` + home.notices.slice().reverse().map((n) => `<div class="notice">${esc(n.text)}<div style="font-size:11px;opacity:.7">— ${esc(state.characters[n.by]?.name)}, ${clock(n.tick)}</div></div>`).join("") : ""}
    </div>`;
  }).join("");
  document.querySelectorAll("#realms .member").forEach((el) => el.addEventListener("click", () => openPerson(el.dataset.person)));
  keepFolds($("#realms"));
}

// ---------- reports and Logos ----------
// One group's chapters only, if the reader picked one (kept in this browser).
let chapters = [];
function drawStories() {
  $("#valley-history").innerHTML = lives?.valley?.length ? `<details class="fold" open><summary>The valley so far · ${lives.valley.length}</summary><ul class="plain changes">${marksList(lives.valley)}</ul></details>` : "";
  keepFolds($("#valley-history"));
  const g = $("#f-group").value;
  try { localStorage.setItem("hollowmark-group", g); } catch {}
  $("#stories").innerHTML = chapters.filter((x) => !g || x.fid === g).map((x) => {
    const [title, ...rest] = x.text.split("\n");
    return `<h3>${esc(title.replace(/^#\s*/, ""))}</h3><div class="muted">${esc(state?.factions?.[x.fid]?.name || x.fid)}, session ${reportNum(x)}</div>${rest.join("\n").split(/\n\s*\n/).filter((p) => p.trim()).map((p) => `<p>${esc(p.trim())}</p>`).join("")}`;
  }).join("") || "<div class='muted'>No chapters yet. They appear after a session in which a player's group took part.</div>";
}
$("#f-group").addEventListener("change", drawStories);
// Session numbers sort as numbers: session-10 after session-9.
const reportNum = (x) => +(x.name.match(/(\d+)\.md$/)?.[1] || 0);
async function loadReports() {
  try {
    const r = (await fetch(API.reports, { cache: "no-store" }).then((x) => x.json())).sort((a, b) => reportNum(b) - reportNum(a));
    const show = (list) => list.map((x) => `<h3>${esc(x.name)}</h3><pre>${esc(x.text)}</pre>`).join("");
    $("#reports").innerHTML = show(r.filter((x) => !/^(logos|chronicle)-/.test(x.name))) || "<div class='muted'>No reports yet.</div>";
    // Chapters are named chronicle-<faction>-<session>.md and start with "# title".
    chapters = r.filter((x) => x.name.startsWith("chronicle-")).map((x) => ({ ...x, fid: x.name.replace(/^chronicle-/, "").replace(/-\d+\.md$/, "") }));
    const sel = $("#f-group"), groups = [...new Set(chapters.map((x) => x.fid))];
    const pick = sel.value || (() => { try { return localStorage.getItem("hollowmark-group") || ""; } catch { return ""; } })();
    sel.innerHTML = `<option value="">All groups</option>` + groups.map((f) => `<option value="${esc(f)}">${esc(state?.factions?.[f]?.name || f)}</option>`).join("");
    sel.value = groups.includes(pick) ? pick : "";
    drawStories();
    // A short line per change: what went live (the commit, without its "since" story and
    // parentheses), or the first sentence of what it did.
    const logos = r.filter((x) => x.name.startsWith("logos-"));
    const proposalsOf = (x) => x.text.match(/^\*\*Proposals:\*\*([\s\S]*?)(?=^\*\*|$(?![\s\S]))/m)?.[1].trim() || "";
    logosSaid = Object.fromEntries(logos.map((x) => [reportNum(x), proposalsOf(x)]).filter(([, t]) => t && !/^none/i.test(t))
      .map(([n, t]) => [n, t.split(/\n(?=- )/).map((b) => b.replace(/^- /, "").trim())]));
    const wake = { Fix: "🔧", Craft: "⚒️", World: "🌍" };
    $("#logos-changes").innerHTML = logos.map((x) => {
      const did = x.text.match(/^\*\*Did:\*\*\s*(.*)$/m)?.[1] || "";
      const live = x.text.match(/^\*\*Live:\*\*\s*(?:[0-9a-f]{7,}\s+)?(?:Logos:\s*)?(.+)$/m)?.[1];
      if (!live && /^nothing/i.test(did)) return "";
      let what = (live || did.replace(/^\w+ wake[^.:]*[.:]\s*/, "").split(/\.\s/)[0]).split(/,? since /)[0];
      const full = what;
      what = what.replace(/\s*\([^)]*\)/g, "");
      if (what.length > 90) what = what.slice(0, what.lastIndexOf(" ", 87)).replace(/[,;:]$/, "") + "…";
      // A change taken from a player's proposal says whose, by the first word of the group named
      // nearest before "taken".
      const prop = proposalsOf(x);
      const before = prop.match(/^[\s\S]*?(?=\btaken\b)/i)?.[0];
      const by = before != null && (Object.values(state?.factions || {}).map((f) => f.name.replace(/^The\s+/, "").split(" ")[0])
        .sort((a, b) => before.lastIndexOf(b) - before.lastIndexOf(a)).find((w) => before.includes(w)) || "A player");
      logosChange[reportNum(x)] = what;
      const icon = by ? "📨" : wake[did.match(/^(\w+) wake/)?.[1]] || "⚙️";
      return what ? `<li title="${esc(full)}"><span class="muted">${reportNum(x)}</span> ${icon} ${by ? `<b>${esc(by)}:</b> ` : ""}${esc(what)}</li>` : "";
    }).filter(Boolean).slice(0, 15).join("") || "<li class='muted'>No changes yet.</li>";
    drawIdeas();
    $("#logos").innerHTML = show(logos.map((x) => ({ name: "", text: x.text }))) ||
      "<div class='muted'>Logos has not looked at the valley yet. It wakes when a session ends.</div>";
  } catch { $("#reports").textContent = $("#logos").textContent = "Could not load reports."; }
}

function drawIdeas() {
  // Every proposal (lives.json, with the session after which Logos read it) and the newest from
  // the log. Each line Logos wrote of proposals, in that session or the next three, goes to the
  // one it shares the most words with; one matched by none gets all of its session's lines.
  const seen = lives?.tick ?? -1;
  const props = [...(lives?.proposals || []), ...events.filter((e) => e.kind === "proposal" && !e.place && e.tick > seen)].map((p) => ({ ...p, notes: [] }));
  const words = (t) => new Set(t.toLowerCase().match(/[a-z]{5,}/g) || []);
  for (const [n, lines] of Object.entries(logosSaid)) for (const line of lines) {
    const w = words(line);
    const best = props.filter((p) => p.session != null && p.session <= n && n <= p.session + 3)
      .map((p) => ({ p, k: [...words(p.text.split(" propose: ")[1] || p.text)].filter((x) => w.has(x)).length }))
      .sort((a, b) => b.k - a.k || b.p.session - a.p.session)[0];
    if (best?.k) best.p.notes.push([n, line]);
  }
  for (const p of props) if (!p.notes.length) p.notes = (logosSaid[p.session] || []).map((line) => [p.session, line]);
  $("#proposals").innerHTML = props.reverse().map((p) => {
    const [who, what] = p.text.includes(" propose: ") ? p.text.split(" propose: ") : ["", p.text];
    const short = what.length > 240 ? what.slice(0, what.lastIndexOf(" ", 237)) + "…" : what;
    const notes = p.session == null ? "waiting for Logos" : p.notes.length ? p.notes.map(([n, line]) => `${n}: ${esc(logosChange[n] ? line.replace(/\s*\(above\)|\s+as above/, ` (${logosChange[n]})`) : line)}`).join("<br>") : `read after session ${p.session}; Logos left no word on it`;
    return `<li title="${esc(what)}"><span class="muted">${clock(p.tick)}</span> ${who ? `<b>${esc(who)}:</b> ` : ""}${esc(short)}<div class="muted">↳ ${notes}</div></li>`;
  }).join("") || "<li class='muted'>No proposals yet. Players propose under Players.</li>";
  const ideas = events.filter((e) => e.kind === "invent").slice(-40).reverse();
  $("#ideas").innerHTML = ideas.map((e) => `<li><span class="muted">${clock(e.tick)}</span> ${esc(e.text)}</li>`).join("") || "<li class='muted'>No ideas yet.</li>";
}

// Open a tab from the URL hash (#people, #chronicle, ...).
window.addEventListener("load", () => {
  const t = location.hash.slice(1);
  document.querySelector(`#tabs button[data-tab="${t}"]`)?.click();
});
document.querySelectorAll("#tabs button").forEach((b) => b.addEventListener("click", () => history.replaceState(null, "", `#${b.dataset.tab}`)));

// ---------- join (public mirror only) ----------
if (BASE) $("#join-button").hidden = false;

function charBlock(i) {
  return `<fieldset class="char"><legend>Character ${i + 1}</legend>
    <label>Name <input name="c-name" required maxlength="60"></label>
    <label>Species <select name="c-species"><option>human</option><option>undead</option></select></label>
    <label>Who they are <textarea name="c-persona" required maxlength="500" rows="3" placeholder="Personality, past, manner of speech..."></textarea></label>
    <label>What they want <textarea name="c-goal" required maxlength="300" rows="2" placeholder="Their first big goal in the valley"></textarea></label>
    <label>Their secret (optional) <textarea name="c-secret" maxlength="300" rows="2" placeholder="What they hide from everyone: whom they deceive, what they would steal"></textarea></label>
    <label class="inline"><input type="checkbox" name="c-paint" checked> Paint a portrait from who they are</label>
    <label>...or upload your own picture <input type="file" name="c-photo" accept="image/*"></label>
  </fieldset>`;
}
function addChar() {
  const n = $("#join-chars").children.length;
  if (n < 3) $("#join-chars").insertAdjacentHTML("beforeend", charBlock(n));
  $("#join-add").hidden = n + 1 >= 3;
}
addChar();
$("#join-add").addEventListener("click", addChar);

// Fill homes and factions from the world once it has loaded.
function fillJoin() {
  if (!state) return setTimeout(fillJoin, 1000);
  const home = $("#join-form select[name=home]");
  if (!home.options[0]?.value) {
    home.innerHTML = known().map(([id, p]) => `<option value="${esc(id)}">${esc(p.name)}</option>`).join("") +
      `<option value="new">✦ A new region of our own</option>`;
    home.addEventListener("change", () => ($("#join-region").hidden = home.value !== "new"));
  }
  const join = $("#join-form select[name=join]");
  if (join.options.length === 1) {
    join.innerHTML += Object.entries(state.factions).map(([id, f]) => `<option value="${esc(id)}">Join ${sig(id)}${esc(f.name)}</option>`).join("");
    // A disabled fieldset is neither shown nor required.
    join.addEventListener("change", () => ($("#join-new").disabled = $("#join-new").hidden = !!join.value));
  }
  $("#join-hostile").innerHTML = Object.entries(state.factions).map(([id, f]) => `<label class="inline"><input type="checkbox" value="${esc(id)}"> ${esc(f.name)}</label>`).join("");
}
fillJoin();

$("#join-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  const all = (n) => [...f.querySelectorAll(`[name=${n}]`)].map((x) => x.value);
  const names = all("c-name"), species = all("c-species"), personas = all("c-persona"), goals = all("c-goal"), secrets = all("c-secret");
  const paint = [...f.querySelectorAll("[name=c-paint]")].map((x) => x.checked);
  const photos = await Promise.all([...f.querySelectorAll("[name=c-photo]")].map((x) => x.files[0] && shrink(x.files[0]).catch(() => null)));
  const join = f.elements.join.value;
  const group = {
    ...(join ? { name: state.factions[join].name, join } : {
      name: f.elements.name.value, home: f.elements.home.value, governance: f.elements.governance.value,
      ...(f.elements.home.value === "new" ? { region: f.elements.region.value } : {}),
      hostile: [...$("#join-hostile").querySelectorAll("input:checked")].map((x) => x.value),
      sigil: f.elements.sigil.value.trim() || undefined,
    }),
    characters: names.map((n, i) => ({ name: n, species: species[i], persona: personas[i], seed_goal: goals[i], secret: secrets[i], portrait: photos[i] || (paint[i] ? "auto" : undefined) })),
  };
  $("#join-result").textContent = "Sending...";
  try {
    const r = await fetch(API.groups, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, group }) });
    const v = await r.json();
    $("#join-result").textContent = r.ok ? "Received. Your group joins at the start of the next session." : `Not sent: ${v.error}`;
    if (r.ok) openCode(myCode);
  } catch {
    $("#join-result").textContent = "Could not reach the mailbox.";
  }
});

// ---------- your code: your group, its characters, whispers and proposals ----------
let myCode = "";

// A picture as a small square JPEG, cut from its middle, before it is sent.
async function shrink(file) {
  const img = await createImageBitmap(file);
  const side = Math.min(img.width, img.height), out = 384;
  const cv = document.createElement("canvas");
  cv.width = cv.height = out;
  cv.getContext("2d").drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, out, out);
  return cv.toDataURL("image/jpeg", 0.85);
}

async function openCode(code) {
  if (!state) return setTimeout(() => openCode(code), 1000);
  myCode = code.trim().toLowerCase();
  try { localStorage.setItem("hollowmark-code", myCode); } catch {}
  $("#check-result").textContent = "Looking...";
  let v;
  try {
    v = await fetch(`${API.groups}/${encodeURIComponent(myCode)}`).then((r) => r.json());
  } catch {
    $("#check-result").textContent = "Could not reach the mailbox.";
    return;
  }
  $("#check-result").textContent = {
    none: "No group sent with this code yet. Bring one in below.",
    pending: `${v.group?.name} is waiting for the next session. You can still change it and send it again below.`,
    building: `Logos is shaping the region of ${v.group?.name}; the group arrives once it stands, usually after the next session.`,
    accepted: `${v.group?.name} is in the valley.`,
    rejected: `${v.group?.name} was not taken in: ${v.reason}. Fix it and send again below.`,
  }[v.status] || v.error || "Unknown code.";
  const ids = v.status === "accepted" ? v.ids || [] : [];
  $("#mine").hidden = !ids.length;
  $("#join-form").hidden = !["none", "pending", "rejected"].includes(v.status);
  drawAdd(v, ids);
  // The dead hear no whispers.
  $("#whisper-form select[name=to]").innerHTML = ids.filter((id) => state?.characters[id]?.alive !== false).map((id) => `<option value="${esc(id)}">${esc(state?.characters[id]?.name || id)}</option>`).join("");
  drawMine(ids);
  drawMyVoices();
}

// The code's own whispers and proposals; one is heard once the world, playing, has taken it in.
async function drawMyVoices() {
  let list = [];
  try {
    list = await fetch(`${BASE}api/messages/${encodeURIComponent(myCode)}`).then((r) => r.json());
  } catch {}
  const seen = state?.mailbox_seen || 0;
  // Whispers to a character who has since died leave the list.
  const gone = (m) => m.kind === "whisper" && state?.characters[m.target]?.alive === false;
  $("#my-voices").innerHTML = (Array.isArray(list) ? list : []).filter((m) => !gone(m)).map((m) => {
    const who = m.kind === "proposal" ? "to Logos" : `${m.kind === "resurrect" ? "asked back" : "to"} ${esc(state?.characters[m.target]?.name || m.target)}`;
    const status = m.id > seen ? "on its way: it reaches the valley while the world plays" : m.kind === "whisper" ? "heard" : m.kind === "resurrect" ? "heard" : "read by Logos after the session";
    const c = m.kind === "whisper" && m.id <= seen && state?.characters[m.target];
    const w = whisperFor(c, m.text);
    if (m.kind === "resurrect") return `<li>🕯️ <b>${who}</b> <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${status}</div></li>`;
    return `<li>${m.kind === "whisper" ? "🤫" : "📨"} <b>${who}:</b> “${esc(m.text)}” <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${status}${w?.done ? `, done ${clock(w.done)}` : w === c?.whisper ? ", carried" : ""}</div>${w ? `<div class="came">${cameOf(c, w, 3)}</div>` : ""}</li>`;
  }).join("") || "<li class='muted'>Nothing sent yet.</li>";
}

// A code keeps up to six living characters in at most two peoples it founded; a dead one frees its place.
const MAX_CHARS = 6;
const MAX_PEOPLES = 2;
function drawAdd(v, ids) {
  const living = ids.filter((id) => state?.characters[id]?.alive).length;
  const waiting = (v.additions || []).filter((a) => a.status === "pending");
  const room = MAX_CHARS - living - waiting.length;
  const told = (v.additions || []).map((a) => `${esc(a.name)}: ${a.status === "pending" ? "arrives at the start of the next session" : a.status === "accepted" ? "in the valley" : `not taken in (${esc(a.reason)})`}`);
  $("#add-form").hidden = v.status !== "accepted";
  $("#add-room").innerHTML = `${living} of your ${MAX_CHARS} places are taken by the living${waiting.length ? `, ${waiting.length} waiting to arrive` : ""}.${told.length ? "<br>" + told.join("<br>") : ""}`;
  $("#add-char").innerHTML = room > 0 ? charBlock(0).replace("Character 1", "New character") : "";
  // Their own people first; any other faction in the valley may take them in too.
  const own = state?.characters[ids[0]]?.faction;
  $("#add-join").hidden = room <= 0;
  $("#add-form select[name=add-join]").innerHTML = Object.entries(state?.factions || {}).sort(([a], [b]) => (b === own) - (a === own))
    .map(([id, f]) => `<option value="${id === own ? "" : esc(id)}">${id === own ? `Your people: ${sig(id)}${esc(f.name)}` : `Join ${sig(id)}${esc(f.name)}`}</option>`).join("") +
    ((v.founded || 1) < MAX_PEOPLES ? `<option value="__found">✦ Found a second people of your own</option>` : "");
  $("#add-form select[name=f-home]").innerHTML = known().map(([id, p]) => `<option value="${esc(id)}">${esc(p.name)}</option>`).join("");
  $("#add-hostile").innerHTML = Object.entries(state?.factions || {}).map(([id, f]) => `<label class="inline"><input type="checkbox" value="${esc(id)}"> ${esc(f.name)}</label>`).join("");
  $("#add-form button[type=submit]").hidden = room <= 0;
}

// A disabled fieldset is neither shown nor required.
$("#add-form select[name=add-join]").addEventListener("change", (ev) => ($("#add-found").disabled = $("#add-found").hidden = ev.target.value !== "__found"));

$("#add-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  const val = (n) => f.querySelector(`[name=${n}]`).value;
  const file = f.querySelector("[name=c-photo]").files[0];
  const photo = file && (await shrink(file).catch(() => null));
  const character = { name: val("c-name"), species: val("c-species"), persona: val("c-persona"), seed_goal: val("c-goal"), secret: val("c-secret"), portrait: photo || (f.querySelector("[name=c-paint]").checked ? "auto" : undefined) };
  $("#add-result").textContent = "Sending...";
  try {
    const pick = f.querySelector("[name=add-join]").value;
    const found = pick === "__found" ? { name: val("f-name"), home: val("f-home"), governance: val("f-governance"), sigil: val("f-sigil").trim() || undefined, hostile: [...$("#add-hostile").querySelectorAll("input:checked")].map((x) => x.value) } : undefined;
    const join = found ? undefined : pick;
    const r = await fetch(`${BASE}api/characters`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, character, join, found }) });
    const v = await r.json();
    $("#add-result").textContent = r.ok ? "Received. They arrive at their faction's home at the start of the next session." : `Not sent: ${v.error}`;
    if (r.ok) openCode(myCode);
  } catch {
    $("#add-result").textContent = "Could not reach the mailbox.";
  }
});

// A slain character's spirit waits to be raised: an undead one at home, a player's at the altar for 15 days, then rises anyway.
function riseOf(c) {
  if (!c || c.alive || !c.spirit) return "";
  const own = Object.entries(state.spirit_cost?.[c.species] || {}).map(([k, n]) => `${n} ${k.replace(/_/g, " ")}`).join(", ");
  if (own) return `<div class="muted rise-line">🕯️ Their spirit waits at ${esc(state.places[state.factions[c.faction]?.home]?.name || "their home")}: one of their people there can call them back for ${esc(own)}.</div>`;
  const until = Math.floor((c.died + 20 * 24) / 24) + 1;
  return `<div class="muted rise-line">🕯️ Their spirit waits at ${esc(state.places[state.altar]?.name || "the altar")} until Day ${until} ends: ${c.offered || 0} of ${state.resurrect_cost?.coins || 0} coins lie on the altar. Anyone there may add theirs; when it is full they rise there, and after Day ${until} they rise anyway, their people's treasury paying what it can.</div>`;
}

function drawMine(ids) {
  // A death in the last week stands above the cards, so it is not missed among them.
  const fresh = ids.map((id) => state?.characters[id]).filter((c) => c && !c.alive && c.died && state.tick - c.died < 7 * 24);
  $("#mine-deaths").innerHTML = fresh.map((c) => `<div>☠️ <b>${esc(c.name)}</b> ${deathOf(c)}</div>`).join("");
  $("#mine-deaths").hidden = !fresh.length;
  $("#mine-chars").innerHTML = ids.map((id) => {
    const c = state?.characters[id];
    return `<div class="mine-char${c && !c.alive ? " dead" : ""}" data-id="${esc(id)}">
      ${portrait(id, "portrait big") || `<div class="portrait big empty">?</div>`}
      <div><h4>${esc(c?.name || id)}${c && !c.alive ? " ☠️" : ""}</h4>
        ${!c ? "" : c.alive ? `<div class="muted">${esc(`${c.activity?.label || (c.asleep ? "asleep" : "idle")} at ${state.places[c.place]?.name}`)}</div>` : `<div class="died">☠️ ${deathOf(c)}</div>`}
        ${riseOf(c)}
        <label class="button">Upload a picture<input type="file" accept="image/*" hidden></label>
        <button type="button" class="paint">Paint from who they are</button>
        <div class="muted result"></div></div>
    </div>`;
  }).join("");
  $("#mine-chars").querySelectorAll(".mine-char").forEach((el) => {
    const send = async (body, wait) => {
      el.querySelector(".result").textContent = wait;
      try {
        const r = await fetch(`${BASE}api/portraits`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, to: el.dataset.id, ...body }) });
        const v = await r.json();
        if (!r.ok) return (el.querySelector(".result").textContent = `Not changed: ${v.error}`);
        portraits[el.dataset.id] = v.updated;
        drawMine(ids);
      } catch {
        el.querySelector(".result").textContent = "Could not reach the mailbox.";
      }
    };
    el.querySelector("input[type=file]").addEventListener("change", async (ev) => {
      const file = ev.target.files[0];
      if (file) send({ image: await shrink(file) }, "Sending...");
    });
    el.querySelector(".paint").addEventListener("click", () => send({}, "Painting... (a few seconds)"));
  });
}

$("#code-form").addEventListener("submit", (ev) => {
  ev.preventDefault();
  openCode(ev.target.elements.code.value);
});
try {
  const saved = localStorage.getItem("hollowmark-code");
  if (saved && BASE) {
    $("#code-form").elements.code.value = saved;
    openCode(saved);
  }
} catch {}

async function sendMessage(body, out) {
  $(out).textContent = "Sending...";
  try {
    const r = await fetch(`${BASE}api/messages`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, ...body }) });
    const v = await r.json();
    $(out).textContent = r.ok ? "Sent. It reaches the valley within a minute while the world plays." : `Not sent: ${v.error}`;
    if (r.ok) drawMyVoices();
    return r.ok;
  } catch {
    $(out).textContent = "Could not reach the mailbox.";
  }
}

$("#whisper-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  if (await sendMessage({ kind: "whisper", to: f.elements.to.value, text: f.elements.text.value }, "#whisper-result")) f.elements.text.value = "";
});

$("#propose-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  if (await sendMessage({ kind: "proposal", text: f.elements.text.value }, "#propose-result")) f.elements.text.value = "";
});

setupZoom();
$("#feed-more").addEventListener("click", () => { feedCount += 60; drawFeed(); });
$("#chronicle-more").addEventListener("click", loadOlder);
