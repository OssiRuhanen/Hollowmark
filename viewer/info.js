// A small card over anything: a click on an item, building or creature named anywhere in the
// viewer tells what it is, how it is made and used, where it grows or roams and who holds it now.
// Links inside it open the next one, and ← steps back.

const info = { stack: [] };

const iname = (k) => wiki?.items?.[k]?.name || (k.startsWith("broken_") ? "broken " + iname(k.slice(7)) : k.replace(/_/g, " "));
const bname = (k) => wiki?.buildings?.[k]?.name || k.replace(/_/g, " ");
const cname = (k) => wiki?.creatures?.[k]?.name || k.replace(/_/g, " ");
const ref = (kind, id, label) => `<a class="ref" data-info="${kind}:${esc(id)}">${label ?? esc({ item: iname, building: bname, creature: cname }[kind](id))}</a>`;
const iref = (k, label) => ref("item", k, label);
const bref = (k, label) => ref("building", k, label);
const cref = (k, label) => ref("creature", k, label);
const ibag = (b) => Object.entries(b || {}).map(([k, n]) => `${n} ${k === "coins" ? "coins" : iref(k)}`).join(", ") || "—";

// What the rarer item powers do, in the engine's words (src/content.rs).
const ITEM_NOTES = {
  drawn: "Drawn fresh where it is found: a settlement with a source of it does not store it.",
  rams: "Carried into a raid, batters the strongest wall a level down before the dice; the raid uses one up.",
  burns: "Hurled over the walls in a raid, sets the gate burning; the raid uses one up.",
  locks: "Kept in a people's stockpile, only a thief with lockpicks robs it, and each picking breaks one.",
  tumblers: (d) => `A hard lock: it takes ${d.tumblers} more stealing and picks to open as easily as a plain padlock.`,
  coffer: "Carried, only a thief with lockpicks takes coins from one's pack.",
  belt: (d) => `Worn, it keeps ${d.belt} coins from whoever beats and robs its bearer, unless they find it.`,
  alarm: (d) => `Kept in a stockpile or pack, it rings when a thief reaches in: ${Math.round(d.alarm * 100)}% likelier caught, even unwatched. Each attempt springs one.`,
  trap: (d) => `Set in a stockpile, stash or pack, it springs on a thief who does not spot it: ${d.trap} harm, nothing taken.`,
  smoke: (d) => `Broken underfoot when running from a fight: ${Math.round(d.smoke * 100)}% likelier to get away; spends one.`,
  loosens: (d) => `Slipped into a drink, the tongue runs loose ${d.loosens}h: prying into them hardly fails and is never caught.`,
  pries: (d) => `Carried, prying into someone succeeds ${Math.round(d.pries * 100)}% likelier.`,
  ciphers: "Carried, one's secret aim is kept in cipher: prying never finds it, unless drink loosens one's tongue.",
  wards_fever: "Carried, it keeps off one fever, caught or slipped, and is used up.",
  wards_poison: "Carried, it turns one dose slipped into one's food and is used up.",
  rouses: "Held under the nose of a sleeper, it wakes them and is used up.",
  stops_ears: "Carried, a lullaby or pall sung nearby does not put one to sleep.",
  veils: "Carried, a war swarm does not sting one or drive one off.",
  assays: "Carried, investigating can name who slipped poison into someone's food unseen.",
  passes_hold: "Carried, minions holding a place who would fall on one let one pass instead, once.",
  excuses: "Shown by a thief caught at a store or pack as leave to take: they walk off unpunished; used up.",
  stains: "Bursts on a thief who takes unseen and does not spot it: they are known as a thief for a week.",
  decoy: (d) => `Kept in a stockpile, a hoarding raider carries it off instead of the treasure and drops ${d.decoy}% of its hoard.`,
  scrubs: "Carried by a thief a stain bursts on, it washes the black off before anyone sees.",
  hides: (d) => `Kept in a stockpile, stash or pack, it hides the ${d.hides} dearest goods from a thief.`,
  dice: (d) => `Thrown for coins, wins ${Math.round(d.dice * 100)}% of throws${d.dice > 0.5 ? " (loaded: may be spotted)" : ""}.`,
  passes_for: (d) => `Set on a stall or cried, it shows and sells as ${iref(d.passes_for)}; the buyer finds out later.`,
  hallows: "Carried by the living, the dead hit them less and their blows bite the dead harder.",
  blesses: "Carried, everyone on one's side of a fight counts as hallowed against the dead.",
  bane: "Carried, beasts hit one less and one's blows bite beasts harder.",
  stands_for: (d) => `Worked into a construction, it stands for ${ibag(d.stands_for)} and weighs far less on the road.`,
  hearty: (d) => `Keeps one well fed ${d.hearty}h: gathering, crafting and building go faster.`,
  keeps: "Carried, the food in one's pack rots at a quarter the rate; each day it does, one is spent.",
  sends: "Flies a message to anyone living in the valley; one is spent.",
  forges: "A notice or bird's message may go under another's name and seal; one is spent.",
  disguises: "Lets one go masked as someone else; not spent.",
  binds: (d) => `Put on someone asleep or senseless, they cannot travel for ${d.binds}h.`,
  brands: "Pressed hot on someone helpless, all take them for a caught thief for a week.",
  beds: (d) => `An hour asleep in it rests ${d.beds}h where no better bed is.`,
  wakes: (d) => `Carried by a sleeper, ${Math.round(d.wakes * 100)}% chance it wakes them as a blade comes.`,
  lamp: (d) => `Carried, one gathers by night at ×${d.lamp}, not half.`,
  light: "A small blade: the only kind a backstab is struck with.",
  reach: "Long: strikes in the opening round, with the bows.",
  two_hands: "Takes two hands: no shield counts with it.",
  parry: (d) => `Turns blows: +${d.parry} guard.`,
  pierce: (d) => `Goes through ${d.pierce} of the guard armour gives.`,
  hews: "Hews through shields: the guard a shield gives counts nothing against it.",
  bulk: (d) => `Heavy (${d.bulk}): unless might from heavy work or arms carries it, its wearer is caught stealing likelier, hits worse and runs slower.`,
};

