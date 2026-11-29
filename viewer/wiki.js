// The wiki: how the valley works. The tables are read from the game's own
// content files, so what Logos adds shows here at once; the rules are in rules.md.

const WIKI_FILES = ["items", "recipes", "buildings", "explore", "creeds", "sigils", "world", "caravan", "professions", "creatures", "looks", "spells", "natures", "uniques"];
let wiki = null;

async function loadWiki() {
  const got = await Promise.all(WIKI_FILES.map((f) => fetch(`content/${f}.json`, { cache: "no-cache" }).then((r) => (r.ok ? r.json() : null)).catch(() => null)));
  wiki = Object.fromEntries(WIKI_FILES.map((f, i) => [f, got[i]]));
  RULES = rulesOf(await fetch("rules.md", { cache: "no-cache" }).then((r) => (r.ok ? r.text() : "")).catch(() => ""));
  // A short guide for players in the browser, open above the rules (the user, Nov 15 2026).
  GUIDE = rulesOf(await fetch("players.md", { cache: "no-cache" }).then((r) => (r.ok ? r.text() : "")).catch(() => ""));
}

const wname = (id) => wiki.items?.[id]?.name || id.replace(/_/g, " ");
const wbag = (b) => ibag(b);
const people = (ids) => (ids || []).map((f) => esc(state?.factions?.[f]?.name || f)).join(", ");

function itemEffect(d) {
  const e = [];
  if (d.hunger) e.push(`feeds ${d.hunger}`);
  if (d.thirst) e.push(`quenches ${d.thirst}`);
  if (d.heal) e.push(`heals ${d.heal}`);
  if (d.work) e.push(`${(d.skills || []).join("/")} ×${d.work}`);
  if (d.power) e.push(`+${d.power} strength${d.kind === "armor" ? " (armour)" : ""}${d.bulk ? `, heavy ${d.bulk}` : ""}${d.light ? ", a small blade for backstabs" : ""}${d.reach ? ", long" : ""}${d.two_hands ? ", two hands" : ""}${d.parry ? `, +${d.parry} guard` : ""}${d.pierce ? `, pierces ${d.pierce}` : ""}${d.hews ? ", hews shields" : ""}`);
  if (d.picks) e.push(`steal ×${d.picks} from a stockpile`);
  if (d.sleep) e.push(`sleep ${d.sleep}h when slipped into food`);
  if (d.harm) e.push(`${d.harm} harm when slipped into food`);
  if (d.fever) e.push("brings on a fever");
  if (d.carry) e.push(`+${d.carry} pack room`);
  if (d.scales) e.push("scales walls in a raid");
  if (d.locks) e.push("locks a stockpile");
  if (d.spoils) e.push(`rots ${Math.round(d.spoils * 100)}% a day`);
  if (d.wear) e.push(`${Math.round(d.wear * 100)}% to break per use`);
  if ((d.weight || 1) !== 1) e.push(`weight ${d.weight}`);
  return e.join("; ");
}

// Raising a building a level from `level`, as the engine asks it (World::upgrade_cost): its cost
// times the level, or doubling each level for walls and halls that open plots; its work times the level.
const levelsUp = (d) => d.housing || d.minion_capacity || d.storage || d.defense || d.plots || d.station || d.resource;
const upgradeText = (d, level) => {
  const m = d.plots > 0 ? 2 ** level : level;
  return `${wbag(Object.fromEntries(Object.entries(d.cost || {}).map(([k, v]) => [k, v * m])))}, ${d.work * level}h`;
};

function buildingEffect(d, kind) {
  const e = [];
  if (d.storage) e.push(`+${d.storage} stockpile room a level (at home)`);
  if (d.housing) e.push(`houses ${d.housing} (at home)`);
  if (d.defense) e.push(`+${d.defense} defence`);
  if (d.plots) e.push(`takes no plot, opens ${d.plots}`);
  if (d.minion_capacity) e.push(`keeps ${d.minion_capacity} minions`);
  if (d.station && d.station !== kind) e.push(`workshop: ${esc(d.station)}`);
  if (d.resource) e.push(`yields ${d.resource.regen_per_day} ${esc(wname(d.resource.item))} a day (holds ${d.resource.max})`);
  return e.join("; ");
}

