// Hollowmark viewer: polls the world state and event log, draws a map,
// people, a chronicle and settlements. No build step.

const BASE = window.HOLLOWMARK_API || "";
const API = { state: `${BASE}api/state`, lean: `${BASE}api/lean`, events: `${BASE}api/log`, reports: `${BASE}api/reports`, lives: `${BASE}api/lives`, groups: `${BASE}api/groups` };
const FACTION_COLORS = ["#d9a441", "#9b7fd6", "#5b9bd5", "#d1345b", "#3fb0a0", "#d27fb0"];
// A people that came later has its own colour, so those before it keep theirs (the Wyrm, Nov 3 2026).
const FIXED_COLORS = { old_wyrm: "#8f3a3a" };
const PLACE_ICONS = { village: "🏘️", fields: "🌾", forest: "🌲", quarry: "⛏️", lake: "🌊", crossroads: "✦", barrow: "⚱️", necropolis: "💀", coast: "⚓", wilds: "🌫️", abbey: "⛪", crater: "☄️", altar: "🕯️", deepwood: "🌳", mine: "⚒️", ruin: "🏚️", warcamp: "⛺",
  grove: "🌳", weir: "🐟", strongroom: "🔐", strand: "🐚", reef: "🪸", pasture: "🐑", mint: "🪙", grave: "✝️", ford: "💧", burn: "🔥", bog: "🐸", battlefield: "⚔️", archive: "📜", pipe: "💎", cave: "🕳️", marsh: "🐸", hill: "⛰️", tower: "🗼", shrine: "🕯️", camp: "⛺", port: "⚓" };
// A kind Logos coins later takes the sign of a kind its name holds (queensbarrow: a barrow), else a plain mark.
const placeIcon = (kind) => PLACE_ICONS[kind] || Object.entries(PLACE_ICONS).find(([k]) => kind.includes(k))?.[1] || "◆";
const EVENT_ICONS = {
  say: "💬", flaw: "⛓", virtue: "✦", spell: "🔮", drink: "🍺", arrive: "👣", depart: "🚶", gathered: "🧺", crafted: "🔨", build_start: "📐", work: "🪚", built: "🏛️",
  trade: "🤝", offer: "📜", decline: "✋", give: "🎁", notice: "📌", raid: "⚔️", combat: "🗡️", beasts: "🐺", death: "☠️", wed: "💍",
  raised: "🦴", command: "📯", invent: "💡", idea_built: "✅", failed: "✗", debt_paid: "🪙", debt_broken: "💔", deposit: "📦",
  withdraw: "📤", council: "🏛️", night: "🌙", dawn: "🌅", logos_wake: "⚙️", world_rest: "💤", logos: "⚙️", explore: "🧭", discovered: "🗺️", whisper: "🤫", proposal: "📨", order: "🧾", deliver: "📦", world_event: "⚡", leave: "🧳", arrival: "🎒", caravan: "🐫", market: "🪙", stall: "🏪", fever: "🤒", tend: "🌿", steal: "🫳", perform: "🎭", investigate: "🔎", raze: "🔥", feast: "🍖", defect: "🏳️", rite: "🕯️", poison: "🧪",
};

// Event kinds that are a person's own deeds, for their "What they did" list.
const DEEDS = new Set(["perform", "investigate", "gathered", "crafted", "built", "build_start", "work", "arrive", "give", "deposit", "withdraw", "trade", "market", "stall", "notice", "invent", "command", "combat", "raid", "steal", "theft", "tend", "raised", "explore", "discovered", "demolished", "debt_paid", "debt_coin", "debt_broken"]);

let state = null;
let events = [];
// Every life counted from the whole archive after each session (reports/lives.json), fetched every few minutes.
let lives = null, livesAt = 0;
// What Logos said of proposals, by session: the lines under "**Proposals:**" in logos-N.md.
let logosSaid = {}, logosChange = {};
let eventTotal = 0;
// The log is long: a visit loads the latest events and older ones only when asked.
const RECENT = 3000, OLDER = 4000;
let eventStart = -1;
let selectedPerson = null;
// Character id -> when their portrait last changed (public mirror only).
let portraits = {};
const factionColor = {};
// A people's sign beside their names: "🗝️ ".
const sig = (fid) => (state?.factions?.[fid]?.sigil ? esc(state.factions[fid].sigil) + " " : "");

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
// A long text cut short at a word: its "…" opens the whole in a popup (the user, Nov 15 2026: players
// could not read the cut lines, and a title shows only on hover, never on a phone). fmt makes the shown part.
const clip = (text, n, fmt = esc) => {
  text = String(text ?? "");
  if (text.length <= n) return fmt(text);
  let cut = text.lastIndexOf(" ", n - 2);
  if (cut < n / 2) cut = n - 2;
  return fmt(text.slice(0, cut).replace(/[,;:]$/, "")) + `<button class="more" data-full="${esc(text)}" title="Read it all">…</button>`;
};
const clock = (t) => `Day ${Math.floor(t / 24) + 1} ${String(t % 24).padStart(2, "0")}:00`;
// How one died, said plainly: a player saw only "dead" under Brother Malachias.
// The engine names the cause, or the killer: "died of Rufus Slyshread" read oddly.
const deathOf = (c) => {
  const by = Object.values(state?.characters || {}).find((o) => c.died_of?.startsWith(o.name + " at "));
  return `${by ? "killed by" : "died of"} ${by ? linkText(c.died_of) : esc(c.died_of || "unknown causes")}${c.died ? ` · ${clock(c.died)}` : ""}`;
};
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
// The map stays on screen and the game is played from it (the user, Nov 10 2026): every other tab opens as
// a window over it, shut by its own button, its × or Esc.
const activeTab = () => document.querySelector(".tab.open")?.id || "tab-map";
document.querySelectorAll(".tab:not(#tab-map)").forEach((t) => t.insertAdjacentHTML("afterbegin", `<button class="win-close" title="Back to the map (Esc)" onclick="document.querySelector('#tabs button[data-tab=map]').click()">×</button>`));
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && document.querySelector(".tab.open") && !e.target.matches("input, textarea, select")) document.querySelector('#tabs button[data-tab="map"]').click(); });
document.querySelectorAll("#tabs button").forEach((b) =>
  b.addEventListener("click", (e) => {
    const sec = document.querySelector(`#tab-${b.dataset.tab}`), open = b.dataset.tab !== "map" && !(e.isTrusted && sec.classList.contains("open"));
    document.querySelectorAll("#tabs button").forEach((x) => x.classList.toggle("active", open ? x === b : x.dataset.tab === "map"));
    document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("open", open && t === sec));
    if (open && b.dataset.tab === "logos") loadReports();
    render();
    if (wantWhole()) wholeNow();
  }),
);

// ---------- data ----------
// Fog of war: the mirror sends the valley as the code's peoples know it (a visitor what everyone knows).
// The code goes with every read of the world; a stranger's card comes with only what is known, so
// what it lacks is filled empty here, and one out of sight has no place.
const coded = (u) => (myCode ? `${u}${u.includes("?") ? "&" : "?"}code=${encodeURIComponent(myCode)}${viewAs ? `&as=${encodeURIComponent(viewAs)}` : ""}` : u);
function fogFill(s) {
  if (!s) return s;
  for (const c of Object.values(s.characters || {})) {
    // Only their own people's needs are known: a stranger is veiled.
    c.veiled = c.hunger === undefined;
    for (const k of ["skills", "inventory", "profession_skills", "mind"]) c[k] ||= {};
    for (const k of ["thoughts", "whispers", "professions"]) c[k] ||= [];
    c.mind.relations ||= {};
    c.fighting ||= { gear: [] };
  }
  for (const f of Object.values(s.factions || {})) {
    f.stockpile ||= {};
    f.truces ||= {};
    for (const k of ["laws", "aims", "proposals", "allies", "hostile"]) f[k] ||= [];
  }
  for (const p of Object.values(s.places || {})) for (const k of ["buildings", "resources", "sites", "notices", "rumors"]) p[k] ||= [];
  return s;
}
// Where a stranger is, as far as one's people know.
const veiledWhere = (c) => (!c.alive ? deathOf(c) : state.places[c.place] ? `at ${esc(state.places[c.place].name)} · ${esc(c.asleep ? "asleep" : c.activity?.label || "idle")}` : "out of your people's sight");
const veiledNote = `<div class="muted">Only what your people know of them: go and see, or ask.</div>`;
// The map polls the lean state (no thoughts or minds past the last few); a person's page,
// the Players tab and the map card's pages of a mind take the whole.
let leanServed = true;
const wantWhole = () => ["tab-people", "tab-join"].includes(activeTab()) || stage.card?.away || (stage.card?.person && (["people", "mind", "deeds", "whispers"].includes(stage.cardTab) || state.characters[stage.card.person]?.veiled));
async function fetchState() {
  if (BASE && leanServed && !wantWhole()) {
    const r = await fetch(coded(API.lean), { cache: "no-cache" });
    if (r.ok) return fogFill(await r.json());
    if (r.status === 404) leanServed = false;
  }
  stage.whole = true;
  return fetch(coded(API.state), { cache: "no-cache" }).then((r) => r.json()).then(fogFill);
}
// Opening something that wants the whole state fetches it at once, not at the next poll.
async function wholeNow() {
  if (!BASE || !leanServed || stage.whole === state) return;
  const s = await fetch(coded(API.state), { cache: "no-cache" }).then((r) => r.json()).then(fogFill).catch(() => null);
  if (s) { state = s; stage.whole = s; render(); }
}

// The lean state and the new log lines in one request (the worker counts each), once the log's
// start is known; a worker from before /api/now answers 404 and the two are asked apart.
let nowServed = true;
// When the mirror was last pushed, and when we last heard it: a page that fetches the whole state
// does not ask /api/now, and its old pushedAt once showed "World stopped" on a running world.
let pushedAt = 0, pushedHeard = 0;
async function fetchNow() {
  if (!BASE || !leanServed || !nowServed || eventStart < 0 || wantWhole()) return null;
  const r = await fetch(coded(`${BASE}api/now?since=${eventTotal}`), { cache: "no-store" });
  if (r.status === 404) nowServed = false;
  const v = r.ok ? await r.json() : null;
  if (v?.at) [pushedAt, pushedHeard] = [v.at, Date.now()];
  return v?.state ? { s: fogFill(v.state), e: v.log } : null;
}
async function poll() {
  try {
    const now = await fetchNow().catch(() => null);
    const s = now ? now.s : await fetchState();
    if (!s) throw new Error("no world published yet");
    if (eventStart < 0) {
      // Asking past the end tells where the log ends.
      const top = (await fetch(coded(`${API.events}?since=999999999`), { cache: "no-store" }).then((r) => r.json())).total;
      eventStart = eventTotal = Math.max(0, top - RECENT);
    }
    const e = now ? now.e : await fetch(coded(`${API.events}?since=${eventTotal}`), { cache: "no-store" }).then((r) => r.json());
    // The mirror now shows another, shorter world: start over.
    if (e.total < eventTotal) {
      events = [];
      eventTotal = 0;
      eventStart = -1;
      return poll();
    }
    // A lean reply that comes back after a person's page fetched the whole does not replace it.
    if (stage.whole === true) state = stage.whole = s;
    else if (!(wantWhole() && state && state === stage.whole)) state = s;
    if (Date.now() - livesAt > 300000) {
      livesAt = Date.now();
      if (BASE) portraits = await fetch(`${BASE}api/portraits`).then((r) => r.json()).catch(() => portraits);
      lives = await fetch(coded(API.lives), { cache: "no-store" }).then((r) => r.json()).catch(() => lives);
    }
    // A static export ignores ?since= and always sends everything from 0.
    if (e.from === 0) { events = e.events; eventStart = 0; }
    else events.push(...e.events);
    eventTotal = e.total;
    // Logos works between sessions; its wake line stays last until it is done, a rest line until play goes on.
    const last = events[events.length - 1]?.kind;
    $("#logos-light").hidden = last !== "logos_wake";
    $("#rest-light").hidden = last !== "world_rest";
    // No push for an hour (a session pushes every tick): the loop has stopped. Logos may work up to
    // 2 h and a rest lasts until the fault is mended, so their lights hold longer before giving way.
    const quiet = last === "logos_wake" ? 3 * 3600 : last === "world_rest" ? 24 * 3600 : 3600;
    const stopped = pushedAt && Date.now() - pushedHeard < 60000 && Date.now() / 1000 - pushedAt > quiet;
    $("#stop-light").hidden = !stopped;
    if (stopped) {
      $("#logos-light").hidden = $("#rest-light").hidden = true;
      $("#stop-light").textContent = `⏸ World stopped since ${new Date(pushedAt * 1000).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" })}`;
    }
    Object.keys(state.factions).filter((f) => !FIXED_COLORS[f]).forEach((f, i) => (factionColor[f] = FACTION_COLORS[i % FACTION_COLORS.length]));
    Object.assign(factionColor, FIXED_COLORS);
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
    // The page ends where the lines held begin: counted in raw lines, a fogged page kept the ~1,000 after them twice.
    const e = await fetch(coded(`${API.events}?since=${from}&until=${eventStart}`), { cache: "no-store" }).then((r) => r.json());
    events = e.events.concat(events);
    eventStart = e.from;
  } finally {
    loadingOlder = false;
  }
  render();
}

// The public mirror refreshes every 15 s at most, so it is asked as often, in one request, and not
// at all from a hidden tab: every open tab asked three times in 15 s, hidden or not, near 17,000 of
// the worker's 100,000 requests a day (Oct 29 2026). Coming back to the tab asks at once.
// The next poll waits for this one, so a slow reply cannot add events twice.
let pollTimer, polling = false;
async function loop() {
  if (polling) return;
  clearTimeout(pollTimer);
  polling = true;
  try { if (document.visibilityState !== "hidden" || !state) await poll(); } finally { polling = false; }
  pollTimer = setTimeout(loop, BASE ? 15000 : 4000);
}
document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && BASE && loop());
// After every script has run: the first poll asks stage.js's state, loaded after this file,
// and threw, so the valley first showed 15 s late.
addEventListener("DOMContentLoaded", loop);

function render() {
  if (!state) return;
  $("#world-name").textContent = state.name;
  $("#clock").textContent = `${calendar(state.tick)} · ${clock(state.tick)}`;
  const active = activeTab();
  stageSync();
  if (active === "tab-people") drawPeople();
  if (active === "tab-chronicle") drawChronicle();
  if (active === "tab-realms") drawRealms();
  if (active === "tab-faith") drawFaith();
  if (active === "tab-logos") drawIdeas();
  if (active === "tab-wiki" && !$("#wiki").innerHTML) drawWiki();
}

// ---------- places ----------
// The places the code's peoples know (fog of war); the join form offers only open ones.
const known = () => Object.entries(state.places);
const openPlaces = () => Object.entries(state.places).filter(([, p]) => !p.hidden);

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

// The dead's buildings are drawn in their own grey stone (stage-art.js); their land in their colour.
const deadPeople = (fid) => !!lookOf(fid).dead;

