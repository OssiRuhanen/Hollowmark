// The realm: one's own people's levers, on the map, as a grand strategy game has its country panels.
// The menu at the map's edge opens a panel: Economy (what its
// works make, rates), Trade (wagons, their routes picked on the map, what they buy and sell,
// the markets' prices), Diplomacy (how it stands with each people, stance, trade, war and peace), War
// (each war's tally and what one would have at its end, land held, who patrols), Workers (its hands:
// what they gather next, their keep, who leaves at dawn), Buildings (its builders and what they could raise,
// the recommended first; 🏗 wishes one for its builders' nights), Spies (webs among
// others and what they open) and People (its course, then one's own folk: follow, whisper, patrol, share, gather). Everything
// goes out as the mailbox takes it (sendMessage), so it is the same on the mirror and on a world served here.

const realm = { tab: "", fid: "", html: "", pick: null, good: "", sent: [], out: Object.assign(document.createElement("span"), { id: "realm-result", className: "muted" }) };
const REALM_TABS = [["economy", "⚒ Economy"], ["workers", "👷 Workers"], ["buildings", "🏗 Buildings"], ["trade", "⚖ Trade"], ["diplomacy", "🤝 Diplomacy"], ["war", "⚔ War"], ["spies", "🕵 Spies"], ["people", "👥 People"], ["council", "📜 Council"]];
// The windows over the map, opened from the same menu: each is a tab of the page.
const WORLD_TABS = [["people", "🧑 Everyone"], ["realms", "🏛 Peoples"], ["chronicle", "📖 Chronicle"], ["logos", "💡 Logos"], ["wiki", "📚 Wiki"], ["join", "🔑 Players"]];
const gname = (k) => wiki?.items?.[k]?.name || String(k).replace(/_/g, " ");
const pname = (pid) => state.places[pid]?.name || String(pid || "").replace(/_/g, " ");
const fname = (fid) => `<b style="color:${factionColor[fid] || "#ccc"}">${sig(fid)}${esc(state.factions[fid]?.name || fid)}</b>`;
const bagText = (b, n = 6) => Object.entries(b || {}).filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k, v]) => `${v} ${esc(gname(k))}`).join(", ");
// A bar from -100 to 100 (or 0 to max), in a colour.
const meter = (v, max, col, from = 0) => `<span class="meter"><i style="left:${from < 0 ? Math.min(50, 50 + (50 * v) / max) : 0}%;width:${from < 0 ? Math.abs((50 * v) / max) : (100 * v) / max}%;background:${col}"></i></span>`;
// Other peoples one deals with: those that keep a market (the Old Wyrm keeps none).
const realmOthers = () => Object.keys(state.factions).filter((o) => o !== realm.fid && state.markets?.[state.factions[o].home]);
const standing = (a, b) => state.relations?.[a < b ? `${a}|${b}` : `${b}|${a}`] || 0;

function realmEconomy(fid, f) {
  const rate = (name, label, max, v) => `<label>${label} <input type="number" name="${name}" min="0" max="${max}" value="${v}" data-was="${v}"></label>`;
  // The keep of its common buildings, a coin a level each day, paid to the townsfolk of its market.
  const keep = Object.values(state.places).flatMap((p) => p.buildings).filter((b) => b.faction === fid && !b.owner).reduce((t, b) => t + (b.level || 1), 0), purse = state.markets?.[f.home]?.purse;
  const keepLine = keep && purse != null ? `<p>🏚 Keep of your buildings <b>${keep}</b> coins a day, paid to your market's townsfolk (their purse ${purse})${f.treasury < keep * 30 ? ` · <span class="bad">${Math.floor((f.treasury || 0) / keep)} days of it in the treasury; what is not kept wears</span>` : ""}</p>` : "";
  // The day's book: yesterday's coin by cause and the store's change, largest first.
  const L = f.ledger || {}, CAUSES = { tax: "tax on sales at home", toll: "tolls", keep: "keep of buildings", market: "coin put to your market's purse", wagons: "wagons' trade", troops: "troops' keep", spies: "spies", other: "other (deposits, deals, fines, tribute)" };
  const flows = Object.entries(L.day || {}).sort((a, b) => b[1] - a[1]), net = flows.reduce((t, [, n]) => t + n, 0), signed = (n) => `<span class="${n > 0 ? "good" : "bad"}">${n > 0 ? "+" : ""}${n}</span>`;
  const stock = Object.entries(L.stock || {}), ins = stock.filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]), outs = stock.filter(([, n]) => n < 0).sort((a, b) => a[1] - b[1]);
  const few = (xs) => xs.slice(0, 8).map(([k, n]) => `${esc(gname(k))} ${signed(n)}`).join(", ") + (xs.length > 8 ? ` <span class="muted">and ${xs.length - 8} more</span>` : "");
  const book = L.day ? `<div class="book"><div><b>Yesterday</b> the treasury ${net ? signed(net) : "stood still"}${flows.length ? ": " + flows.map(([k, n]) => `${CAUSES[k] || k} ${signed(n)}`).join(" · ") : ""}</div>
    <div><span class="muted">Into the store</span> ${ins.length ? few(ins) : "nothing"}</div><div><span class="muted">Out of it</span> ${outs.length ? few(outs) : "nothing"}</div></div>` : `<p class="muted">The day's book opens at the next dawn.</p>`;
  // One's own folk's purses (the user, Nov 24 2026: they asked Logos for them again and again):
  // carried, at their homes and in their chest at the people's home.
  const folk = Object.values(state.characters).filter((c) => c.alive && c.faction === fid && realmMine(c.id)).map((c) => {
    const home = Object.values(state.places).flatMap((p) => p.buildings).filter((b) => b.owner === c.id && b.stash).reduce((t, b) => t + (b.stash.coins || 0), 0), chest = c.chest?.coins || 0;
    return [c, c.coins || 0, home, chest, (c.coins || 0) + home + chest];
  }).sort((a, b) => b[4] - a[4]);
  const purses = folk.length ? `<h4>Your folk's purses</h4><table class="grid"><tr><th></th><th>carrying</th><th>at home</th><th>chest</th><th>all</th></tr>${folk.map(([c, ...n]) => `<tr><td class="left"><a data-act="follow" data-arg="${esc(c.id)}">${esc(c.name)}</a></td>${n.map((v, i) => `<td>${i === 3 ? `<b>${v}</b>` : v || "—"}</td>`).join("")}</tr>`).join("")}${folk.length > 1 ? `<tr><td class="left muted">together</td>${[1, 2, 3, 4].map((i) => `<td>${folk.reduce((t, r) => t + r[i], 0)}</td>`).join("")}</tr>` : ""}</table>` : "";
  // What lies in the store, good by good (the user, Nov 24 2026: players asked Logos what was in it).
  const kept = Object.entries(f.stockpile || {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]), find = (realm.find || "").trim().toLowerCase();
  // A worn tool keeps its wear after an @ in its key: it is named as the tool.
  const gn = (k) => gname(k.split("@")[0]), hits = find ? kept.filter(([k]) => gn(k).toLowerCase().includes(find)) : kept, shown = find || realm.storeAll ? hits : hits.slice(0, 16);
  const store = `<h4>Your store <span class="muted">${kept.reduce((t, [, n]) => t + n, 0)} goods of ${kept.length} kinds</span></h4>
    ${kept.length > 12 ? `<div class="row"><input name="find" data-input="find" placeholder="Find a good…" value="${esc(realm.find || "")}" autocomplete="off">${find ? ` <span class="muted">${hits.length} of ${kept.length}</span>` : ""}</div>` : ""}
    <p class="store">${shown.map(([k, n]) => `<span class="chip">${n} ${esc(gn(k))}</span>`).join(" ") || `<span class="muted">${kept.length ? "none of that" : "bare"}</span>`}${hits.length > shown.length ? ` <a data-act="store-all">all ${hits.length} kinds…</a>` : ""}</p>`;
  // Tallies its counting house bought are owed to the people itself, so no card of its folk shows them.
  const tallies = (state.contracts || []).filter((k) => k.creditor === fid && k.status === "sold").map((k) => `${esc(state.characters[k.debtor]?.name || k.debtor)} ${k.owed?.coins || 0} (#${k.id})`);
  const talliesLine = tallies.length ? `<p>⚖ Tallies bought, taken each dawn till paid: ${tallies.join(", ")}</p>` : "";
  return `<p>💰 Treasury <b>${f.treasury ?? "?"}</b> coins${state.unrest?.[fid] > state.tick ? ` · <b class="bad">unrest: labourers at half pace until ${clock(state.unrest[fid])}</b>` : ""}</p>${talliesLine}${keepLine}${book}
${purses}${store}
    <p class="muted">What your hands gather, their keep and who would leave: <a data-act="tab" data-arg="workers">👷 Workers</a></p>
    <h4>Rates <span class="muted">each one changed goes to your council as a motion</span></h4>
    <div class="row rates">${rate("tax", "Tax %", 50, f.tax ?? 0)}${rate("toll", "Toll c", 50, f.toll ?? 0)} <button data-act="levy">Propose</button></div>
    <details class="fold"><summary class="muted">what the rates do</summary>${rateCards(f)}</details>`;
}

