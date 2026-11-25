// A fight played back on a small field from its event (combat.rs settle): data.fighters (side,
// health at the start and end, to hit, guard, dice, gear, stance, mercy, back rank), data.blows,
// each [round, striker, struck, d20, harm] by index into fighters (round 0 from hiding, harm 0 a
// miss), and data.marks, each [blow, fighter, text, then?]: a line before that blow, `then` what it
// changed ({out}, a spell's {at, harm, heal}). Older fights lack marks and gear.
const REPLAYS = new Map();
const fight = { e: null, steps: [], at: 0, timer: 0, who: -1 };
const fightKey = (e) => `${e.tick}:${e.place}:${e.actors?.[0] || ""}`;

// A fight the event can play back: one with no blow (a flight or a yield at once) plays too.
const watchable = (e) => e?.kind === "combat" && e.data?.fighters?.length && Array.isArray(e.data.blows);

// " ▶ fight" after a combat line that carries its fighters.
function fightLink(e) {
  if (!watchable(e)) return "";
  const k = fightKey(e);
  REPLAYS.set(k, e);
  return ` <a class="fight-link" data-fight="${esc(k)}" title="Watch the fight blow by blow">▶ fight</a>`;
}

document.addEventListener("click", (ev) => {
  const a = ev.target.closest?.("[data-fight]");
  if (!a) return;
  ev.preventDefault(); ev.stopPropagation();
  if (a.dataset.fight === "list") return openFightList();
  const e = REPLAYS.get(a.dataset.fight) || events.find((x) => x.kind === "combat" && fightKey(x) === a.dataset.fight);
  if (e) openFight(e);
});

function fightPanel() {
  let p = document.getElementById("fight");
  if (!p) {
    p = document.createElement("div");
    p.id = "fight"; p.className = "fight";
    document.body.append(p);
    p.addEventListener("click", (ev) => {
      const b = ev.target.closest("button[data-do], input[data-do]"), t = ev.target.closest(".tok[data-i]");
      if (b) fightDo(b.dataset.do);
      // A tap on a fighter tells their gear and ways (a phone has no hover).
      else if (t) { fight.who = fight.who === +t.dataset.i ? -1 : +t.dataset.i; drawFight(); }
    });
  }
  p.hidden = false;
  return p;
}

// Blows and marks in one line of steps: a mark stands before the blow it names.
function fightSteps(d) {
  const steps = [], marks = d.marks || [];
  for (let k = 0; k <= d.blows.length; k++) {
    for (const m of marks.filter((m) => m[0] === k)) steps.push({ mark: m });
    if (k < d.blows.length) steps.push({ blow: d.blows[k] });
  }
  return steps;
}

function openFight(e) {
  clearInterval(fight.timer);
  Object.assign(fight, { e, steps: fightSteps(e.data), at: 0, timer: 0, who: -1 });
  fightPanel();
  history.replaceState(null, "", `#fight=${encodeURIComponent(fightKey(e))}`);
  fightDo("play");
}

function fightDo(what) {
  const n = fight.steps.length;
  const stop = () => { clearTimeout(fight.timer); fight.timer = 0; };
  if (what === "close") {
    stop();
    document.getElementById("fight").hidden = true;
    if (location.hash.startsWith("#fight")) history.replaceState(null, "", location.pathname + location.search);
    return;
  }
  if (what === "list") { stop(); return openFightList(); }
  if (what === "beasts") { fight.beasts = !fight.beasts; return openFightList(); }
  if (what === "link") {
    navigator.clipboard?.writeText(location.href).then(() => { const b = document.querySelector('#fight [data-do="link"]'); if (b) b.textContent = "✓ Copied"; });
    return;
  }
  if (what === "play") {
    if (fight.timer) stop();
    else {
      if (fight.at >= n) fight.at = 0;
      const tick = () => { fight.at++; drawFight(); fight.timer = fight.at >= n ? (drawFight(), 0) : setTimeout(tick, fight.steps[fight.at]?.mark ? 1500 : 900); };
      fight.timer = setTimeout(tick, 400);
    }
  }
  if (what === "step") { stop(); fight.at = Math.min(n, fight.at + 1); }
  if (what === "back") { stop(); fight.at = Math.max(0, fight.at - 1); }
  if (what === "start") { stop(); fight.at = 0; }
  if (what === "end") { stop(); fight.at = n; }
  drawFight();
}