function eventRow(e) {
  const who = (e.actors || []).map((a) => state.characters[a]?.name).filter(Boolean);
  return `<li class="ev ${e.kind}"><span class="t">${clock(e.tick)}</span><span class="i">${EVENT_ICONS[e.kind] || "·"}</span><span class="x">${linkText(e.text)}${fightLink(e)}</span></li>`;
}

// ---------- people ----------
function needBars(c) {
  const bar = (label, v, col, invert) => `<span>${label}</span><div class="bar"><i style="width:${invert ? 100 - v : v}%;background:${col}"></i></div>`;
  return `<div class="bars">${bar("health", c.health, "#7fae5b")}${state.species_needs[c.species] ? bar("fed", c.hunger, "#d9a441", true) + bar("water", c.thirst, "#5b9bd5", true) : ""}${bar("rested", Math.min(100, (c.tired || 0) / 0.72), "#9b7fd1", true)}</div>`;
}

const portrait = (id, cls) => portraits[id] ? `<img class="${cls}" alt="" src="${BASE}api/portraits/${encodeURIComponent(id)}?v=${portraits[id]}">` : "";

// How far they trust their whispers: up 2 for each carried through, down 1 for each let go.
const heedText = (c) => c.heed ? ` · trusts the voice ${c.heed > 0 ? "+" : ""}${c.heed}` : "";
// The same, as a line at the head of the card's Whispers tab, with what it does to them (-5 to 10).
const heedLine = (c) => `<div class="whisper-now">🤫 Trusts the voice <b>${c.heed > 0 ? "+" : ""}${c.heed || 0}</b> <span class="muted">· ${
  (c.heed || 0) >= 6 ? "follows it readily" : (c.heed || 0) >= 2 ? "it has led them well before" : (c.heed || 0) < 0 ? "weighs it before heeding" : "neither trusts nor doubts it yet"}</span></div>`;

// A question one of one's own put to their voice and waits on (sim::ask_voice), and what it is about.
const asking = (c) => c.alive && c.asked && !c.asked.answered;
const ASK_KINDS = { voice: "about you, the voice", stir: "how to answer a blow to their people", choice: "a crossroads before them", open: "what they want of you", mark: "a faded skill of their trade" };
// How long ago in real time a question was asked: a game day is about 10 minutes.
const askAge = (tick) => { const m = Math.round((state.tick - tick) / 24 * 10); return m < 90 ? `about ${Math.max(m, 1)} min ago` : m < 2880 ? `about ${Math.round(m / 60)} h ago` : `about ${Math.round(m / 1440)} days ago`; };
// Who asks their player, and how often (Character::may_ask): by night, by day or both, every so many days.
const ASKING = [["", "by night, every couple of days"], ["night:150", "by night, about once a day"], ["night:40", "by night, a few times a day"], ["night:6", "by night, about hourly"], ["day:40", "by day, a few times a day"], ["day:6", "by day, about hourly"], ["both:1", "night and day, as often as they will"], ["off", "never"]];
const askingLine = (c) => !(BASE && c.alive && myIds.includes(c.id)) ? "" : `<div class="whisper-now">❓ <b>Asks you</b> <select onchange="sendMessage({ kind: 'asking', to: '${esc(c.id)}', text: this.value || 'night:300' }, '#card-asking-out')">${
  ASKING.map(([k, t]) => `<option value="${k}" ${(c.asking || "") === k ? "selected" : ""}>${t}</option>`).join("")}</select> <button title="They ask you something at their next thought, by night or day, in place of any question left open" onclick="sendMessage({ kind: 'asking', to: '${esc(c.id)}', text: 'now' }, '#card-asking-out')">${c.called ? "🔔 asked for" : "🔔 Ask me"}</button> <span class="muted">the night asks from all they have lived; the day of what is before them now. One left unanswered lets asking sleep till you are back</span> <span id="card-asking-out" class="muted"></span></div>`;

// A whisper stays with them until another comes.
const hearing = (c) => c.alive && c.whisper;

// A person's whispers, newest first; each keeps what came of it (older ones only what thoughts still hold).
const heardBy = (c) => [...(c.queued || []).slice().reverse(), c.whisper, ...(c.whispers || []).slice().reverse()].filter(Boolean);
const inLine = (c, w) => (c?.queued || []).includes(w);
// Paths set down, newest first: walked, let go (and why) or replaced.
const pathsOf = (c) => (c.paths || []).slice().reverse().map((p) => `<div class="whisper-block"><div>🧭 <b>“${esc(p.text)}”</b> <span class="muted">${clock(p.tick)}</span> <span class="chip">${p.how === "done" ? "walked" : esc(p.how)} ${clock(p.done)}</span></div>${p.answer ? `<div>💬 “${esc(p.answer)}”</div>` : ""}</div>`).join("");
// What failed lately while the whisper is carried: the step it lacks is often the next whisper.
const failedOf = (w) => (w.did || []).filter((t) => t.failed).slice(-1).map((t) => `<div class="fail">⚠ ${clock(t.tick)} ${esc(shortDeed(t.action))}: ${esc(t.failed)}</div>`).join("");
const shortDeed = (a) => { const t = a.split(/ [({]/)[0]; return t.length > 60 ? t.slice(0, 57) + "…" : t; };
const whisperFor = (c, text) => c && heardBy(c).find((w) => w.text.slice(0, 60) === text.slice(0, 60));

// What came of a whisper: their own word on it that night, and the day's decisions after it.
function cameOf(c, w, n) {
  const did = (w.did?.length ? w.did : c.thoughts.filter((t) => t.tick >= w.tick && t.tick < w.tick + 24)).slice(0, n)
    .map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick)} · ${esc(t.action)}${t.failed ? ` · failed: ${esc(t.failed)}` : ""}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}</div>`).join("");
  const answer = (w.answer ? `<div class="answer">💬 ${esc(c.name)}: “${esc(w.answer)}”</div>` : "") + (w.step && !w.done ? `<div class="muted">Next step: ${esc(w.step)}</div>` : "");
  const waiting = state.tick - w.tick < 24 ? "<div class='muted'>their word on it comes tonight</div>" : "<div class='muted'>what they did next is no longer kept</div>";
  return answer + did || waiting;
}

// How a whisper was set down; "replaced" when a newer one pushed it out unfinished.
const setDown = (w) => ({ mine: "made their own", "let go": "let go", replaced: "pushed out by a newer one", idle: "set down: it kept them idle" })[w.how] || "done";

function whispersOf(c) {
  return heardBy(c).map((w) => {
    const how = setDown(w);
    const now = w.done ? ` <span class="chip">${how} ${clock(w.done)}</span>` : w === c.whisper ? ` <span class="chip">carried</span>` : inLine(c, w) ? ` <span class="chip">waiting in line</span>` : "";
    const asked = w.asked ? `<div class="muted">❓ They asked: “${esc(w.asked)}”</div>` : "";
    return `<div class="whisper-block">${asked}<div>${w.asked ? "🗣" : "🤫"} <b>“${esc(w.text)}”</b> <span class="muted">${clock(w.tick)}</span>${now}</div>${cameOf(c, w, 6)}</div>`;
  }).join("");
}

// ---------- lives ----------
// A life's deeds, most telling first; a deed never done is left out.
const DEED_NAMES = [
  ["made", "🔨", "made"], ["gathered", "🧺", "gathered"], ["built", "🏛️", "buildings and levels raised"], ["trades", "🤝", "trades"],
  ["delivered", "📦", "orders delivered"], ["gifts", "🎁", "gifts"], ["feasts", "🍖", "feasts laid"], ["performed", "🎭", "performances"],
  ["fights", "🗡️", "fights"], ["slain", "🐺", "foes slain"], ["beaten", "🩸", "people struck down"], ["raids", "⚔️", "raids"], ["razed", "🔥", "buildings burned"],
  ["stole", "🫳", "thefts unseen"], ["caught", "🚨", "times caught stealing"], ["poisoned", "🧪", "poisonings"], ["solved", "🔎", "thefts solved"],
  ["raised", "🦴", "minions raised or hired"], ["rites", "🕯️", "rites"], ["found", "🗺️", "ways found"], ["invented", "💡", "ideas"], ["debts_broken", "💔", "debts broken"],
  ["deaths", "☠️", "deaths"],
];
const num = (x) => x.toLocaleString("en");
const marksList = (marks) => [...marks].reverse().map((m) => {
  return `<li><span class="muted">Day ${Math.floor(m.tick / 24) + 1}</span> ${EVENT_ICONS[m.kind] || "•"} ${clip(m.text, 160)}</li>`;
}).join("");
const titleOf = (c) => lives?.people?.[c.id]?.title || "";
// Their ideas Logos built into the world, newest first. Each opens the card of what Logos made of it;
// an older idea, before Logos listed that, links the things it names: item names of two words or
// five letters, and recipe ids ("to hide books" is no animal hide).
const madeRef = (id) => wiki.items?.[id] ? iref(id) : wiki.buildings?.[id] ? bref(id) : wiki.creatures?.[id] ? cref(id) : wiki.recipes?.[id] ? rref(id) : esc(id.replace(/_/g, " "));
let ideaNames;
function ideaText(text) {
  if (!ideaNames) {
    const m = {};
    for (const [id, d] of Object.entries(wiki.items || {})) if (d.name && (d.name.includes(" ") || d.name.length >= 5)) m[d.name] = ["item", id];
    for (const [id, r] of Object.entries(wiki.recipes || {})) if (id.includes("_") && (r.creature || r.outputs)) m[id] ??= r.creature ? ["creature", r.creature] : ["item", Object.keys(r.outputs).find((k) => !r.inputs?.[k]) || Object.keys(r.outputs)[0]];
    const keys = Object.keys(m).sort((a, b) => b.length - a.length).map((k) => k.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    ideaNames = [m, new RegExp(`\\b(${keys.join("|")})s?\\b`, "g")];
  }
  const [m, re] = ideaNames;
  let out = "", at = 0;
  for (const x of text.matchAll(re)) { out += esc(text.slice(at, x.index)) + ref(...m[x[1]], esc(x[0].replace(/_/g, " "))); at = x.index + x[0].length; }
  return out + esc(text.slice(at));
}
const ideasOf = (c) => `<ul class="plain changes">${[...(lives?.people?.[c.id]?.ideas || [])].reverse().map((m) => `<li><span class="muted">Day ${Math.floor(m.tick / 24) + 1}</span> ✅ ${
  !wiki ? esc(m.text) : m.made?.length ? `${esc(m.text)}: ${m.made.map(madeRef).join(", ")}` : ideaText(m.text)}</li>`).join("")}</ul>`;
function lifeOf(c, ideas = true) {
  const l = lives?.people?.[c.id];
  if (!l) return "";
  const from = Math.floor(l.first / 24) + 1, to = Math.floor((c.alive ? state.tick : c.died || l.last) / 24) + 1;
  const goods = (list) => list.length ? ` <span class="muted">(${list.map(([k, x]) => `${esc(k)} ${num(x)}`).join(" · ")})</span>` : "";
  const deeds = DEED_NAMES.filter(([k]) => l.deeds[k]).map(([k, icon, name]) =>
    `<span class="chip">${icon} ${num(l.deeds[k])} ${name}${k === "made" ? goods(l.made) : k === "gathered" ? goods(l.gathered) : ""}</span>`).join("");
  return `<div class="life"><h3>Life <span class="muted">· Day ${from}–${to}${c.alive ? "" : " ☠️"}, ${to - from + 1} days</span></h3>
    <div>${deeds || "<span class='muted'>nothing done yet</span>"}</div>
    ${ideas && l.ideas?.length ? `<details class="fold"><summary>💡 Ideas made real · ${l.ideas.length}</summary>${ideasOf(c)}</details>` : ""}
    ${l.marks.length ? `<details class="fold" open><summary>Milestones · ${l.marks.length}</summary><ul class="plain changes">${marksList(l.marks)}</ul></details>` : ""}</div>`;
}

function drawPeople() {
  // Players' peoples (mostly player-made) first, then the valley's own; in each, players' characters first.
  const all = Object.values(state.characters), lean = {};
  for (const c of all) lean[c.faction] = (lean[c.faction] || 0) + (c.player ? 1 : -1);
  const list = all.sort((a, b) => (lean[b.faction] > 0) - (lean[a.faction] > 0) || a.faction.localeCompare(b.faction)
    || b.player - a.player || a.name.localeCompare(b.name));
  const card = (c) => {
    if (c.veiled) return `<div class="card" data-person="${c.id}" style="border-top-color:${factionColor[c.faction]}">
      ${portrait(c.id, "portrait")}<h4>${sig(c.faction)}${esc(c.name)} ${c.alive ? "" : "☠️"}</h4>
      ${titleOf(c) ? `<div class="epithet">${esc(titleOf(c))}</div>` : ""}
      ${c.professions?.length ? `<div class="meta">⚒ ${c.professions.map(esc).join(" · ")}</div>` : ""}
      <div class="meta">${esc(state.factions[c.faction]?.name || "")}</div><div class="doing">${veiledWhere(c)}</div></div>`;
    const last = c.thoughts[c.thoughts.length - 1];
    return `<div class="card" data-person="${c.id}" style="border-top-color:${factionColor[c.faction]}">
      ${portrait(c.id, "portrait")}<h4>${sig(c.faction)}${esc(c.name)} ${c.alive ? "" : "☠️"}</h4>
      ${titleOf(c) ? `<div class="epithet">${esc(titleOf(c))}</div>` : ""}
      ${c.professions?.length ? `<div class="meta">⚒ ${c.professions.map(esc).join(" · ")}</div>` : ""}
      <div class="meta">${esc(state.factions[c.faction]?.name || "")} · ${c.alive ? esc(state.places[c.place]?.name) : deathOf(c)}</div>
      ${faithTag(c)}
      ${c.alive ? needBars(c) : ""}
      <div class="muted" style="font-size:12px">skills ${skillTotal(c)}/${SKILL_CAP}</div>
      <div class="doing">${esc(c.alive ? c.activity?.label || (c.asleep ? "asleep" : "idle") : "dead")}</div>
      ${last?.why ? `<div class="why">“${esc(last.why)}”</div>` : ""}
      ${c.alive && c.path ? `<div class="whisper path">🧭 ${clip(c.path.text, 70)}</div>` : ""}
      ${hearing(c) || c.whisper?.answer && state.tick - c.whisper.tick < 48 ? `<div class="whisper">🤫 ${clip(c.whisper.text, 70)}${c.whisper.answer ? `<div class="answer">💬 “${esc(c.whisper.answer)}”</div>` : `<div class="muted">acted on by day; answered when they next sleep</div>`}</div>` : ""}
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