// A building's note is written for the characters: Logos adds each new recipe to it as one more
// clause after a semicolon, by its id (forge_hoops). Shown as a list, with ids and item names as words
// and items as links (the forge's ran 1000 characters in one line).
let noteNames;
function noteText(text) {
  if (!noteNames) {
    const m = {};
    for (const [id, d] of Object.entries(wiki.items || {})) { m[id] = ["item", id]; if (d.name) m[d.name] = ["item", id]; }
    for (const id of Object.keys(wiki.recipes || {})) m[id] ??= ["recipe", id];
    const keys = Object.keys(m).sort((a, b) => b.length - a.length).map((k) => k.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    noteNames = [m, new RegExp(`\\b(${keys.join("|")})(s?)\\b`, "g")];
  }
  const [m, re] = noteNames;
  let out = "", at = 0;
  for (const x of text.matchAll(re)) {
    const [kind, id] = m[x[1]], word = x[1].replace(/_/g, " ") + x[2];
    out += esc(text.slice(at, x.index)) + (kind === "item" ? iref(id, esc(word)) : `<b>${esc(word)}</b>`);
    at = x.index + x[0].length;
  }
  return out + esc(text.slice(at));
}
function buildingNote(note) {
  const parts = [""];
  let depth = 0;
  for (const ch of note || "") {
    depth += ch === "(" ? 1 : ch === ")" ? -1 : 0;
    if (ch === ";" && depth <= 0) parts.push(""); else parts[parts.length - 1] += ch;
  }
  const [lead, ...rest] = parts.map((x) => x.trim()).filter(Boolean);
  return lead ? `<div>${noteText(lead)}</div>${rest.length ? `<ul class="note">${rest.map((c) => `<li>${noteText(c)}</li>`).join("")}</ul>` : ""}` : "";
}

const table = (head, rows) => `<table class="wiki"><thead><tr>${head.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table>`;

// The rules are written out by hand from the engine and name its numbers, in rules.md (an agent reads
// the same file through the mirror's MCP); a section is "## Title" and its paragraphs, **bold** marked.
let RULES = [], GUIDE = [];
const rulesOf = (md) => md.split(/^## /m).slice(1).map((s) => {
  const [t, ...ps] = s.split(/\n\s*\n/).map((x) => x.trim()).filter(Boolean);
  return [esc(t), ps.map((x) => `<p>${esc(x).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")}</p>`).join("")];
});