// Health before any blow: as the fight began (older events lack it: the end plus the harm taken).
const fightStart = (fs, blows) => fs.map((f, i) => f.hp0 ?? Math.min(f.max, f.hp + blows.filter((b) => b[2] === i).reduce((s, b) => s + b[4], 0)));

// Who stands how after the first `at` steps; at the end the event's own health and fates.
function fightAt(d, steps, at) {
  const fs = d.fighters, hp = fightStart(fs, d.blows), out = fs.map(() => "");
  for (const s of steps.slice(0, at)) {
    if (s.blow) { const t = s.blow[2]; hp[t] = Math.max(0, hp[t] - s.blow[4]); if (hp[t] <= 0) out[t] = "down"; }
    const then = s.mark?.[3];
    if (then) {
      const t = then.at ?? s.mark[1];
      if (then.harm) { hp[t] = Math.max(0, hp[t] - then.harm); if (hp[t] <= 0) out[t] = "down"; }
      if (then.heal) hp[s.mark[1]] = Math.min(fs[s.mark[1]].max, hp[s.mark[1]] + then.heal);
      if (then.out) out[t] = then.out;
    }
  }
  if (at >= steps.length) fs.forEach((f, i) => { hp[i] = f.hp; out[i] = { Down: "down", Fled: "fled", Yielded: "yielded" }[f.out] || ""; });
  return { hp, out };
}

function blowLine(fs, b, hp) {
  const [r, s, t, roll, harm] = b, A = esc(fs[s].name), T = esc(fs[t].name);
  const d20 = `<span class="muted">d20 ${roll}${fs[s].hit ? ` ${fs[s].hit > 0 ? "+" : "−"}${Math.abs(fs[s].hit)}` : ""}</span>`;
  const when = r === 0 ? "From hiding" : `Round ${r}`;
  if (!harm) return `<b>${when}</b> · ${A} swings at ${T} ${d20}, and misses`;
  const telling = roll === 20 ? " — a telling blow!" : "";
  return `<b>${when}</b> · ${A} strikes ${T} ${d20}${telling} <span class="harm">−${harm}</span>${hp <= 0 ? ` · <b>${T} falls</b>` : ""}`;
}

// A fighter's colour and face: a person's people and portrait, a creature's owners, else grey.
function fighterLook(f) {
  const c = state?.characters?.[f.id];
  const m = f.id.startsWith("creature:") && state?.creatures?.find((x) => `creature:${x.id}` === f.id);
  const col = factionColor[c?.faction || m?.faction] || "#8a8170";
  const face = c && portraits[c.id] ? `<img src="${BASE}api/portraits/${encodeURIComponent(c.id)}?v=${portraits[c.id]}" alt="">` : `<span>${esc((f.name || "?")[0])}</span>`;
  return { col, face };
}

function fighterTitle(f) {
  return [f.name, f.stance && `came on ${f.stance}`, f.mercy && `means to ${f.mercy} the fallen`, f.gear?.length && f.gear.join(", "),
    f.ac && `${f.hit >= 0 ? "+" : ""}${f.hit} to hit · guard ${f.ac} · ${f.dice || ""}`].filter(Boolean).join("\n");
}