// A people's hands (the user, Nov 16 2026: a window to steer the workers, so they do not just vanish):
// who leaves at dawn and why, each kind's work and keep, and the goods its labourers gather, in the
// order idle ones take them; ▲ 🔒 ▼ are the produce lever.
function realmWorkers(fid, f) {
  const wv = f.work_view || {}, mine = state.creatures.filter((m) => m.faction === fid);
  const leaves = (wv.leaves || []).map((t) => `<li>${esc(t)}</li>`).join("");
  const warn = leaves ? `<div class="bad"><b>⚠ At dawn</b><ul class="plain">${leaves}</ul></div>` : mine.length ? `<p class="good">✓ No one leaves at dawn.</p>` : "";
  const doing = (m) => { const o = m.order || {}; return o.order === "gather" ? `${gname(o.item)} at ${pname(o.place)}` : o.place ? `${o.order} ${pname(o.place)}` : o.order || "idle"; };
  const kinds = (wv.keep || []).map((k) => {
    const what = {};
    for (const m of mine.filter((m) => m.kind === k.kind)) what[doing(m)] = (what[doing(m)] || 0) + 1;
    const days = k.days == null ? "—" : k.days >= 365 ? "a year+" : `<span class="${k.days < 3 ? "bad" : ""}">${k.days} d</span>`;
    return `<tr><td>${k.n} ${cref(k.kind)}</td><td class="left">${Object.entries(what).map(([t, n]) => `${n} ${esc(t)}`).join("<br>")}</td><td>${k.keep.map(esc).join(" or ") || "—"}</td><td>${days}</td></tr>`;
  }).join("");
  const coin = wv.coins_a_day ? ` · 💰 hired hands take <b>${wv.coins_a_day}</b> coins a day; treasury and masters hold ${wv.purse}, ${wv.coin_days} days (under ${wv.reserve_days}, the newest leaves)` : "";
  const find = (realm.find || "").trim().toLowerCase(), all = wv.gather || [], goods = find ? all.filter((g) => gname(g.item).toLowerCase().includes(find)) : all;
  const next = all.find((g) => !g.full && g.want >= 0 && (g.works || g.hours <= wv.reach || g.want > 0));
  // Marked as skills are (the user, Nov 18 2026): ▲ more, 🔒 hold at what the store holds now, ▼ less; a
  // click on the lit one sets it back to normal. Shown as set till the next hour takes it up.
  const rows = goods.map((g) => {
    const key = `produce:${realm.fid}:${g.item}`, now = shownSet(key, g.want > 0 ? "more" : g.want < 0 ? "less" : g.hold != null ? "hold" : "normal");
    const btn = (how, text, tip) => `<button class="${now === how ? "on" : ""}" data-act="produce" data-arg="${esc(g.item)}=${now === how ? "normal" : how}" title="${now === how ? "back to normal" : tip}">${text}</button>`;
    const where = `${esc(g.at)} · ${g.hours}h${g.works ? " · your works" : g.hours > wv.reach && now !== "more" ? ` <span class="muted">(past ${wv.reach}h: only on ▲)</span>` : ""}`;
    const held = `${g.held}${g.hold != null && now === "hold" ? ` <span class="muted">/ ${g.hold}</span>` : ""}${g.full ? ` <span class="muted">${g.hold != null && g.held >= g.hold ? "held" : "full"}</span>` : ""}${now === "less" && g.held < 30 ? ` <span class="bad" title="▼ keeps every hand off it though the store runs low: 🔒 holds it at a count instead">▼ yet low</span>` : ""}`;
    return `<tr><td>${g === next ? "→ " : ""}${esc(gname(g.item))}</td><td>${held}</td><td>${where}</td><td>${g.hands || ""}</td><td class="pick3">${btn("more", "▲", "more: idle hands take it first, from any distance")}${btn("hold", "🔒", `hold: gather only while the store holds under ${g.held}`)}${btn("less", "▼", "less: no hand gathers it, and those at it stop")}${pendingNote(key)}</td></tr>`;
  }).join("");
  const finder = all.length > 8 ? `<div class="row"><input name="find" data-input="find" placeholder="Find a good…" value="${esc(realm.find || "")}" autocomplete="off"> <span class="muted">${find ? `${goods.length} of ${all.length}` : `${all.length} goods`}</span></div>` : "";
  return `${warn}<p>🏠 Lodging <b>${wv.count ?? mine.length}</b> of ${wv.lodging ?? "?"}${coin}</p>
    ${kinds ? `<table class="grid"><tr><th>hands</th><th>doing</th><th>keep each a day</th><th>stores keep them</th></tr>${kinds}</table>` : `<p class="muted">Your people keeps no hands: a builder hires them (hired hands, quarrymen), others raise, swear or tame them.</p>`}
    <h4>Gathering <span class="muted">idle labourers take the top (→): ▲ what you want more of, then your works, then the good the fewest hands gather, then what the store holds least of, within ${wv.reach ?? 8}h of home; they gather till the store is full, or 🔒 holds what it held when marked; ▼ none gathers. A mark sets your hands to work again at once</span></h4>
    ${finder}${rows ? `<table class="grid"><tr><th></th><th>in store</th><th>nearest</th><th>hands</th><th>gather</th></tr>${rows}</table>` : all.length ? `<p class="muted">No good by that name.</p>` : `<p class="muted">None of your hands gathers.</p>`}`;
}

