// The map's cards and search: a person's card and its pages, a building's, a home's and a place's,
// finding someone by name and one's own characters a click from being followed. Uses stage.js.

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
  const html = mine.map((c) => `<button class="${stage.follow === c.id ? "on" : ""}" onclick="followPerson('${esc(c.id)}')" title="Follow ${esc(c.name)}${asking(c) ? " — they ask you something" : ""}">${faceOf(c)}${esc(c.name.split(" ")[0])}${asking(c) ? " ❓" : ""}</button>`).join("");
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
  stage.demolishNote = stage.pathNote = "";
  if (what.person !== stage.follow) stage.follow = null;
  cardRefresh(true);
  if (wantWhole()) wholeNow();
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
  const html = stage.card.away ? awayCard() : stage.card.person ? personCard(state.characters[stage.card.person]) : stage.card.place ? placeCard(stage.card.place) : stage.card.creature ? creatureCard(stage.card.creature) : buildingCard(stage.card.building);
  if (!html) return cardClose();
  if (force || stage.cardHtml !== html) {
    // A whisper half written survives the card's rebuilding with each poll.
    const drafts = [...el.querySelectorAll("[data-keep]")].map((x) => [x.dataset.keep, x.value, document.activeElement === x]);
    el.innerHTML = stage.cardHtml = html;
    for (const [k, v, typing] of drafts) {
      const nx = el.querySelector(`[data-keep="${k}"]`);
      if (nx && v) nx.value = v;
      if (nx && typing) nx.focus();
    }
  }
  el.hidden = false;
}

const shortAction = (a) => { const t = a.split(/ [({]/)[0]; return t.length > 60 ? t.slice(0, 57) + "…" : t; };

// A link that opens the map following someone.
function cardLink(id, btn) {
  const url = `${location.origin}${location.pathname}#follow=${encodeURIComponent(id)}`;
  navigator.clipboard?.writeText(url).then(() => (btn.textContent = "✓ copied"), () => prompt("Link:", url));
}

// One's own character can be whispered to from their card (once a minute, as on the Players tab).
async function cardWhisper(ev, id) {
  ev.preventDefault();
  const ta = ev.target.querySelector("textarea");
  const sent = await sendWhisper(id, ta.value, ev.submitter?.value === "then", "#card-whisper-out");
  stage.cardNote = $("#card-whisper-out")?.textContent || "";
  if (sent) ta.value = "";
}
// The voice answers what one of its own asked it: the answer goes to them as a whisper that knows the question.
async function cardAnswer(ev, id) {
  ev.preventDefault();
  const ta = ev.target.querySelector("textarea");
  const sent = await sendMessage({ kind: "answer", to: id, text: ta.value }, "#card-ask-out");
  stage.askNote = $("#card-ask-out")?.textContent || "";
  if (sent) ta.value = "";
}
// Speaking with one of one's own: the talk so far, fetched with their card and again while they answer.
const speech = {};
async function loadSpeech(id) {
  try {
    const r = await fetch(`${BASE}api/speak/${encodeURIComponent(myCode)}?to=${encodeURIComponent(id)}`);
    if (r.ok) speech[id] = await r.json();
  } catch {}
  cardRefresh(true);
  if (speech[id]?.some((t) => t.status === "pending")) setTimeout(() => loadSpeech(id), 5000);
}
async function cardSpeak(ev, id) {
  ev.preventDefault();
  const ta = ev.target.querySelector("textarea"), out = $("#card-speak-out");
  out.textContent = "Speaking...";
  try {
    const r = await fetch(`${BASE}api/speak`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ code: myCode, to: id, text: ta.value }) });
    const v = await r.json();
    stage.speakNote = r.ok ? "" : `Not heard: ${v.error}`;
    if (r.ok) ta.value = "";
  } catch { stage.speakNote = "Could not reach the valley; try again."; }
  loadSpeech(id);
}
const speechBlock = (c, first) => {
  if (speech[c.id] === undefined) { speech[c.id] = []; setTimeout(() => loadSpeech(c.id)); }
  const lines = speech[c.id].slice(-4).map((t) => `<div class="muted">You: “${esc(t.said)}”</div>${t.reply ? `<div class="why">${first}: “${esc(t.reply)}”</div>` : `<div class="muted">${t.status === "pending" ? `${first} is answering…` : "no answer came"}</div>`}`).join("");
  return `<div class="whisper-now">🗣 <b>Speak with ${first}</b> <span class="muted">they hear you in the hour they live and answer as themselves; they remember it that night</span>${lines}<form class="card-whisper" onsubmit="cardSpeak(event, '${esc(c.id)}')"><textarea data-keep="speak" maxlength="400" rows="2" placeholder="Say something to ${first}" required></textarea><div class="row"><button>🗣 Speak</button> <span id="card-speak-out" class="muted">${esc(stage.speakNote || "")}</span></div></form></div>`;
};
// Their path is set apart from whispers: the long way, not the next deed (players missed it as a third whisper button).
async function cardPath(ev, id, text) {
  ev?.preventDefault();
  const input = ev?.target.querySelector("input");
  const sent = await sendPath(id, text ?? input.value, "#card-path-out");
  stage.pathNote = $("#card-path-out")?.textContent || "";
  if (sent && input) input.value = "";
}

// A motion to pull down one of one's people's buildings, with a reason the council reads.
async function cardDemolish(fid, id) {
  const why = prompt(`Why pull down #${id}? Your council reads it before it votes.`);
  if (why === null) return;
  await sendMessage({ kind: "motion", to: myPeoples.get(fid), text: JSON.stringify({ motion: "demolish", building: id, why: why.trim() }) }, "#card-demolish-out");
  stage.demolishNote = $("#card-demolish-out")?.textContent || "";
}

// A person's card: who they are and where, then one of their pages. The open page stays
// open from person to person, so one can go round comparing packs or skills.
const CARD_TABS = [["now", "Now"], ["bag", "Bag"], ["skills", "Skills"], ["people", "People"], ["mind", "Mind"], ["deeds", "Deeds"], ["whispers", "Whispers"], ["ideas", "Ideas"], ["life", "Life"]];
function cardTab(t) { stage.cardTab = t; cardRefresh(true); $("#stage-card").scrollTop = 0; if (wantWhole()) wholeNow(); }