// A person's page in parts, which the map's card shows too.
const skillChips = (c) => Object.entries(c.skills).filter(([, x]) => level(x) > 0).sort(([, a], [, b]) => b - a).map(([k, x]) => `<span class="chip">${SKILL_ICONS[k] || "·"} ${esc(k)} ${level(x)}</span>`).join("") || "<span class='muted'>none</span>";
function relationLines(c) {
  // Their own people first (with the sigil), the dead last, marked; a week after a death the engine drops them.
  const rank = (k) => (state.characters[k]?.alive === false ? 2 : state.characters[k]?.faction === c.faction ? 0 : 1);
  return Object.entries(c.mind.relations).sort(([a], [b]) => rank(a) - rank(b))
    .map(([k, r]) => `<li${state.characters[k]?.alive === false ? ' class="muted"' : ""}><b>${state.characters[k] ? sig(state.characters[k].faction) + pref(k) : esc(k)}</b>${state.characters[k]?.alive === false ? " ☠️" : ""} — ${esc(r.feeling)} (trust ${r.trust}) <span class="muted">${esc(r.note)}</span></li>`).join("");
}
// What one's people know of someone (all who know them, in the god's view): each one's view of
// them, where they last saw them, and what they know or remember of them, the strongest feelings first.
function knownOf(c) {
  const first = c.name.split(" ")[0];
  const names = (t) => t.includes(c.name) || (first.length > 3 && t.includes(first));
  const rows = Object.values(state.characters).filter((o) => o.id !== c.id && !o.veiled && o.mind).map((o) => {
    const r = o.mind.relations?.[c.id], s = o.sighted?.[c.id];
    const said = [...(o.mind.knowledge || []), ...(o.mind.memories || []).map((m) => m.text)].filter((t) => typeof t === "string" && names(t)).slice(-3);
    return { o, r, s, said };
  }).filter(({ r, s, said }) => r || s || said.length);
  rows.sort((a, b) => Math.abs(b.r?.trust || 0) - Math.abs(a.r?.trust || 0) || (b.s?.tick || 0) - (a.s?.tick || 0));
  return rows.map(({ o, r, s, said }) => `<li${o.alive ? "" : ' class="muted"'}><b>${sig(o.faction)}${pref(o.id)}</b>${o.alive ? "" : " ☠️"}${r ? ` — ${esc(r.feeling)} (trust ${r.trust})${r.note ? ` <span class="muted">${esc(r.note)}</span>` : ""}` : ""}
    ${s ? `<div class="muted">saw them last at ${esc(state.places[s.place]?.name || s.place)}, ${clock(s.tick)}${s.purse ? `, carrying ${num(s.purse)} coins` : ""}</div>` : ""}
    ${said.map((t) => `<div class="muted">“${esc(t)}”</div>`).join("")}</li>`).join("");
}
const knownBlock = (c, title) => { const k = knownOf(c); return `<h3>${title}</h3>${k ? `<ul class="plain">${k}</ul>` : "<div class='muted'>No one has a word of them yet.</div>"}`; };
const goalLines = (c) => c.mind.goals.map((g) => `<li>${esc(g.text)}${g.targets?.length ? `<div class="muted">${g.targets.map((t) => esc(t.build ? "build " + t.build : t.craft ? "craft " + t.craft : "have " + bag(t.have))).join(" · ")}</div>` : ""}</li>`).join("");
const thoughtLines = (c, n = Infinity) => c.thoughts.slice(-n).reverse().map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick)} · ${esc(t.action)}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}${t.failed ? `<div class="muted">✗ ${esc(t.failed)}</div>` : ""}</div>`).join("");
// Memories are written at night, so the day they belong to says more than the hour.
const memoryLines = (c) => [...c.mind.memories].reverse().map((m) => `<li><span class="muted">Day ${Math.floor(m.tick / 24) + 1}</span> ${esc(m.text)}</li>`).join("");
// What they did, a short line each, the same deed in a row counted once.
function deedLines(c, n) {
  const deeds = [];
  for (const e of events) {
    if (e.actors?.[0] !== c.id || !DEEDS.has(e.kind)) continue;
    const text = (e.text.startsWith(c.name + " ") ? e.text.slice(c.name.length + 1) : e.text).replace(/\.$/, "");
    const last = deeds[deeds.length - 1];
    if (last?.text === text) last.n++;
    else deeds.push({ tick: e.tick, kind: e.kind, text, n: 1, e });
  }
  return deeds.slice(-n).reverse().map((d) => {
    return `<li><span class="muted">${clock(d.tick)}</span> ${EVENT_ICONS[d.kind] || "•"} ${clip(d.text, 90, linkText)}${fightLink(d.e)}${d.n > 1 ? ` <span class="muted">×${d.n}</span>` : ""}</li>`;
  }).join("");
}

// Whom they are wed to, when their people know it (a secret marriage only once found out).
const wedLine = (c) => c.spouse ? `<div class="wed">💍 wed to ${pref(c.spouse, esc(state.characters[c.spouse]?.name || c.spouse))}${c.wed_secret ? " <span class=\"muted\">(in secret)</span>" : ""}</div>` : "";
// A virtue and a flaw the engine holds them to, how they hold them now, and what they do.
const flawLine = (c) => wedLine(c) + (c.virtue_now ? `<div class="virtue">✦ ${esc(c.virtue_now)}${c.virtue_does ? `<span class="does"> – ${esc(c.virtue_does)}</span>` : ""}</div>` : "")
  + (c.flaw_now ? `<div class="flaw">⛓ ${esc(c.flaw_now)}${c.flaw_does ? `<span class="does"> – ${esc(c.flaw_does)}</span>` : ""}</div>` : "");

// Where one of yours stands among other peoples: what their spying learns there, and what you see at that home.
const standingLine = (c) => c.standing?.length ? `<div class="standing" title="Trust 0-100 with each other people: known at 10 (their store's comings and goings), trusted at 30 (their aims, plans and orders), inner circle at 60 (their secret pacts). Gifts, trade, delivered orders and time among them unmasked build it; caught spying or stealing unmasked loses it. One of them bribed into their pay makes them inner circle there for 14 days.">🤝 Among other peoples: ${c.standing.map((s) => `${sig(s.people)}${esc(state.factions[s.people]?.name || s.people)} <b>${esc(s.as === "one of their inner circle" ? "inner circle" : s.as.replace(/^a /, ""))}</b> <span class="muted">${Math.round(s.trust)}${s.via ? `, ${esc(s.via)} in their pay` : ""}</span>`).join(" · ")}</div>` : "";

function drawPerson() {
  const c = state.characters[selectedPerson];
  if (!c) return;
  // Their ideas link to the wiki's cards: the map loads it, the page alone did not.
  if (!wiki) (stage.loading ||= loadWiki()).then(drawPerson);
  const el = $("#person");
  el.hidden = false;
  if (c.veiled) {
    el.innerHTML = `<button class="close" onclick="document.getElementById('person').hidden=true">×</button>
      ${portrait(c.id, "portrait big")}<h2 style="color:${factionColor[c.faction]}">${sig(c.faction)}${esc(c.name)}${titleOf(c) ? `<span class="epithet">, ${esc(titleOf(c))}</span>` : ""}</h2>
      <div class="muted">${esc(state.factions[c.faction]?.name)} · ${esc(c.species)} · ${veiledWhere(c)}${c.leader ? " · leader" : ""}</div>
      <p>${esc(c.persona)}</p>${knownBlock(c, "What your people know of them")}${veiledNote}`;
    return;
  }
  const skills = skillChips(c), rel = relationLines(c), goals = goalLines(c), thoughts = thoughtLines(c), mems = memoryLines(c), done = deedLines(c, 15);
  // The living they have formed no view of yet are named too, so the list holds everyone.
  const unknown = Object.values(state.characters).filter((o) => o.alive && o.id !== c.id && !c.mind.relations[o.id]).map((o) => sig(o.faction) + esc(o.name));
  const relCount = Object.keys(c.mind.relations).length;
  const mine = state.creatures.filter((m) => m.owner === c.id);
  el.innerHTML = `<button class="close" onclick="document.getElementById('person').hidden=true">×</button>
    ${portrait(c.id, "portrait big")}<h2 style="color:${factionColor[c.faction]}">${sig(c.faction)}${esc(c.name)}${titleOf(c) ? `<span class="epithet">, ${esc(titleOf(c))}</span>` : ""}</h2>
    <div class="muted">${esc(state.factions[c.faction]?.name)} · ${esc(c.species)} · ${c.alive ? `at ${esc(state.places[c.place]?.name)}` : `☠️ ${deathOf(c)}`} · reputation ${c.reputation}${c.leader ? " · leader" : ""}</div>
    ${flawLine(c)}${standingLine(c)}
    <p>${esc(c.persona)}</p>
    ${c.secret ? `<p><b>Secret:</b> <i>${esc(c.secret)}</i> <span class="muted">(only they know)</span></p>` : ""}
    ${lifeOf(c)}
    ${c.path ? `<p>🧭 <b>Path:</b> “${esc(c.path.text)}” <span class="muted">since ${clock(c.path.tick)}; their nights set goals toward it</span></p>` : ""}
    ${(() => { const w = whispersOf(c) + pathsOf(c); return w ? fold(`Whispers, paths and what came of them${heedText(c)}`, w, true) : ""; })()}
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
        ${fold("What others think of them", `<ul class="plain">${knownOf(c) || "<li class='muted'>no one has a word of them yet</li>"}</ul>`, false)}
        ${c.mind.story ? fold("Their story", `<p>${esc(c.mind.story)}</p>`, false) : ""}
        ${c.mind.belief?.length ? fold("🕯 What they believe", `<ul class="plain">${c.mind.belief.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>`, true) : ""}
        ${bondsHtml(c) ? fold("Oaths & schemes", bondsHtml(c), true) : ""}
        ${fold(`Memories · ${c.mind.memories.length}`, `<ul class="plain">${mems || "<li class='muted'>none yet</li>"}</ul>`, false)}
        ${fold(`Lessons · ${(c.mind.lessons || []).length}`, `<ul class="plain">${(c.mind.lessons || []).map((l) => `<li>${esc(l)}</li>`).join("") || "<li class='muted'>none yet</li>"}</ul>`, false)}
        ${fold(`Holds true · ${c.mind.knowledge.length}`, `<ul class="plain">${c.mind.knowledge.map((l) => `<li>${esc(l)}</li>`).join("") || "<li class='muted'>—</li>"}</ul>`, false)}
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
          return m ? `<div class="line"><b>${linkText(m[1])}:</b> ${esc(m[3])}</div>` : `<div class="line">${linkText(e.text)}</div>`;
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
  // Each takes its kind's keep times how many of the kind its people keep (creatures.rs upkeep).
  const kept = (m) => state.creatures.filter((x) => x.faction === m.faction && x.kind === m.kind).length || 1;
  for (const m of minions) for (const [k, v] of Object.entries(state.creature_kinds?.[m.kind]?.upkeep || {})) sum[k] = (sum[k] || 0) + v * kept(m);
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
  return Object.entries(groups).map(([key, g]) => `<li><b>${esc(key)}:</b> ${Object.entries(g.kinds).map(([k, n]) => `${n} ${cref(k)}`).join(", ")}${owners && g.owners.size ? ` <span class="muted">(${[...g.owners].map(esc).join(", ")})</span>` : ""}</li>`);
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

// War, truces and alliances, both ways; offers and calls waiting for an answer.
function relationsLine(f, fid) {
  const name = (id) => fref(id);
  const lands = Object.entries(state.places).filter(([, p]) => p.owner === fid).map(([id, p]) => plref(id) + (p.occupier ? ` (occupied by ${name(p.occupier)})` : ""));
  const held = Object.entries(state.places).filter(([, p]) => p.occupier === fid).map(([id]) => plref(id));
  const truces = Object.entries(f.truces || {}).filter(([, t]) => t > state.tick).map(([id, t]) => `${name(id)} until ${clock(t)}`);
  const offers = (f.proposals || []).filter((p) => p.motion === "accept" || p.motion === "join_war")
    .map((p) => p.motion === "accept" ? `${p.ally ? "alliance" : p.treaty ? "treaty" : "peace"} offered by ${name(p.from)}${clausesText(p.clauses)}` : `${name(p.ally)}'s call to war on ${name(p.against)}`);
  const parts = [
    `🏳 land: ${lands.join(", ") || "none"}`,
    held.length ? `🚩 occupies ${held.join(", ")}` : "",
    `⚔ at war with ${f.hostile.map(name).join(", ") || "nobody"}`,
    truces.length ? `🕊 truce with ${truces.join(", ")}` : "",
    f.allies?.length ? `🤝 allied with ${f.allies.map(name).join(", ")}` : "",
    offers.length ? `✉ waiting: ${offers.join("; ")}` : "",
    f.broken ? `💔 broke ${f.broken} treat${f.broken === 1 ? "y" : "ies"}` : "",
  ].filter(Boolean);
  return `<div class="relations">${parts.join(" · ")}</div>`;
}

// A treaty's clauses in words, from its offerer's side.
function clausesText(c) {
  if (!c) return "";
  const lands = (ps) => ps.map((p) => state.places[p]?.name || p).join(", ");
  const goods = (b) => Object.entries(b || {}).map(([k, v]) => `${v} ${esc(k.replace(/_/g, " "))}`).join(", ");
  const parts = [
    c.daily ? `${c.daily} coins a day paid` : "", c.tribute ? `${c.tribute} coins a day asked` : "", c.trade ? "free trade" : "",
    c.cede?.length ? `gives up ${lands(c.cede)}` : "", c.claim?.length ? `asks ${lands(c.claim)}` : "", c.terms ? `“${esc(c.terms)}”` : "",
    goods(c.goods) ? `hands over ${goods(c.goods)}` : "", goods(c.wants) ? `asks ${goods(c.wants)}` : "",
    c.days ? `for ${c.days} days` : "",
  ].filter(Boolean);
  return parts.length ? `: ${parts.join(", ")}` : "";
}

// The peoples one deals with: the Old Wyrm keeps a hoard as a people's store, but it is a beast, not a
// people to treat with, and stands in no list of them (the user, Nov 10 2026).
const peopleIds = () => { const beasts = new Set(Object.values(state.characters).filter((c) => c.species === "dragon").map((c) => c.faction)); return Object.keys(state.factions).filter((f) => !beasts.has(f)); };
const peopleEntries = () => peopleIds().map((f) => [f, state.factions[f]]);

// Who stands how with whom: a cell per pair (war, truce, alliance, treaty), then the treaties in force.
function diplomacyBoard() {
  const ids = peopleIds();
  const cell = (a, b) => {
    if (a === b) return `<td class="muted">·</td>`;
    const f = state.factions[a];
    const t = (state.treaties || []).find((x) => (x.a === a && x.b === b) || (x.a === b && x.b === a));
    const marks = [f.hostile.includes(b) ? "⚔" : "", (f.truces?.[b] || 0) > state.tick ? "🕊" : "", f.allies?.includes(b) ? "🤝" : "", t ? "📜" : ""].join("");
    return `<td title="${esc(f.name)} · ${esc(state.factions[b].name)}">${marks || "<span class='muted'>–</span>"}</td>`;
  };
  const table = `<table class="diplo"><tr><th></th>${ids.map((b) => `<th>${sig(b)}</th>`).join("")}</tr>${ids.map((a) => `<tr><th>${sig(a)}${esc(state.factions[a].name)}</th>${ids.map((b) => cell(a, b)).join("")}</tr>`).join("")}</table>`;
  const treaties = (state.treaties || []).map((t) => `<li>${fref(t.a)} with ${fref(t.b)}${clausesText(t.clauses)} <span class="muted">since ${clock(t.since)}${t.until ? `, until ${clock(t.until)}` : ""}</span></li>`).join("");
  return `<div class="realm diplo-board"><h2>⚖ Diplomacy</h2><div class="muted">⚔ war · 🕊 truce · 🤝 alliance · 📜 treaty. A treaty binds two peoples to its clauses (tribute, free trade, land, promises) until it runs its days or one breaks it, and every people hears who broke it.</div>${table}${treaties ? `<h3>Treaties in force</h3><ul class="plain">${treaties}</ul>` : ""}</div>`;
}