// What a people could raise (the user, Nov 16 2026: builders' skills, the buildings one could build,
// sorted by a recommended value): the engine tries each kind with its best builder (actions::build_view).
function realmBuildings(fid, f) {
  const bv = f.build_view || {}, all = bv.kinds || [], find = (realm.find || "").trim().toLowerCase();
  const paths = bv.paths || [], icon = Object.fromEntries(paths.map((p) => [p.path, p.icon]));
  const builders = (bv.builders || []).map((b) => `<li>${pref(b.id)} <b>${b.level}</b> <span class="muted">at ${esc(b.at)}</span></li>`).join("");
  // A wish with no place (kind) is the row's 🏗; one with a place (kind@place) is set on the map's place card.
  const bare = new Set((bv.wishes || []).filter((w) => !w.includes("@")));
  const can = all.filter((k) => !k.why || k.wish), shown = (realm.allKinds ? all : can).filter((k) => !find || k.name.toLowerCase().includes(find));
  const rows = shown.map((k, i) => {
    const status = k.why ? `<span class="bad" title="${esc(k.why)}">not now</span>` : `<span class="good">✓</span>`;
    const why = k.why ? `<div class="muted small">${esc(k.why)}</div>` : "";
    return `<tr title="${esc(k.note)}"><td class="left">${i < 3 && !k.why && !find ? "★ " : ""}${k.path ? `<span title="${esc(k.path)} path">${esc(icon[k.path] || "")}</span> ` : ""}${bref(k.kind, `<b>${esc(k.name)}</b>`)}${k.standing ? ` <span class="muted">(${k.standing} stand)</span>` : ""}${k.min_skill ? ` <span class="muted">· building ${k.min_skill}</span>` : ""}${k.crafts ? ` <span class="muted">· ${k.crafts} of your crafts</span>` : ""}<div class="muted small">${esc(k.cost)} · at ${esc(k.at)}</div>${why}</td><td>${meter(k.cover, 100, k.cover >= 100 ? "#7a9a5a" : "#b8925a")} ${k.cover}%</td><td>${status}</td><td><button class="${bare.has(k.kind) ? "on" : ""}" data-act="build" data-arg="${esc(k.kind)}=${bare.has(k.kind) ? "off" : "want"}" title="${bare.has(k.kind) ? "no longer wish it" : "wish your builders raise it where it goes best (or pick the place on the map: 🏗 Build here)"}">🏗</button></td></tr>`;
  }).join("");
  const wishes = (bv.wished || []).map((w) => `<li><b>${esc(w.name)}</b> at ${esc(w.at)} <span class="muted small">${esc(w.rising || (w.why ? `not yet: ${w.why}` : "builders are drawn there"))}</span> <button data-act="build" data-arg="${esc(w.wish)}=off" title="no longer wish it">✕</button></li>`).join("");
  const pathRow = (p) => `<tr><td class="left">${p.suited ? "★ " : ""}${esc(p.icon)} <b>${esc(p.name)}</b> <span class="muted">rank</span> <b>${p.rank}</b>${p.pace ? ` <span class="good" title="work at its skills on your own ground">+${p.pace}% work</span>` : ""}
      <div class="muted small">${p.folk.length ? `made for it: ${esc(p.folk.join(", "))}` : "none of your folk keeps its trades"}</div>
      ${p.open.length ? `<div class="small">open: ${esc(p.open.join(", "))}</div>` : ""}${p.next.length ? `<div class="muted small">opens at rank: ${esc(p.next.join(", "))}</div>` : ""}</td>
      <td class="left">${bref(p.hall, esc(p.hall_name))} ${p.hall_level ? `level ${p.hall_level}` : `<span class="muted">none yet</span>`}<div class="muted small">${p.hall_level ? `level ${p.hall_level + 1}` : "laid"}: ${esc(p.next_cost)}</div></td>
      <td><button class="${bare.has(p.hall) ? "on" : ""}" data-act="build" data-arg="${esc(p.hall)}=${bare.has(p.hall) ? "off" : "want"}" title="${p.wish ? "no longer wish it" : "wish your builders raise the hall (or its next level)"}">🏗</button></td></tr>`;
  const near = paths.filter((p) => p.suited || p.rank > 0 || p.wish), far = paths.filter((p) => !near.includes(p));
  const pathRows = near.map(pathRow).join("") + (far.length ? `<tr><td colspan="3" class="left"><details><summary class="muted">${far.length} more paths: ${far.map((p) => esc(p.icon + " " + p.name)).join(", ")}</summary><table class="grid">${far.map(pathRow).join("")}</table></details></td></tr>` : "");
  return `<h4>Paths <span class="muted">what your people grows into: each kind of a path's buildings adds its level to the rank, and its hall rises without end; work at its skills goes faster on your own ground, and its best goods open at ranks. ★ what your folk's trades are made for</span></h4>
    ${pathRows ? `<table class="grid"><tr><th></th><th>hall</th><th></th></tr>${pathRows}</table>` : ""}
    <h4>Builders <span class="muted">building level; a builder lays the foundation, anyone may help after</span></h4>
    ${builders ? `<ul class="plain">${builders}</ul>` : `<p class="muted">None of your people keeps the builder's trade.</p>`}
    ${wishes ? `<p>🏗 Your builders are asked to raise (at most 3, the oldest drops; one at a place is done once it stands there):</p><ul class="plain">${wishes}</ul>` : `<p class="muted">🏗 Mark up to 3 with 🏗 here, or click a place of your land on the map and pick what to build there (🏗 Build here): your builders read it at night and go there to lay it.</p>`}
    <h4>Could raise <span class="muted">recommended first: your wishes, then what can go up now, the store holding its cost, none yet, a station your crafts need, a path your folk are made for, defence at war</span></h4>
    <div class="row"><input name="find" data-input="find" placeholder="Find a building…" value="${esc(realm.find || "")}" autocomplete="off"> <label class="muted"><input type="checkbox" data-change="allkinds"${realm.allKinds ? " checked" : ""}> also those not possible now (${all.length - can.length})</label></div>
    ${rows ? `<table class="grid"><tr><th></th><th>store holds</th><th></th><th></th></tr>${rows}</table>` : `<p class="muted">Nothing ${find ? "by that name" : "your builders can raise now"}.</p>`}`;
}

function realmTrade(fid, f) {
  const picking = realm.pick;
  const wagons = (f.wagons || []).map((w) => {
    const route = w.route?.length ? w.route.map(pname).map(esc).join(" → ") : "its own way (works home, surplus to the market that pays best)";
    const pickRow = picking?.wagon === w.id
      ? `<div class="picking">Click places on the map in turn: <b>${picking.stops.map(pname).map(esc).join(" → ") || "…"}</b> <button data-act="route-done">Done</button> <button data-act="route-cancel">Cancel</button></div>`
      : `<button data-act="route-pick" data-arg="${w.id}">Set route on the map</button> ${w.route?.length ? `<button data-act="route" data-arg="${w.id}=">Its own way</button>` : ""}`;
    return `<div class="unit"><b>Wagon ${w.id}</b> ${w.heading ? `on the road to ${esc(pname(w.heading))}` : `at ${esc(pname(w.place))}`}${bagText(w.cargo) ? ` · bound home: ${bagText(w.cargo)}` : ""}${bagText(w.sent) ? ` · wanted by ${esc(state.factions[w.sent_to]?.name || w.sent_to)}: ${bagText(w.sent)}` : ""}${bagText(w.wares) ? ` · wares: ${bagText(w.wares)}` : ""}${w.purse ? ` · ${w.purse}c` : ""}
      <div class="muted">Route: ${route}</div><div class="row">${pickRow}</div>
      <div class="row">Fit out (from the store at home): <button data-act="wagon" data-arg="${w.id}=capacity" title="a handcart">load ${w.capacity || 0}</button> <button data-act="wagon" data-arg="${w.id}=speed" title="a horse">speed ${w.speed || 0}</button> <button data-act="wagon" data-arg="${w.id}=guards" title="a sword and leather armor">guards ${w.guards || 0}</button></div></div>`;
  }).join("");
  const rules = Object.entries(f.trade || {}).map(([k, n]) => `<li>${esc(gname(k))}: ${n > 0 ? `bring home until the store holds ${n}` : `keep ${-n} at home, sell the rest`} <a data-act="trade" data-arg="${esc(k)}=off" title="drop this rule">✕</a></li>`).join("");
  // The goods a rule may name: raw goods (gathered somewhere), the only ones peoples ever bought by rule;
  // the engine sells the unused and carries other peoples' wants itself (the user, Nov 12 2026).
  const tv = f.trade_view || {};
  const goods = [...new Set([...(tv.raw || []), ...Object.keys(f.trade || {})])].sort((a, b) => gname(a).localeCompare(gname(b)));
  // Typed letters narrow both lists of goods.
  const find = (realm.find || "").trim().toLowerCase(), all = goods.length;
  if (find) goods.splice(0, all, ...goods.filter((k) => gname(k).toLowerCase().includes(find)));
  const opts = goods.map((k) => `<option value="${esc(k)}"${k === realm.good ? " selected" : ""}>${esc(gname(k))}</option>`).join("");
  const good = goods.includes(realm.good) ? realm.good : goods[0];
  const wantList = Object.entries(tv.wants || {}).sort((a, b) => (b[1][0] - b[1][1]) - (a[1][0] - a[1][1])).slice(0, 12).map(([k, [n, have]]) => `${esc(gname(k))} ${have}/${n}`).join(", ");
  const othersList = Object.entries(tv.others || {}).map(([o, bag]) => `<li><b>${esc(state.factions[o]?.name || o)}</b>: ${bagText(bag, 8)}</li>`).join("");
  const selling = (tv.selling || []).slice(0, 12).map(([k, n]) => `${n} ${esc(gname(k))}`).join(", ") + ((tv.selling || []).length > 12 ? ` <span class="muted">and ${(tv.selling.length - 12)} more</span>` : "");
  const finder = `<div class="row"><input name="find" data-input="find" placeholder="Find a good…" value="${esc(realm.find || "")}" autocomplete="off"> <span class="muted">${find ? `${goods.length} of ${all}` : `${all} goods`}</span></div>`;
  const markets = Object.entries(state.markets || {}).map(([pid, m]) => {
    const owner = Object.keys(state.factions).find((o) => state.factions[o].home === pid), shut = owner !== fid && (f.hostile?.includes(owner) || standing(fid, owner) < -40);
    return `<tr><td>${esc(pname(pid))}${shut ? ' <span class="bad">shut to you</span>' : ""}</td><td>${m.purse}</td><td>${m.stock?.[good] || 0}</td><td>${m.prices?.[good]?.[0] || "–"}</td><td>${m.prices?.[good]?.[1] || "–"}</td></tr>`;
  }).join("");
  return `<h4>Wagons <span class="muted">a tilt wagon laid in your store becomes one (three at most); the engine drives them</span></h4>
    ${wagons || `<p class="muted">Your people has no wagon, and without one the rules below do nothing: nothing of the store is sold. A linen-tilted wagon laid in the store at home becomes one.</p>`}
    <h4>What your people wants <span class="muted">its building sites, and what its folk asked the store for in vain; the wagons buy it</span></h4>
    ${wantList || `<p class="muted">Nothing wanted now.</p>`}
    <h4>What others want of you <span class="muted">the wagons carry what your store can spare to them, and they pay from their treasury</span></h4>
    ${othersList ? `<ul class="plain">${othersList}</ul>` : `<p class="muted">No other people wants what your store can spare.</p>`}
    <h4>What the wagons sell <span class="muted">made goods no one has touched in 10 days (ten of each arm kept), raw goods past 300; only at markets of peoples as rich as yours or richer</span></h4>
    ${selling ? `<p>${selling}</p>` : `<p class="muted">Nothing lies unused.</p>`}
    <h4>Bring home raw goods <span class="muted">a rule the wagons keep to beside the rest</span></h4>
    ${rules ? `<ul class="plain">${rules}</ul>` : ""}
    ${finder}
    <div class="row"><select name="item">${opts}</select> <input type="hidden" name="how" value="buy">until the store holds <input type="number" name="n" min="0" value="40"> <button data-act="trade-add">Add rule</button></div>
    <h4>Markets <span class="muted">what each pays and asks for</span> <select name="good" data-change="good">${opts}</select></h4>
    <table class="grid"><tr><th></th><th>purse</th><th>holds</th><th>pays</th><th>asks</th></tr>${markets}</table>`;
}

function realmDiplomacy(fid, f) {
  const rows = realmOthers().map((o) => {
    const of = state.factions[o], r = standing(fid, o), war = f.hostile?.includes(o), truce = f.truces?.[o] > state.tick, ally = f.allies?.includes(o);
    const now = f.stance?.[o] || "neutral", wish = f.wish?.[o] || now, t = f.toward?.[o] || {};
    const sel = (name, steps, v) => `<select name="${name}">${steps.map((s) => `<option${s === v ? " selected" : ""}>${s}</option>`).join("")}</select>`;
    const state_ = war ? '<b class="bad">at war</b>' : ally ? '<b class="good">allies</b>' : truce ? `truce until ${clock(f.truces[o])}` : "at peace";
    const cause = Object.entries(state.claims || {}).some(([pid, by]) => by === fid && state.places[pid]?.owner === o);
    const warns = war || ally ? "" : truce ? "" : `<div class="muted">War on them: ${cause ? "you hold a claim to their land, so the war has a cause (-10 with them)" : "you hold no claim to their land: a war without cause costs -30 with them and -10 with every other people, and can win only coin (a web of spies at 60 forges a claim)"}.</div>`;
    const acts = war ? `<button data-act="motion" data-arg="peace ${esc(o)}">Offer peace</button>` : `${ally ? "" : `<button data-act="motion" data-arg="ally ${esc(o)}">Offer alliance</button>`} <button data-act="motion" data-arg="${ally ? "break" : "war"} ${esc(o)}" class="danger"${truce && !ally ? " disabled title=\"a truce holds\"" : ""}>${ally ? "Break alliance" : "Declare war"}</button>`;
    return `<div class="unit row" data-other="${esc(o)}"><div>${fname(o)} · ${state_}</div>
      <div>Stand ${meter(r, 100, r < 0 ? "#c9573f" : "#7fae5b", -100)} <b>${r > 0 ? "+" : ""}${r}</b>${r < -40 ? ' <span class="bad">markets shut</span>' : r >= 50 ? ' <span class="good">no tolls</span>' : ""}</div>
      <div>Hold them as ${sel("stance", STANCE_STEPS, wish)}${wish !== now ? ` <span class="muted">(now ${now})</span>` : ""} · trade ${sel("trade", TRADE_STEPS, t.trade || "open")}</div>
      <div><input name="note" maxlength="150" placeholder="a word on them, for all your people" value="${esc(t.note || "")}"> <button data-act="toward">Save</button></div>
      <div>${acts} <span class="muted">${of.renown ? `renown ${of.renown}` : ""}</span></div>${warns}
      <div class="muted">Court (a hall of guarantees): ${(f.guarantees || []).includes(o) ? `you guarantee them <button data-act="court" data-arg="${esc(o)}=off">Take it back</button>` : `<button data-act="court" data-arg="${esc(o)}=guarantee" title="war on them is war with you; it binds only you">Guarantee them</button>`}${ally ? ` · ask an embargo on <select name="embargo">${realmOthers().filter((y) => y !== o).map((y) => `<option value="${esc(y)}"${state.embargoes?.[`${fid}>${o}`] === y ? " selected" : ""}>${esc(state.factions[y].name)}</option>`).join("")}</select> <button data-act="embargo">Ask</button>${state.embargoes?.[`${fid}>${o}`] ? ` <button data-act="court" data-arg="${esc(o)}=embargo off">Let it go</button>` : ""}` : ""}${state.embargoes?.[`${o}>${fid}`] ? ` · <b>they ask you to trade no more with ${fname(state.embargoes[`${o}>${fid}`])}</b>: shun that trade to agree` : ""}</div></div>`;
  }).join("");
  return `<p class="muted">Stance and trade are what you would have; how you stand is what has come of deeds (trade and gifts raise it, harm and war lower it). War, peace and alliances go to your council as motions.</p>${rows}`;
}

function realmWar(fid, f) {
  const wars = (f.hostile || []).filter((o) => state.factions[o]).map((o) => {
    const k = fid < o ? `${fid}|${o}` : `${o}|${fid}`, w = state.wars?.[k] || {}, first = fid < o, score = (first ? 1 : -1) * (w.standing || 0);
    const weary = w.weary || [0, 0], aim = (w.aim || ["", ""])[first ? 0 : 1] || "any";
    const lands = (owner, holder) => Object.values(state.places).filter((p) => p.owner === owner && p.occupier === holder).map((p) => esc(p.name)).join(", ") || "none";
    const taking = Object.values(state.places).filter((p) => p.taking && [fid, o].includes(p.taking[0]) && [fid, o].includes(p.occupier || p.owner)).map((p) => `${esc(p.name)} (${p.taking[0] === fid ? "you" : "they"}, day ${p.taking[1]} of 10)`).join(", ");
    const claim = Object.entries(state.claims || {}).filter(([pid, by]) => by === fid && state.places[pid]?.owner === o).map(([pid]) => esc(pname(pid))).join(", ");
    // What its end would bring as it stands, and at 100.
    const mineClaims = Object.entries(state.claims || {}).filter(([pid, by]) => by === fid && state.places[pid]?.owner === o).map(([pid]) => pname(pid));
    const quarter = (x) => (state.factions[x]?.treasury != null ? `${Math.floor(state.factions[x].treasury / 4)} coins` : "a quarter of the treasury");
    const prize = aim !== "tribute" && mineClaims.length ? `${mineClaims.map(esc).join(", ")} becomes your land` : `${esc(state.factions[o].name)} pays you ${quarter(o)}`;
    const loss = `you lose the land they claim (their claims are their secret), else ${quarter(fid)}`;
    const ends = score >= 25 ? `You lead: won at +100, or by the count when it ends, ${prize}.` : score <= -25 ? `They lead: at -100, or by the count when it ends, ${loss}.` : `Nobody leads by 25: ended now it has no winner. If you win, ${prize}; if they do, ${loss}.`;
    const blows = (w.blows || []).slice(-8).reverse().map(([t, n]) => { const m = (first ? 1 : -1) * n, what = { 10: "a foe slain", 5: "a wagon taken", 3: "a building burnt" }[Math.abs(n)] || "a blow"; return `<li><span class="${m > 0 ? "good" : "bad"}">${m > 0 ? "+" : ""}${m}</span> ${what} <span class="muted">${clock(t)}</span></li>`; }).join("");
    return `<div class="unit"><div>${fname(o)} · day ${w.days || 1} of 365 at most</div>
      <div>Tally ${meter(score, 100, score < 0 ? "#c9573f" : "#7fae5b", -100)} <b>${score > 0 ? "+" : ""}${score}</b> <span class="muted">at ±100 the leader ends it on its terms</span></div>
      <div class="muted">Weariness: yours ${weary[first ? 0 : 1]}, theirs ${weary[first ? 1 : 0]} of 120 (both spent and no one 25 ahead: it ends with no winner)</div>
      <div>You hold: ${lands(o, fid)} · they hold: ${lands(fid, o)}${taking ? ` · being taken: ${taking}` : ""}${claim ? ` · your claim: ${claim}` : ""}</div>
      <div>${ends}${mineClaims.length ? "" : ` <span class="bad">You hold no claim to their land: land you take goes back at the peace.</span> <a data-act="tab" data-arg="spies">Forge one</a>`}</div>
      ${blows ? `<details><summary class="muted">The count's last blows</summary><ul class="plain">${blows}</ul></details>` : ""}
      <div class="row">At its end you would have <select name="aim" data-change="war_aim" data-other="${esc(o)}">${["any", "land", "tribute"].map((a) => `<option${a === aim ? " selected" : ""}>${a}</option>`).join("")}</select> <button data-act="motion" data-arg="peace ${esc(o)}">Offer peace</button></div></div>`;
  }).join("");
  const troops = {};
  for (const m of state.creatures) if (m.faction === fid) (troops[m.place] ||= []).push(m);
  const posts = Object.entries(troops).map(([pid, ms]) => `${esc(pname(pid))} ${ms.length}`).join(", ");
  // How each of one's own fights: held to defence, free, or on patrol (a player, Nov 15 2026: they
  // would choose when to strike).
  const modeOf = (c) => (c.patrol ? "on" : c.hold ? "hold" : "off");
  const folk = Object.values(state.characters).filter((c) => c.alive && c.faction === fid && realmMine(c.id)).map((c) => {
    const now = shownSet(`patrol:${c.id}`, modeOf(c));
    return `<label>${esc(c.name)} <select data-change="patrol" data-to="${esc(c.id)}">${[["hold", "🛡 Defend"], ["off", "⚖ Free"], ["on", "⚔ Patrol"]].map(([v, t]) => `<option value="${v}"${v === now ? " selected" : ""}>${t}</option>`).join("")}</select>${pendingNote(`patrol:${c.id}`)}</label>`;
  }).join(" ");
  const plan = f.war_plan || "off";
  const planRow = `<div class="row">All your folk at war: <select data-change="war_plan">${[["off", "each as set below"], ["defend", "🛡 defend"], ["attack", "⚔ attack"]].map(([v, t]) => `<option value="${v}"${v === plan ? " selected" : ""}>${t}</option>`).join("")}</select> <span class="muted">defend: they fall on enemies only on your land and strike, raid and band with no one off it; attack: all on patrol. Free folk follow it, Defend and Patrol below outweigh it.</span></div>`;
  // Fights among people in the days loaded: one's own first, then the greatest of others' (the user, Nov 25 2026).
  const ours = pvpFights(0, fid).slice(0, 5), others = pvpFights(0).filter((e) => !fightPeoples(e).has(fid)).sort((a, b) => fightWeight(b) - fightWeight(a)).slice(0, 3);
  const fights = `<h4>Fights <span class="muted">between people, in the days loaded</span> <a class="fight-link" data-fight="list">all 🗡️</a></h4>
    ${ours.length ? ours.map(fightCard).join("") : `<p class="muted">None of your folk has fought another lately.</p>`}
    ${others.length ? `<details><summary class="muted">Others' fights (${others.length})</summary>${others.map(fightCard).join("")}</details>` : ""}`;
  return `${wars || `<p class="muted">Your people is at peace.${f.besieged ? "" : ""}</p>`}${f.besieged ? '<p class="bad">Your home is besieged: no other people trades at your market, your tax brings half, and every hand\'s keep is doubled.</p>' : ""}
${fights}
    <h4>Troops <span class="muted">your people's hands, by where they stand</span></h4><p>${posts || "none"}</p>
    <h4>How your folk fight</h4>${planRow}<p class="muted">🛡 Defend: off your land they strike no one, and raid, waylay, burn and band with no one, until you send them out; at home they fight whoever comes. ⚖ Free: they choose. ⚔ Patrol: at war they fight and burn by themselves where they stand, and go out together: they gather first where most of your patrol is; with a ship they can sail, at a harbour they fall on other peoples\' wagons coming in by sea (piracy).</p><p class="checks">${folk || '<span class="muted">none of your own folk</span>'}</p>`;
}