function personCard(c) {
  if (!c) return "";
  const col = factionColor[c.faction] || "#ccc", a = c.activity;
  const face = portraits[c.id] ? `<img src="${BASE}api/portraits/${encodeURIComponent(c.id)}?v=${portraits[c.id]}" alt="" style="border-color:${col}">` : `<div class="face" style="border-color:${col}">${esc(c.name[0])}</div>`;
  const where = !c.alive ? `☠️ ${deathOf(c)}` : a?.action?.verb === "move" ? `on the road to ${plref(a.action.to)}` : `at ${plref(c.place)}`;
  const heard = heardBy(c).length;
  if (c.veiled) return `<button class="close" onclick="cardClose()">×</button>
    <div class="who">${face}<div><b style="color:${col}">${sig(c.faction)}${esc(c.name)}</b>${titleOf(c) ? `<span class="muted">, ${esc(titleOf(c))}</span>` : ""}
      <div class="muted">${state.factions[c.faction] ? fref(c.faction) : ""} · ${veiledWhere(c)}</div>${wedLine(c)}</div></div>
    <p>${esc(c.persona || "")}</p>${knownBlock(c, "What your people know of them")}${veiledNote}`;
  const ideas = lives?.people?.[c.id]?.ideas?.length || 0;
  const tabs = CARD_TABS.filter(([t]) => (t !== "whispers" || heard) && (t !== "ideas" || ideas));
  const page = { now: nowTab, bag: bagTab, skills: skillsTab, people: (c) => `<ul class="plain">${relationLines(c) || "<li class='muted'>none yet</li>"}</ul>${knownBlock(c, "What others think of them")}`, mind: mindTab, deeds: deedsTab, whispers: (c) => heedLine(c) + askingLine(c) + whispersOf(c) + pathsOf(c), ideas: (c) => `<h3>💡 Ideas made real · ${ideas}</h3>${ideasOf(c)}`, life: lifeTab }[tabs.some(([t]) => t === stage.cardTab) ? stage.cardTab : "now"];
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who">${face}<div><b style="color:${col}">${sig(c.faction)}${esc(c.name)}</b>${titleOf(c) ? `<span class="muted">, ${esc(titleOf(c))}</span>` : ""}
      <div class="muted">${state.factions[c.faction] ? fref(c.faction) : ""} · ${where}</div>${flawLine(c)}</div></div>
    <div class="acts"><button onclick="cardFollow()">${stage.follow === c.id ? "■ Stop following" : "👁 Follow"}</button><button onclick="openPerson('${esc(c.id)}')">Full page →</button><button onclick="cardLink('${esc(c.id)}', this)" title="Copy a link that follows them">🔗</button></div>
    <div class="tabs">${tabs.map(([t, label]) => `<button class="${t === stage.cardTab ? "on" : ""}" onclick="cardTab('${t}')">${label}${t === "whispers" ? " · " + heard : t === "ideas" ? " · " + ideas : ""}</button>`).join("")}</div>
    ${page(c)}`;
}

// What they are at and why, their plan, who is about and what they make of them.
function nowTab(c) {
  const a = c.activity, rel = c.mind?.relations || {};
  const about = Object.values(state.characters)
    .filter((o) => o.alive && o.id !== c.id && o.place === c.place && o.activity?.action?.verb !== "move")
    .sort((x, y) => (rel[y.id] ? 1 : 0) - (rel[x.id] ? 1 : 0)).slice(0, 10)
    .map((o) => `<li><b style="color:${factionColor[o.faction] || "#ccc"}">${pref(o.id)}</b> <span class="muted">${esc(o.asleep ? "asleep" : o.activity?.label || "idle")}</span>${rel[o.id] ? `<div>${esc(rel[o.id].feeling)} <span class="muted">· trust ${rel[o.id].trust}</span></div>` : ""}</li>`).join("");
  const memory = c.mind?.memories?.[c.mind.memories.length - 1];
  // A whisper they carry steers what they do, so it stands first.
  const w = c.whisper;
  const { x, line } = lineOf(c, "#card-whisper-out");
  const carried = w && !w.done ? `<div class="whisper-now">🤫 <b>Whispered to them</b> <span class="muted">${clock(w.tick)}${heedText(c)}</span>${x(-1)}<div class="why">“${esc(w.text)}”</div>${downWarn(c.id, w.text)}${w.answer ? `<div>💬 “${esc(w.answer)}”</div>` : ""}${w.step ? `<div class="muted">Next step: ${esc(w.step)}</div>` : ""}${failedOf(w)}${line}</div>` : "";
  // Their path, the voice's long way for them, held until their night says it is walked or let go.
  const mine = BASE && myIds.includes(c.id), p = c.path;
  const first = esc(c.name.split(" ")[0]);
  const pathForm = mine && c.alive ? `<form class="card-whisper" onsubmit="cardPath(event, '${esc(c.id)}')"><input data-keep="path" maxlength="300" placeholder="${p ? "A new path in its place" : `Who ${first} is to become, or what to win`}" required><div class="row"><button>🧭 ${p ? "Change path" : "Set path"}</button>${p ? ` <button type="button" title="set it down" onclick="cardPath(null, '${esc(c.id)}', '')">✕ Set down</button>` : ""} <span id="card-path-out" class="muted">${esc(stage.pathNote || "")}</span></div></form>` : "";
  const path = p || pathForm ? `<div class="whisper-now">🧭 <b>${p ? "Their path" : "No path yet"}</b> <span class="muted">${p ? `since ${clock(p.tick)}` : "their long way: e.g. rise to lead the people, become the valley's master poisoner"}</span>${p ? `<div class="why">“${esc(p.text)}”</div>${downWarn(c.id, p.text)}` : ""}${pathForm}<div class="muted" style="margin-top:4px">Their nights set goals toward it until they walk it or let it go; a whisper is one deed on the way.</div></div>` : "";
  // Whisper takes the place of what they carry; Then adds a step in line after it; Path sets their long way.
  const whisperForm = BASE && c.alive && myIds.includes(c.id) ? `<form class="card-whisper" onsubmit="cardWhisper(event, '${esc(c.id)}')"><textarea data-keep="whisper" maxlength="400" rows="2" placeholder="Whisper to ${esc(c.name.split(" ")[0])} (a concrete deed works best)" required></textarea><div class="row"><button value="now">🤫 Whisper</button> <button value="then" title="after the one they carry, up to four in line">➕ Then</button> <span id="card-whisper-out" class="muted">${esc(stage.cardNote || "")}</span></div></form>` : "";
  // How one of one's own fights: 🛡 held to defence, ⚖ free, ⚔ on patrol (a player, Nov 15 2026:
  // they would choose when to strike).
  const atWar = state.factions[c.faction]?.hostile?.length > 0;
  const fights = c.patrol ? "on" : c.hold ? "hold" : "off";
  const fightsAs = { hold: ["🛡", "Holds to defence", "off their people's land they strike no one, and raid, waylay, burn and band with no one; at home they fight whoever comes"], off: ["⚖", "Fights as they choose", atWar ? "at war: hold them to defence, or send them to fight and burn by themselves" : "hold them to defence, or put them on patrol"], on: ["⚔️", "On patrol", "falls on enemies here they would beat, burns the enemy's unguarded buildings near by"] };
  const patrol = c.alive && (fights !== "off" || mine) ? `<div class="whisper-now">${fightsAs[fights][0]} <b>${fightsAs[fights][1]}</b> <span class="muted">${fightsAs[fights][2]}</span>${mine ? " " + [["hold", "🛡 Defend"], ["off", "⚖ Free"], ["on", "⚔️ Patrol"]].filter(([k]) => k !== fights).map(([k, t]) => `<button onclick="sendMessage({ kind: 'patrol', to: '${esc(c.id)}', text: '${k}' }, '#card-whisper-out')">${t}</button>`).join(" ") : ""}</div>` : "";
  // What they bring home is unpacked by the engine: to their home, their people's store, or half each.
  const shares = { "": "their own home", people: "their people's store", half: "half to each" };
  const share = c.alive && mine && state.factions[c.faction] ? `<div class="whisper-now">📦 <b>Brings home to ${shares[c.share || ""]}</b> ${["", "people", "half"].filter((k) => k !== (c.share || "")).map((k) => `<button onclick="sendMessage({ kind: 'share', to: '${esc(c.id)}', text: '${k || "own"}' }, '#card-whisper-out')">${k === "" ? "own home" : k === "people" ? "people's store" : "half"}</button>`).join(" ")}</div>` : "";
  const gear = c.alive && mine ? gearBlock(c) : "";
  // A question they put to their voice stands first, for their player to answer.
  const q = c.asked, rate = (k, t) => `<button class="${q?.rated === (k === "up" ? 1 : -1) ? "on" : ""}" title="${k === "up" ? "a good question" : "not a good question"}" onclick="sendMessage({ kind: 'rate', to: '${esc(c.id)}', text: '${k}' }, '#card-ask-out')">${t}</button>`;
  const ask = mine && q && (!q.answered || state.tick - q.answered < 24) ? `<div class="whisper-now asked">❓ <b>${first} asks you</b> <span class="muted">${clock(q.tick)}, ${askAge(q.tick)} · ${ASK_KINDS[q.kind] || ""}</span> ${rate("up", "👍")} ${rate("down", "👎")}<div class="why">“${esc(q.text)}”</div>${q.answered ? `<div class="muted">You answered ${clock(q.answered)}: it reaches them as a whisper.</div>` : `<form class="card-whisper" onsubmit="cardAnswer(event, '${esc(c.id)}')"><textarea data-keep="answer" maxlength="400" rows="2" placeholder="Answer ${first} (it comes to them as a whisper, in place of the one they carry)" required></textarea><div class="row"><button>🗣 Answer</button></div></form>`}<span id="card-ask-out" class="muted">${esc(stage.askNote || "")}</span></div>` : "";
  // What they told their voice unasked by night (sim::tell_voice): a find, a secret, a chance and what
  // could be done with it; 🤫 starts a whisper about it.
  const tips = mine ? c.tips || [] : [], t = tips[tips.length - 1];
  const rateTip = (k, e) => `<button class="${t?.rated === (k === "up" ? 1 : -1) ? "on" : ""}" title="${k === "up" ? "this helped" : "this did not help"}" onclick="sendMessage({ kind: 'rate', to: '${esc(c.id)}', text: 'tip ${k}' }, '#card-tip-out')">${e}</button>`;
  const tip = t ? `<div class="whisper-now">💡 <b>${first} tells you</b> <span class="muted">${clock(t.tick)}, ${askAge(t.tick)}</span> ${rateTip("up", "👍")} ${rateTip("down", "👎")} <button title="whisper them about it" onclick="tipWhisper()">🤫 Whisper of this</button><div class="why">“${esc(t.text)}”</div>${tips.length > 1 ? `<details><summary class="muted">Told before (${tips.length - 1})</summary>${tips.slice(0, -1).reverse().map((o) => `<div class="muted">${clock(o.tick)} “${esc(o.text)}”</div>`).join("")}</details>` : ""}<span id="card-tip-out" class="muted"></span></div>` : "";
  if (!c.alive) return `<h3>Dead</h3><div>☠️ ${deathOf(c)}</div>
    ${memory ? `<h3>Their last night's memory</h3><div class="why">${esc(memory.text)}</div>` : ""}`;
  const talk = mine ? speechBlock(c, first) : "";
  return `${ask}${tip}${patrol}${share}${gear}${path}${carried}${whisperForm}${talk}${needBars(c)}
    <h3>Now</h3><div>${esc(c.asleep ? "asleep" : a?.label || "idle")}</div>${a?.why ? `<div class="why">“${esc(a.why)}”</div>` : ""}
    ${c.mind?.plan ? `<h3>Plan</h3><div>${esc(c.mind.plan)}</div>` : ""}
    ${c.mind?.goals?.length ? `<h3>Wants</h3><div>${esc(c.mind.goals[0].text)}</div>` : ""}
    ${about ? `<h3>Around them</h3><ul class="plain">${about}</ul>` : ""}
    <h3>Lately</h3>${c.thoughts.slice(-4).reverse().map((t) => `<div class="thought ${t.failed ? "fail" : ""}"><div class="a">${clock(t.tick).slice(-5)} · ${esc(shortAction(t.action))}</div>${t.why ? `<div>“${esc(t.why)}”</div>` : ""}${t.failed ? `<div class="muted">✗ ${esc(t.failed)}</div>` : ""}</div>`).join("") || "<div class='muted'>nothing yet</div>"}
    ${memory ? `<h3>Last night they remembered</h3><div class="why">${esc(memory.text)}</div>` : ""}`;
}