function drawFight() {
  const e = fight.e, d = e.data, fs = d.fighters, steps = fight.steps, n = steps.length, at = fight.at;
  const { hp, out } = fightAt(d, steps, at);
  const now = steps[at - 1], blow = now?.blow, mark = now?.mark;
  const said = mark && /^[^:]+(, hurt)?: "/.test(mark[2]);
  const token = (f, i) => {
    const { col, face } = fighterLook(f), pct = Math.max(0, Math.min(100, (100 * hp[i]) / f.max));
    const cls = ["tok", out[i] && `out ${out[i]}`, blow?.[1] === i && "striking", blow?.[2] === i && (blow[4] ? "struck" : "dodged"), mark?.[1] === i && "speaking"].filter(Boolean).join(" ");
    const pop = blow?.[2] === i ? `<em class="pop${blow[4] ? "" : " miss"}${blow[3] === 20 ? " crit" : ""}">${blow[4] ? `−${blow[4]}` : "miss"}</em>` : "";
    const bubble = mark?.[1] === i ? `<q class="bubble${said ? "" : " deed"}">${esc(said ? mark[2].replace(/^[^:]+: /, "").replace(/^"|"$/g, "") : mark[2])}</q>` : "";
    const flag = { down: "💀", fled: "🏃", yielded: "🏳️" }[out[i]] || "";
    return `<div class="${cls}" data-i="${i}" title="${esc(fighterTitle(f))}">${bubble}${pop}
      <div class="face" style="border-color:${col}">${face}${flag ? `<b class="flag">${flag}</b>` : ""}</div>
      <div class="nm">${esc(f.name)}</div>
      <div class="bar"><i style="width:${pct}%;background:${pct > 50 ? "#7fae5b" : pct > 20 ? "#d9a441" : "#c9573f"}"></i></div>
      <div class="muted small">${Math.round(hp[i])}/${Math.round(f.max)}</div></div>`;
  };
  // Each side in two ranks: bows and pots at the back, the rest in front facing the foe.
  const side = (k) => {
    const rank = (back) => fs.map((f, i) => (f.side === k && !!f.back === back ? token(f, i) : "")).join("");
    const ranks = [`<div class="rank">${rank(true)}</div>`, `<div class="rank front">${rank(false)}</div>`];
    return `<div class="side s${k}">${(k === 0 ? ranks : ranks.reverse()).join("")}</div>`;
  };
  const lines = [];
  const run = fightStart(fs, d.blows);
  steps.slice(0, at).forEach((s) => {
    if (s.blow) { run[s.blow[2]] = Math.max(0, run[s.blow[2]] - s.blow[4]); lines.push(blowLine(fs, s.blow, run[s.blow[2]])); }
    else lines.push(`<i class="mark">${esc(s.mark[2])}</i>`);
  });
  const round = blow ? blow[0] : [...steps.slice(0, at)].reverse().find((s) => s.blow)?.blow[0] ?? 0;
  const blows = steps.slice(0, at).filter((s) => s.blow).length;
  const p = document.getElementById("fight");
  const many = fs.length > 8 ? " crowd" : "";
  p.innerHTML = `<div class="fight-head"><b>🗡️ ${esc(state?.places?.[e.place]?.name || "A fight")}</b> <span class="muted">${clock(e.tick)}</span>
      <span class="round">${at >= n ? "The end" : round ? `Round ${round}` : at ? "The opening" : "They square off"}</span>
      <button data-do="list" title="All fights">☰</button><button data-do="link" title="Copy a link to this fight">🔗</button><button data-do="close" title="Close">✕</button></div>
    <div class="field${many}">${side(0)}<div class="vs">⚔</div>${side(1)}</div>
    ${fs[fight.who] ? `<div class="fight-who">${esc(fighterTitle(fs[fight.who])).replace(/\n/g, " · ")}</div>` : ""}
    <ol class="fight-log">${lines.map((l, i) => `<li${i === at - 1 ? ' class="now"' : ""}>${l}</li>`).join("") || `<li class="muted">They square off…</li>`}</ol>
    ${at >= n ? `<p class="fight-end">${linkText(e.text)}</p>` : ""}
    <div class="fight-go"><button data-do="start" title="From the start">⏮</button><button data-do="back" title="One step back">◀</button>
      <button data-do="play">${fight.timer ? "⏸ Pause" : "▶ Play"}</button><button data-do="step" title="One step on">▶︎|</button><button data-do="end" title="To the end">⏭</button>
      <span class="muted">${blows} / ${d.blows.length} blows</span></div>`;
  const log = p.querySelector(".fight-log");
  log.scrollTop = log.scrollHeight;
}