function realmSpies(fid, f) {
  const rows = realmOthers().map((o) => {
    const [web, paid] = state.spies?.[`${fid}>${o}`] || [0, false], of = state.factions[o];
    const lands = Object.entries(state.places).filter(([pid, p]) => p.owner === o && pid !== of.home).map(([pid, p]) => `<option value="${esc(pid)}">${esc(p.name)}</option>`).join("");
    const seen = of.stockpile ? `<div class="muted">${web >= 30 ? "Your spies report" : "Known to your people"}: treasury ${of.treasury} coins; store ${bagText(of.stockpile, 5) || "bare"}${(of.wagons || []).length ? `; wagons ${of.wagons.map((w) => (w.heading ? `to ${esc(pname(w.heading))}` : `at ${esc(pname(w.place))}`)).join(", ")}` : ""}</div>` : "";
    return `<div class="unit row" data-other="${esc(o)}"><div>${fname(o)}</div>
      <div>Web ${meter(web, 100, "#9b7fd6")} <b>${web}</b> <label><input type="checkbox" data-change="spy" data-other="${esc(o)}"${shownSet(`spy:${fid}>${o}`, !!paid) ? " checked" : ""}> keep spies (15 coins a day)${pendingNote(`spy:${fid}>${o}`)}</label></div>
      ${seen}
      <div><select name="place"${lands ? "" : " disabled"}>${lands || "<option>no land of theirs known</option>"}</select> <button data-act="spy-claim"${web >= 60 && lands ? "" : " disabled"} title="needs a web of 60, spends 40">Forge a claim</button> <button data-act="spy" data-arg="${esc(o)}=unrest"${web >= 80 ? "" : " disabled"} title="needs a web of 80, spends 60">Stir unrest</button> <button data-act="spy" data-arg="${esc(o)}=slander"${web >= 50 ? "" : " disabled"} title="a forgers' chancery: needs a web of 50, spends 40">Slander under their seal</button> <select name="poach">${Object.values(state.characters).filter((c) => c.alive && c.faction === o).map((c) => `<option value="${esc(c.id)}">${esc(c.name)}</option>`).join("")}</select> <button data-act="spy-poach"${web >= 70 ? "" : " disabled"} title="a shadow council: needs a web of 70, spends 50">Lure them over</button></div></div>`;
  }).join("");
  const claims = Object.entries(state.claims || {}).filter(([, by]) => by === fid).map(([pid]) => esc(pname(pid))).join(", ");
  return `<p class="muted">A web grows 3 a day while paid, toward 100. From 30 it shows their store, treasury and wagons; at 60 it can forge a claim to their land (a cause for war, and yours at its end if you lead it); at 80 stir their labourers to half pace for a week. Each day it may be found out, the likelier the stronger: it is lost and held against you.</p>
    ${claims ? `<p>Claims you hold: ${claims}</p>` : ""}${rows}`;
}