// A whisper begun from what they told: the whisper box below takes it up, for the player to finish.
window.tipWhisper = () => {
  const box = document.querySelector('textarea[data-keep="whisper"]');
  if (!box) return;
  box.value = `Of what you told me: `;
  box.focus();
};

// The gear their player sets them, a piece a slot, of what they carry or their people's store holds
// (src/actions.rs kit_slot, kit_up): 🔒 they fight with it, keep it and take it up from the store at home.
const KIT_SLOTS = { near: "Near weapon", far: "Far weapon", armor: "Armour", shield: "Shield", ammo: "Ammo", ward: "Ward", tool: "Tool" };
function kitSlot(k) {
  const d = wiki?.items?.[work(k)?.item || k];
  if (!d) return null;
  return d.kind === "weapon" ? (d.ranged ? "far" : "near") : KIT_SLOTS[d.kind] ? d.kind : null;
}
function gearBlock(c) {
  const kit = c.kit || {}, store = state.factions[c.faction]?.stockpile || {};
  // Their own home, the first they own with room (actions::home_of).
  const home = Object.values(state.places).flatMap((p) => p.buildings).find((b) => b.owner === c.id && wiki?.buildings?.[b.kind]?.stash > 0)?.stash || {};
  const by = {};
  for (const [bag, where] of [[c.inventory, "carried"], [home, "home"], [store, "store"]]) {
    for (const [k, n] of Object.entries(bag || {})) {
      const s = n > 0 && kitSlot(k);
      if (s && !(by[s] ||= []).some((o) => o.k === k)) by[s].push({ k, where, p: wiki.items[work(k)?.item || k]?.power || 0 });
    }
  }
  const slots = Object.keys(KIT_SLOTS).filter((s) => by[s]?.length || kit[s]);
  if (!slots.length) return "";
  const row = (s) => {
    const opts = (by[s] || []).sort((a, b) => b.p - a.p || (work(b.k) ? 1 : 0) - (work(a.k) ? 1 : 0));
    return `<div>${KIT_SLOTS[s]}: <select onchange="sendMessage({ kind: 'kit', to: '${esc(c.id)}', text: '${s}=' + this.value }, '#card-whisper-out')"><option value="">their own choice</option>${opts.map((o) => `<option value="${esc(o.k)}"${kit[s] === o.k ? " selected" : ""}>🔒 ${esc(iname(o.k))}${o.p ? ` (${o.p})` : ""}${o.where !== "carried" ? ` · ${o.where === "home" ? "own home" : "store"}` : ""}</option>`).join("")}</select>${kit[s] ? ` ${iref(kit[s])}${c.inventory?.[kit[s]] ? "" : ' <span class="muted">· taken up when they are there</span>'}` : ""}</div>`;
  };
  return `<div class="whisper-now">⚔️ <b>Gear</b> <span class="muted">a piece set 🔒 they fight with, keep and take up from their own home or the store when there</span>${slots.map(row).join("")}</div>`;
}

// Goods as a small table, by kind, with what they are worth.
function goodsTable(b) {
  const rows = Object.entries(b || {}).filter(([k, n]) => k !== "coins" && n > 0).map(([k, n]) => [k, n, wiki?.items?.[k]])
    .sort(([ka, , a], [kb, , b]) => (a?.kind || "zz").localeCompare(b?.kind || "zz") || ka.localeCompare(kb));
  if (!rows.length) return "<div class='muted'>nothing</div>";
  const worth = rows.reduce((s, [, n, d]) => s + (d?.value || 0) * n, 0);
  return `<table class="mini"><tbody>${rows.map(([k, n, d]) => `<tr><td>${iref(k)}</td><td class="n">${n}</td><td class="muted">${esc(d?.kind || "")}</td></tr>`).join("")}</tbody></table>
    <div class="muted">worth about ${worth} coins</div>`;
}

// What they carry, keep at home, sell at a stall, ordered and command.
function bagTab(c) {
  const homes = Object.values(state.places).flatMap((p) => p.buildings.filter((b) => b.owner === c.id && b.stash).map((b) => [p, b]));
  const stall = state.stalls?.[c.id];
  const orders = (state.orders || []).filter((o) => o.by === c.id || o.maker === c.id);
  const mine = state.creatures.filter((m) => m.owner === c.id);
  const f = c.fighting;
  // What they fight with stands apart from the rest of the pack: one of each, a quiver whole.
  const used = {}, pack = { ...c.inventory };
  for (const k of f?.gear || []) {
    const n = wiki?.items?.[k]?.kind === "ammo" ? pack[k] || 0 : Math.min(1, pack[k] || 0);
    if (n > 0) { used[k] = n; pack[k] -= n; }
  }
  const fight = f ? `<h3>In use</h3>${Object.keys(used).length ? goodsTable(used) : "<div>bare hands</div>"}<div class="muted">${esc(f.odds)}</div>` : "";
  return `${fight}<h3>Carrying · ${c.coins} coins</h3>${goodsTable(pack)}
    ${homes.map(([p, b]) => `<h3>Home at ${esc(p.name)} · ${b.stash.coins || 0} coins</h3>${goodsTable(b.stash)}`).join("")}
    ${Object.keys(c.chest || {}).length ? `<h3>Chest at ${esc(state.places[state.factions[c.faction]?.home]?.name || "home")} · ${c.chest.coins || 0} coins</h3>${goodsTable(c.chest)}` : ""}
    ${stall ? `<h3>Stall: ${esc(stall.name || "")} <span class="muted">at ${esc(state.places[stall.place]?.name || "")}</span></h3><table class="mini"><tbody>${Object.entries(stall.goods || {}).map(([k, n]) => `<tr><td>${iref(k)}</td><td class="n">${n}</td><td class="muted">${stall.prices?.[k] ?? "?"} each</td></tr>`).join("")}</tbody></table>` : ""}
    ${orders.length ? `<h3>Orders</h3><ul class="plain">${orders.map((o) => `<li>${o.by === c.id ? "wants" : "makes for " + esc(state.characters[o.by]?.name || o.by) + ":"} ${o.count} ${iref(o.item)} for ${o.pay} coins at ${esc(state.places[o.place]?.name || o.place)}${o.ready ? " · ready" : ""}</li>`).join("")}</ul>` : ""}
    ${mine.length ? `<h3>Minions · ${mine.length}${upkeepText(mine)}</h3><ul class="plain">${troopLines(mine, false).join("")}</ul>` : ""}`;
}