// The levers of a people the code speaks for: the same as an agent's (set_course, set_stance,
// set_levy, council_motion), so a player at the site plays as well as one with an agent (the user,
// Nov 2 2026). Players found the old panel too many fields; how to hold and trade with each people
// is now two sliders and a note, and a motion shows only what it takes.
const STANCE_STEPS = ["enemy", "rival", "neutral", "friend"];
const TRADE_STEPS = ["shun", "wary", "open", "seek"];
// The motion form of a people one speaks for (the realm's Council on the map): any motion the engine's
// propose takes, with its own fields.
function councilForm(fid, f) {
  const to = myPeoples.get(fid);
  if (!to) return "";
  const others = peopleIds().filter((x) => x !== fid);
  const home = state.places[f.home];
  const buildings = (home?.buildings || []).filter((b) => b.faction === fid && !b.owner).map((b) => `<option value="${b.id}">${esc(wiki?.buildings?.[b.kind]?.name || b.kind)} #${b.id}</option>`).join("");
  const people = Object.values(state.characters || {}).filter((c) => c.alive).map((c) => `<option value="${esc(c.id)}">${esc(c.name)}</option>`).join("");
  return `<div class="levers"><form class="motion-form" data-to="${esc(to)}">
      <select name="motion">${Object.entries(MOTION_GROUPS).map(([g, ms]) => `<optgroup label="${g}">${ms.map((m) => `<option value="${m}">${MOTIONS[m][0]}</option>`).join("")}</optgroup>`).join("")}</select>
      <div class="motion-what muted"></div>
      <div class="motion-fields">${MOTION_FIELDS.filter(([, , , , , part]) => part !== "terms").map((x) => motionField(x, { others, buildings, people })).join("")}</div>
      <details class="fold motion-terms" data-only="treaty peace ally"><summary>Terms <span class="muted">(optional: tribute, free trade, land, goods, promises, a seal, union)</span></summary>
        <div class="motion-fields">${MOTION_FIELDS.filter(([, , , , , part]) => part === "terms").map((x) => motionField(x, { others, buildings, people })).join("")}</div></details>
      <datalist id="people-${esc(fid)}">${people}</datalist>
      <button>Put to the council</button> <span class="motion-result muted"></span>
    </form></div>`;
}

// The council motions a voice may put, as the engine's propose takes them: [label, what it does].
const MOTIONS = {
  treaty: ["Offer a treaty", "In peace, bind both peoples to the terms below for its days or until one breaks it. Their council accepts or refuses; a treaty broken is heard by all and counted against the breaker's word."],
  peace: ["Offer peace", "End your war with them: both are held to a truce of 180 days. It may carry terms. Their council accepts or refuses."],
  ally: ["Offer an alliance", "An open alliance: each is called to the other's wars, and refusing breaks it; an ally's renown counts half toward your home's defense. It may carry terms. Their council answers."],
  pact: ["Offer a secret pact", "An alliance sworn in secret: no other people hears of it unless they spy or pry it out or are told, and it comes to light when your ally marches to your war. Their council answers."],
  war: ["Declare war", "Declare war on them. It breaks any treaty you have with them, which every people hears and counts against your word."],
  break: ["Break a treaty or alliance", "Break your alliance or treaty with them. A treaty broken is heard by all and counted against your word."],
  law: ["Write a law", "A law in your people's book (up to six). Begin with #N to rewrite law N. The engine keeps none of them: your people and Logos give them teeth."],
  repeal: ["Repeal a law", "Strike a law from your people's book, by its number."],
  aim: ["Set an aim", "An end your people works toward together (up to three). Begin with #N to rewrite aim N."],
  creed: ["Change the creed", "Your people's creed in its own words, up to 500 characters."],
  pay: ["Pay from the treasury", "Pay coins from your treasury to someone, or into a construction's purse (#id)."],
  guards: ["Hire guards or muster troops", "Hire sellswords to guard your home (needs an inn there), or muster troops at your barracks from the treasury and stores (militia at level 1, archers 2, men-at-arms 3, riders 4), to guard home or patrol at war. Each takes its keep each dawn, a fifth more for each other one of its kind."],
  terms: ["Set a building's terms", "Who may use one of your people's buildings (open to all, or your people only), the fee a use, and the wage an hour for repairs."],
  sell: ["Sell a building", "Sell one of your people's buildings to someone, for coins they pay into your treasury."],
  demolish: ["Pull down a building", "Pull down one of your people's buildings at home; part of what it took comes back to the store."],
  pass: ["Give a pass", "On your land none of your people may rob, poison, bind or strike the holder, nor they you, your store or homes; off it, all is as before. Give it to one outsider or a whole people. With work in it, it is a commission for any trade: a building they raise with your stores at home, or a craft they make at your stations from your store into it, the coins being their pay; the pass ends 12 hours after the work is done. To anyone posts the work to all not at war with you: whoever first takes it up holds the pass. War ends it, with 12 hours to leave."],
  revoke: ["Take back a pass", "Take back the passes held by one outsider or a whole people: they lapse 12 hours later, time to leave your land, and an unspent commission's coins come back."],
  withdraw: ["Withdraw my motion", "Take back the motion waiting in this voice's name, to put another."],
};
const MOTION_GROUPS = {
  "With another people": ["treaty", "peace", "ally", "pact", "war", "break", "pass", "revoke"],
  "Laws and aims": ["law", "repeal", "aim", "creed"],
  "Treasury and buildings": ["pay", "guards", "terms", "sell", "demolish", "withdraw"],
};
// [field, label, motions it is for, what it is, kind, part ("terms": under the treaty's terms)]
const MOTION_FIELDS = [
  ["faction", "With", "treaty peace ally pact war break", "The other people.", "people"],
  ["law", "Words", "law aim creed", "In your own words; begin with #N to rewrite number N.", "long"],
  ["repeal", "Law number", "repeal", "The number of the law to strike.", "num"],
  ["building", "Building", "terms sell demolish", "One of your people's buildings at home.", "building"],
  ["to", "To whom", "pay sell pass revoke", "A person (pick from the list), or #id of a construction to fill its purse; for a pass, a person, a people's id, or anyone (work posted to all).", "person"],
  ["coins", "Coins", "pay sell pass", "How many coins: paid out, the price, or a commission's pay.", "num"],
  ["build", "Commission", "pass", "A building kind they raise for you (keep, inn...), #id of one of yours to raise a level, or a recipe and how many (forge_tools 20); empty: a pass alone.", "text"],
  ["guards", "How many", "guards", "How many to hire or muster, 1-10.", "num"],
  ["troop", "Who", "guards", "Sellswords from an inn, or troops from your barracks, armed from your store (what it lacks the treasury buys in at twice the price).", "troop"],
  ["patrol", "Send on patrol", "guards", "At war they burn the enemy's unguarded buildings near by (each takes 4 hours to burn) and fall on its weaker folk; else they guard home.", "check"],
  ["rule", "Who may use it", "terms", "Open to all, or your people only.", "rule"],
  ["fee", "Fee a use", "terms", "Coins each use pays into your treasury.", "num"],
  ["wage", "Repair wage an hour", "terms", "Coins an hour paid to who mends it.", "num"],
  ["give", "Coins paid once", "treaty peace ally pact", "Coins your treasury pays them once, when they accept: a sweetener.", "num"],
  ["ask", "Coins asked once", "treaty peace ally pact", "Coins you ask from their treasury once, when they accept.", "num"],
  ["daily", "Paid them a day", "treaty peace ally", "Tribute: coins your treasury pays theirs each dawn while it runs. Left unpaid, the treaty breaks.", "num", "terms"],
  ["tribute", "Asked of them a day", "treaty peace ally", "Tribute they pay your treasury each dawn while it runs. If they cannot pay, the treaty breaks.", "num", "terms"],
  ["days", "Days it runs", "treaty peace ally", "How long the terms hold, up to 360; 0 or empty holds until one breaks it.", "num", "terms"],
  ["trade", "Free trade", "treaty peace ally", "Neither people's tax or toll falls on the other's people.", "check", "terms"],
  ["cede", "Places you give", "treaty peace ally", "Place ids you give up to them, with your common buildings there (never a home). Commas between.", "text", "terms"],
  ["claim", "Places you ask", "treaty peace ally", "Place ids you ask of them, with their common buildings there (never a home). Commas between.", "text", "terms"],
  ["goods", "Goods you give", "treaty peace ally", "Goods your people's store hands them at signing: item ids with counts, commas between (bread 40, coronet 1). A treasure carries its renown with it.", "text", "terms"],
  ["wants", "Goods you ask", "treaty peace ally", "Goods you ask of their store at signing, as above (iron_ingot 20).", "text", "terms"],
  ["terms_text", "Promises", "treaty peace ally", "Promises in your own words (not passage through, no raids...). The engine does not enforce them: each people keeps its word or breaks it, and the valley sees.", "text", "terms"],
  ["seal", "Sealed by", "treaty peace ally", "A third people that keeps a notary's house (the Black Library) seals it: each side pays it at signing, and a breaker forfeits more and its word counts twice.", "seal", "terms"],
  ["union", "Become one people", "treaty", "The two peoples become one, the smaller folding into the larger.", "check", "terms"],
  ["why", "Why", "treaty peace ally pact war break law repeal aim creed pay guards terms sell demolish pass revoke", "Your reason, in a sentence: your council reads it before it votes.", "text"],
];

function motionField([name, label, only, help, type], { others, buildings, people }) {
  const input = {
    check: `<input name="${name}" type="checkbox">`,
    num: `<input name="${name}" type="number" min="0">`,
    long: `<textarea name="${name}" maxlength="500" rows="2"></textarea>`,
    people: `<select name="${name}">${others.map((o) => `<option value="${esc(o)}">${esc(state.factions[o].name)}</option>`).join("")}</select>`,
    seal: `<select name="${name}"><option value="">none</option>${others.map((o) => `<option value="${esc(o)}">${esc(state.factions[o].name)}</option>`).join("")}</select>`,
    building: `<select name="${name}">${buildings || "<option value=''>none at home</option>"}</select>`,
    rule: `<select name="${name}"><option value="open">open to all</option><option value="people">our people only</option></select>`,
    troop: `<select name="${name}"><option value="">sellswords</option><option value="militia">militia</option><option value="archer">archers</option><option value="man_at_arms">men-at-arms</option><option value="rider">riders</option></select>`,
    person: `<input name="${name}" list="" data-people maxlength="80">`,
    text: `<input name="${name}" maxlength="200">`,
  }[type];
  return `<label class="field" data-only="${only}"><span>${label} <a class="hint" tabindex="0" title="${esc(help)}">ⓘ</a></span>${input}<small class="muted" hidden>${help}</small></label>`;
}

function bindLevers(root) {
  for (const form of document.querySelectorAll(`${root} .motion-form`)) {
    const list = form.querySelector("datalist");
    for (const i of form.querySelectorAll("[data-people]")) i.setAttribute("list", list.id);
    // Only the fields the chosen motion takes show (and are sent), and the motion says what it does.
    const show = () => {
      const m = form.elements.motion.value;
      for (const el of form.querySelectorAll("[data-only]")) el.hidden = !el.dataset.only.split(" ").includes(m);
      form.querySelector(".motion-what").textContent = MOTIONS[m][1];
    };
    form.elements.motion.addEventListener("change", show);
    show();
    for (const a of form.querySelectorAll(".hint")) a.addEventListener("click", (ev) => { ev.preventDefault(); const h = a.closest("label").querySelector("small"); h.hidden = !h.hidden; });
    form.addEventListener("submit", async (ev) => {
      ev.preventDefault();
      const e = form.elements, motion = e.motion.value, on = (k) => e[k] && !e[k].closest("[data-only]")?.hidden;
      const n = (k) => (on(k) && +e[k].value) || 0, text = (k) => (on(k) ? e[k].value.trim() : ""), list = (k) => text(k).split(",").map((x) => x.trim()).filter(Boolean);
      const bag = (k) => Object.fromEntries(list(k).map((x) => x.match(/^(.+?)[\s:x]+(\d+)$/)).filter(Boolean).map(([, i, c]) => [i.trim().replace(/\s+/g, "_"), +c]));
      const clauses = Object.fromEntries(Object.entries({ daily: n("daily"), tribute: n("tribute"), days: n("days"), trade: on("trade") && e.trade.checked, cede: list("cede"), claim: list("claim"), goods: bag("goods"), wants: bag("wants"), terms: text("terms_text"), seal: text("seal"), union: on("union") && e.union.checked }).filter(([, v]) => v && (typeof v !== "object" || Object.keys(v).length)));
      const coins = { guards: n("guards"), terms: n("fee"), pay: n("coins"), sell: n("coins"), pass: n("coins") }[motion] ?? n("give");
      const to = text("to"), building = +text("building") || 0;
      const m = { motion, why: text("why"), coins, ask: n("ask"), clauses };
      if (on("faction")) m.faction = e.faction.value;
      if (to) m.to = to;
      if (building) m.building = building;
      if (on("rule")) m.rule = e.rule.value;
      const build = text("build");
      if (build.startsWith("#")) m.building = +build.slice(1) || 0;
      else if (build) m.rule = build;
      if (motion === "guards") m.rule = [e.troop.value, e.patrol.checked ? "patrol" : ""].filter(Boolean).join("_");
      if (on("wage")) m.wage = n("wage");
      if (on("law")) m.law = text("law");
      if (on("repeal")) m.law = String(n("repeal"));
      if (await sendMessage({ kind: "motion", to: form.dataset.to, text: JSON.stringify(m) }, form.querySelector(".motion-result"))) { form.reset(); show(); }
    });
  }
}

// What each rate does, as the engine levies it (actions::levy and the toll on coming in).
function rateCards(f) {
  const cards = [
    ["🏛 Tax", `${f.tax ?? 0} in 100`, "Every sale at your home, from a stall, a pack or to the caravan, gives this share to your treasury, whoever sells, your own people too. Set 0-50.", "Higher fills the treasury but sends sellers to other markets. A people you hold free trade with pays none."],
    ["🚪 Toll", `${f.toll ?? 0} coins`, "Each outsider coming into your home pays this to your treasury, from what they carry, as far as it goes. Set 0-50.", "A toll pays from every visitor but keeps traders, buyers and guests away. A people you hold free trade with pays none."],
  ];
  return cards.map(([name, now, what, weigh]) => `<details class="rate-card"><summary><b>${name}</b> <span class="muted">${now}</span></summary><p>${what}</p><p class="muted">${weigh}</p></details>`).join("");
}