function drawWiki() {
  if (!wiki) {
    $("#wiki").innerHTML = "<p class='muted'>Loading…</p>";
    loadWiki().then(drawWiki);
    return;
  }
  const q = ($("#wiki-q")?.value || "").trim().toLowerCase();
  const keep = (row) => !q || row.join(" ").toLowerCase().replace(/<[^>]+>/g, "").includes(q);
  const items = Object.entries(wiki.items || {}).filter(([, d]) => d.kind !== "broken").map(([id, d]) => [iref(id, `<b>${esc(d.name)}</b>`), esc(d.kind), d.value ?? "", itemEffect(d)]).filter(keep);
  const recipes = Object.entries(wiki.recipes || {}).map(([id, r]) => [
    `<b>${esc(id)}</b>`, wbag(r.inputs), r.creature ? `a ${cref(r.creature)}` : r.feast ? "a feast" : wbag(r.outputs),
    `${esc(r.skill)}${r.min_skill ? ` ${r.min_skill}+` : ""}`, r.station ? bref(r.station) : "anywhere", `${r.hours}h`,
    [r.species?.length ? `only ${esc(r.species.join(", "))}` : "", r.factions?.length ? `only ${people(r.factions)}` : ""].filter(Boolean).join("; "),
  ]).filter(keep);
  const buildings = Object.entries(wiki.buildings || {}).map(([id, b]) => [
    bref(id, `<b>${esc(b.name)}</b>`), wbag(b.cost), `${b.work}h`, levelsUp(b) ? `to 2: ${upgradeText(b, 1)}<br>to 3: ${upgradeText(b, 2)}` : `<span class="muted">no levels</span>`, buildingEffect(b, id),
    [(b.requires || []).length ? `needs ${esc(b.requires.join(", "))}` : "", b.min_skill ? `building ${b.min_skill}+` : "", b.species?.length ? `only ${esc(b.species.join(", "))}` : "", b.factions?.length ? `only ${people(b.factions)}` : ""].filter(Boolean).join("; "),
    `<span class="muted">${buildingNote(b.note)}</span>`,
  ]).filter(keep);
  const creatures = Object.entries(wiki.world?.creatures || {}).map(([id, c]) => [cref(id, `<b>${esc(c.name)}</b>`), c.strength, wbag(c.upkeep) === "—" ? "none" : `${wbag(c.upkeep)} a day`, c.leash ? `${c.leash}h from home or a shrine` : "anywhere"]).filter(keep);
  const beasts = Object.entries(wiki.creatures || {}).map(([id, c]) => [cref(id, `<b>${esc(c.name)}</b>`), c.strength, esc((c.haunts || []).join(", ")), wbag(c.loot), c.tame ? `tamed with ${wbag(c.tame.bait)}` : ""]).filter(keep);
  const relics = (wiki.explore?.relics || []).map((r) => [iref(r.item, `<b>${esc(wname(r.item))}</b>`), esc(r.kinds.join(", ")), esc(r.tale), itemEffect(wiki.items?.[r.item] || {})]).filter(keep);
  const veins = (wiki.explore?.veins || []).map((v) => [iref(v.item, `<b>${esc(wname(v.item))}</b>`), v.stock, esc(v.kinds.join(", ")), v.min_skill ? `exploring ${v.min_skill}+` : ""]).filter(keep);
  const factions = Object.entries(state?.factions || {}).map(([fid, f]) => [`${esc(wiki.sigils?.[fid] || f.sigil || "")} ${fref(fid, `<b>${esc(f.name)}</b>`)}`, plref(f.home), esc(f.governance), esc((f.hostile || []).map((h) => state.factions[h]?.name || h).join(", ")), esc(f.creed || wiki.creeds?.[fid]?.text || "")]).filter(keep);
  const trades = Object.entries(wiki.professions || {}).map(([k, d]) => [`<b>${esc(k)}</b>`, esc(d.skills.join(", ")), esc(d.text) + (d.hardy ? " Hardy: its skills give might, which carries heavy armour." : "") + (d.factions?.length ? ` (only ${esc(d.factions.join(", ").replaceAll("_", " "))})` : "")]).filter(keep);
  const rules = RULES.filter(([t, h]) => !q || (t + h).toLowerCase().includes(q));
  $("#wiki").innerHTML = `
    ${q ? "" : GUIDE.map(([t, h]) => `<details class="fold wiki-rule" open><summary>${t}</summary>${h}</details>`).join("")}
    ${rules.map(([t, h]) => `<details class="fold wiki-rule" ${q ? "open" : ""}><summary>${t}</summary>${h}</details>`).join("")}
    <h3>Professions · ${trades.length}</h3>${table(["Profession", "Skills", "Work"], trades)}
    <h3>Peoples</h3>${table(["People", "Home", "Rule", "Enemies", "Creed"], factions)}
    <h3>Buildings · ${buildings.length}</h3>${table(["Building", "Cost", "Work", "Level up", "What it does", "Needs", ""], buildings)}
    <h3>Recipes · ${recipes.length}</h3>${table(["Recipe", "Takes", "Makes", "Skill", "Where", "Time", ""], recipes)}
    <h3>Items · ${items.length}</h3>${table(["Item", "Kind", "Value", "Use"], items)}
    <h3>Minions</h3>${table(["Kind", "Strength", "Keep", "Reach"], creatures)}
    <h3>Beasts and the wild · ${beasts.length}</h3>${table(["Creature", "Strength", "Haunts", "Leaves", ""], beasts)}
    <h3>Spells</h3>${table(["Spell", "Skill", "Burns", "Where", "Does"], Object.entries(wiki.spells || {}).map(([id, d]) => [`<b>${esc(d.name)}</b> <span class="muted">${esc(id)}</span>`, `${esc(d.skill || "necromancy")} ${d.min_skill}+`, wbag(d.reagents), ["terror", "drain"].includes(d.effect) ? "in a fight" : "at anyone, anywhere", esc(d.note)]).filter(keep))}
    <h3>Relics</h3>${table(["Relic", "Found in", "Tale", "Use"], relics)}
    <h3>Veins found by exploring</h3>${table(["Vein", "Holds", "Found in", "Needs"], veins)}`;
}
$("#wiki-q").addEventListener("input", () => wiki && drawWiki());