// A skill marked as in Ultima Online: ▲ grows (no mark), ▼ gives way to other skills once the cap is full and is not offered by
// day, 🔒 neither grows nor fades. A click turns it to the next (players, Nov 7 2026).
const MARKS = { "": ["▲", "grows; click: let it fade"], down: ["▼", "learns nothing, gives its levels to other skills once the cap is full, and is not offered by day; click: hold it"], lock: ["🔒", "neither grows nor fades; click: let it grow"] };
const NEXT_MARK = { "": "down", down: "lock", lock: "up" };
function markSkill(ev, id, k) {
  ev.stopPropagation();
  const m = shownSet(`mark:${id}:${k}`, state.characters[id]?.marks?.[k] || ""), next = NEXT_MARK[m];
  pendingSet(`mark:${id}:${k}`, next === "up" ? "" : next);
  cardRefresh(true);
  sendMessage({ kind: "mark", to: id, text: `${k}=${next}` }, "#card-skill-out");
}

// A nature from the list, or the player's own words; the mailbox takes one a week a character.
function natureSet(sel, id) {
  const text = sel.value === "*" ? prompt("How do they take what they are bidden? In the second person, 10-300 characters (\"You help only where it pays you...\"). Once a week.") : sel.value;
  if (text) sendMessage({ kind: "nature", to: id, text: text.trim() }, "#card-skill-out");
}

// Each skill with how far to the next level; their trades marked.
function skillsTab(c) {
  const trade = new Set(c.profession_skills || []);
  const mine = BASE && c.alive && myIds.includes(c.id), marks = c.marks || {};
  const mark = (k) => { const [icon, tip] = MARKS[shownSet(`mark:${c.id}:${k}`, marks[k] || "")]; return mine ? `<button class="x" title="${tip}" onclick="markSkill(event, '${esc(c.id)}', '${esc(k)}')">${icon}</button>` : marks[k] ? icon : ""; };
  const nature = wiki?.natures?.[c.nature];
  const own = c.nature && !nature ? c.nature : "";
  const natures = mine && wiki?.natures ? `<select onchange="natureSet(this, '${esc(c.id)}')">${c.nature ? "" : "<option value=''>— their night will pick —</option>"}${Object.entries(wiki.natures).map(([k, n]) => `<option value="${esc(k)}"${k === c.nature ? " selected" : ""} title="${esc(n.line)}">${esc(n.name)}</option>`).join("")}<option value="*"${own ? " selected" : ""}>✍️ in your own words…</option></select> <span class="muted">once a week</span>` : esc(nature?.name || "");
  const natureLine = mine || c.nature ? `<div>🎭 <b>Nature</b> ${natures}${nature || own ? `<div class="why">${esc(nature?.line || own)}</div>` : ""}</div>` : "";
  // Trades (★) first, or by mark (▲, 🔒, ▼; the user, Nov 17 2026); each by level, highest first.
  if (stage.skillSort === undefined) try { stage.skillSort = localStorage.getItem("skillSort") || ""; } catch { stage.skillSort = ""; }
  const byMark = stage.skillSort === "mark", rank = (k) => ({ "": 0, lock: 1, down: 2 })[shownSet(`mark:${c.id}:${k}`, marks[k] || "")];
  const sorter = `<a href="#" onclick="event.preventDefault(); skillSort()">sort by ${byMark ? "trade ★" : "mark ▲🔒▼"}</a>`;
  // A skill at nothing still shows when it is marked or one's trade's: Alban Morina's brewing, a brewer's, sat
  // at 0 marked ▼, hidden, so the player never saw the mark that kept kilju off his list (Nov 17 2026).
  const rows = Object.entries({ ...Object.fromEntries([...trade, ...Object.keys(marks)].map((k) => [k, 0])), ...c.skills }).filter(([k, x]) => x > 0 || marks[k] || trade.has(k)).sort(([ka, a], [kb, b]) => (byMark ? rank(ka) - rank(kb) : trade.has(kb) - trade.has(ka)) || b - a).map(([k, x]) => {
    const l = level(x), f = Math.min(100, (100 * (x - l * l)) / (2 * l + 1)), open = stage.cardSkill === k;
    return `<tr class="skill${open ? " open" : ""}" onclick="cardSkill('${esc(k)}')"><td>${mark(k)} ${SKILL_ICONS[k] || "·"} ${esc(k)}${trade.has(k) ? " ★" : ""}</td><td class="n">${l}</td><td><div class="bar"><i style="width:${f}%;background:var(--gold)"></i></div></td></tr>
      ${open ? `<tr class="skill-info"><td colspan="3">${skillInfo(k, l)}</td></tr>` : ""}`;
  }).join("");
  // Prompt genes kept for good (src/genes.rs): what this mind thinks with, and whose it took up.
  const g = c.genome, geneLine = g?.genes?.length ? `<div>🧬 <b>Genes</b> ${g.genes.map(esc).join(", ")}<span class="muted"> · since session ${g.since}${g.from ? `, from ${esc(g.from)}` : ""}</span></div>` : "";
  return `${natureLine}${geneLine}<div class="muted">${skillTotal(c)} of ${SKILL_CAP} levels a mind holds${c.professions?.length ? ` · trades: ${c.professions.map(esc).join(", ")} (★)` : ""}${mine ? " · ▲ grows, ▼ gives way at the cap and is not done by day, 🔒 held" : ""} · ${sorter} <span id="card-skill-out"></span></div>
    ${c.mind?.study ? `<div>Studying <b>${esc(c.mind.study)}</b></div>` : ""}
    <table class="mini"><tbody>${rows || "<tr><td class='muted'>none yet</td></tr>"}</tbody></table>`;
}

function mindTab(c) {
  const m = c.mind || {};
  const list = (xs) => `<ul class="plain">${xs.map((x) => `<li>${esc(x)}</li>`).join("") || "<li class='muted'>—</li>"}</ul>`;
  return `${m.story ? `<h3>Their story</h3><div class="why">${esc(m.story)}</div>` : ""}
    ${m.belief?.length ? `<h3>🕯 What they believe</h3>${list(m.belief)}` : ""}
    ${m.threads || (state.oaths || []).some((p) => p.members.includes(c.id)) ? `<h3>Oaths & schemes</h3>${bondsHtml(c)}` : ""}
    ${debtsHtml(c) ? `<h3>⚖ Debts</h3>${debtsHtml(c)}` : ""}
    <h3>Plan</h3><div>${esc(m.plan || "—")}</div>
    <h3>Goals</h3><ul class="plain">${goalLines(c) || "<li class='muted'>—</li>"}</ul>
    ${m.today?.length ? `<h3>Today</h3>${list(m.today)}` : ""}
    <h3>Lessons</h3>${list(m.lessons || [])}
    <h3>Holds true</h3>${list(m.knowledge || [])}
    <h3>Memories</h3><ul class="plain">${memoryLines(c) || "<li class='muted'>none yet</li>"}</ul>`;
}

function skillSort() { stage.skillSort = stage.skillSort === "mark" ? "" : "mark"; try { localStorage.setItem("skillSort", stage.skillSort); } catch {} cardRefresh(true); }

function cardSkill(k) { stage.cardSkill = stage.cardSkill === k ? null : k; cardRefresh(true); }