// Where every one of an item is now, biggest holders first: packs, homes, stockpiles, stalls, the ground, the caravan.
function holders(k) {
  const out = [];
  for (const c of Object.values(state.characters)) if (c.alive && c.inventory?.[k]) out.push([c.inventory[k], `${esc(c.name)}`]);
  for (const p of Object.values(state.places)) {
    for (const b of p.buildings) if (b.stash?.[k]) out.push([b.stash[k], `${esc(state.characters[b.owner]?.name || "someone")}'s home`]);
    if (p.ground?.[k]) out.push([p.ground[k], `the ground at ${esc(p.name)}`]);
  }
  for (const f of Object.values(state.factions)) if (f.stockpile?.[k]) out.push([f.stockpile[k], `${esc(f.name)} stockpile`]);
  for (const s of Object.values(state.stalls || {})) if (s.goods?.[k]) out.push([s.goods[k], `${esc(s.name || "a stall")} (stall)`]);
  if (state.caravan?.stock?.[k]) out.push([state.caravan.stock[k], "the caravan"]);
  return out.sort((a, b) => b[0] - a[0]);
}

const recipeLine = (id, r) => `${esc(r.skill)}${r.min_skill ? " " + r.min_skill : ""}${r.station ? ` at ${bref(r.station)}` : ""}: ${ibag(r.inputs)} → ${r.creature ? "a " + cref(r.creature) : ibag(r.outputs)} <span class="muted">· ${r.hours}h${r.factions?.length ? " · only " + people(r.factions) : ""}</span>`;
const more = (list, n) => list.slice(0, n).join("") + (list.length > n ? `<li class="muted">and ${list.length - n} more</li>` : "");