// One's own folk of the people: on the mirror those one's code brought, on a world served here all of them.
const realmMine = (id) => myIds.includes(id) || isKeeper;
// The people's course heads its folk (the user, Nov 22 2026: it sat under Economy, and a sent course showed
// the old text again till the next hour took it up).
function realmPeople(fid, f) {
  const key = `course:${fid}`, course = shownSet(key, f.course?.text || "");
  const head = `<h4>🧭 Course <span class="muted">the long way your people goes; its nights plan by it</span></h4>
    <div class="row"><textarea name="course" rows="3" maxlength="500" placeholder="Where your people should head: what to build, whom to court or fight, what to become">${esc(course)}</textarea> <button data-act="course">Set course</button>${pendingNote(key)}</div>
    ${fallen(fid, f)}<h4>Your folk</h4>`;
  const rows = Object.values(state.characters).filter((c) => c.alive && c.faction === fid && realmMine(c.id)).map((c) => `<div class="unit row" data-to="${esc(c.id)}">
      <div><a data-act="follow" data-arg="${esc(c.id)}"><b>${esc(c.name)}</b></a> <span class="muted">${esc(c.asleep ? "asleep" : c.activity?.label || "idle")} · ${esc(pname(c.place))}</span></div>
      ${nowLine(c)}
      ${c.path ? `<div class="muted">🧭 path: “${esc(c.path.text)}”</div>${downWarn(c.id, c.path.text)}` : ""}
      ${c.whisper && !c.whisper.done ? `<div class="muted">🤫 carries: “${esc(c.whisper.text)}”${lineOf(c, "#realm-result").x(-1)}</div>${downWarn(c.id, c.whisper.text)}${lineOf(c, "#realm-result").line}` : ""}
      <textarea name="whisper" maxlength="400" rows="2" placeholder="Whisper to ${esc(c.name.split(" ")[0])} (a concrete deed), or their long path"></textarea>
      <div class="buttons"><button data-act="whisper">🤫 Whisper</button><button data-act="whisper" data-arg="then" title="after the one they carry, up to four in line">➕ Then</button><button data-act="path" title="their long way: the nights set goals toward it">🧭 ${c.path ? "Change path" : "Set path"}</button>${c.path ? `<button data-act="path" data-arg="drop" title="set their path down">✕ Path</button>` : ""}</div>
      <div class="muted">What they bring home goes to <select name="share" data-change="share" data-to="${esc(c.id)}">${[["", "themselves"], ["half", "half to the people"], ["people", "the people"]].map(([v, t]) => `<option value="${v}"${(c.share || "") === v ? " selected" : ""}>${t}</option>`).join("")}</select></div></div>`).join("");
  return head + (rows || `<p class="muted">None of this people's folk are yours to whisper to.</p>`) + realmGather();
}