// Rules the content does not tell: what a skill does beyond its crafts and gathering (from the wiki).
const SKILL_RULES = {
  stealth: "Divides the chance of being caught stealing or dosing by 1 + 0.1 × level; spots a spring trap (10% + 5% a level); lets a backstab strike unseen (it wants stealth 10).",
  stealing: "Each theft carries off 10% more a level (4 items or 10 coins at 0); lockpicks open a lock 40% of the time + 5% a level.",
  investigation: "Traces a theft nobody saw: 35% + 6% a level − 4% a level of the thief's stealth; sees through a rumour whose teller performs worse.",
  performing: "Each awake listener enjoys it 50% + 5% a level, trusts the performer more and tips a coin or two.",
  exploring: "Opens hidden roads: 25% + 10% a level, at most 80%; rare finds want a practised explorer (4 to 10).",
  husbandry: "Tames a wild beast with bait: a wolf, boar or fell sheep easily, a bear at about 4, an aurochs at about 6, an ember drake at about 15; gathers eggs, milk and fleece from the pens; butchers livestock.",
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
  const where = {};
  for (const p of Object.values(state.places)) for (const r of p.resources) if (r.skill === k) (where[r.item] ||= new Set()).add(p.name);
  for (const [id, b] of Object.entries(wiki?.buildings || {})) if (b.resource?.skill === k) (where[b.resource.item] ||= new Set()).add(`a ${b.name || id}`);
  const gathers = Object.entries(where).map(([item, at]) => `${iref(item)} <span class="muted">(${[...at].slice(0, 4).map(esc).join(", ")}${at.size > 4 ? "…" : ""})</span>`);
  return `${SKILL_RULES[k] ? `<div>${SKILL_RULES[k]}</div>` : ""}
    ${trades.length ? `<div><b>Trades:</b> ${trades.join(", ")}</div>` : ""}
    ${open.length ? `<div><b>Can make · ${open.length}:</b> ${open.slice(0, 10).map(([id]) => rref(id)).join(", ")}${open.length > 10 ? "…" : ""}</div>` : ""}
    ${locked.length ? `<div class="muted"><b>Next:</b> ${locked.slice(0, 5).map(([id, r]) => `${rref(id)} (${r.min_skill})`).join(", ")}${locked.length > 5 ? "…" : ""}</div>` : ""}
    ${gathers.length ? `<div><b>Gathers:</b> ${gathers.join(", ")}</div>` : ""}
    ${!SKILL_RULES[k] && !trades.length && !recipes.length && !gathers.length ? "<div class='muted'>Rises by use; nothing in the valley's content names it yet.</div>" : ""}
    <div class="muted">Level is the square root of practice: ${(l + 1) ** 2} for level ${l + 1}.</div>`;
}

const deedsTab = (c) => `<h3>What they did</h3><ul class="plain">${deedLines(c, 30) || "<li class='muted'>nothing yet</li>"}</ul>
  <h3>Thoughts and decisions</h3>${thoughtLines(c) || "<div class='muted'>none yet</div>"}`;

const lifeTab = (c) => `<div>${esc(c.species)} · ${esc(c.persona)}</div>
  ${c.seed_goal ? `<div class="muted">Came seeking: ${esc(c.seed_goal)}</div>` : ""}
  ${c.secret ? `<p><b>Secret:</b> <i>${esc(c.secret)}</i> <span class="muted">(only they know)</span></p>` : ""}
  ${lifeOf(c, false)}`;

