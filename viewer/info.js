// A small card over anything: a click on an item, building, creature, person, people or place named
// anywhere in the viewer tells what it is, how it is made and used, where it grows or roams, who
// holds it now, who someone is and what they are at. Links inside it open the next one, and ← steps back.

const info = { stack: [] };

// A work ("greataxe@3", src/content.rs Work): a grandmaster's of the old kind, named by its maker and
// glowing by its tier, or a rolled piece (magic, rare, unique) named for its powers, coloured by its rarity.
const TIERS = ["", "masterwork", "exceptional", "legendary"];
const RARITY = ["", "magic", "rare", "unique"];
const work = (k) => (k.includes("@") ? state?.works?.[k] : null);
const iname = (k) => work(k)?.name || (work(k) ? `${work(k).maker}'s ${TIERS[work(k).tier]} ${iname(work(k).item)}` : wiki?.items?.[k]?.name || (k.startsWith("broken_") ? "broken " + iname(k.slice(7)) : k.replace(/_/g, " ")));
const shine = (w) => (w.rarity ? " rar" + w.rarity : " glow" + w.tier);
// What each rolled power does, in the engine's words (content/affixes.json stat, src/combat.rs).
const STATS = {
  power_pct: (v) => `+${v}% strength`, power: (v) => `+${v} strength`, dmg: (v) => `+${v} harm`, hit: (v) => `+${v} to hit`,
  fire: (v) => `+1–${v} fire harm`, cold: (v) => `+1–${v} cold harm`, lightning: (v) => `+1–${v} lightning harm`, holy: (v) => `+1–${v} holy harm to the dead`,
  poison: (v) => `poisons 1–${v} a round for 3 rounds`, bleed: (v) => `wounds bleed 1–${v} a round for 3 rounds`, pierce: (v) => `goes through ${v} of armour`,
  drains_pct: (v) => `drinks ${v}% of the harm as life`, crit: (v) => `telling blows ${v} sooner`, crit_pct: (v) => `+${v}% harm on a telling blow`, double: (v) => `${v}% a second blow`,
  slay_beast: (v) => `+${v}% harm to beasts`, slay_undead: (v) => `+${v}% harm to the dead`, slay_man: (v) => `+${v}% harm to people`, reach: () => "strikes in the opening round",
  resist_fire: (v) => `resists fire ${v}%`, resist_cold: (v) => `resists cold ${v}%`, resist_lightning: (v) => `resists lightning ${v}%`, resist_poison: (v) => `resists poison ${v}%`, resist_all: (v) => `resists all ${v}%`,
  hp: (v) => `+${v} health in a fight`, regen: (v) => `heals ${v} a round`, thorns: (v) => `thorns 1–${v} to who strikes close`, deflect: (v) => `−${v} harm from each blow`, evade: (v) => `dodges ${v}% of blows`,
  bulk: (v) => `${v} lighter to wear`, heal_h: (v) => `heals ${v} an hour`, stealth: (v) => `+${v} stealth`, deft: (v) => `+${v} stealing`, charm: (v) => `+${v} charm`, haggle: (v) => `+${v} haggling`,
  carry: (v) => `+${v} carrying`, work_pct: (v) => `works ${v}% faster`, wear_pct: (v) => (v >= 100 ? "never wears" : `wears ${v}% slower`),
};
const statLine = (w, k, v) => (k.startsWith("gift_") ? `✦ ${esc(wiki?.uniques?.[w.unique]?.about || k.slice(5).replace(/_/g, " "))}` : STATS[k] ? STATS[k](v) : `${esc(k.replace(/_/g, " "))} ${v}`);
const bname = (k) => wiki?.buildings?.[k]?.name || k.replace(/_/g, " ");
const cname = (k) => wiki?.creatures?.[k]?.name || k.replace(/_/g, " ");
const NAMES = { item: iname, building: bname, creature: cname, person: (k) => state.characters[k]?.name || k, people: (k) => state.factions[k]?.name || k, place: (k) => state.places[k]?.name || k };
// A relic wears its 🏆 wherever it is named: the four of Nagash looked like any armour and blade.
const relicMark = (k) => wiki?.items?.[k]?.renown ? ` <span title="relic: ${wiki.items[k].renown} renown">🏆</span>` : "";
const ref = (kind, id, label) => `<a class="ref${kind === "item" && work(id) ? shine(work(id)) : ""}" data-info="${kind}:${esc(id)}">${label ?? esc(NAMES[kind](id))}${kind === "item" ? relicMark(id) : ""}</a>`;
const pref = (k, label) => ref("person", k, label);
const fref = (k, label) => ref("people", k, label);
const plref = (k, label) => ref("place", k, label);
const iref = (k, label) => ref("item", k, label);
const bref = (k, label) => ref("building", k, label);
const cref = (k, label) => ref("creature", k, label);
// A recipe's name opens what it makes: "pit saw" in a saw pit's list did nothing.
const rref = (id) => { const r = wiki.recipes[id], out = Object.keys(r.outputs || {})[0], n = esc(id.replace(/_/g, " ")); return r.creature ? cref(r.creature, n) : out ? iref(out, n) : n; };
const BOONS = { work: "gather, craft and build ×1.3", sated: "hunger stands still", vigour: "tire at half pace", mend: "heal 2 more an hour", fight: "+1 to hit and harm in fights" };
const ibag = (b) => Object.entries(b || {}).map(([k, n]) => `${n} ${k === "coins" ? "coins" : iref(k)}`).join(", ") || "—";