// Two or more of one's own living characters gathered at one place, to go on as company (Ossi, Dec 2 2026:
// it stood alone on the Players tab). What is picked is kept in realm.gather through the panel's redraws.
function realmGather() {
  const ids = myIds.filter((id) => state.characters[id]?.alive);
  if (ids.length < 2) return "";
  const g = (realm.gather ||= { to: "", with: [], place: "", then: "", for: "", hours: 12 });
  if (!ids.includes(g.to)) g.to = ids[0];
  const name = (id) => esc(state.characters[id].name);
  const places = Object.entries(state.places).sort((a, b) => a[1].name.localeCompare(b[1].name));
  const pick = (v, first) => `<option value="">${first}</option>` + places.map(([k, p]) => `<option value="${esc(k)}"${k === v ? " selected" : ""}>${esc(p.name)}</option>`).join("");
  return `<h4>🤝 Gather <span class="muted">a whisper to wait for someone does not hold; a gathering does: each goes to the place when free, the first wait there working till the rest come (at most 12 hours past the farthest), then all go with the leader as company</span></h4>
    <div class="row gather">
      <label>Leads <select name="g-to" data-change="gather">${ids.map((id) => `<option value="${esc(id)}"${id === g.to ? " selected" : ""}>${name(id)}</option>`).join("")}</select></label>
      <div>With ${ids.filter((id) => id !== g.to).map((id) => `<label class="inline"><input type="checkbox" name="g-with" value="${esc(id)}" data-change="gather"${g.with.includes(id) ? " checked" : ""}> ${name(id)}</label>`).join(" ")}</div>
      <label>At <select name="g-place" data-change="gather">${pick(g.place, "where the leader stands")}</select></label>
      <label>Then together to <select name="g-then" data-change="gather">${pick(g.then, "stay (go as company)")}</select></label>
      <label>For <input name="g-for" data-change="gather" maxlength="200" value="${esc(g.for)}" placeholder="what for, in a few words (they see it)"></label>
      <label>Company for <input name="g-hours" data-change="gather" type="number" min="1" max="48" value="${g.hours}"> hours</label>
      <button data-act="gather">🤝 Gather</button>
    </div>`;
}
// The gather row as picked now.
function gatherRead(row) {
  const v = (n) => row.querySelector(`[name=${n}]`)?.value ?? "";
  realm.gather = { to: v("g-to"), with: [...row.querySelectorAll("[name=g-with]:checked")].map((x) => x.value), place: v("g-place"), then: v("g-then"), for: v("g-for"), hours: +v("g-hours") || 12 };
  return realm.gather;
}

// How one of one's folk fares and why they do what they do (the user, Nov 24 2026: players asked
// Logos again and again what their folk were doing and why): health and need when low, the goal they
// work toward, and the reason of their last deed in their own words.
function nowLine(c) {
  const low = [c.health < 100 && `❤ ${Math.round(c.health)}`, c.hunger >= 50 && `hungry ${Math.round(c.hunger)}`, c.thirst >= 50 && `thirsty ${Math.round(c.thirst)}`].filter(Boolean).join(" · ");
  const goal = c.mind?.goals?.[0]?.text, last = c.thoughts?.[c.thoughts.length - 1];
  const cut = (t, n) => (t.length > n ? t.slice(0, n - 1) + "…" : t);
  return [low && `<div class="${c.health < 40 ? "bad" : "muted"}">${low}</div>`,
    goal && `<div class="muted">🎯 ${esc(cut(goal, 140))}</div>`,
    last && `<div class="muted">${clock(last.tick)} ${esc(last.action.split(/ \(|: | \{/)[0])}${last.why ? `: “${esc(cut(last.why, 160))}”` : ""}${last.failed ? ` <span class="bad">✗</span>` : ""}</div>`].filter(Boolean).join("");
}

// One's fallen folk waiting to be raised, with what lies on the altar and when the treasury pays.
const fallenOf = (fid) => Object.values(state.characters).filter((c) => !c.alive && c.spirit && c.faction === fid && realmMine(c.id));
function fallen(fid, f) {
  const price = state.resurrect_cost?.coins || 0;
  const rows = fallenOf(fid).map((c) => {
    const own = Object.keys(state.spirit_cost?.[c.species] || {}).length, rest = Math.max(0, price - (c.offered || 0));
    const pays = !own && c.died != null ? `<div class="muted">From Day ${Math.floor((c.died + 168) / 24) + 1} the treasury pays the ${num(rest)} left at midnight, if it holds that (it holds ${num(f.treasury || 0)}${(f.treasury || 0) < rest ? `: <span class="bad">${num(rest - (f.treasury || 0))} short</span>` : ""}).</div>` : "";
    return `<div class="unit"><div>☠️ <a data-act="follow" data-arg="${esc(c.id)}"><b>${esc(c.name)}</b></a></div>${riseOf(c)}${pays}</div>`;
  }).join("");
  return rows ? `<h4>Fallen</h4>${rows}` : "";
}

// Motions waiting for the council, the people's aims and laws, and the form to put a motion of any kind.
function realmCouncil(fid, f) {
  const who = (id) => esc(state.characters[id]?.name || id);
  const waits = (f.proposals || []).map((p) => { const { id, by, motion, said, why, tick, ballots, ...rest } = p; return `<li>#${id} <b>${esc(said || String(motion).replace(/_/g, " "))}</b> ${esc(said ? "" : Object.entries(rest).filter(([, v]) => v && typeof v !== "object").map(([k, v]) => k === "text" ? v : `${k} ${v}`).join(", "))} <span class="muted">by ${who(p.by)}${p.why ? `: “${esc(p.why)}”` : ""}</span></li>`; }).join("");
  const list = (title, xs) => (xs?.length ? `<h4>${title}</h4><ol class="plain">${xs.map((l) => `<li>${esc(l.text)}</li>`).join("")}</ol>` : "");
  return `<p class="muted">${esc(f.governance || "")}${f.governance_note ? ` · ${esc(f.governance_note)}` : ""}. You are its voice, not its ruler: a motion is put in a member's name and the council votes.</p>
    <h4>Waiting for the council</h4>${waits ? `<ul class="plain">${waits}</ul>` : `<p class="muted">No motion waits.</p>`}
    ${list("Aims", f.aims)}${list("Laws", f.laws)}
    <h4>Put a motion</h4>${councilForm(fid, f)}`;
}

// The menu at the map's edge, as a grand strategy game has it: one's own realm above, the world's books below.
// What wants one's eye now, as flags over the map: each opens the panel or flies to the place it is about
// (the user, Nov 10 2026: how do we show what one needs to know to play this well?).
function realmAlerts(fid, f) {
  const out = [], of = (o) => state.factions[o]?.name || o, places = Object.entries(state.places);
  const add = (icon, text, tab, place, bad) => out.push({ icon, text, tab, place, bad });
  if (f.besieged) add("⛓", "Your home is besieged", "war", f.home, true);
  for (const [pid, p] of places) {
    if (p.owner === fid && p.taking && p.taking[0] !== fid) add("🏴", `${of(p.taking[0])} is taking ${p.name}: day ${p.taking[1]} of 10`, "war", pid, true);
    if (p.owner === fid && p.occupier && p.occupier !== fid) add("🏴", `${of(p.occupier)} holds ${p.name}`, "war", pid, true);
    if (p.owner !== fid && p.taking?.[0] === fid) add("⚔️", `Taking ${p.name}: day ${p.taking[1]} of 10`, "war", pid);
    if (p.owner === fid && p.scorched > state.tick) add("🔥", `${p.name} lies scorched`, "economy", pid, true);
  }
  for (const o of f.hostile || []) {
    if (!state.factions[o]) continue;
    const k = fid < o ? `${fid}|${o}` : `${o}|${fid}`, w = state.wars?.[k] || {}, score = (fid < o ? 1 : -1) * (w.standing || 0);
    const claim = Object.entries(state.claims || {}).some(([pid, by]) => by === fid && state.places[pid]?.owner === o);
    if (score >= 75) add("🏆", `The war with ${of(o)} is nearly won (+${score})`, "war");
    if (score <= -75) add("☠️", `The war with ${of(o)} is nearly lost (${score})`, "war", null, true);
    if (!claim) add("⚑", `No claim in the war with ${of(o)}: winning it brings only coin`, "spies");
  }
  for (const [k, [web]] of Object.entries(state.spies || {})) {
    const [by, on] = k.split(">");
    if (by === fid && state.factions[on] && web >= 60 && !Object.entries(state.claims || {}).some(([pid, c]) => c === fid && state.places[pid]?.owner === on)) add("🕵", `Your web among ${of(on)} can forge a claim (${web})`, "spies");
  }
  if (state.unrest?.[fid] > state.tick) add("🔥", "Unrest: your labourers work at half pace", "spies", null, true);
  const keep = Object.values(state.places).flatMap((p) => p.buildings).filter((b) => b.faction === fid && !b.owner).reduce((t, b) => t + (b.level || 1), 0);
  if (keep && state.markets?.[f.home] && (f.treasury || 0) < keep * 7) add("💰", `The treasury keeps your buildings ${Math.floor((f.treasury || 0) / keep)} more days`, "economy", null, true);
  if (state.markets?.[f.home] && !(f.wagons || []).length) add("🛒", "No wagon: nothing of your store is sold", "trade");
  const price = state.resurrect_cost?.coins || 0;
  for (const c of fallenOf(fid)) add("☠️", Object.keys(state.spirit_cost?.[c.species] || {}).length ? `${c.name}'s spirit waits at home to be called back` : `${c.name} waits at the altar: ${num(c.offered || 0)} of ${num(price)} coins`, "people", Object.keys(state.spirit_cost?.[c.species] || {}).length ? f.home : state.altar, true);
  // A fight one's folk fought with others in the last day.
  const fought = pvpFights(state.tick - 24, fid)[0];
  if (fought) add("⚔️", fought.text.length > 70 ? `${fought.text.slice(0, 68)}…` : fought.text, "war", fought.place, /\bkills\b|\bslain\b/.test(fought.text));
  return out;
}