// A place: what it is, what can be gathered there, its people's stockpile, what is going up and who is here.
function placeCard(pid) {
  const p = state.places[pid];
  if (!p) return "";
  const home = homeOf(pid);
  const people = Object.values(state.characters).filter((c) => c.place === pid && c.alive);
  // A place's wells, fields and pits of one yield count as one.
  const sum = {};
  for (const r of p.resources) { const t = (sum[r.item] ||= [0, 0]); t[0] += r.stock; t[1] += r.max; }
  const res = Object.entries(sum).map(([k, [n, max]]) => `<tr><td>${iref(k)}</td><td class="n">${Math.floor(n)} / ${max}</td></tr>`).join("");
  const kinds = {};
  for (const b of p.buildings) kinds[b.kind] = (kinds[b.kind] || 0) + 1;
  // All the place card of the wiki tells, so the map leaves nothing out.
  const beasts = {};
  for (const m of state.creatures || []) if (m.place === pid) beasts[m.kind] = (beasts[m.kind] || 0) + 1;
  const stalls = Object.entries(state.stalls || {}).filter(([, s]) => s.place === pid).map(([o, s]) => `${esc(s.name || "a stall")} <span class="muted">(${pref(o)})</span>`);
  const roads = (state.routes || []).filter((r) => r.includes(pid)).map((r) => plref(r[0] === pid ? r[1] : r[0]));
  const notices = (p.notices || []).slice(-3).reverse();
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${placeIcon(p.kind)}</div><div><b>${esc(p.name)}</b>
      <div class="muted">${home ? sig(home) + fref(home) + "'s home" : esc(p.kind)}${p.owner && p.owner !== home ? ` · land of ${fref(p.owner)}` : ""}${occText(p)}${p.plots_total ? ` · ${plotsText(p)}` : ""}</div></div></div>
    <div class="why">${esc(p.description)}</div>
    ${pid === state.altar ? altarBlock() : ""}
    ${p.seen === undefined ? "" : `<div class="muted">🌫️ ${p.seen ? `As your people last saw it, ${clock(p.seen)}.` : "None of your people has been here."}</div>`}
    ${(() => { const l = lately()[pid]; return l ? `<h3>Lately here</h3><ul class="plain">${l.slice(0, 8).map((m) => `<li>${m.icon} <span class="muted">${clock(m.e.tick)}</span> ${clip(m.e.text, 220)}${fightLink(m.e)}</li>`).join("")}</ul>` : ""; })()}
    ${p.buildings.length ? `<h3>Buildings · ${p.buildings.length}</h3><div>${Object.entries(kinds).map(([b, n]) => bref(b) + (n > 1 ? ` ×${n}` : "")).join(", ")}</div>` : ""}
    ${res ? `<h3>To gather</h3><table class="mini"><tbody>${res}</tbody></table>` : ""}
    ${p.sites.map((x) => `<h3>Going up: ${bref(x.kind)}</h3><div>${Math.round((100 * x.work_done) / x.work_needed)}% done${Object.keys(x.needed || {}).length ? `; still wants ${wbag(x.needed)}` : ""}</div>`).join("")}
    ${Object.keys(beasts).length ? `<h3>Creatures</h3><div>${Object.entries(beasts).map(([b, n]) => `${n} ${cref(b)}`).join(", ")}</div>` : ""}
    ${stalls.length ? `<h3>Stalls</h3><div>${stalls.join(", ")}</div>` : ""}
    ${Object.keys(p.ground || {}).length ? `<h3>On the ground</h3><div>${ibag(p.ground)}</div>` : ""}
    ${notices.length ? `<h3>Notices</h3><ul class="plain">${notices.map((n) => `<li>“${clip(n.text, 160)}” <span class="muted">— ${pref(n.by)}</span></li>`).join("")}</ul>` : ""}
    ${roads.length ? `<h3>Roads to</h3><div>${roads.join(", ")}</div>` : ""}
    ${home && state.factions[home].treasury !== undefined ? `<h3>Stockpile</h3>${goodsTable(state.factions[home].stockpile)}` : ""}
    ${p.seen !== undefined ? "" : `<h3>Here · ${people.length}</h3>`}<div>${people.map((c) => `<span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"};cursor:pointer" onclick="cardOpen({ person: '${esc(c.id)}' })">${esc(c.name)}</span>`).join("") || "<span class='muted'>nobody</span>"}</div>`;
}

// The altar's price and the spirits waiting there, each with how much is laid for them.
function altarBlock() {
  const price = state.resurrect_cost?.coins || 0, dead = altarSpirits();
  return `<h3>🕯️ Raise the fallen · ${num(price)} coins</h3><div>A slain player's character waits here until ${num(price)} coins lie on the altar for them; anyone standing here may lay theirs. Nothing else raises them.</div>
    ${dead.length ? `<ul class="plain">${dead.map((c) => `<li><span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"};cursor:pointer" onclick="cardOpen({ person: '${esc(c.id)}' })">👻 ${esc(c.name)}</span> ${num(c.offered || 0)} / ${num(price)} <span class="muted">· ${num(price - (c.offered || 0))} still wanted</span></li>`).join("")}</ul>` : `<div class="muted">No spirit waits here now.</div>`}`;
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
    .map(([id, r]) => `<li><b>${rref(id)}</b> <span class="muted">${wbag(r.inputs)} → ${r.creature ? "a " + cref(r.creature) : r.feast ? "a feast" : wbag(r.outputs)} · ${esc(r.skill)}${r.min_skill ? " " + r.min_skill : ""}</span></li>`);
  const levels = [...new Set(bs.map((b) => b.level))].sort((x, y) => x - y);
  // As the engine's no_need: a level that adds only walls is not raised away from its people's home
  // (the user, Nov 15 2026: the card offered the next level of a watch post afield).
  const wallsAfield = d.defense && !(d.housing || d.minion_capacity || d.storage || d.pens || d.plots || d.station || d.resource)
    && bs.length && bs.every((b) => b.faction && state.factions[b.faction]?.home !== stage.scene);
  // Whose each one is (homes stand on lots of their own).
  const byOwner = {};
  for (const b of bs) if (b.owner) byOwner[b.owner] = (byOwner[b.owner] || 0) + 1;
  const owned = Object.keys(byOwner).length ? `<h3>Owned by</h3><div>${Object.entries(byOwner).map(([o, n]) => esc(state.characters[o]?.name || o) + (n > 1 ? ` ×${n}` : "")).join(", ")}</div>` : "";
  const free = d.stash ? bs.filter((b) => !b.owner).length : 0;
  // One's own people's common buildings here at home may be put to its council to pull down, as the
  // Council's demolish motion (players asked for it on the building, Nov 12 2026).
  const fid = homeOf(stage.scene), mine = fid && myPeoples.get(fid) ? bs.filter((b) => b.faction === fid && !b.owner) : [];
  const pull = mine.length ? `<h3>Pull down</h3><div class="muted">Put it to your council: if it votes yes at its next meeting, the building comes down and part of what it took comes back to the store.</div>${mine.map((b) => `<div>#${b.id} <span class="muted">lvl ${b.level || 1} · ${Math.round(b.condition ?? 100)}/100</span> <button onclick="cardDemolish('${esc(fid)}', ${b.id})">🪓 Propose</button></div>`).join("")}<div id="card-demolish-out" class="muted">${esc(stage.demolishNote || "")}</div>` : "";
  const working = (stage.atLot?.[kind] || []).map((c) => `<span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"}">${esc(c.name)}</span>`).join("");
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${BUILDING_ICONS[kind] || "🏠"}</div><div><b>${esc(d.name || kind.replace(/_/g, " "))}</b>${bs.length > 1 ? ` ×${bs.length}` : ""}
      <div class="muted">${esc(p.name)}${whose ? " · " + whose : ""}</div></div></div>
    ${buildingEffect(d, kind) || d.note ? `<h3>What it does</h3>${buildingEffect(d, kind) ? `<div>${buildingEffect(d, kind)}</div>` : ""}${buildingNote(d.note)}` : ""}
    <div style="margin-top:4px">${bref(kind, "What it costs and where else it stands →")}</div>
    ${bs.length ? `<div class="muted" style="margin-top:6px">Level ${levels.join(", ")}${bs[0].wage ? ` · wage ${bs[0].wage}` : ""}</div>` : ""}
    ${conditionLine(d, bs)}
    ${wallsAfield ? `<div class="muted">Levels add only walls, and walls count only at a people's home: this one rises no higher here.</div>` : levelsUp(d) && levels.some((l) => l < 3) ? `<div class="muted">Next level: ${levels.filter((l) => l < 3).map((l) => `to ${l + 1}: ${upgradeText(d, l)}`).join(" · ")}</div>` : ""}
    ${sites.map((x) => `<h3>Being built${x.upgrade ? " (a level up)" : ""}</h3><div>${Math.round((100 * x.work_done) / x.work_needed)}% of the work done${Object.keys(x.needed || {}).length ? `; still wants ${wbag(x.needed)}` : ""}</div>`).join("")}
    ${owned}${free ? `<div class="muted" style="margin-top:6px">${free} nobody's home yet</div>` : ""}
    ${pull}
    ${working ? `<h3>Here now</h3><div>${working}</div>` : ""}
    ${made.length ? `<h3>Made here · ${made.length}</h3><ul class="plain">${made.slice(0, 12).join("")}${made.length > 12 ? `<li>${bref(kind, `all ${made.length} →`)}</li>` : ""}</ul>` : ""}`;
}

// How worn buildings are (wear 1 a day from 100); below 50 a station works and a source yields at half.
function conditionLine(d, bs) {
  if (!bs.length) return "";
  const cs = bs.map((b) => Math.round(b.condition ?? 100)).sort((x, y) => x - y), worn = cs.filter((x) => x < 50).length;
  const half = worn && (d.station || d.resource) ? (d.station ? ", working at half speed" : ", yielding half") : "";
  const range = cs[0] === cs[cs.length - 1] ? `${cs[0]}/100` : `${cs[0]}–${cs[cs.length - 1]}/100`;
  const note = !worn ? "" : bs.length === 1 ? ` · worn${half}` : ` · ${worn} of ${bs.length} worn below 50${half}`;
  return `<div class="muted">Condition <span style="color:${worn ? "var(--red)" : "var(--green)"}">${range}</span>${note}</div>`;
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
    ${conditionLine(d, [b])}
    <div style="margin-top:6px"><span class="chip" style="border-color:${factionColor[c.faction] || "var(--line)"};cursor:pointer" onclick="cardOpen({ person: '${esc(cid)}' })">${esc(c.name)}</span> <span class="muted">${where}</span></div>
    <h3>Kept here · ${b.stash?.coins || 0} coins</h3>${goodsTable(b.stash)}
    ${d.stash ? `<div class="muted" style="margin-top:4px">Room for weight ${d.stash * b.level}; only ${esc(c.name.split(" ")[0])} opens it.</div>` : ""}`;
}

// Back after a while: what one's own characters and their people went through since this browser last
// looked, on four pages (a player, Nov 17 2026: the deeds and goods were there, the stories missing):
// the people's story, each one's deeds, skills gained, and coin and goods. Skills, coin, store and trust
// are told against what this browser saw last time (stage.awaySnap); the rest from the log, which is
// loaded back to the hour one left (at most 8 more pages).
const AWAY_TABS = [["story", "📜 Story"], ["folk", "👥 Folk"], ["skills", "📈 Skills"], ["coin", "💰 Coin & goods"]];
function awayTab(t) { stage.awayTab = t; cardRefresh(true); $("#stage-card").scrollTop = 0; }

// What a motion is about, its numbers dropped: "declare war on Ashford Folk", "pay coins from the treasury to Beard".
const motionWhat = (t) => (t.match(/council: (.*?)(?: - "|: "|\. The council|$)/)?.[1] || "").replace(/\d+ /g, "").replace(/\.$/, "");
// The people's news worth a line, the dearest first: war and peace, votes decided, raids, deaths, buildings.
// Scheming counts as a turn too: the Brotherhood's summary read "no great turns" while it stole and set rumours (Nov 18, 2026).
const STORY_KINDS = new Set(["council", "raid", "death", "built", "wagon_robbed", "raze", "defect", "arrival", "leave", "feast", "discovered", "combat", "gaol", "arrest",
  "steal", "theft", "arson", "brand", "capture", "blood", "avenged", "bounty", "secret", "rumor", "pry", "debt_broken", "treasure", "disguise", "deal"]);
function storyWeight(e) {
  const t = e.text;
  if (/\bwar\b|peace|alliance|truce|treaty/i.test(t) && !t.includes("puts a motion") && !t.includes("withdraws")) return 0;
  if (e.kind === "council" && /passes motion|rejects motion|aim is set down/.test(t)) return 1;
  if (["raid", "death", "raze", "defect", "wagon_robbed", "steal", "theft", "arson", "brand", "blood", "avenged"].includes(e.kind)) return 1;
  if (["disguise", "deal"].includes(e.kind)) return 3;
  if (e.kind === "council" && /puts a motion|withdraws|not put/.test(t)) return 9;
  return 2;
}