// A place's building plots: in use, in all, how many free.
// " · occupied by the Crimson Pact · Ashford taking it 3/10": land changing hands in war.
const occText = (p) => `${p.occupier ? ` · occupied by ${fref(p.occupier)}` : ""}${p.taking ? ` · ${fref(p.taking[0])} taking it ${p.taking[1]}/10` : ""}`;
const plotsText = (p) => p?.plots_total ? `plots ${p.plots_used}/${p.plots_total} (${p.plots_used >= p.plots_total ? "full" : `${p.plots_total - p.plots_used} free`})` : "";

// What a people's renown is made of, worth first (the engine's renown_parts).
const renownParts = (f) => f.renown_from?.length
  ? `<div>${f.renown_from.map(([what, n]) => `<span class="chip">${esc(what)} <b>${n.toLocaleString("en")}</b></span>`).join("")}</div>`
  : `<div class="muted">nothing yet</div>`;

// A character's faith by its sign (the founding people's player sets it), or nothing.
const faithTag = (c) => c.faith ? `<div class="meta" title="faith">${esc(state.faiths?.[c.faith]?.icon || "🕯")} ${esc(c.faith)}</div>` : "";

// The Faith tab (Ossi, Nov 30 2026): every faith of the valley, and for one's own people's a Civ-like tree:
// slots open from the founding people's faith buildings, their player picks beliefs and the faith's sign.
const SLOTS = [["founder", "Founder", "for the founding people"], ["follower", "Follower", "for every believer"], ["enhancer", "Enhancer", "for the faith"]];
function drawFaith() {
  if (document.activeElement?.closest?.("#faith input")) return;
  const defs = state.belief_defs || {}, opens = state.belief_slots || {};
  const faiths = Object.entries(state.faiths || {}).sort((a, b) => Object.values(b[1].believers || {}).reduce((x, y) => x + y, 0) - Object.values(a[1].believers || {}).reduce((x, y) => x + y, 0));
  const boon = { work: "work faster", sated: "hunger held off", vigour: "vigour", mend: "mending", fight: "heartened in a fight" };
  $("#faith").innerHTML = (faiths.length ? "" : `<p class="muted">No faith has been founded yet.</p>`) + faiths.map(([name, f]) => {
    const fid = f.people, mine = myPeoples.has(fid), room = state.factions[fid]?.faith_room?.[name] || {};
    const total = Object.values(f.believers || {}).reduce((x, y) => x + y, 0);
    const by = Object.entries(f.believers || {}).map(([p, n]) => `<span class="chip">${sig(p)}${esc(state.factions[p]?.name || p)} <b>${n}</b></span>`).join("");
    const held = (f.beliefs || []).map((b) => defs[b]).filter(Boolean);
    const tree = SLOTS.map(([slot, title, whom]) => {
      const chosen = (f.beliefs || []).filter((b) => defs[b]?.slot === slot);
      const free = Math.max(0, (room[slot] || 0) - chosen.length);
      const choices = Object.entries(defs).filter(([id, d]) => d.slot === slot && !(f.beliefs || []).includes(id));
      const filled = chosen.map((b) => `<div class="belief held">✦ <b>${esc(defs[b].name)}</b><div class="muted">${esc(defs[b].text)}</div></div>`).join("");
      const open = mine && free > 0 ? `<div class="belief open">${free} free: ${choices.map(([id, d]) => `<button data-belief="${esc(id)}" data-faith="${esc(name)}" title="${esc(d.text)}">${esc(d.name)}</button>`).join(" ")}</div>` : "";
      const locked = !filled && !open ? `<div class="belief muted">🔒 opens with ${esc((opens[slot] || []).join(" or ") || "a faith building")}</div>` : "";
      return `<div class="slot-col"><h4>${title} <span class="muted">${whom}</span></h4>${filled}${open}${locked}</div>`;
    }).join("");
    const icon = mine ? `<span class="faith-icon-edit"><input data-icon-for="${esc(name)}" maxlength="4" size="3" value="${esc(f.icon || "")}" placeholder="🕯"> <button data-icon="${esc(name)}">Set sign</button></span>` : "";
    return `<div class="realm faith-card"><h2>${esc(f.icon || "🕯")} ${esc(name)} ${icon}</h2>
      <div class="muted">First preached by ${esc(state.characters[f.prophet]?.name || f.prophet)} of ${sig(fid)}${esc(state.factions[fid]?.name || fid)} · ${total} believers</div>
      <p>“${esc(f.teaching)}”</p>
      <div>${by}</div>
      <div class="muted">Its sermons give: ${(f.gifts || [f.gift]).map((g) => esc(boon[g] || g)).join(", ")}${held.length ? ` · beliefs: ${held.map((d) => esc(d.name)).join(", ")}` : ""}</div>
      ${f.canon?.length ? `<details><summary>Canon</summary>${f.canon.map((l) => `<div>${esc(l)}</div>`).join("")}</details>` : ""}
      ${f.legends?.length ? `<details><summary>Legends</summary>${f.legends.map((l) => `<div>${esc(l)}</div>`).join("")}</details>` : ""}
      ${mine || held.length ? `<div class="belief-tree">${tree}</div>` : ""}
      ${mine ? `<div class="muted faith-out" id="faith-out-${esc(fid)}"></div>` : ""}</div>`;
  }).join("");
  document.querySelectorAll("#faith [data-belief]").forEach((b) => b.addEventListener("click", () => {
    const f = state.faiths[b.dataset.faith];
    if (!confirm(`Give ${b.dataset.faith} the belief ${state.belief_defs[b.dataset.belief].name}? A belief is for good.`)) return;
    sendMessage({ kind: "faith", to: myPeoples.get(f.people), text: JSON.stringify({ faith: b.dataset.faith, belief: b.dataset.belief }) }, $(`#faith-out-${f.people}`));
  }));
  document.querySelectorAll("#faith [data-icon]").forEach((b) => b.addEventListener("click", () => {
    const f = state.faiths[b.dataset.icon], v = document.querySelector(`#faith [data-icon-for="${CSS.escape(b.dataset.icon)}"]`).value.trim();
    if (v) sendMessage({ kind: "faith", to: myPeoples.get(f.people), text: JSON.stringify({ faith: b.dataset.icon, icon: v }) }, $(`#faith-out-${f.people}`));
  }));
}

function drawRealms() {
  // A refresh must not wipe a motion being written.
  if (document.activeElement?.closest?.("#realms select")) return;
  // Renown is public: the worth of each people's treasures and treasury, most famed first.
  const famed = peopleEntries().sort((a, b) => (b[1].renown || 0) - (a[1].renown || 0));
  const board = `<div class="realm renown-board"><h2>🏆 Renown</h2><div class="muted">The worth of the treasures in each people's store (each more of a kind counts half the one before), the relics its folk carry or keep, its great works, the square root of its treasury, and glory: a lich or a lord of the wild slain wins renown for every people that fought it. It stiffens their home's defense (an ally's counts half), fetches more from the caravan and lends their words weight. Click a people to see what theirs is made of.</div><ol class="laws">${famed.map(([fid, f]) => `<li><details class="fold"><summary>${sig(fid)}${esc(f.name)} <b>${(f.renown || 0).toLocaleString("en")}</b></summary>${renownParts(f)}</details></li>`).join("")}</ol></div>`;
  // One's own peoples' levers first; a keeper picks whose eyes to see through here as well.
  const keeper = isKeeper ? `<div class="realm diplo-board"><label>👁 Keeper: see the valley as <select onchange="setViewAs(this.value)"><option value="">the whole valley</option>${Object.entries(state.factions).map(([id, x]) => `<option value="${esc(id)}"${id === viewAs ? " selected" : ""}>${esc(x.name)}</option>`).join("")}</select></label> <span class="muted">${viewAs ? "its players' levers show below; the mailbox takes them only from its own players" : "pick a people to see its levers as its players do"}</span></div>` : "";
  // One's own people's levers are on the map (the realm's menu); here is every people as it is known.
  // Paths are public too (Ossi, Dec 2 2026): which way each people grows, its ranks highest first.
  const grown = famed.filter(([, f]) => f.path_ranks?.length);
  const pathBoard = grown.length ? `<div class="realm renown-board"><h2>🧭 Paths</h2><div class="muted">Where each people is heading: each kind of a path's buildings adds its level to the rank, and higher ranks open its best goods and works.</div><ol class="laws">${grown.map(([fid, f]) => `<li>${sig(fid)}${esc(f.name)} ${f.path_ranks.map(([n, r]) => `<span class="chip">${esc(n)} <b>${r}</b></span>`).join("")}</li>`).join("")}</ol></div>` : "";
  $("#realms").innerHTML = keeper + diplomacyBoard() + board + pathBoard + famed.map(([fid, f]) => {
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
      const list = Object.entries(kinds).map(([k, lv]) => `${bref(k)}${lv.length > 1 ? ` ×${lv.length}` : ""}${Math.max(...lv) > 1 ? ` <span class="muted">(${lv.length > 1 ? "up to " : ""}lvl ${Math.max(...lv)})</span>` : ""}`);
      const plots = p.plots_total ? ` · ${plotsText(p)}` : "";
      // Who owns what privately, and what wants mending.
      const held = own.filter((b) => b.owner).map((b) => `${bref(b.kind)} (${esc(state.characters[b.owner]?.name || b.owner)}${b.fee ? `, ${b.fee}c a use` : ""}${b.price ? `, for sale ${b.price}c` : ""})`);
      const worn = own.filter((b) => (b.condition ?? 100) < 50).length;
      const more = (held.length ? `<div><b>Owned:</b> ${held.join(", ")}</div>` : "") + (worn ? `<div class="muted">${worn} worn, working at half until repaired</div>` : "");
      return `<details class="fold"><summary>${esc(p.name)} · ${own.length} building${own.length > 1 ? "s" : ""}${plots}</summary><div>${list.join(", ")}</div>${more}</details>`;
    }).join("");
    return `<div class="realm" style="border-top-color:${factionColor[fid]}">
      <h2>${sig(fid)}${esc(f.name)}${f.renown ? ` <span class="muted">🏆 ${f.renown.toLocaleString("en")}</span>` : ""}</h2>
      <div class="muted">${esc(f.governance)} · home ${plref(f.home)}${home?.plots_total ? ` (${plotsText(home)})` : ""} · ${esc(f.governance_note)}</div>
      ${relationsLine(f, fid)}
      <div class="members">${members.map((c) => `<span class="member" data-person="${esc(c.id)}">${portrait(c.id, "portrait tiny")}${esc(c.name)}${c.leader ? " 👑" : ""}</span>`).join("") || "<span class='muted'>nobody left</span>"}</div>
      ${f.course ? `<h3>🧭 Course</h3><p>${esc(f.course.text)} <span class="muted">from its players, the voice · since ${clock(f.course.since)}</span></p>` : ""}
      ${f.aims?.length ? `<h3>Aims</h3><ol class="laws">${f.aims.map((l) => `<li>${esc(l.text)} <span class="muted">since ${clock(l.since)}</span></li>`).join("")}</ol>` : ""}
      ${f.laws?.length ? `<h3>Laws</h3><ol class="laws">${f.laws.map((l) => `<li>${esc(l.text)} <span class="muted">since ${clock(l.since)}</span></li>`).join("")}</ol>` : ""}
      ${f.treasury === undefined ? `<div class="muted">Their stores, treasury and laws are their own (fog of war).</div>` : `<details class="fold"><summary>Stockpile · ${stockN.toLocaleString("en")} goods · treasury ${f.treasury} coins</summary>
        <div>${stock.map(([k, n]) => `<span class="chip">${n.toLocaleString("en")} ${iref(k)}</span>`).join("") || "<span class='muted'>empty</span>"}</div></details>`}
      <h3>Buildings</h3>${blds || "<div class='muted'>none</div>"}
      ${lives?.peoples?.[fid]?.length ? `<details class="fold"><summary>History · ${lives.peoples[fid].length}</summary><ul class="plain changes">${marksList(lives.peoples[fid])}</ul></details>` : ""}
      ${sites.map((s) => `<div class="site">🚧 ${bref(s.kind)} at ${esc(s.at)} <span class="muted">${Math.round(s.work_done)}/${s.work_needed} work</span><div class="bar"><i style="width:${(100 * s.work_done) / s.work_needed}%;background:var(--gold)"></i></div></div>`).join("")}
      ${troops.length ? `<h3>Minions · ${minions.length}${upkeepText(minions)}</h3><ul class="plain">${troops.join("")}</ul>` : ""}
      ${home?.notices?.length ? `<h3 style="margin-top:10px">Notice board at ${esc(home.name)}</h3><div class="muted" style="font-size:12px">The place's board, not the people's: anyone standing there may post one notice (a new one replaces their old, 8 at most), and only those who come there read it.</div>` + home.notices.slice().reverse().map((n) => `<div class="notice">${esc(n.text)}<div style="font-size:11px;opacity:.7">— ${esc(state.characters[n.by]?.name)}, ${clock(n.tick)}</div></div>`).join("") : ""}
    </div>`;
  }).join("");
  document.querySelectorAll("#realms .member").forEach((el) => el.addEventListener("click", () => openPerson(el.dataset.person)));
  keepFolds($("#realms"));
}

// ---------- reports and Logos ----------
// Session numbers sort as numbers: session-10 after session-9.
const reportNum = (x) => +(x.name.match(/(\d+)\.md$/)?.[1] || 0);
const WIKI_SAYS = /[.;]\s*[^.;]*\bwiki\b[^.;]*\bsays? so\b[^.;]*\.?$/i;
async function loadReports() {
  try {
    const r = (await fetch(API.reports, { cache: "no-store" }).then((x) => x.json())).sort((a, b) => reportNum(b) - reportNum(a));
    const show = (list) => list.map((x) => `<h3>${esc(x.name)}</h3><pre>${esc(x.text)}</pre>`).join("");
    // A short line per change: what went live (the commit, without its "since" story and
    // parentheses), or the first sentence of what it did.
    const logos = r.filter((x) => x.name.startsWith("logos-"));
    const proposalsOf = (x) => x.text.match(/^\*\*Proposals:\*\*([\s\S]*?)(?=^\*\*|$(?![\s\S]))/m)?.[1].trim() || "";
    logosSaid = Object.fromEntries(logos.map((x) => [reportNum(x), proposalsOf(x)]).filter(([, t]) => t && !/^none/i.test(t))
      .map(([n, t]) => [n, t.split(/\n(?=- )/).map((b) => b.replace(/^- /, "").trim())]));
    const wake = { Fix: "🔧", Craft: "⚒️", World: "🌍" };
    $("#logos-changes").innerHTML = logos.map((x) => {
      const did = x.text.match(/^\*\*Did:\*\*\s*(.*)$/m)?.[1] || "";
      // "The wiki says so" closing a commit tells us the wiki was kept, not the players anything.
      const live = x.text.match(/^\*\*Live:\*\*\s*(?:[0-9a-f]{7,}\s+)?(?:Logos:\s*)?(.+)$/m)?.[1]?.replace(WIKI_SAYS, "");
      // A wake whose whole change was an event shows the event, not "the event below is the whole change".
      const event = x.text.match(/^\*\*Event:\*\*\s*(.*)$/m)?.[1];
      if (!live && /^nothing/i.test(did)) return "";
      let what = (live || (event && !/^none/i.test(event) ? event : did.replace(/^\w+ wake[^.:]*[.:]\s*/, "")).split(/\.\s/)[0]).split(/,? since /)[0];
      const full = what;
      what = what.replace(/\s*\([^)]*\)/g, "");
      // A change taken from a player's proposal says whose, by the first word of the group named
      // nearest before "taken".
      const prop = proposalsOf(x);
      const before = prop.match(/^[\s\S]*?(?=\btaken\b)/i)?.[0];
      const by = before != null && (Object.values(state?.factions || {}).map((f) => f.name.replace(/^The\s+/, "").split(" ")[0])
        .sort((a, b) => before.lastIndexOf(b) - before.lastIndexOf(a)).find((w) => before.includes(w)) || "A player");
      logosChange[reportNum(x)] = what;
      const icon = by ? "📨" : wake[did.match(/^(\w+) wake/)?.[1]] || "⚙️";
      return what ? `<li><span class="muted">${reportNum(x)}</span> ${icon} ${by ? `<b>${esc(by)}:</b> ` : ""}${what.length > 90 ? clip(full, 90) : esc(what)}</li>` : "";
    }).filter(Boolean).slice(0, 15).join("") || "<li class='muted'>No changes yet.</li>";
    drawIdeas();
    $("#logos").innerHTML = show(logos.map((x) => ({ name: "", text: x.text }))) ||
      "<div class='muted'>Logos has not looked at the valley yet. It wakes when a session ends.</div>";
  } catch { $("#logos").textContent = "Could not load reports."; }
}