// The map flies to a place.
function flyTo(pid) {
  const p = state.places[pid];
  if (!p || !window.projector) return;
  if (stage.scene) leavePlace();
  const [x, y] = projector()(p.x, p.y);
  Object.assign(stage.aim, { x, y, s: Math.max(stage.aim.s, 2.6) });
}

// The map's panels fold away to a small button each (the user, Nov 10 2026: every one of them should
// minimise): a button with data-fold names its panel, the choice is kept in the browser, and a phone begins
// with the alerts folded. The peoples' list stays shut until opened from the views (the user, Dec 2 2026: it
// should not stand in the stack at the left): "peoples-open" is kept, not "peoples".
const folded = (() => { try { return new Set(JSON.parse(localStorage.getItem("hollowmark-folded") || (innerWidth < 700 ? '["alerts"]' : "[]"))); } catch { return new Set(); } })();
const foldShow = () => {
  const w = document.querySelector(".stage-wrap");
  for (const k of ["modes", "rail", "alerts"]) w?.classList.toggle(`fold-${k}`, folded.has(k));
  w?.classList.toggle("fold-peoples", !folded.has("peoples-open"));
  document.querySelector("#m3-list-open")?.classList.toggle("on", folded.has("peoples-open"));
};
foldShow();
const foldFlip = (k) => {
  if (k === "peoples") k = "peoples-open";
  folded.has(k) ? folded.delete(k) : folded.add(k);
  try { localStorage.setItem("hollowmark-folded", JSON.stringify([...folded])); } catch {}
  foldShow();
};
document.addEventListener("click", (e) => { const k = e.target.closest?.("[data-fold]")?.dataset.fold; if (k) foldFlip(k); });

function alertsSync(fid, f) {
  const wrap = document.querySelector(".stage-wrap");
  if (!$("#alerts")) {
    // Under one's people's name in the stack at the left, where no card or window opens over them
    // (the user, Nov 10 2026: at the top right a character's card was often on them).
    ($("#realm-bar") || wrap).insertAdjacentHTML($("#realm-bar") ? "afterend" : "beforeend", `<div id="alerts"></div>`);
    $("#alerts").addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b || b.dataset.fold) return;
      if (b.dataset.place) flyTo(b.dataset.place);
      if (document.querySelector(".tab.open")) document.querySelector('#tabs button[data-tab="map"]').click();
      realm.tab = b.dataset.tab; realmSync(true);
    });
  }
  const alerts = f ? realmAlerts(fid, f) : [];
  const html = (alerts.length ? `<button data-fold="alerts" data-label="🔔 ${alerts.length}" title="Fold away, or open"></button>` : "") + alerts.map((a) => `<button class="${a.bad ? "bad" : ""}" data-tab="${a.tab}" data-place="${esc(a.place || "")}" title="${esc(a.text)}"><span>${a.icon}</span> ${esc(a.text)}</button>`).join("");
  if ($("#alerts").dataset.html !== html) $("#alerts").innerHTML = $("#alerts").dataset.html = html;
}

function railSync(f) {
  const wrap = document.querySelector(".stage-wrap");
  if (!$("#rail")) {
    const btn = (attr, [t, label]) => { const [icon, ...name] = label.split(" "); return `<button data-${attr}="${t}" title="${name.join(" ")}"><span>${icon}</span><small>${name.join(" ")}</small></button>`; };
    wrap.insertAdjacentHTML("beforeend", `<div id="rail" class="m3-panel"><button data-fold="rail" data-label="☰" title="Fold the menu away, or open it"></button><div class="rail-realm">${REALM_TABS.map((t) => btn("realm", t)).join("")}<hr></div>${WORLD_TABS.map((t) => btn("win", t)).join("")}</div>`);
    $("#rail").addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b || b.dataset.fold) return;
      if (b.dataset.win) return document.querySelector(`#tabs button[data-tab="${b.classList.contains("on") ? "map" : b.dataset.win}"]`).click();
      realm.tab = realm.tab === b.dataset.realm ? "" : b.dataset.realm; realm.pick = null;
      // A realm panel and a window do not lie over each other.
      if (document.querySelector(".tab.open")) document.querySelector('#tabs button[data-tab="map"]').click();
      realmSync(true);
    });
    document.querySelector("#tabs").addEventListener("click", () => setTimeout(() => { if (document.querySelector(".tab.open")) realm.tab = ""; realmSync(true); }));
    // A phone has one bar for all of it (the user, Nov 11 2026: the rows of buttons were a muddle): the menu
    // and the map's views are two lists to pick from, and a pick presses the button it stands for.
    wrap.insertAdjacentHTML("beforeend", `<div id="phone-bar" class="m3-panel"><select data-pick="menu" title="Your realm and the world's windows"></select><select data-pick="view" title="What the map shows"></select></div>`);
    $("#phone-bar").addEventListener("change", (e) => {
      const v = e.target.value, [kind, t] = v.split(":");
      // The list then says what is open again, not the deed picked from it.
      e.target.dataset.html = ""; e.target.blur();
      if (kind === "realm" || kind === "win") $(`#rail button[data-${kind}="${t}"]:not(.on)`)?.click();
      else if (kind === "mode") document.querySelector(`#m3-modes button[data-mode="${t}"]`).click();
      else if (v === "list") foldFlip("peoples");
      else if (v) $(v).click();
      else { if (document.querySelector(".tab.open")) document.querySelector('#tabs button[data-tab="map"]').click(); realm.tab = ""; realm.pick = null; }
      realmSync(true);
    });
  }
  $("#rail .rail-realm").hidden = !f;
  const open = document.querySelector(".tab.open")?.id;
  for (const b of $("#rail").querySelectorAll("button")) b.classList.toggle("on", b.dataset.realm ? !!f && realm.tab === b.dataset.realm : open === `tab-${b.dataset.win}`);
  const opt = (v, text, on) => `<option value="${v}"${on ? " selected" : ""}>${esc(text)}</option>`;
  const now = $("#rail button.on"), modes = [...document.querySelectorAll("#m3-modes button[data-mode]:not([hidden])")];
  const lists = {
    menu: opt("", now ? "✕ Close" : "☰ Menu") + (f ? `<optgroup label="${esc(f.name)}">${REALM_TABS.map(([t, l]) => opt(`realm:${t}`, l, now?.dataset.realm === t)).join("")}</optgroup>` : "") + `<optgroup label="The world">${WORLD_TABS.map(([t, l]) => opt(`win:${t}`, l, now?.dataset.win === t)).join("")}</optgroup>`,
    view: (modes.length ? `<optgroup label="The map shows">${modes.map((b) => opt(`mode:${b.dataset.mode}`, `🗺 ${b.textContent}`, b.classList.contains("on"))).join("")}</optgroup>` : opt("", "🗺 Map")) + `<optgroup label="More">${opt("#legend-open", "Legend: what the signs mean")}${opt("#m3-show-open", "What is drawn…")}${modes.length ? opt("list", folded.has("peoples-open") ? "Hide the list of peoples" : "List of peoples") : ""}${$("#m3-flat") ? opt("#m3-flat", modes.length ? "Flat 2D map" : "Relief 3D map") : ""}</optgroup>`,
  };
  for (const el of $("#phone-bar").children) if (el.dataset.html !== lists[el.dataset.pick] && el !== document.activeElement) el.innerHTML = el.dataset.html = lists[el.dataset.pick];
}