function awayStory(since, mine, snap) {
  const peoples = [...new Set(mine.map((c) => c.faction))].filter((f) => state.factions[f]);
  return peoples.map((f) => {
    const p = state.factions[f], ours = (a) => state.characters[a]?.faction === f;
    const evs = events.filter((e) => e.tick > since && STORY_KINDS.has(e.kind) && (e.data?.news_for === f || (e.kind !== "council" && e.kind !== "combat" && e.actors?.some(ours))));
    // The council in one line: what was put how often, then how the votes went.
    const council = evs.filter((e) => e.kind === "council"), put = {};
    for (const e of council) if (e.text.includes("puts a motion")) { const w = motionWhat(e.text); if (w) put[w] = (put[w] || 0) + 1; }
    const n = (re) => council.filter((e) => re.test(e.text)).length;
    const puts = Object.entries(put).sort((a, b) => b[1] - a[1]);
    const councilLine = puts.length ? `<div>🏛 <b>Council</b>: ${puts.reduce((s, x) => s + x[1], 0)} motions put — ${puts.slice(0, 4).map(([w, k]) => `${k > 1 ? k + "× " : ""}${esc(w)}`).join("; ")}${puts.length > 4 ? "; …" : ""} · ${n(/passes motion/)} passed, ${n(/rejects motion/)} rejected, ${n(/withdraws motion/)} withdrawn</div>` : "";
    const lines = evs.filter((e) => storyWeight(e) < 9).map((e, i) => [storyWeight(e), i, e]).sort((a, b) => a[0] - b[0] || b[1] - a[1]).slice(0, 10).map((x) => x[2]).sort((a, b) => a.tick - b.tick);
    // Trust among one's own toward their fellows and others, against last time: what moved most.
    const moves = [];
    for (const c of mine) for (const [o, r] of Object.entries(c.mind?.relations || {})) {
      const was = snap?.chars?.[c.id]?.trust?.[o];
      if (c.faction === f && was != null && r.trust != null && r.trust !== was) moves.push([c, o, r.trust, r.trust - was]);
    }
    const kin = moves.filter((m) => ours(m[1])), avg = kin.length ? kin.reduce((s, m) => s + m[3], 0) / kin.length : 0;
    const trust = moves.length ? `<div>🤝 <b>Trust</b>${kin.length ? ` among ${esc(p.name)}: ${avg > 0 ? "+" : ""}${avg.toFixed(1)} on the ties that moved` : ""} · ${moves.sort((a, b) => Math.abs(b[3]) - Math.abs(a[3])).slice(0, 4).map(([c, o, t, d]) => `${esc(c.name.split(" ")[0])} → ${esc(state.characters[o]?.name?.split(" ")[0] || o)} ${t} (${d > 0 ? "+" : ""}${d})`).join(", ")}</div>` : "";
    const aims = (p.aims || []).map((a) => `<li>${a.since > since ? "🆕 " : ""}${esc(a.text)}</li>`).join("");
    const plans = mine.filter((c) => c.faction === f && c.alive && c.mind?.plan).map((c) => `<li><b>${esc(c.name.split(" ")[0])}</b>: ${clip(c.mind.plan, 220)}</li>`).join("");
    const words = mine.filter((c) => c.faction === f).flatMap((c) => (c.mind?.memories || []).filter((m) => m.tick > since).slice(-2).map((m) => `<li><b>${esc(c.name.split(" ")[0])}</b>: <i>${esc(m.text)}</i></li>`)).join("");
    // Fights among people come first, as cards to watch (the user, Nov 25 2026).
    const fights = pvpFights(since, f).sort((a, b) => fightWeight(b) - fightWeight(a)).slice(0, 4);
    return `<h3>${esc(p.name)}</h3>
      ${fights.length ? `<h3>⚔ Your folk fought</h3>${fights.map(fightCard).join("")}` : ""}
      ${lines.length ? `<ul class="plain">${lines.map((e) => `<li><span class="muted">${clock(e.tick)}</span> ${EVENT_ICONS[e.kind] || "•"} ${clip(e.text, 200, linkText)}</li>`).join("")}</ul>` : "<div class='muted'>No great turns for the people.</div>"}
      ${councilLine}${trust}
      ${aims ? `<h3>🎯 Aims now</h3><ul class="plain">${aims}</ul>` : ""}
      ${plans ? `<h3>🗺 What they mean to do</h3><ul class="plain">${plans}</ul>` : ""}
      ${words ? `<h3>💭 In their own words</h3><ul class="plain">${words}</ul>` : ""}`;
  }).join("") + awayBattles(since, peoples);
}

// The greatest fights among others while one was away.
function awayBattles(since, peoples) {
  const big = pvpFights(since).filter((e) => !peoples.some((f) => fightPeoples(e).has(f))).sort((a, b) => fightWeight(b) - fightWeight(a)).slice(0, 2);
  return big.length ? `<h3>⚔ Elsewhere in the valley</h3>${big.map(fightCard).join("")}` : "";
}

function awayFolk(since, mine) {
  return mine.map((c) => {
    const mineEv = events.filter((e) => e.tick > since && e.actors?.includes(c.id) && e.kind !== "say" && e.kind !== "failed");
    const counts = {};
    for (const e of mineEv) if (e.actors[0] === c.id && DEEDS.has(e.kind)) counts[e.kind] = (counts[e.kind] || 0) + 1;
    const big = mineEv.filter((e) => ["combat", "death", "steal", "theft", "trade", "built", "raid", "backstab", "debt_broken"].includes(e.kind)).slice(-4).reverse();
    const said = events.filter((e) => e.kind === "say" && e.tick > since && e.actors?.[0] === c.id).length;
    return `<h3>${faceOf(c)} ${esc(c.name)}${c.alive ? "" : " ☠️"}</h3>
      <div>${Object.entries(counts).map(([k, n]) => `${EVENT_ICONS[k] || "•"} ${n}`).join(" · ") || "<span class='muted'>little of note</span>"}${said ? ` · 💬 ${said}` : ""}</div>
      ${big.length ? `<ul class="plain">${big.map((e) => `<li><span class="muted">${clock(e.tick)}</span> ${EVENT_ICONS[e.kind] || "•"} ${clip(e.text, 140, linkText)}${fightLink(e)}</li>`).join("")}</ul>` : ""}
      <div class="muted">Now: ${esc(c.alive ? (c.asleep ? "asleep" : c.activity?.label || "idle") + " at " + (state.places[c.place]?.name || "") : "dead")}</div>`;
  }).join("");
}

const awayNoSnap = "<div class='muted'>Told against what this browser saw last time: from your next visit.</div>";
function awaySkills(mine, snap) {
  if (!snap) return awayNoSnap;
  return mine.map((c) => {
    const was = snap.chars?.[c.id]?.skills;
    if (!was) return "";
    const rows = Object.entries(c.skills || {}).map(([k, x]) => [k, level(was[k] || 0), level(x), x - (was[k] || 0)]).filter((r) => r[3] > 0.5).sort((a, b) => b[2] - b[1] - (a[2] - a[1]) || b[3] - a[3]);
    const up = rows.filter((r) => r[2] > r[1]), down = Object.entries(was).filter(([k, x]) => level(c.skills?.[k] || 0) < level(x));
    return `<h3>${faceOf(c)} ${esc(c.name)}</h3>
      ${up.length ? `<div>${up.map(([k, a, b]) => `${SKILL_ICONS[k] || "·"} <b>${esc(k)}</b> ${a} → ${b}`).join(" · ")}</div>` : `<div class="muted">no new levels${rows.length ? `; practised most: ${rows.slice(0, 3).map((r) => esc(r[0])).join(", ")}` : ""}</div>`}
      ${down.length ? `<div class="muted">gave way: ${down.map(([k, x]) => `${esc(k)} ${level(x)} → ${level(c.skills?.[k] || 0)}`).join(", ")}</div>` : ""}`;
  }).join("") || "<div class='muted'>No skills moved.</div>";
}