function itemInfo(k) {
  const broken = k.startsWith("broken_") ? k.slice(7) : null;
  const d = wiki.items?.[k] || {};
  const recipes = Object.entries(wiki.recipes || {});
  const made = recipes.filter(([, r]) => r.outputs?.[k]).map(([id, r]) => `<li>${recipeLine(id, r)}</li>`);
  const used = recipes.filter(([, r]) => r.inputs?.[k]).map(([id, r]) => `<li>${recipeLine(id, r)}</li>`);
  const built = Object.entries(wiki.buildings || {}).filter(([, b]) => b.cost?.[k]).map(([id, b]) => bref(id) + ` <span class="muted">(${b.cost[k]})</span>`);
  const grows = {};
  for (const p of Object.values(state.places)) for (const r of p.resources) if (r.item === k) { const g = (grows[p.name] ||= [0, 0, r.skill]); g[0] += r.stock; g[1] += r.max; }
  const yards = Object.entries(wiki.buildings || {}).filter(([, b]) => b.resource?.item === k).map(([id]) => bref(id));
  const loot = Object.entries(wiki.creatures || {}).filter(([, c]) => c.loot?.[k]).map(([id]) => cref(id));
  const fits = (d.with || []).map((w) => iref(w));
  const fitted = Object.entries(wiki.items || {}).filter(([, x]) => x.with?.includes(k)).map(([id]) => iref(id));
  const notes = Object.entries(ITEM_NOTES).filter(([f]) => d[f]).map(([f, t]) => `<li>${typeof t === "function" ? t(d) : t}</li>`);
  const held = holders(k), total = held.reduce((s, [n]) => s + n, 0);
  const stalls = Object.values(state.stalls || {}).filter((s) => s.goods?.[k]).map((s) => `${esc(s.name || "a stall")} at ${esc(state.places[s.place]?.name || "")}: ${s.prices?.[k] ?? "?"} coins`);
  const facts = [d.kind && esc(d.kind), d.arm && `${esc(d.arm)} weapon${d.ranged ? ", shoots or is thrown" : ""}`, d.value != null && `worth ${d.value} coins`, `weight ${d.weight || 1}`].filter(Boolean).join(" · ");
  return `<h4>${esc(iname(k))}</h4><div class="muted">${facts}</div>
    ${broken ? `<p>Broken: mended at the station that makes a ${iref(broken)}, by the same skill at half the level, in half the hours, for a quarter of what making one takes.</p>` : ""}
    ${itemEffect(d) ? `<p>${itemEffect(d)}</p>` : ""}
    ${notes.length ? `<ul class="plain">${notes.join("")}</ul>` : ""}
    ${fits.length ? `<div><b>For:</b> ${fits.join(", ")}</div>` : ""}
    ${fitted.length ? `<div><b>Takes:</b> ${fitted.join(", ")}</div>` : ""}
    ${made.length ? `<h5>Made</h5><ul class="plain">${more(made, 6)}</ul>` : ""}
    ${Object.keys(grows).length || yards.length ? `<h5>Gathered</h5><div>${Object.entries(grows).map(([pl, [n, max, sk]]) => `${esc(pl)} <span class="muted">(${Math.floor(n)}/${max}, ${esc(sk)})</span>`).concat(yards).join(", ")}</div>` : ""}
    ${loot.length ? `<div><b>From:</b> ${loot.join(", ")}</div>` : ""}
    ${used.length ? `<h5>Used in · ${used.length}</h5><ul class="plain">${more(used, 8)}</ul>` : ""}
    ${built.length ? `<h5>Builds</h5><div>${built.join(", ")}</div>` : ""}
    ${stalls.length ? `<h5>For sale</h5><ul class="plain">${stalls.map((s) => `<li>${s}</li>`).join("")}</ul>` : ""}
    <h5>In the valley · ${total.toLocaleString("en")}</h5>${held.length ? `<ul class="plain">${more(held.map(([n, who]) => `<li>${n.toLocaleString("en")} · ${who}</li>`), 8)}</ul>` : "<div class='muted'>none anywhere</div>"}`;
}

function buildingInfo(k) {
  const d = wiki.buildings?.[k] || {};
  const made = Object.entries(wiki.recipes || {}).filter(([, r]) => r.station === k).map(([id, r]) => `<li>${recipeLine(id, r)}</li>`);
  const stands = Object.values(state.places).map((p) => [p, p.buildings.filter((b) => b.kind === k)]).filter(([, bs]) => bs.length)
    .map(([p, bs]) => `${esc(p.name)}${bs.length > 1 ? ` ×${bs.length}` : ""} <span class="muted">(${[...new Set(bs.map((b) => b.faction ? state.factions[b.faction]?.name || b.faction : "common"))].map(esc).join(", ")})</span>`);
  const needs = [(d.requires || []).length && `needs ${d.requires.map((r) => bref(r)).join(", ")}`, d.min_skill && `building ${d.min_skill}+`, d.factions?.length && `only ${people(d.factions)}`].filter(Boolean).join("; ");
  return `<h4>${esc(bname(k))}</h4><div class="muted">${d.work ? `${d.work}h of work` : ""}${needs ? " · " + needs : ""}</div>
    ${d.cost ? `<div><b>Costs:</b> ${ibag(d.cost)}</div>` : ""}
    ${buildingEffect(d) ? `<p>${buildingEffect(d)}</p>` : ""}
    ${d.note ? `<p class="muted">${esc(d.note)}</p>` : ""}
    ${made.length ? `<h5>Made here · ${made.length}</h5><ul class="plain">${more(made, 10)}</ul>` : ""}
    <h5>Standing</h5><div>${stands.join(", ") || "<span class='muted'>none yet</span>"}</div>`;
}