// Draws the menu, the bar and the open panel; a panel one is typing in is left alone until one is done.
function realmSync(force) {
  foldShow();
  const side = $("#m3-side");
  if (!side || !state) return;
  if (!$("#realm-bar")) {
    $("#m3-show").insertAdjacentHTML("afterend", `<div id="realm-bar" class="m3-panel" hidden></div><div id="realm" class="m3-panel" hidden></div>`);
    $("#realm-bar").addEventListener("change", (e) => { realm.want = e.target.value; realm.tab = ""; realmSync(true); });
    $("#realm").addEventListener("click", realmClick);
    $("#realm").addEventListener("change", realmChange);
    // The finder narrows as one types: the panel is drawn again and the caret put back.
    $("#realm").addEventListener("input", (e) => {
      if (e.target.dataset.input !== "find") return;
      realm.find = e.target.value; realmSync(true);
      const el = $("#realm [name=find]"); el.focus(); el.setSelectionRange(el.value.length, el.value.length);
    });
  }
  const mine = [...myPeoples.keys()].filter((id) => state.factions[id]);
  const fid = (realm.fid = mine.includes(realm.want) ? realm.want : mine[0] || ""), f = state.factions[fid], bar = $("#realm-bar"), panel = $("#realm");
  railSync(f);
  alertsSync(fid, f);
  bar.hidden = !f || mine.length < 2;
  panel.hidden = !f || !realm.tab;
  // An open panel takes the list of peoples' place.
  side.classList.toggle("realm-open", !!f && !!realm.tab);
  if (!f) return;
  // One who speaks for several peoples (the keeper) picks whose realm it is; one's only people needs no bar
  // (the user, Nov 11 2026: its name and purse there were of no use; the treasury is on Economy).
  const head = `<select>${mine.map((id) => `<option value="${esc(id)}"${id === fid ? " selected" : ""}>${esc(state.factions[id].name)}</option>`).join("")}</select>`;
  if (bar.dataset.html !== head && !bar.contains(document.activeElement)) { bar.innerHTML = head; bar.dataset.html = head; }
  if (!realm.tab) return;
  const body = { economy: realmEconomy, workers: realmWorkers, buildings: realmBuildings, trade: realmTrade, diplomacy: realmDiplomacy, war: realmWar, spies: realmSpies, people: realmPeople, council: realmCouncil }[realm.tab](fid, f);
  const waits = (realm.sent = realm.sent.filter((w) => w.tick === state.tick));
  const html = `<div class="realm-head"><b>${REALM_TABS.find(([t]) => t === realm.tab)[1]}</b> <span id="realm-result" class="muted"></span>${waits.length ? ` <span class="waits" title="On the way, taken up the next hour played:\n${esc(waits.map((w) => w.what).join("\n"))}">⏳ ${waits.length}</span>` : ""}<button data-tab-close="1" title="Close">×</button></div>${body}`;
  const typing = panel.contains(document.activeElement) && document.activeElement.matches("input, textarea, select");
  if (html !== realm.html && (force || !typing)) { const top = panel.scrollTop; panel.innerHTML = realm.html = html; panel.scrollTop = top; if (realm.tab === "council") bindLevers("#realm"); }
  // What the last sending came to stays through redraws.
  if ($("#realm-result") !== realm.out) $("#realm-result").replaceWith(realm.out);
}

// What was sent this hour waits for the next hour played: the head says how much is on its way, in a
// word (the mailbox's whole sentence took the head three rows on a phone; a refusal is still said whole).
const realmSend = (kind, text, to) => { realm.sent.push({ tick: state.tick, what: `${kind} ${text}` }); realmSync(true); return Promise.resolve(sendMessage({ kind, to: to || myPeoples.get(realm.fid), text }, realm.out)).then((r) => { if (/^Sent/.test(realm.out.textContent)) realm.out.textContent = "✓ sent"; return r; }); };

function realmClick(e) {
  if (e.target.dataset.tabClose) { realm.tab = ""; realm.pick = null; return realmSync(true); }
  const b = e.target.closest("[data-act]");
  if (!b) return;
  const act = b.dataset.act, arg = b.dataset.arg || "", row = b.closest(".row") || b.closest(".unit") || $("#realm"), val = (name) => row.querySelector(`[name=${name}]`)?.value ?? "";
  if (act === "produce") { const [item, how] = arg.split("="); pendingSet(`produce:${realm.fid}:${item}`, how); }
  if (act === "produce" || act === "build" || act === "trade" || act === "route" || act === "wagon" || act === "spy") return realmSend(act, arg);
  if (act === "course") { const text = val("course").trim(); pendingSet(`course:${realm.fid}`, text); return realmSend("course", text); }
  if (act === "levy") return (async () => { for (const i of row.querySelectorAll("input")) if (i.value !== i.dataset.was) await realmSend("levy", `${i.name}=${i.value}`); })();
  if (act === "trade-add") return realmSend("trade", `${val("item")}=${val("how")} ${val("n")}`);
  if (act === "toward") return realmSend("stance", `${row.dataset.other}=${val("stance")}`).then(() => realmSend("toward", `${row.dataset.other}=${val("trade")}${val("note").trim() ? ": " + val("note").trim() : ""}`));
  if (act === "motion") { const [motion, faction] = arg.split(" "); if (motion !== "war" || confirm(`Put a declaration of war on ${state.factions[faction]?.name} to your council?`)) realmSend("motion", JSON.stringify({ motion, faction, why: "the voice's wish, set on the map", coins: 0, ask: 0, clauses: {} })); return; }
  if (act === "tab") { realm.tab = arg; return realmSync(true); }
  if (act === "store-all") { realm.storeAll = true; return realmSync(true); }
  if (act === "spy-claim") return realmSend("spy", `${row.dataset.other}=claim ${val("place")}`);
  if (act === "spy-poach") return realmSend("spy", `${row.dataset.other}=poach ${val("poach")}`);
  if (act === "court") return realmSend("court", arg);
  if (act === "embargo") return realmSend("court", `${row.dataset.other}=embargo ${val("embargo")}`);
  if (act === "whisper" || act === "path") {
    const text = arg === "drop" ? "" : val("whisper").trim(), clear = (ok) => ok && text && (row.querySelector("[name=whisper]").value = "");
    if (act === "whisper" && text) sendWhisper(row.dataset.to, text, arg === "then", realm.out).then(clear);
    if (act === "path" && (text || arg === "drop")) sendPath(row.dataset.to, text, realm.out).then(clear);
    return;
  }
  if (act === "gather") {
    const g = gatherRead(row), w = g.with.filter((id) => id !== g.to);
    if (!w.length) return (realm.out.textContent = "Pick at least one to come with them.");
    return sendMessage({ kind: "gather", to: g.to, text: JSON.stringify({ with: w, place: g.place, then: g.then, for: g.for.trim(), hours: g.hours }) }, realm.out);
  }
  if (act === "follow") return followPerson(arg);
  // A wagon's route is picked on the map: each place clicked is its next stop.
  if (act === "route-pick") { realm.pick = { wagon: +arg, stops: [] }; return realmSync(true); }
  if (act === "route-cancel") { realm.pick = null; return realmSync(true); }
  if (act === "route-done") { const p = realm.pick; realm.pick = null; if (p.stops.length) realmSend("route", `${p.wagon}=${p.stops.join(",")}`); return realmSync(true); }
}

function realmChange(e) {
  const el = e.target, what = el.dataset.change;
  if (what === "good") { realm.good = el.value; return realmSync(true); }
  if (what === "allkinds") { realm.allKinds = el.checked; return realmSync(true); }
  if (what === "war_aim") return realmSend("war_aim", `${el.dataset.other}=${el.value}`);
  if (what === "spy") { pendingSet(`spy:${realm.fid}>${el.dataset.other}`, el.checked); return realmSend("spy", `${el.dataset.other}=${el.checked ? "on" : "off"}`); }
  if (what === "patrol") { pendingSet(`patrol:${el.dataset.to}`, el.value); return realmSend("patrol", el.value, el.dataset.to); }
  if (what === "war_plan") return realmSend("war_plan", `war=${el.value}`);
  if (what === "share") return realmSend("share", el.value, el.dataset.to);
  if (what === "gather") { gatherRead(el.closest(".row")); if (el.name === "g-to") realmSync(true); }
}

// While a route is picked, a place clicked on the map is a stop, not a step in.
window.realmPick = (pid) => {
  if (!realm.pick) return false;
  if (realm.pick.stops[realm.pick.stops.length - 1] !== pid) realm.pick.stops.push(pid);
  realmSync(true);
  return true;
};