function awayCoin(since, mine, snap) {
  const sign = (d) => `${d > 0 ? "+" : ""}${d}`;
  const peoples = [...new Set(mine.map((c) => c.faction))].filter((f) => state.factions[f]);
  const folk = snap ? mine.map((c) => { const w = snap.chars?.[c.id]?.coins; return w == null ? "" : `<tr><td>${esc(c.name)}</td><td class="n">${c.coins}</td><td class="n">${sign(c.coins - w)}</td></tr>`; }).join("") : "";
  const ppl = peoples.map((f) => {
    const p = state.factions[f], was = snap?.peoples?.[f];
    const evs = events.filter((e) => e.tick > since && e.data?.news_for === f);
    const sum = (kind, get) => evs.filter((e) => e.kind === kind).reduce((s, e) => s + (get(e) || 0), 0);
    const keep = sum("keep", (e) => +(e.text.match(/pays its townsfolk (\d+)/)?.[1] || 0)), spoiled = sum("spoiled", (e) => e.data.value);
    const bought = evs.filter((e) => e.kind === "delivery" && e.text.includes(`brings ${p.name}`)).reduce((s, e) => s + (e.data.coins || 0), 0);
    const robbed = events.filter((e) => e.tick > since && e.kind === "raid" && e.place === p.home && e.data?.success && !e.actors?.some((a) => state.characters[a]?.faction === f)).length;
    let goods = "";
    if (was?.stockpile) {
      const worth = (k) => wiki?.items?.[k]?.value || 0;
      const d = [...new Set([...Object.keys(was.stockpile), ...Object.keys(p.stockpile || {})])].map((k) => [k, (p.stockpile?.[k] || 0) - (was.stockpile[k] || 0)]).filter((x) => x[1]).map(([k, n]) => [k, n, n * worth(k)]);
      const row = ([k, n, v]) => `<tr><td>${iref(k)}</td><td class="n">${sign(n)}</td><td class="n muted">${v ? sign(v) + "c" : ""}</td></tr>`;
      const more = d.filter((x) => x[1] > 0).sort((a, b) => b[2] - a[2] || b[1] - a[1]).slice(0, 8), less = d.filter((x) => x[1] < 0).sort((a, b) => a[2] - b[2] || a[1] - b[1]).slice(0, 8);
      const net = d.reduce((s, x) => s + x[2], 0);
      goods = d.length ? `<div class="muted">Store: ${sign(net)} coins' worth in goods</div><table class="mini"><tbody>${more.map(row).join("")}${less.map(row).join("")}</tbody></table>` : "<div class='muted'>Store: as it was.</div>";
    }
    const flows = [keep && `🔧 ${keep} paid to keep buildings`, bought && `🛒 ${bought} paid for goods wagons brought`, spoiled && `🥀 ${spoiled} coins' worth spoiled`, robbed && `🗝 store robbed ${robbed}×`].filter(Boolean);
    return `<h3>${esc(p.name)}</h3>
      <div>🏦 Treasury <b>${p.treasury ?? "?"}</b>${was?.treasury != null && p.treasury != null ? ` (${sign(p.treasury - was.treasury)})` : ""}</div>
      ${flows.length ? `<div class="muted">${flows.join(" · ")}</div>` : ""}${goods}`;
  }).join("");
  return `${ppl}${folk ? `<h3>Purses</h3><table class="mini"><tbody>${folk}</tbody></table>` : snap ? "" : awayNoSnap}`;
}

function awayCard() {
  const since = stage.away, mine = myIds.map((id) => state.characters[id]).filter(Boolean), snap = stage.awaySnap;
  if (!mine.length) return "";
  if (events.length && events[0].tick > since && eventStart > 0 && (stage.awayLoads || 0) < 8 && !loadingOlder) { stage.awayLoads = (stage.awayLoads || 0) + 1; loadOlder(); }
  const tab = AWAY_TABS.some(([t]) => t === stage.awayTab) ? stage.awayTab : "story";
  const page = { story: () => awayStory(since, mine, snap), folk: () => awayFolk(since, mine), skills: () => awaySkills(mine, snap), coin: () => awayCoin(since, mine, snap) }[tab]();
  const short = events.length && events[0].tick > since ? `<div class="muted">The log loaded reaches back to ${clock(events[0].tick)}.</div>` : "";
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">⏳</div><div><b>While you were away</b><div class="muted">${state.tick - since} hours since you last looked</div></div></div>
    <div class="tabs">${AWAY_TABS.map(([t, label]) => `<button class="${t === tab ? "on" : ""}" onclick="awayTab('${t}')">${label}</button>`).join("")}</div>
    ${short}${page}`;
}

// What one's own looked like, kept with the hour so the next visit can tell what changed.
function awaySnapshot() {
  const chars = {}, peoples = {};
  for (const id of myIds) {
    const c = state.characters[id];
    if (!c) continue;
    chars[id] = { skills: c.skills || {}, coins: c.coins, trust: Object.fromEntries(Object.entries(c.mind?.relations || {}).map(([o, r]) => [o, r.trust])) };
    const p = state.factions[c.faction];
    if (p && !peoples[c.faction]) peoples[c.faction] = { treasury: p.treasury, stockpile: p.stockpile || {} };
  }
  return { tick: state.tick, chars, peoples };
}

// The hour this browser last looked, kept; on coming back after six hours or more, with one's own
// characters known (their code is looked up a moment after the page opens), the card above opens once.
{
  let seen = 0, snapAt = 0;
  const opened = Date.now();
  try { seen = +localStorage.getItem("hollowmark-seen") || 0; } catch {}
  try { stage.awaySnap = JSON.parse(localStorage.getItem("hollowmark-snap") || "null"); } catch {}
  setInterval(() => {
    if (!state || (!myIds.length && Date.now() - opened < 8000)) return;
    if (!stage.awayChecked) {
      stage.awayChecked = true;
      if (seen && myIds.length && state.tick - seen >= 6 && !stage.card) { stage.away = seen; cardOpen({ away: true }); }
    }
    try { localStorage.setItem("hollowmark-seen", String(state.tick)); } catch {}
    if (myIds.length && state.tick !== snapAt) {
      snapAt = state.tick;
      try { localStorage.setItem("hollowmark-snap", JSON.stringify(awaySnapshot())); } catch {}
    }
  }, 2000);
}

// One creature on the map: whose it is, where and what it is at, its health and load, then what its kind is.
function creatureCard(id) {
  const m = (state.creatures || []).find((x) => x.id === id);
  if (!m) return "";
  const d = wiki?.creatures?.[m.kind] || state.creature_kinds?.[m.kind] || wiki?.world?.creatures?.[m.kind] || {};
  const order = m.order?.order === "hold" ? `holding ${plref(m.order.place)}` : m.order?.order === "guard" ? "guarding home" : m.order?.order && m.order.order !== "idle" ? esc(m.order.order) : "idle";
  const doing = m.heading && m.busy_until > state.tick ? `on the way to ${plref(m.heading)}` : order;
  const whose = m.owner ? `${pref(m.owner)}'s` : m.faction ? `of ${fref(m.faction)}` : "wild";
  const strong = m.empower && m.empowered_until > state.tick ? ` (+${m.empower}% till ${clock(m.empowered_until)})` : "";
  return `<button class="close" onclick="cardClose()">×</button>
    <div class="who"><div class="face">${BEAST_ICONS[m.kind] || (RISEN.has(m.kind) ? "💀" : "🐾")}</div><div><b>${esc(d.name || m.kind.replace(/_/g, " "))}</b>
      <div class="muted">${whose} · at ${plref(m.place)}</div></div></div>
    <div>${doing}</div>
    <table class="mini"><tbody>
      ${d.strength != null ? `<tr><td>strength</td><td class="n">${d.strength}${strong}</td></tr>` : ""}
      <tr><td>health</td><td class="n">${Math.round(m.health)}</td></tr>
      ${d.carry ? `<tr><td>carries</td><td class="n">${d.carry}</td></tr>` : ""}
      ${d.gather_rate ? `<tr><td>gathers</td><td class="n">×${+d.gather_rate.toFixed(2)}</td></tr>` : ""}
    </tbody></table>
    ${Object.keys(m.carrying || {}).length ? `<h3>Carrying</h3><div>${ibag(m.carrying)}</div>` : ""}
    <h3>Its kind</h3><div class="info-in-card">${creatureInfo(m.kind)}</div>`;
}