function creatureInfo(k) {
  const w = wiki.creatures?.[k], m = state.creature_kinds?.[k] || wiki.world?.creatures?.[k];
  const now = {};
  for (const c of state.creatures || []) if (c.kind === k) now[c.place] = (now[c.place] || 0) + 1;
  const where = Object.entries(now).sort((a, b) => b[1] - a[1]).map(([p, n]) => `${esc(state.places[p]?.name || p)}${n > 1 ? ` ×${n}` : ""}`);
  const d = w || m || {};
  const facts = [d.strength != null && `strength ${d.strength}`, d.undead && "undead", d.beast && "beast", d.game && "game", w ? "wild" : "a minion"].filter(Boolean).join(" · ");
  return `<h4>${esc(d.name || cname(k))}</h4><div class="muted">${facts}</div>
    ${w?.haunts?.length ? `<div><b>Haunts:</b> ${esc(w.haunts.join(", "))}</div>` : ""}
    ${w?.loot ? `<div><b>Leaves:</b> ${ibag(w.loot)}</div>` : ""}
    ${w?.tame ? `<div><b>Tamed</b> with ${ibag(w.tame.bait)} into ${cref(w.tame.into)}${w.tame.skill ? ` (husbandry ${w.tame.skill})` : ""}</div>` : ""}
    ${m?.upkeep && Object.keys(m.upkeep).length ? `<div><b>Keep:</b> ${ibag(m.upkeep)} a day</div>` : ""}
    ${m?.gathers?.length ? `<div><b>Gathers:</b> ${esc(m.gathers.join(", "))}${m.carry ? `, carries ${m.carry}` : ""}</div>` : ""}
    ${m?.remains ? `<div><b>Remains:</b> ${ibag(m.remains)}</div>` : ""}
    ${m?.leash ? `<div class="muted">Goes ${m.leash}h from home or a shrine</div>` : ""}
    ${w?.note || m?.note ? `<p class="muted">${esc(w?.note || m?.note)}</p>` : ""}
    <h5>Now · ${(state.creatures || []).filter((c) => c.kind === k).length}</h5><div>${where.join(", ") || "<span class='muted'>none about</span>"}</div>`;
}

function infoOpen(kind, id, at, push) {
  if (!wiki || !state) return;
  const el = document.getElementById("info-pop") || document.body.appendChild(Object.assign(document.createElement("div"), { id: "info-pop", className: "info-pop" }));
  if (push && info.stack.length) info.stack.push([kind, id]); else info.stack = [[kind, id]];
  const body = { item: itemInfo, building: buildingInfo, creature: creatureInfo }[kind]?.(id);
  if (!body) return;
  el.innerHTML = `<div class="info-acts">${info.stack.length > 1 ? `<button data-info-back>←</button>` : ""}<button data-info-close>×</button></div>${body}`;
  el.hidden = false;
  el.scrollTop = 0;
  if (at) {
    const w = el.offsetWidth, h = el.offsetHeight;
    el.style.left = `${Math.max(8, Math.min(at.x + 14, innerWidth - w - 8))}px`;
    el.style.top = `${Math.max(8, Math.min(at.y - 20, innerHeight - h - 8))}px`;
  }
}
const infoClose = () => { const el = document.getElementById("info-pop"); if (el) el.hidden = true; info.stack = []; };

document.addEventListener("click", (e) => {
  const pop = document.getElementById("info-pop");
  if (e.target.closest("[data-info-close]")) return infoClose();
  if (e.target.closest("[data-info-back]")) { info.stack.pop(); const [k, id] = info.stack.pop(); return infoOpen(k, id, null, true); }
  const a = e.target.closest("[data-info]");
  if (a) {
    e.preventDefault();
    e.stopPropagation();
    const [kind, ...id] = a.dataset.info.split(":");
    const inside = pop && !pop.hidden && pop.contains(a);
    return infoOpen(kind, id.join(":"), inside ? null : { x: e.clientX, y: e.clientY }, inside);
  }
  if (pop && !pop.hidden && !pop.contains(e.target)) infoClose();
}, true);
document.addEventListener("keydown", (e) => {
  const pop = document.getElementById("info-pop");
  if (e.key === "Escape" && pop && !pop.hidden) { infoClose(); e.stopImmediatePropagation(); }
}, true);