function drawIdeas() {
  // Every proposal (lives.json, with the session after which Logos read it) and the newest from
  // the log. A line Logos wrote of proposals opens with the id it answers ("P123: taken"). Older
  // lines, before ids (Dec 2 2026), go to the proposal of that session or the next three they share
  // the most words with; a line matched by none is shown as said of its session, not as the answer
  // to each proposal in it (one on coins read "Harvest turnips taken", written of another).
  const seen = lives?.tick ?? -1;
  const props = [...(lives?.proposals || []), ...events.filter((e) => e.kind === "proposal" && !e.place && e.tick > seen).map((e) => ({ ...e, id: e.data?.proposal }))].map((p) => ({ ...p, notes: [], loose: [] }));
  const words = (t) => new Set(t.toLowerCase().match(/[a-z]{5,}/g) || []);
  const loose = {};
  for (const [n, lines] of Object.entries(logosSaid)) for (const line of lines) {
    const id = line.match(/^\**P(\d+)\b\**:?\s*/);
    if (id) {
      const p = props.find((p) => p.id === +id[1]);
      if (p) p.notes.push([n, line.slice(id[0].length)]);
      continue;
    }
    const w = words(line);
    const best = props.filter((p) => p.id == null && p.session != null && p.session <= n && n <= p.session + 3)
      .map((p) => ({ p, k: [...words(p.text.split(" propose: ")[1] || p.text)].filter((x) => w.has(x)).length }))
      .sort((a, b) => b.k - a.k || b.p.session - a.p.session)[0];
    if (best?.k) best.p.notes.push([n, line]);
    else (loose[n] ||= []).push(line);
  }
  // Alone in its session, an old proposal is what every unmatched line of it speaks of.
  for (const p of props) if (!p.notes.length && p.id == null && p.session != null) {
    const alone = props.filter((q) => q.session === p.session).length === 1;
    (alone ? p.notes : p.loose).push(...(loose[p.session] || []).map((line) => [p.session, line]));
  }
  $("#proposals").innerHTML = props.reverse().map((p) => {
    const [who, what] = p.text.includes(" propose: ") ? p.text.split(" propose: ") : ["", p.text];
    const said = ([n, line]) => `${n}: ${esc(logosChange[n] ? line.replace(/\s*\(above\)|\s+as above/, ` (${logosChange[n]})`) : line)}`;
    const notes = p.session == null ? "waiting for Logos" : p.notes.length ? p.notes.map(said).join("<br>")
      : `read after session ${p.session}; Logos left no word on it${p.loose.length ? `<br>said of that session's proposals, naming none: ${p.loose.map(said).join("<br>")}` : ""}`;
    return `<li><span class="muted">${clock(p.tick)}</span> ${who ? `<b>${esc(who)}:</b> ` : ""}${clip(what, 240)}<div class="muted">↳ ${notes}</div></li>`;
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
// The Players tab is where a code is entered: on the mirror an invite code, on a world served here a people's id (or "keeper").
$("#join-button").hidden = false;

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
  if (n < 6) $("#join-chars").insertAdjacentHTML("beforeend", charBlock(n));
  $("#join-add").hidden = n + 1 >= 6;
}
addChar();
$("#join-add").addEventListener("click", addChar);

// Fill homes and factions from the world once it has loaded.
function fillJoin() {
  if (!state) return setTimeout(fillJoin, 1000);
  const home = $("#join-form select[name=home]");
  if (!home.options[0]?.value) {
    home.innerHTML = openPlaces().map(([id, p]) => `<option value="${esc(id)}">${esc(p.name)}</option>`).join("") +
      `<option value="new">✦ A new region of our own</option>`;
    home.addEventListener("change", () => ($("#join-region").hidden = home.value !== "new"));
  }
  const join = $("#join-form select[name=join]");
  if (join.options.length === 1) {
    join.innerHTML += peopleEntries().map(([id, f]) => `<option value="${esc(id)}">Join ${sig(id)}${esc(f.name)}</option>`).join("");
    // A disabled fieldset is neither shown nor required.
    join.addEventListener("change", () => ($("#join-new").disabled = $("#join-new").hidden = !!join.value));
  }
  $("#join-hostile").innerHTML = peopleEntries().map(([id, f]) => `<label class="inline"><input type="checkbox" value="${esc(id)}"> ${esc(f.name)}</label>`).join("");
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
// A keeper's code may look through one people's eyes (its fog and levers) in place of the whole valley.
let isKeeper = false;
let viewAs = (() => { try { return localStorage.getItem("hollowmark-as") || ""; } catch { return ""; } })();
// The ids of the characters this code brought (the map shows them first).
let myIds = [];

// A picture as a small square JPEG, cut from its middle, before it is sent.
async function shrink(file) {
  const img = await createImageBitmap(file);
  const side = Math.min(img.width, img.height), out = 384;
  const cv = document.createElement("canvas");
  cv.width = cv.height = out;
  cv.getContext("2d").drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, out, out);
  return cv.toDataURL("image/jpeg", 0.85);
}

function setViewAs(f) {
  viewAs = f;
  try { f ? localStorage.setItem("hollowmark-as", f) : localStorage.removeItem("hollowmark-as"); } catch {}
  events = [];
  eventStart = -1;
  eventTotal = 0;
  livesAt = 0;
  stage.whole = null;
  openCode(myCode);
  poll();
}

async function openCode(code) {
  if (!state) return new Promise((done) => setTimeout(() => done(openCode(code)), 1000));
  // Another code sees another valley: its log and lives are read again.
  if (code.trim().toLowerCase() !== myCode) {
    events = [];
    eventStart = -1;
    eventTotal = 0;
    livesAt = 0;
    stage.whole = null;
  }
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
  // A wrong or retired code is not kept: its every poll would count against the site's wrong codes.
  if (v.status === "unknown") {
    myCode = "";
    try { localStorage.removeItem("hollowmark-code"); } catch {}
  }
  $("#check-result").textContent = {
    none: "No group sent with this code yet. Bring one in below.",
    pending: `${v.group?.name} is waiting for the next session. You can still change it and send it again below.`,
    taken: `${v.group?.name} is being taken into the valley; it can no longer be changed.`,
    building: `Logos is shaping the region of ${v.group?.name}; the group arrives once it stands, usually after the next session.`,
    accepted: `${v.group?.name} is in the valley.`,
    rejected: `${v.group?.name} was not taken in: ${v.reason}. Fix it and send again below.`,
  }[v.status] || v.error || "Unknown code.";
  const ids = v.status === "accepted" ? v.ids || [] : [];
  myIds = ids;
  $("#mine").hidden = !ids.length;
  $("#join-form").hidden = !["none", "pending", "rejected"].includes(v.status);
  drawAdd(v, ids);
  // The dead hear no whispers.
  $("#whisper-form select[name=to]").innerHTML = ids.filter((id) => state?.characters[id]?.alive !== false).map((id) => `<option value="${esc(id)}">${esc(state?.characters[id]?.name || id)}</option>`).join("");
  drawGather(ids.filter((id) => state?.characters[id]?.alive !== false));
  // A people the code founded or its group joined takes a course through one of its characters there (the first living one).
  const peoples = (myPeoples = new Map());
  isKeeper = !!v.keeper;
  $("#view-as").hidden = !v.keeper;
  if (!v.keeper) viewAs = "";
  else {
    $("#view-as select").innerHTML = `<option value="">the whole valley</option>` + Object.entries(state.factions).map(([f, x]) => `<option value="${esc(f)}"${f === viewAs ? " selected" : ""}>${esc(x.name)}</option>`).join("");
    // Seen as a people, its levers show as its players see them (the mailbox takes them only from its own).
    const m = viewAs && Object.values(state.characters).find((c) => c.faction === viewAs && c.alive);
    if (m) peoples.set(viewAs, m.id);
  }
  for (const id of v.founders || []) {
    const f = state?.characters[id]?.faction;
    if (f && state.factions[f] && (!peoples.has(f) || state.characters[peoples.get(f)]?.alive === false)) peoples.set(f, id);
  }
  $("#aim-form").hidden = !peoples.size;
  $("#aim-form select[name=to]").innerHTML = [...peoples].map(([f, id]) => `<option value="${esc(id)}">${esc(state.factions[f].name)}</option>`).join("");
  const mcpUrl = new URL(`${BASE}mcp`, location.href).href;
  $("#agent-url").textContent = mcpUrl;
  for (const e of document.querySelectorAll(".agent-code")) e.textContent = myCode;
  $("#agent-cmd").textContent = `claude mcp add --transport http hollowmark ${mcpUrl} --header "Authorization: Bearer ${myCode}"`;
  $("#agent-codex").textContent = `codex mcp add hollowmark --url "${mcpUrl}?code=${encodeURIComponent(myCode)}"`;
  $("#agent-cmd-update").textContent = `claude mcp remove hollowmark\n${$("#agent-cmd").textContent}`;
  $("#agent-codex-update").textContent = `codex mcp remove hollowmark\n${$("#agent-codex").textContent}`;
  drawMine(ids);
  drawMyVoices();
  $("#ask").hidden = !ids.length;
  $("#talk-open").hidden = !ids.length;
  chatPoll();
  // One's people's levers on the map (realm.js) follow the code at once.
  realmSync(true);
  return v.status;
}

// ---------- the chat: at the bottom of the map, all that players say, as one stream with channels one may
// filter out: the tavern, one's peoples' halls (their players only), one's own questions to Logos, every code's whispers and courses (public on the
// cards and people pages anyway) and proposals. One writes where the list points, or by a command. ----------
// Light markdown in an answer: **bold**, list lines, paragraphs.
const askText = (t) => esc(t).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/^[-*] /gm, "• ").replace(/\n/g, "<br>");
const CHANNELS = { tavern: "💬 Tavern", hall: "🛡 Hall", letter: "✉ Letters", logos: "✦ Logos", whisper: "🤫 Whispers", course: "🧭 Courses", proposal: "📨 Proposals" };
let chatShow = { tavern: true, hall: true, letter: true, logos: true, whisper: true, course: true, proposal: true, mine: false }, chatSmall = true, chatTo = "tavern";
let myPeoples = new Map(), talkLines = [], voices = [], chats = [], talkLast = 0, voiceLast = 0, chatPolls = 0, chatSeen = 0, chatTimer = null, chatShown = "", chatChrome = "";
try {
  Object.assign(chatShow, JSON.parse(localStorage.getItem("hollowmark-chat-show") || "{}"));
  chatTo = localStorage.getItem("hollowmark-voice") || "tavern";
  chatSeen = +localStorage.getItem("hollowmark-chat-seen") || 0;
  $("#ask-form").elements.name.value = localStorage.getItem("hollowmark-name") || "";
} catch {}
const chatKeep = (k, v) => { try { localStorage.setItem(k, v); } catch {} };

// Where a line can go: "tavern", "h:<one's people's hall>", "logos", "proposal", "c:<one's character>", "p:<a people one speaks for>".
function chatTargets() {
  const t = [["tavern", "💬 Tavern"]];
  for (const f of new Set(myIds.map((id) => state?.characters[id]?.faction))) if (state?.factions[f]) t.push([`h:${f}`, `🛡 ${state.factions[f].name}'s hall`]);
  // Letters between one's people and another, read by the players of both.
  const own = [...new Set(myIds.map((id) => state?.characters[id]?.faction))].filter((f) => state?.factions[f]);
  for (const f of own) for (const o of peopleIds()) if (!own.includes(o)) t.push([`d:${[f, o].sort().join("+")}`, `✉ ${state.factions[o].name}${own.length > 1 ? ` (as ${state.factions[f].name})` : ""}`]);
  t.push(["logos", "✦ Ask Logos"], ["proposal", "📨 Propose to Logos"]);
  for (const id of myIds) if (state?.characters[id]?.alive) t.push([`c:${id}`, `🤫 ${state.characters[id].name}`]);
  for (const f of myPeoples.keys()) t.push([`p:${f}`, `🧭 ${state.factions[f].name}'s course`]);
  return t;
}
const CHAT_TO = {
  tavern: { max: 500, hint: () => "Say something… (/help)" },
  h: { max: 500, hint: (id) => `Only ${state.factions[id]?.name}'s players read this…` },
  d: { max: 500, hint: (id) => `Only the players of ${roomName(id)} read this…` },
  logos: { max: 1000, hint: () => "Ask Logos…" },
  proposal: { max: 1000, hint: () => "Propose a change…" },
  c: { max: 200, hint: (id) => `A deed for ${state.characters[id]?.name.split(" ")[0]}…` },
  p: { max: 500, hint: (id) => `${state.factions[id]?.name}'s long course…` },
};
const chatKind = (to) => to.split(":")[0];
const talks = (kind) => kind === "tavern" || kind === "h" || kind === "d";
const roomName = (room) => room.split("+").map((f) => state.factions[f]?.name || f).join(" ↔ ");

const chatWhen = (t) => `<span class="muted">${new Date(t * 1000).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" })}</span>`;
const chatLine = (cls, who, t, body) => `<div class="line ${cls}"><b>${who}</b> ${chatWhen(t)}<div>${body}</div></div>`;
const talkLine = (l) => chatLine(`${l.mine ? "mine" : ""}${l.name === "Logos" && !l.grp ? " logos" : ""}`, (l.room ? `${l.room.includes("+") ? "✉" : "🛡"} <span class="muted">${esc(roomName(l.room))}</span> ` : "") + esc(l.name) + (l.grp ? ` <span class="muted">${esc(l.grp)}</span>` : ""), l.created, askText(l.text));
// What Logos noted for its next wake, and what it did with it after a session: the asker helped.
const noted = (n) => `<div class="noted">${n.outcome
  ? `${/^fixed/.test(n.outcome) ? "✓ Thanks to your question, Logos" : "Logos looked into what your question turned up"} after session ${n.session}: ${esc(n.outcome)}`
  : `📌 Your question turned something up; Logos noted it for its next look between sessions: ${esc(n.note)}`}</div>`;
function voiceLine(m) {
  const grp = esc(m.grp || "A player"), cls = m.mine ? "mine" : "";
  if (m.kind === "proposal") return chatLine(cls, `📨 ${grp} <span class="muted">proposes to Logos</span>`, m.created, `“${esc(m.text)}”`);
  if (m.kind !== "whisper") return chatLine(`${cls} course`, `🧭 ${grp} <span class="muted">sets ${esc(state.factions[state.characters[m.target]?.faction]?.name || "their people")} a course</span>`, m.created, `“${esc(m.text)}”`);
  // A whisper heard shows what came of it: their word on it and how it was set down.
  const c = state.characters[m.target], w = m.id <= (state.mailbox_seen || 0) && whisperFor(c, m.text);
  const came = w ? (w.answer ? `<div class="came">💬 ${esc(c.name)}: “${esc(w.answer)}”</div>` : "") + (w.done ? `<div class="muted">${setDown(w)} ${clock(w.done)}</div>` : inLine(c, w) ? `<div class="muted">waiting in line behind the one they carry</div>` : failedOf(w)) : "";
  return chatLine(`${cls} whisper`, `🤫 ${grp} <span class="muted">→</span> ${c ? `<a onclick="cardOpen({ person: '${esc(c.id)}' })">${esc(c.name)}</a>` : esc(m.target)}`, m.created, `“${esc(m.text)}”${came}`);
}
function chatEntries() {
  const e = talkLines.map((l) => ({ t: l.created, ch: !l.room ? "tavern" : l.room.includes("+") ? "letter" : "hall", mine: !!l.mine, html: talkLine(l) }));
  for (const c of chats) e.push({ t: c.created, ch: "logos", mine: true, html: chatLine("mine", "You <span class='muted'>ask ✦ Logos</span>", c.created, esc(c.question))
    + (c.status === "pending" ? `<div class="line logos wait">Logos is looking into it…</div>` : `<div class="line logos"><b>✦ Logos</b><div>${askText(c.answer)}</div>${(c.notes || []).map(noted).join("")}</div>`) });
  for (const m of voices) e.push({ t: m.created, ch: m.kind === "aim" ? "course" : m.kind, mine: !!m.mine, html: voiceLine(m) });
  return e.sort((a, b) => a.t - b.t);
}

// The filters, the list of where a line goes and the stream itself; redrawn on each poll and each world.
function chatDraw() {
  if (!state || !myIds.length) return;
  const targets = chatTargets();
  if (!targets.some(([k]) => k === chatTo)) chatTo = "tavern";
  $("#ask").classList.toggle("min", chatSmall);
  // The buttons and the list are rebuilt only when they change: a rebuild with each poll shut
  // an open list and swallowed clicks.
  const f = $("#ask-form").elements, filters = Object.entries(CHANNELS).map(([k, label]) => `<button class="${chatShow[k] ? "on" : ""}" onclick="chatFilter('${k}')">${label}</button>`).join("")
    + `<button class="${chatShow.mine ? "on" : ""}" onclick="chatFilter('mine')" title="Only what your group said">Only mine</button>`;
  const sel = targets.map(([k, label]) => `<option value="${esc(k)}">${esc(label)}</option>`).join("");
  if (filters + sel !== chatChrome) {
    chatChrome = filters + sel;
    $("#chat-filters").innerHTML = filters;
    f.to.innerHTML = sel;
  }
  if (f.to.value !== chatTo) f.to.value = chatTo;
  const kind = chatKind(chatTo);
  f.text.maxLength = CHAT_TO[kind].max;
  f.text.placeholder = CHAT_TO[kind].hint(chatTo.slice(2));
  f.name.hidden = !talks(kind);
  const all = chatEntries(), list = all.filter((e) => chatShow[e.ch] && (!chatShow.mine || e.mine));
  const html = list.map((e) => e.html).join("") || "<div class='muted'>Nothing here yet. Write below, or /help for the commands.</div>";
  const log = $("#chat-log");
  if (html !== chatShown) {
    const atEnd = !chatShown || log.scrollHeight - log.scrollTop - log.clientHeight < 60;
    log.innerHTML = chatShown = html;
    if (atEnd) log.scrollTop = log.scrollHeight;
  }
  // What others said since one last had the map open counts on the 💬 in the header.
  const newest = all.reduce((t, e) => (e.mine ? t : Math.max(t, e.t)), 0);
  // One who has never looked starts with all of it seen, not with the whole history counted as new.
  if (!chatSeen && newest) chatKeep("hollowmark-chat-seen", (chatSeen = newest));
  if (!chatSmall && $("#tab-map").classList.contains("active") && document.visibilityState === "visible" && newest > chatSeen) chatKeep("hollowmark-chat-seen", (chatSeen = newest));
  const unseen = list.filter((e) => !e.mine && e.t > chatSeen).length;
  $("#talk-new").textContent = unseen;
  $("#talk-new").hidden = !unseen;
}
// Shut, only the line shows; writing in it opens the stream above it, – or Esc shuts it again.
function chatMin(small) {
  if (chatSmall === small) return;
  chatSmall = small;
  chatShown = "";
  chatDraw();
  if (small) document.activeElement?.blur();
}
for (const ev of ["focus", "click"]) $("#ask-form").elements.text.addEventListener(ev, () => chatMin(false));
$("#ask-form").elements.text.addEventListener("keydown", (ev) => ev.key === "Escape" && chatMin(true));
// A channel's filter and where a line goes follow each other: clicked to a filter, one wrote on
// to the line still set to another and set a people's course with a word meant for the tavern.
const chatChannel = (to) => ({ c: "whisper", p: "course", h: "hall", d: "letter" })[chatKind(to)] || to;
function chatFilter(k) {
  chatShow[k] = !chatShow[k];
  chatKeep("hollowmark-chat-show", JSON.stringify(chatShow));
  const to = chatShow[k] && chatTargets().find(([t]) => chatChannel(t) === k);
  if (to && chatChannel(chatTo) !== k) chatKeep("hollowmark-voice", (chatTo = to[0]));
  chatDraw();
}
$("#ask-form").elements.to.addEventListener("change", (ev) => {
  chatKeep("hollowmark-voice", (chatTo = ev.target.value));
  if (!chatShow[chatChannel(chatTo)]) chatShow[chatChannel(chatTo)] = true, chatKeep("hollowmark-chat-show", JSON.stringify(chatShow));
  chatDraw();
  $("#ask-form").elements[talks(chatKind(chatTo)) && !$("#ask-form").elements.name.value ? "name" : "text"].focus();
});

// New lines every 15 s (the addresses' limit is 30 calls a minute), none in a hidden tab; one's own
// questions to Logos every minute, or every 5 s while one waits for its answer.
async function chatPoll() {
  clearTimeout(chatTimer);
  if (!myIds.length) return;
  const waiting = chats.some((c) => c.status === "pending");
  if (document.visibilityState === "visible") {
    const get = (p) => fetch(`${BASE}api/${p}`).then((r) => r.json()).catch(() => null), code = encodeURIComponent(myCode);
    const [t, v, c] = await Promise.all([get(`talk/${code}?after=${talkLast}`), get(`voices/${code}?after=${voiceLast}`), waiting || chatPolls++ % 4 === 0 ? get(`chat/${code}`) : chats]);
    if (Array.isArray(t) && t.length) talkLines.push(...t), (talkLast = t[t.length - 1].id);
    if (Array.isArray(v) && v.length) voices.push(...v), (voiceLast = v[v.length - 1].id);
    if (Array.isArray(c)) chats = c;
    chatDraw();
  }
  chatTimer = setTimeout(chatPoll, chats.some((c) => c.status === "pending") ? 5000 : 15000);
}

// A command picks where the line goes for this once: /t, /l, /p, /w <character>, /c <people>.
const CHAT_HELP = "/t words: the tavern · /h words: your people's hall · /m People words: a letter to that people's players, read only by theirs and yours · /l question: ask Logos · /p proposal: propose to Logos · /w Name deed: whisper to your character (in place of what they carry) · /n Name deed: next, in line after it · /c People course: set the course of a people you speak for";
function chatCommand(text) {
  const m = text.match(/^\/(\w+)\s*([\s\S]*)$/);
  if (!m) return [chatTo, text];
  const cmd = m[1].toLowerCase(), rest = m[2];
  if (["t", "tavern", "say"].includes(cmd)) return ["tavern", rest];
  if (["h", "hall"].includes(cmd)) {
    const hall = chatTargets().find(([k]) => k.startsWith("h:"))?.[0];
    return hall ? [hall, rest] : [null, "you have no people's hall yet"];
  }
  if (["l", "logos", "ask"].includes(cmd)) return ["logos", rest];
  if (["p", "propose"].includes(cmd)) return ["proposal", rest];
  const who = ["w", "whisper"].includes(cmd) ? "c" : ["c", "course"].includes(cmd) ? "p" : ["m", "msg", "letter"].includes(cmd) ? "d" : null;
  if (!who) return [null, CHAT_HELP];
  // The longest name (an id, a whole name or its first word) the words begin with.
  const names = chatTargets().filter(([k]) => k.startsWith(who + ":")).flatMap(([k]) => {
    // A letter is named by the other people.
    const id = who === "d" ? k.slice(2).split("+").find((f) => !myIds.some((c) => state.characters[c]?.faction === f)) : k.slice(2), name = who === "c" ? state.characters[id].name : state.factions[id].name;
    return [id, name, name.split(" ")[0]].map((n) => [k, n.toLowerCase()]);
  }).sort((a, b) => b[1].length - a[1].length);
  const low = rest.toLowerCase(), hit = names.find(([, n]) => low.startsWith(n) && /^(\s|$)/.test(low.slice(n.length)));
  if (!hit) return [null, who === "d" ? "/m <a people> <words>" : `${who === "c" ? "/w <your character> <deed>" : "/c <your people> <course>"}; yours: ${[...new Set(names.map(([k]) => (who === "c" ? state.characters[k.slice(2)].name : state.factions[k.slice(2)].name)))].join(", ") || "none"}`];
  return [hit[0], rest.slice(hit[1].length).trim()];
}

// Enter sends, Shift+Enter breaks the line.
$("#ask-form textarea").addEventListener("keydown", (ev) => {
  if (ev.key === "Enter" && !ev.shiftKey && !ev.isComposing) {
    ev.preventDefault();
    $("#ask-form").requestSubmit();
  }
});
$("#ask-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target.elements, out = $("#ask-result");
  // /n is a whisper that waits in line behind the one carried; any other takes its place.
  const then = /^\/n\s/i.test(f.text.value.trim());
  const [to, text] = chatCommand(f.text.value.trim().replace(/^\/n\s/i, "/w "));
  if (!to) return (out.textContent = text);
  if (!text.trim()) return (out.textContent = "Write something to send.");
  const kind = chatKind(to), name = f.name.value.trim();
  if (talks(kind) && !name) {
    f.name.hidden = false;
    out.textContent = "Pick the name you go by in the tavern first.";
    return f.name.focus();
  }
  if (talks(kind)) chatKeep("hollowmark-name", name);
  let sent;
  if (kind === "c" || kind === "p" || kind === "proposal") {
    sent = kind === "c" ? await sendWhisper(to.slice(2), text, then, "#ask-result")
      : await sendMessage(kind === "proposal" ? { kind: "proposal", text } : { kind: "course", to: myPeoples.get(to.slice(2)), text }, "#ask-result");
  } else {
    out.textContent = "Sending...";
    try {
      const r = await fetch(`${BASE}api/${talks(kind) ? "talk" : "chat"}`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, text, ...(talks(kind) ? { name, room: kind === "h" || kind === "d" ? to.slice(2) : undefined } : {}) }) }).then((r) => r.json());
      out.textContent = r.error || (r.logos === null ? "Logos is looking into it; the answer comes here in a minute or two." : r.logos ? `Logos was not asked: ${r.logos}.` : "");
      sent = !r.error;
    } catch {
      out.textContent = "Could not reach the mailbox.";
    }
  }
  if (sent) f.text.value = "";
  // Only a question taken waits for an answer: a refused one stood as "looking into it" for good.
  if (sent && kind === "logos") chats.push({ question: text, status: "pending", created: Date.now() / 1000 });
  chatPoll();
});
// The 💬 in the header brings one to the chat on the map.
$("#talk-open").addEventListener("click", () => {
  document.querySelector('#tabs button[data-tab="map"]')?.click();
  chatMin(false);
  $("#ask-form").elements.text.focus();
});