// What the rarer item powers do, in the engine's words (src/content.rs).
const ITEM_NOTES = {
  renown: (d) => `🏆 A relic: carried by one of a people or kept in its store, it adds ${d.renown} to their renown.`,
  drawn: "Drawn fresh where it is found: a settlement with a source of it does not store it.",
  herd: (d) => `Livestock: kept in its people's store at home, penned in a ${bref(d.herd.pen)}; ${Object.keys(d.herd.eats || {}).length ? `eats ${Object.entries(d.herd.eats).map(([k, n]) => `${n} ${iname(k)}`).join(", ")} from the store at dawn` : "grazes"}${d.herd.gives ? `, gives ${d.herd.gives} a dawn into its pen` : ""}, and breeds while the pens have room.`,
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
  boons: (d) => `Eaten, for some hours: ${Object.entries(d.boons).map(([k, h]) => `${BOONS[k] || k} ${h}h`).join(", ")}.`,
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
  const w = work(k);
  if (w?.rarity) {
    const day = Math.floor(w.tick / 24) + 1;
    return `<h4 class="${shine(w).trim()}">${esc(iname(k))}</h4><div class="muted">${RARITY[w.rarity]}${w.grand ? ", a treasure" : ""} · ${w.maker ? `made by ${esc(w.maker)}` : "found as spoils"} on Day ${day}</div>
      <ul class="plain affixes">${Object.entries(w.mods || {}).map(([s, v]) => `<li>${statLine(w, s, v)}</li>`).join("")}</ul>
      <div>Of its kind: ${iref(w.item)}</div>
      <h5>Held by</h5><ul class="plain">${holders(k).map(([n, who]) => `<li>${n} · ${who}</li>`).join("") || "<li class='muted'>no one known</li>"}</ul>`;
  }
  if (w) {
    const day = Math.floor(w.tick / 24) + 1;
    return `<h4 class="glow${w.tier}">${esc(iname(k))}</h4><div class="muted">a master's work, made on Day ${day}</div>
      <p>${{ 1: "A masterwork (a master from 60 makes some, a grandmaster at 100 all): a third better than a plain one and wears half as fast.", 2: "Exceptional, one in ten of a grandmaster's works: 60% better, wears a quarter as fast, and counts as a treasure for its people's renown.", 3: "Legendary, one in fifty of a grandmaster's works: twice as good, never breaks, a treasure of great worth." }[w.tier]}</p>
      <div>Of its kind: ${iref(w.item)}</div>
      <h5>Held by</h5><ul class="plain">${holders(k).map(([n, who]) => `<li>${n} · ${who}</li>`).join("") || "<li class='muted'>no one known</li>"}</ul>`;
  }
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
  return `<h4>${esc(iname(k))}${relicMark(k)}</h4><div class="muted">${facts}</div>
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
  const made = Object.entries(wiki.recipes || {}).filter(([, r]) => r.station === k)
    .map(([id, r]) => `<li><b>${rref(id)}</b> ${ibag(r.inputs)} → ${r.creature ? "a " + cref(r.creature) : r.feast ? "a feast" : ibag(r.outputs)} <span class="muted">· ${esc(r.skill)}${r.min_skill ? " " + r.min_skill : ""} · ${r.hours}h${r.factions?.length ? " · only " + people(r.factions) : ""}</span></li>`);
  const stands = Object.values(state.places).map((p) => [p, p.buildings.filter((b) => b.kind === k)]).filter(([, bs]) => bs.length)
    .map(([p, bs]) => `${esc(p.name)}${bs.length > 1 ? ` ×${bs.length}` : ""} <span class="muted">(${[...new Set(bs.map((b) => b.faction ? state.factions[b.faction]?.name || b.faction : "common"))].map(esc).join(", ")})</span>`);
  const needs = [(d.requires || []).length && `needs ${d.requires.map((r) => bref(r)).join(", ")}`, d.min_skill && `building ${d.min_skill}+`, d.factions?.length && `only ${people(d.factions)}`].filter(Boolean).join("; ");
  return `<h4>${esc(bname(k))}</h4><div class="muted">${d.work ? `${d.work}h of work` : ""}${needs ? " · " + needs : ""}</div>
    ${d.cost ? `<div><b>Costs:</b> ${ibag(d.cost)}</div>` : ""}
    ${buildingEffect(d, k) ? `<p>${buildingEffect(d, k)}</p>` : ""}
    ${d.note ? `<div class="muted">${buildingNote(d.note)}</div>` : ""}
    ${made.length ? `<h5>Made here · ${made.length}</h5><ul class="plain">${made.join("")}</ul>` : ""}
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
    ${w?.tame ? `<div><b>Tamed</b> with ${ibag(w.tame.bait)} into ${(wiki?.items?.[w.tame.into] ? iref : cref)(w.tame.into)}${w.tame.skill ? ` (husbandry ${w.tame.skill})` : ""}</div>` : ""}
    ${m?.upkeep && Object.keys(m.upkeep).length ? `<div><b>Keep:</b> ${ibag(m.upkeep)} a day</div>` : ""}
    ${m?.gathers?.length ? `<div><b>Gathers:</b> ${esc(m.gathers.join(", "))}${m.carry ? `, carries ${m.carry}` : ""}</div>` : ""}
    ${m?.remains ? `<div><b>Remains:</b> ${ibag(m.remains)}</div>` : ""}
    ${m?.leash ? `<div class="muted">Goes ${m.leash}h from home or a shrine</div>` : ""}
    ${w?.note || m?.note ? `<p class="muted">${esc(w?.note || m?.note)}</p>` : ""}
    <h5>Now · ${(state.creatures || []).filter((c) => c.kind === k).length}</h5><div>${where.join(", ") || "<span class='muted'>none about</span>"}</div>`;
}

function personInfo(k) {
  const c = state.characters[k];
  if (!c) return "";
  const a = c.activity, skills = Object.entries(c.skills || {}).map(([s, x]) => [s, level(x)]).filter(([, l]) => l > 0).sort((x, y) => y[1] - x[1]).slice(0, 6);
  const doing = !c.alive ? `☠️ ${deathOf(c)}` : c.asleep ? "asleep" : esc(a?.label || "idle");
  const where = a?.action?.verb === "move" ? `on the road to ${plref(a.action.to)}` : `at ${plref(c.place)}`;
  return `<div class="info-who">${faceOf(c)}<div><h4>${esc(c.name)}</h4><div class="muted">${titleOf(c) ? esc(titleOf(c)) + " · " : ""}${fref(c.faction)}${c.leader ? " 👑" : ""} · ${esc(c.species)}</div></div></div>
    <div>${c.alive ? where + " · " : ""}${doing}</div>
    ${a?.why && c.alive ? `<div class="why">“${esc(a.why)}”</div>` : ""}
    ${c.alive ? `<div class="muted">health ${Math.round(c.health)} · hunger ${Math.round(c.hunger)} · ${c.coins} coins</div>` : ""}
    ${c.professions?.length ? `<div><b>Trades:</b> ${c.professions.map(esc).join(", ")}</div>` : ""}
    ${skills.length ? `<div><b>Best at:</b> ${skills.map(([s, l]) => `${esc(s)} ${l}`).join(", ")}</div>` : ""}
    ${c.fighting ? `<div><b>Fights with</b> ${c.fighting.gear.map((g) => iref(g)).join(", ") || "bare hands"}<div class="muted">${esc(c.fighting.odds)}</div></div>` : ""}
    ${c.mind?.plan ? `<h5>Plan</h5><div>${esc(c.mind.plan)}</div>` : ""}
    <div class="info-go">${c.alive ? `<button data-info-go="follow:${esc(k)}">👁 On the map</button>` : ""}<button data-info-go="page:${esc(k)}">Full page →</button></div>`;
}

function peopleInfo(k) {
  const f = state.factions[k];
  if (!f) return "";
  const members = Object.values(state.characters).filter((c) => c.alive && c.faction === k).sort((a, b) => b.leader - a.leader || a.name.localeCompare(b.name));
  const land = Object.entries(state.places).filter(([, p]) => p.owner === k).map(([id]) => plref(id));
  const kinds = {};
  for (const m of state.creatures || []) if (m.faction === k) kinds[m.kind] = (kinds[m.kind] || 0) + 1;
  const minions = Object.values(kinds).reduce((s, n) => s + n, 0);
  const stock = Object.entries(f.stockpile || {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
  const truces = Object.entries(f.truces || {}).filter(([, t]) => t > state.tick).map(([id]) => fref(id));
  const buildings = Object.values(state.places).reduce((s, p) => s + p.buildings.filter((b) => b.faction === k).length, 0);
  const creed = f.creed || wiki.creeds?.[k]?.text;
  return `<h4>${sig(k)}${esc(f.name)}</h4><div class="muted">${esc(f.governance)} · home ${plref(f.home)}${state.places[f.home]?.plots_total ? ` (${plotsText(state.places[f.home])})` : ""}${f.renown ? ` · 🏆 renown ${f.renown}` : ""}${f.exiled ? " · in exile" : ""}${f.shelter > state.tick ? ` · 🛡 sheltered till Day ${Math.floor(f.shelter / 24) + 1}` : ""}${f.treasury === undefined ? "" : ` · treasury ${f.treasury} coins`} · ${buildings} buildings</div>
    ${land.length ? `<div><b>Land:</b> ${land.join(", ")}</div>` : ""}
    <div><b>At war with:</b> ${(f.hostile || []).map((h) => fref(h)).join(", ") || "nobody"}</div>
    ${f.allies?.length ? `<div><b>Allies:</b> ${f.allies.map((x) => fref(x) + (f.secret?.includes(x) ? " (in secret)" : "")).join(", ")}</div>` : ""}
    ${truces.length ? `<div><b>Truce:</b> ${truces.join(", ")}</div>` : ""}
    ${creed ? `<h5>Creed</h5><div class="why">${esc(creed)}</div>` : ""}
    ${f.course ? `<h5>🧭 Course <span class="muted">from its players</span></h5><div class="why">${esc(f.course.text)}</div>` : ""}
    ${f.aims?.length ? `<h5>Aims</h5><ol class="laws">${f.aims.map((l) => `<li>${esc(l.text)}</li>`).join("")}</ol>` : ""}
    ${f.intel?.length || f.rumours?.length ? `<h5>🕯 What your folk know · ${(f.intel?.length || 0) + (f.rumours?.length || 0)}</h5><ul class="laws">${(f.rumours || []).map((r) => `<li><span class="muted">Rumour at ${plref(r.place)}:</span> ${esc(r.text)}</li>`).join("")}${(f.intel || []).slice(0, 20).map((i) => `<li><span class="muted">Day ${Math.floor(i.tick / 24) + 1}, ${pref(i.held_by)}${i.told_by ? `, told by ${pref(i.told_by)}` : ""}:</span> ${esc(i.text)}</li>`).join("")}</ul>` : ""}
    ${f.laws?.length ? `<h5>Laws</h5><ol class="laws">${f.laws.map((l) => `<li>${esc(l.text)}</li>`).join("")}</ol>` : ""}
    <h5>Members · ${members.length}</h5><div>${members.map((c) => pref(c.id) + (c.leader ? " 👑" : "")).join(", ") || "<span class='muted'>nobody left</span>"}</div>
    ${minions ? `<h5>Minions · ${minions}</h5><div>${Object.entries(kinds).map(([m, n]) => `${n} ${cref(m)}`).join(", ")}</div>` : ""}
    ${stock.length || f.treasury ? `<h5>Stockpile · ${stock.reduce((s, [, n]) => s + n, 0).toLocaleString("en")}${f.treasury ? ` · ${f.treasury.toLocaleString("en")} coins` : ""}</h5><div>${stock.slice(0, 12).map(([i, n]) => `${n.toLocaleString("en")} ${iref(i)}`).join(", ")}${stock.length > 12 ? `, and ${stock.length - 12} more kinds` : ""}</div>` : ""}`;
}

function placeInfo(k) {
  const p = state.places[k];
  if (!p) return "";
  const home = Object.entries(state.factions).find(([, f]) => f.home === k)?.[0];
  const here = Object.values(state.characters).filter((c) => c.alive && c.place === k);
  const sum = {};
  for (const r of p.resources) { const t = (sum[r.item] ||= [0, 0]); t[0] += r.stock; t[1] += r.max; }
  const kinds = {}, beasts = {};
  for (const b of p.buildings) kinds[b.kind] = (kinds[b.kind] || 0) + 1;
  for (const m of state.creatures || []) if (m.place === k) beasts[m.kind] = (beasts[m.kind] || 0) + 1;
  const stalls = Object.entries(state.stalls || {}).filter(([, s]) => s.place === k).map(([o, s]) => `${esc(s.name || "a stall")} <span class="muted">(${pref(o)})</span>`);
  const roads = (state.routes || []).filter((r) => r.includes(k)).map((r) => plref(r[0] === k ? r[1] : r[0]));
  const notices = (p.notices || []).slice(-3).reverse();
  return `<h4>${esc(p.name)}</h4><div class="muted">${esc(p.kind)}${home ? ` · home of ${fref(home)}` : ""}${p.owner && p.owner !== home ? ` · land of ${fref(p.owner)}` : p.owner ? "" : " · no people's land"}${occText(p)}${p.plots_total ? ` · ${plotsText(p)}` : ""}</div>
    ${p.description ? `<p class="why">${esc(p.description)}</p>` : ""}
    <h5>Here · ${here.length}</h5><div>${here.map((c) => pref(c.id)).join(", ") || "<span class='muted'>nobody</span>"}</div>
    ${Object.keys(sum).length ? `<h5>To gather</h5><div>${Object.entries(sum).map(([i, [n, max]]) => `${iref(i)} <span class="muted">${Math.floor(n)}/${max}</span>`).join(", ")}</div>` : ""}
    ${p.buildings.length ? `<h5>Buildings · ${p.buildings.length}</h5><div>${Object.entries(kinds).map(([b, n]) => bref(b) + (n > 1 ? ` ×${n}` : "")).join(", ")}</div>` : ""}
    ${p.sites?.length ? `<div><b>Going up:</b> ${p.sites.map((x) => `${bref(x.kind)} <span class="muted">${Math.round((100 * x.work_done) / x.work_needed)}%</span>`).join(", ")}</div>` : ""}
    ${Object.keys(beasts).length ? `<h5>Creatures</h5><div>${Object.entries(beasts).map(([b, n]) => `${n} ${cref(b)}`).join(", ")}</div>` : ""}
    ${stalls.length ? `<h5>Stalls</h5><div>${stalls.join(", ")}</div>` : ""}
    ${Object.keys(p.ground || {}).length ? `<h5>On the ground</h5><div>${ibag(p.ground)}</div>` : ""}
    ${notices.length ? `<h5>Notices</h5><ul class="plain">${notices.map((n) => `<li>“${clip(n.text, 160)}” <span class="muted">— ${pref(n.by)}</span></li>`).join("")}</ul>` : ""}
    ${roads.length ? `<h5>Roads to</h5><div>${roads.join(", ")}</div>` : ""}
    <div class="info-go"><button data-info-go="place:${esc(k)}">Step in on the map →</button></div>`;
}

// Names in a line of text (an event, a deed) as links: people, peoples, places and goods.
const linker = { key: "", re: null, map: {} };
function linkText(text) {
  const s = esc(text);
  if (!state || !wiki) return s;
  const key = `${Object.keys(state.characters).length}:${Object.keys(state.places).length}:${Object.keys(wiki.items || {}).length}`;
  if (linker.key !== key) {
    const map = {};
    // Short item names (ale) would light up half the words.
    for (const [id, d] of Object.entries(wiki.items || {})) if (d.name?.length > 3) map[esc(d.name)] = ["item", id];
    for (const [id, p] of Object.entries(state.places)) map[esc(p.name)] = ["place", id];
    for (const [id, f] of Object.entries(state.factions)) map[esc(f.name)] = ["people", id];
    // A player's new character may take the name of their dead one: the living one is linked.
    for (const [id, c] of Object.entries(state.characters).sort(([, a], [, b]) => a.alive - b.alive)) map[esc(c.name)] = ["person", id];
    const names = Object.keys(map).sort((a, b) => b.length - a.length).map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    Object.assign(linker, { key, map, re: names.length ? new RegExp(`(?<![\\w-])(${names.join("|")})(?![\\w-])`, "g") : null });
  }
  return linker.re ? s.replace(linker.re, (m) => ref(...linker.map[m], m)) : s;
}

function infoOpen(kind, id, at, push) {
  if (!wiki || !state) return;
  const el = document.getElementById("info-pop") || document.body.appendChild(Object.assign(document.createElement("div"), { id: "info-pop", className: "info-pop" }));
  if (push && info.stack.length) info.stack.push([kind, id]); else info.stack = [[kind, id]];
  const body = { item: itemInfo, building: buildingInfo, creature: creatureInfo, person: personInfo, people: peopleInfo, place: placeInfo }[kind]?.(id);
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
  const go = e.target.closest("[data-info-go]");
  if (go) {
    const [what, id] = go.dataset.infoGo.split(":");
    infoClose();
    if (what === "page") return openPerson(id);
    document.querySelector('#tabs button[data-tab="map"]').click();
    return what === "place" ? enterPlace(id) : followPerson(id);
  }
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