// The fights the site holds, newest first: the line, the sides, how long it went, ▶.
function openFightList() {
  const p = fightPanel();
  const every = events.filter(watchable).reverse();
  const all = fight.beasts ? every : every.filter(fightPvp);
  const side = (d, k) => {
    const fs = d.fighters.filter((f) => f.side === k), names = {};
    for (const f of fs) names[f.name] = (names[f.name] || 0) + 1;
    return Object.entries(names).map(([nm, c]) => (c > 1 ? `${c}× ${esc(nm)}` : esc(nm))).join(", ");
  };
  const rows = all.map((e) => {
    const d = e.data, rounds = Math.max(0, ...d.blows.map((b) => b[0]));
    const pvp = fightPvp(e);
    return `<li><a data-fight="${esc(fightKey(e))}">▶</a> <span class="muted">${clock(e.tick)} · ${esc(state?.places?.[e.place]?.name || "")}</span><br>
      <b>${side(d, 0)}</b> <span class="muted">vs</span> <b>${side(d, 1)}</b> <span class="muted">· ${d.blows.length ? `${rounds} round${rounds === 1 ? "" : "s"}` : "no blow struck"}${pvp ? " · people on both sides" : ""}</span></li>`;
  });
  p.innerHTML = `<div class="fight-head"><b>🗡️ Fights</b> <span class="muted">${all.length} in the days loaded</span>
      <label class="small"><input type="checkbox" data-do="beasts"${fight.beasts ? " checked" : ""}> with beasts and hired hands too</label><button data-do="close" title="Close">✕</button></div>
    <ul class="fight-list">${rows.join("") || `<li class="muted">No fights ${fight.beasts ? "" : "between people "}in the days loaded.</li>`}</ul>
    ${eventStart > 0 ? `<div class="fight-go"><button onclick="loadOlder().then(openFightList)">Load older days</button></div>` : ""}`;
}

// A shared link (#fight=tick:place:who) opens that fight once the log holds it, reaching back a few pages.
async function fightFromHash() {
  const m = location.hash.match(/^#fight=(.+)$/);
  if (!m) return;
  const k = decodeURIComponent(m[1]), tick = +k.split(":")[0];
  for (let tries = 0; tries < 12; tries++) {
    const e = events.find((x) => x.kind === "combat" && fightKey(x) === k);
    if (e) return openFight(e);
    if (!events.length) { await new Promise((r) => setTimeout(r, 1000)); continue; }
    if (eventStart <= 0 || events[0].tick < tick) break;
    await loadOlder();
  }
}
setTimeout(fightFromHash, 1500);

// ---------- fights between people, lifted above the rest ----------
// The user (Nov 25 2026): fights against beasts may stay in the Chronicle; people against people
// should stand out, in "While you were away" and the War panel.
const fightPerson = (f) => f.person ?? !f.id.startsWith("creature:");
const fightPvp = (e) => watchable(e) && [0, 1].every((k) => e.data.fighters.some((f) => f.side === k && fightPerson(f)));
// Which peoples fought in it, by the characters the site knows (a mask's alias is known to none).
const fightPeoples = (e) => new Set(e.data.fighters.map((f) => state.characters[f.id]?.faction).filter(Boolean));
// How big a fight is: people in it, rounds, and a death or a kill.
const fightWeight = (e) => e.data.fighters.filter(fightPerson).length * 2 + e.data.fighters.length + Math.max(0, ...e.data.blows.map((b) => b[0])) / 2 + (/\bkills\b|\bslain\b|\bdies\b/.test(e.text) ? 6 : 0);
// The people fights in the log after `since`, newest first; `fid` keeps those its folk fought in.
const pvpFights = (since, fid) => events.filter((e) => e.tick > since && fightPvp(e) && (!fid || fightPeoples(e).has(fid))).reverse();

// A fight as a card: both sides with faces, where and when, how it ended, and a button to watch.
function fightCard(e) {
  const d = e.data, rounds = Math.max(0, ...d.blows.map((b) => b[0]));
  const side = (k) => d.fighters.filter((f) => f.side === k).map((f) => {
    const { col, face } = fighterLook(f), down = f.out === "Down" ? " down" : f.out === "Fled" || f.out === "Yielded" ? " gone" : "";
    return `<span class="fc-f${down}" title="${esc(fighterTitle(f))}"><span class="face" style="border-color:${col}">${face}</span>${fightPerson(f) ? esc(f.name.split(" ")[0]) : ""}</span>`;
  }).join("");
  return `<div class="fight-card"><div class="fc-sides"><div>${side(0)}</div><b class="fc-vs">⚔</b><div>${side(1)}</div></div>
    <div class="muted small">${clock(e.tick)} · ${esc(state?.places?.[e.place]?.name || "")} · ${rounds ? `${rounds} round${rounds === 1 ? "" : "s"}` : "no blow struck"}</div>
    <div>${clip(e.text, 240, linkText)}</div>
    <button class="fc-watch" data-fight="${esc(fightKey(e))}">▶ Watch the fight</button></div>`;
}