// A player sends their own character away for good: they leave the valley between sessions,
// what they carry goes to their people, and the last of a people ends it.
async function sendAway(id, out) {
  const c = state.characters[id];
  const last = !Object.values(state.characters).some((o) => o.id !== id && o.faction === c.faction && !state.leaving?.includes(o.id));
  const warn = last ? `\n\n${c.name} is the last of ${state.factions[c.faction]?.name || c.faction}: the people ends with them and their buildings stand unowned.` : "";
  const typed = prompt(`${c.name} leaves the valley for good and does not return. What they carry goes to their people; their story stays in the chronicle.${warn}\n\nType their name to send them away:`);
  if (typed === null) return;
  if (typed.trim().toLowerCase() !== c.name.toLowerCase()) return (out.textContent = "The name did not match; nobody was sent away.");
  out.textContent = "Sending...";
  try {
    const r = await fetch(`${BASE}api/messages`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, kind: "leave", to: id, text: c.name }) });
    const v = await r.json();
    out.textContent = r.ok ? "Sent away: they leave between sessions, once the valley has heard it." : `Not sent: ${v.error}`;
    if (r.ok) drawMyVoices();
  } catch {
    out.textContent = "Could not reach the mailbox.";
  }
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
    if (m.kind === "leave") return `<li>🧳 <b>sent away ${esc(m.text)}</b> <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${m.id > seen ? "on its way" : state?.characters[m.target] ? "leaves between sessions" : "left the valley"}</div></li>`;
    if (m.kind === "aim" || m.kind === "course") return `<li>${m.kind === "aim" ? "🎯 <b>aim" : "🧭 <b>course"} for ${esc(state?.factions[state?.characters[m.target]?.faction]?.name || "your people")}:</b> “${esc(m.text)}” <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${m.id > seen ? "on its way: it reaches the valley while the world plays" : "set"}</div></li>`;
    if (m.kind === "resurrect") return `<li>🕯️ <b>${who}</b> <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${status}</div></li>`;
    return `<li>${m.kind === "whisper" ? "🤫" : "📨"} <b>${who}:</b> “${esc(m.text)}” <div class="muted">${new Date(m.created * 1000).toLocaleString()} · ${status}${w?.done ? `, ${setDown(w)} ${clock(w.done)}` : w && w === c.whisper ? (w.answer ? ", carried" : ", carried; they answer it when they next sleep") : inLine(c, w) ? ", waiting in line behind the one they carry" : ""}</div>${w ? `<div class="came">${cameOf(c, w, 3)}</div>` : ""}</li>`;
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
  $("#add-form select[name=f-home]").innerHTML = openPlaces().map(([id, p]) => `<option value="${esc(id)}">${esc(p.name)}</option>`).join("");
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

// The spirits waiting at the altar (an undead one waits at home instead).
const altarSpirits = () => Object.values(state.characters).filter((c) => !c.alive && c.spirit && !Object.keys(state.spirit_cost?.[c.species] || {}).length);

// A slain character's spirit waits to be raised: an undead one at home, a player's at the altar until coins raise them.
function riseOf(c) {
  if (!c || c.alive || !c.spirit) return "";
  const own = Object.entries(state.spirit_cost?.[c.species] || {}).map(([k, n]) => `${n} ${k.replace(/_/g, " ")}`).join(", ");
  if (own) return `<div class="muted rise-line">🕯️ Their spirit waits at ${esc(state.places[state.factions[c.faction]?.home]?.name || "their home")}: one of their people there can call them back for ${esc(own)}.</div>`;
  return `<div class="muted rise-line">🕯️ Their spirit waits at ${esc(state.places[state.altar]?.name || "the altar")}: ${num(c.offered || 0)} of ${num(state.resurrect_cost?.coins || 0)} coins lie on the altar. Anyone there may lay theirs; when it is full they rise there. Nothing else raises them.</div>`;
}

function drawMine(ids) {
  // A death in the last week stands above the cards, so it is not missed among them.
  const fresh = ids.map((id) => state?.characters[id]).filter((c) => c && !c.alive && c.died && state.tick - c.died < 7 * 24);
  $("#mine-deaths").innerHTML = fresh.map((c) => `<div>☠️ <b>${esc(c.name)}</b> ${deathOf(c)}</div>`).join("");
  $("#mine-deaths").hidden = !fresh.length;
  // One sent away and gone leaves the list.
  $("#mine-chars").innerHTML = ids.filter((id) => !state?.departed?.includes(id)).map((id) => {
    const c = state?.characters[id];
    return `<div class="mine-char${c && !c.alive ? " dead" : ""}" data-id="${esc(id)}">
      ${portrait(id, "portrait big") || `<div class="portrait big empty">?</div>`}
      <div><h4>${esc(c?.name || id)}${c && !c.alive ? " ☠️" : ""}</h4>
        ${!c ? "" : c.alive ? `<div class="muted">${veiledWhere(c)}</div>` : `<div class="died">☠️ ${deathOf(c)}</div>`}
        ${riseOf(c)}
        <label class="button">Upload a picture<input type="file" accept="image/*" hidden></label>
        <button type="button" class="paint">Paint from who they are</button>
        ${!c ? "" : state.leaving?.includes(id) ? `<div class="muted">🧳 Leaves the valley for good after this session.</div>` : `<button type="button" class="leave">🧳 Send away</button>`}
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
    el.querySelector(".leave")?.addEventListener("click", () => sendAway(el.dataset.id, el.querySelector(".result")));
  });
}

$("#code-form").addEventListener("submit", (ev) => {
  ev.preventDefault();
  openCode(ev.target.elements.code.value);
});
// The gate: one who comes without a code is asked for it once, before the valley; a code once taken is
// kept, and a visitor looks around without one (asked again at the next visit).
let savedCode = "";
try { savedCode = localStorage.getItem("hollowmark-code") || ""; } catch {}
if (savedCode) {
  $("#code-form").elements.code.value = savedCode;
  openCode(savedCode);
} else {
  $("#gate").hidden = false;
  $("#gate-form").elements.code.focus();
}
$("#gate-skip").addEventListener("click", () => ($("#gate").hidden = true));
$("#gate-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const code = ev.target.elements.code.value;
  $("#gate-result").textContent = "Looking...";
  const status = await openCode(code);
  if (!status || status === "unknown") return ($("#gate-result").textContent = status ? "No such code. Check it and try again." : "Could not reach the mailbox. Try again in a moment.");
  $("#code-form").elements.code.value = myCode;
  $("#gate").hidden = true;
  // A code with no group in the valley yet goes on to bring one in.
  if (status !== "accepted") $("#join-button").click();
});

// A whisper takes the place of what they carry (the mailbox hushes them first, only if the whisper is taken),
// or, then, waits in line behind it.
const sendWhisper = async (to, text, then, out) => {
  const keep = keepAsk(to, text), ok = await sendMessage({ kind: "whisper", to, text, hush: !then && !!state?.characters[to]?.whisper }, out);
  if (ok) lifted(to, text, keep);
  return ok;
};
const sendPath = async (to, text, out) => {
  const keep = keepAsk(to, text), ok = await sendMessage({ kind: "path", to, text }, out);
  if (ok) lifted(to, text, keep);
  return ok;
};

// The skills marked ▼ that a player's words name ("investigate" names investigation). Corvin's path and whisper
// bade him master investigation, his own ▼ let it fade (the user, Nov 17 2026), and Velora's whisper released
// glazing while its ▼ stood (Nov 30): the engine lifts them as the words arrive (Character::lift_named_marks,
// the same stems), and the player, who may have meant "stop investigating", is asked whether to keep ▼.
// The worker's downNamed is the same.
function downNamed(id, text) {
  const c = state?.characters[id], marks = c?.marks || {};
  const skills = new Set([...Object.keys(c?.skills || {}), ...Object.keys(marks)]);
  const stem = (k) => (k.length <= 5 ? k : k.slice(0, Math.max(5, k.length - 3)));
  const words = String(text || "").toLowerCase().match(/[a-z]+/g) || [];
  return Object.keys(marks).filter((k) => shownSet(`mark:${id}:${k}`, marks[k]) === "down" && words.some((w) => w === k || (!skills.has(w) && w.startsWith(stem(k)))));
}
// Beside a whisper or path that names a skill marked ▼ again: why it may not come about.
const downWarn = (id, text) => { const d = downNamed(id, text); return d.length ? `<div class="muted">⚠ names ${d.join(", ")}, marked ▼: ${d.length > 1 ? "they learn" : "it learns"} nothing and ${d.length > 1 ? "their" : "its"} work is not offered them (the Skills tab lifts it)</div>` : ""; };
function keepAsk(id, text) {
  const d = text ? downNamed(id, text) : [];
  const who = state?.characters[id]?.name.split(" ")[0] || "they";
  return d.length && !confirm(`Your words name ${d.join(", ")}, which ${who} has marked ▼. Sent, ${d.length > 1 ? "they are" : "it is"} lifted to ▲, so ${who} may learn and work at ${d.length > 1 ? "them" : "it"} again.\n\nOK: send it and lift ▼.\nCancel (you meant them to stop): send it and keep ▼.`) ? d : [];
}
// The engine lifts what the words name; what the player keeps is marked ▼ again after it.
function lifted(id, text, keep) {
  for (const k of downNamed(id, text)) pendingSet(`mark:${id}:${k}`, keep.includes(k) ? "down" : "");
  for (const k of keep) sendMessage({ kind: "mark", to: id, text: `${k}=down` }, document.createElement("span"));
}

// The whisper carried (i -1, the next is taken up) or one waiting, taken back by its words.
async function dropWhisper(id, i, out) {
  const c = state.characters[id], w = i < 0 ? c?.whisper : c?.queued?.[i];
  if (w && (await sendMessage({ kind: "drop", to: id, text: w.text }, out))) $(out).textContent = "Taken back: it leaves them within a minute while the world plays.";
}

// The line behind the whisper carried, each with ✕ for one's own.
function lineOf(c, out) {
  const mine = BASE && myIds.includes(c.id), x = (i) => (mine ? ` <a class="muted" title="take it back" onclick="dropWhisper('${esc(c.id)}', ${i}, '${out}')">✕</a>` : "");
  const line = (c.queued || []).map((w, i) => `<li>“${esc(w.text)}”${x(i)}</li>`).join("");
  return { x, line: line ? `<div class="muted">Then, in turn:</div><ol class="whisper-line">${line}</ol>` : "" };
}

// A setting sent waits for the next hour played; meanwhile the site shows it as set (a player, Nov 15 2026: on
// a phone the ticks for spies and skill marks sprang back). Kept until the world shows it, or 3 hours pass.
const pendingSets = new Map();
const pendingSet = (key, value) => pendingSets.set(key, { value, tick: state.tick });
function shownSet(key, now) {
  const p = pendingSets.get(key);
  if (!p || p.value === now || state.tick > p.tick + 3) { pendingSets.delete(key); return now; }
  return p.value;
}
// Beside a box shown as set but not yet taken up, so it is plain that it is on its way (a player, Nov 15
// 2026: the tick sat only in the panel's head and "did anything happen?").
const pendingNote = (key) => (pendingSets.has(key) ? ' <span class="muted" title="Sent: taken up the next hour played">⏳ next hour</span>' : "");

async function sendMessage(body, to) {
  const out = typeof to === "string" ? $(to) : to;
  out.textContent = "Sending...";
  try {
    const r = await fetch(`${BASE}api/messages`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, ...body }) });
    const v = await r.json();
    out.textContent = r.ok ? "Sent. It reaches the valley within a minute while the world plays." : `Not sent: ${v.error}`;
    if (r.ok) drawMyVoices();
    return r.ok;
  } catch {
    out.textContent = "Could not reach the mailbox.";
  }
}

$("#whisper-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  if (await sendWhisper(f.elements.to.value, f.elements.text.value, ev.submitter?.value === "then", "#whisper-result")) f.elements.text.value = "";
});

// Two or more living characters of one's own may be gathered; the choices keep what was picked across polls.
function drawGather(ids) {
  const f = $("#gather-form"), el = f.elements, keep = { to: el.to.value, place: el.place.value, then: el.then.value };
  const ticked = new Set([...f.querySelectorAll("#gather-with input:checked")].map((x) => x.value));
  f.hidden = !state || ids.length < 2;
  if (f.hidden) return;
  const name = (id) => esc(state.characters[id]?.name || id);
  el.to.innerHTML = ids.map((id) => `<option value="${esc(id)}">${name(id)}</option>`).join("");
  if (ids.includes(keep.to)) el.to.value = keep.to;
  $("#gather-with").innerHTML = ids.filter((id) => id !== el.to.value).map((id) => `<label><input type="checkbox" value="${esc(id)}"${ticked.has(id) ? " checked" : ""}> ${name(id)}</label>`).join(" ");
  const places = Object.entries(state.places).sort((a, b) => a[1].name.localeCompare(b[1].name)).map(([k, p]) => `<option value="${esc(k)}">${esc(p.name)}</option>`).join("");
  el.place.innerHTML = `<option value="">where the leader stands</option>${places}`;
  el.then.innerHTML = `<option value="">stay (go as company)</option>${places}`;
  el.place.value = keep.place;
  el.then.value = keep.then;
}
$("#gather-form select[name=to]").addEventListener("change", () => drawGather(myIds.filter((id) => state?.characters[id]?.alive !== false)));
$("#gather-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const el = ev.target.elements, w = [...ev.target.querySelectorAll("#gather-with input:checked")].map((x) => x.value);
  if (!w.length) return ($("#gather-result").textContent = "Pick at least one to come with them.");
  const g = { with: w, place: el.place.value, then: el.then.value, for: el.for.value.trim(), hours: +el.hours.value || 12 };
  await sendMessage({ kind: "gather", to: el.to.value, text: JSON.stringify(g) }, "#gather-result");
});

$("#aim-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  if (await sendMessage({ kind: "course", to: f.elements.to.value, text: f.elements.text.value }, "#aim-result")) f.elements.text.value = "";
});

$("#propose-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target;
  if (await sendMessage({ kind: "proposal", text: f.elements.text.value }, "#propose-result")) f.elements.text.value = "";
});

$("#chronicle-more").addEventListener("click", loadOlder);

// Oaths sworn in talk (only their members know them) and the schemes a person carries over days.
function bondsHtml(c) {
  const nm = (id) => esc(state.characters[id]?.name || id);
  const days = (t) => Math.floor((state.tick - t) / 24);
  const oaths = (state.oaths || []).filter((p) => p.members.includes(c.id))
    .map((p) => `<li><b>🤝 ${esc(p.name)}</b> with ${p.members.filter((m) => m !== c.id).map(nm).join(", ")} <span class="muted">(${days(p.since)} days)</span> — ${esc(p.terms)}</li>`);
  const threads = (c.mind.threads || []).map((t) => `<li><b>🧵 ${t.with.map(nm).join(", ") || "alone"}</b> <span class="muted">(${days(t.since)} days)</span> — ${esc(t.aim)} <span class="muted">Next: ${esc(t.next)}</span></li>`);
  return oaths.length || threads.length ? `<ul class="plain">${oaths.join("")}${threads.join("")}</ul>` : "";
}

// What one owes and is owed, from the debts (#id) its people may see: a deal's line names the same #id,
// and "repaid … (contract #id)" was not to be tied back to it from the site (review, Nov 30 2026).
function debtsHtml(c) {
  const nm = (id) => esc(state.characters[id]?.name || state.factions[id]?.name || id);
  const bag = (b) => Object.entries(b || {}).map(([k, v]) => `${v} ${esc(k === "coins" ? "coins" : iname(k))}`).join(", ");
  // A sold tally has no day left: its people take what they can each dawn (dun) till it is paid.
  const due = (k) => k.status === "sold" ? "tally sold: taken each dawn till paid" : k.status === "broken" ? `<b>broken</b> ${clock(k.due)}` : `by ${clock(k.due)}`;
  const rows = (state.contracts || []).filter((k) => k.debtor === c.id || k.creditor === c.id).map((k) => k.debtor === c.id
    ? `<li>Owes ${nm(k.creditor)} ${bag(k.owed)} <span class="muted">(#${k.id}, ${due(k)})</span></li>`
    : `<li>Owed by ${nm(k.debtor)} ${bag(k.owed)} <span class="muted">(#${k.id}, ${due(k)})</span></li>`);
  return rows.length ? `<ul class="plain">${rows.join("")}</ul>` : "";
}

// Feedback to the people who run the world; a player's code goes with it, so we know whose it is.
$("#feedback-open").addEventListener("click", () => { $("#feedback-result").textContent = ""; $("#feedback").showModal(); });
$("#feedback-cancel").addEventListener("click", () => $("#feedback").close());
// A cut text's "…" opens the whole; caught before the card or row it sits in takes the click.
document.addEventListener("click", (ev) => {
  const b = ev.target.closest?.("button.more[data-full]");
  if (!b) return;
  ev.stopPropagation(); ev.preventDefault();
  $("#full-text-body").innerHTML = linkText(b.dataset.full);
  $("#full-text").showModal();
}, true);
$("#full-text").addEventListener("click", (ev) => { if (ev.target.id === "full-text" || ev.target.closest("a, [data-info], button")) $("#full-text").close(); });
$("#feedback-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const f = ev.target.elements;
  $("#feedback-result").textContent = "Sending...";
  try {
    const r = await fetch(`${BASE}api/feedback`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text: f.text.value, name: f.name.value, code: myCode }) }).then((r) => r.json());
    $("#feedback-result").textContent = r.error || "Thank you, sent!";
    if (!r.error) f.text.value = "";
  } catch {
    $("#feedback-result").textContent = "Could not send; try again.";
  }
});
