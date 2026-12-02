// A fight played back on a small field from its event (combat.rs settle): data.fighters (side,
// health at the start and end, to hit, guard, dice, gear, stance, mercy, back rank), data.blows,
// each [round, striker, struck, d20, harm, free?, thorns?, drained?] by index into fighters (round 0
// from hiding, harm 0 a miss, drained what the striker's draining weapon healed them), and data.marks, each [blow, fighter, text, then?]: a line before that blow, `then` what it
// changed ({out}, a spell's {at, harm, heal}). Older fights lack marks and gear.
const REPLAYS = new Map();
const fight = { e: null, steps: [], at: 0, timer: 0, who: -1, later: [] };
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

// Marks, moves and blows in one line of steps: marks and moves stand before the blow they name.
function fightSteps(d) {
  const steps = [], marks = d.marks || [], moves = d.moves || [];
  for (let k = 0; k <= d.blows.length; k++) {
    for (const m of marks.filter((m) => m[0] === k)) steps.push({ mark: m });
    for (const v of moves.filter((v) => v[0] === k)) steps.push({ move: v });
    if (k < d.blows.length) steps.push({ blow: d.blows[k] });
  }
  return steps;
}

// The ground and where each stood as the fight opened. Fights before the grid (Nov 25 2026) had
// neither: they play on open ground, each side in its ranks as the engine places them now.
function fightGround(d) {
  if (d.field && d.pos) return { field: d.field, pos: d.pos };
  const per = Math.max(...[0, 1].map((k) => d.fighters.filter((f) => f.side === k).length));
  const w = 17, h = Math.min(19, Math.max(9, Math.floor((per + 3) / 4) * 2 + 1)), mid = Math.floor(h / 2);
  const taken = new Set(), pos = d.fighters.map((f) => {
    const cols = f.side === 0 ? (f.back ? [0, 1, 2, 3] : [2, 3, 1, 0]) : f.back ? [w - 1, w - 2, w - 3, w - 4] : [w - 3, w - 4, w - 2, w - 1];
    for (const x of cols) for (let k = 0; k < h; k++) {
      const y = mid + (k % 2 ? -(k + 1) / 2 : k / 2);
      if (!taken.has(`${x},${y}`)) { taken.add(`${x},${y}`); return [x, y]; }
    }
    return [cols[0], mid];
  });
  return { field: { w, h, ground: Array(h).fill(".".repeat(w)) }, pos };
}

function openFight(e) {
  clearTimeout(fight.timer);
  Object.assign(fight, { e, steps: fightSteps(e.data), at: 0, timer: 0, who: -1, speed: fight.speed || 1 });
  const p = fightPanel();
  history.replaceState(null, "", `#fight=${encodeURIComponent(fightKey(e))}`);
  buildFight(p);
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
    navigator.clipboard?.writeText(location.href).then(() => { const b = document.querySelector('#fight [data-do="link"]'); if (b) b.textContent = "✓"; });
    return;
  }
  if (what === "speed") { fight.speed = fight.speed >= 4 ? 1 : fight.speed * 2; return drawFight(); }
  if (what === "play") {
    if (fight.timer) stop();
    else {
      if (fight.at >= n) { fight.at = 0; drawFight(); }
      // A step lasts as long as it shows: a walk a beat a square, a blow or a word longer.
      const wait = (s) => (s?.move ? 140 * s.move[2].length + 120 : s?.mark ? 1400 : 750) / fight.speed;
      const tick = () => {
        fight.at++;
        const end = fight.at >= n;
        if (end) fight.timer = 0;
        drawFight(true);
        if (!end) fight.timer = setTimeout(tick, wait(fight.steps[fight.at - 1]));
      };
      fight.timer = setTimeout(tick, 300);
    }
  }
  if (what === "step") { stop(); fight.at = Math.min(n, fight.at + 1); return drawFight(true); }
  if (what === "back") { stop(); fight.at = Math.max(0, fight.at - 1); }
  if (what === "start") { stop(); fight.at = 0; }
  if (what === "end") { stop(); fight.at = n; }
  drawFight();
}

// Health before any blow: as the fight began (older events lack it: the end plus the harm taken).
const fightStart = (fs, blows) => fs.map((f, i) => f.hp0 ?? Math.min(f.max, f.hp + blows.filter((b) => b[2] === i).reduce((s, b) => s + b[4], 0)));

// How many rounds a fight went, and how its length reads: one blow from hiding is round 0, not
// "no blow struck" (Dec 2 2026).
const fightRounds = (d) => Math.max(0, ...d.blows.map((b) => b[0]));
const fightLength = (d) => {
  const r = fightRounds(d);
  return r ? `${r} round${r === 1 ? "" : "s"}` : d.blows.length ? "struck from hiding" : "no blow struck";
};

// Who stands how and where after the first `at` steps, and the log's lines; at the end the event's
// own health and fates. The bars and the log walk the same steps in the engine's order (harm, the
// striker's drain, then thorns; a mark's poison or heal): a log that counted blows alone left a foe
// poisoned 4 and struck 7 of 10 at 3 while the bar stood at 0 (Dec 2 2026).
function fightAt(d, steps, at) {
  const fs = d.fighters, hp = fightStart(fs, d.blows), out = fs.map(() => ""), pos = fight.ground.pos.map((p) => [...p]), lines = [];
  for (const s of steps.slice(0, at)) {
    if (s.blow) {
      const [, a, t, , harm, , thorns, drained] = s.blow;
      hp[t] = Math.max(0, hp[t] - harm); if (hp[t] <= 0) out[t] = "down";
      if (drained) hp[a] = Math.min(fs[a].max, hp[a] + drained);
      if (thorns) { hp[a] = Math.max(0, hp[a] - thorns); if (hp[a] <= 0) out[a] = "down"; }
      lines.push(blowLine(fs, s.blow, hp[t], hp[a]));
    } else if (s.mark) lines.push(`<i class="mark">${esc(s.mark[2])}</i>`);
    if (s.move?.[2].length) pos[s.move[1]] = [...s.move[2].at(-1)];
    const then = s.mark?.[3];
    if (then) {
      const t = then.at ?? s.mark[1];
      if (then.harm) { hp[t] = Math.max(0, hp[t] - then.harm); if (hp[t] <= 0) out[t] = "down"; }
      if (then.heal) hp[s.mark[1]] = Math.min(fs[s.mark[1]].max, hp[s.mark[1]] + then.heal);
      if (then.out) out[t] = then.out;
    }
  }
  if (at >= steps.length) fs.forEach((f, i) => { hp[i] = f.hp; out[i] = { Down: "down", Fled: "fled", Yielded: "yielded" }[f.out] || ""; });
  return { hp, out, pos, lines };
}

function blowLine(fs, b, hp, own) {
  const [r, s, t, roll, harm, free, thorns, drained] = b, A = esc(fs[s].name), T = esc(fs[t].name);
  const d20 = `<span class="muted">d20 ${roll}${fs[s].hit ? ` ${fs[s].hit > 0 ? "+" : "−"}${Math.abs(fs[s].hit)}` : ""}</span>`;
  const when = r === 0 ? "From hiding" : `Round ${r}`;
  const how = free ? ` as ${T} breaks away` : "";
  if (!harm) return `<b>${when}</b> · ${A} swings at ${T}${how} ${d20}, and misses`;
  const telling = roll === 20 ? " — a telling blow!" : "";
  const drain = drained ? ` · ${A} drains <span class="heal">+${Math.round(drained)}</span>` : "";
  const thorn = thorns ? ` · ${T}'s thorns bite ${A} <span class="harm">−${thorns}</span>${own <= 0 ? ` · <b>${A} falls</b>` : ""}` : "";
  return `<b>${when}</b> · ${A} strikes ${T}${how} ${d20}${telling} <span class="harm">−${harm}</span>${hp <= 0 ? ` · <b>${T} falls</b>` : ""}${drain}${thorn}`;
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

// The panel, built once a fight: the ground and a token for each fighter, which then only move
// and change (a panel drawn anew at every step jumped and grew with its log, the user, Nov 25 2026).
const FIGHT_GROUND = { ".": "o", T: "t", ",": "b", "#": "r", "~": "w" };
function buildFight(p) {
  const e = fight.e, d = e.data, fs = d.fighters;
  fight.ground = fightGround(d);
  const { w, h, ground } = fight.ground.field;
  const cells = ground.map((r) => [...r].map((c) => `<i class="g${FIGHT_GROUND[c] || "o"}"></i>`).join("")).join("");
  const toks = fs.map((f, i) => {
    const { col, face } = fighterLook(f);
    return `<div class="tok s${f.side}" data-i="${i}" title="${esc(fighterTitle(f))}">
      <div class="face" style="border-color:${col}">${face}<b class="flag"></b></div><div class="bar"><i></i></div><span class="nm">${esc((f.name || "").split(/[ ,]/)[0])}</span></div>`;
  }).join("");
  p.innerHTML = `<div class="fight-head"><b>🗡️ ${esc(state?.places?.[e.place]?.name || "A fight")}</b> <span class="muted">${clock(e.tick)}</span>
      <span class="round"></span>
      <button data-do="list" title="All fights">☰</button><button data-do="link" title="Copy a link to this fight">🔗</button><button data-do="close" title="Close">✕</button></div>
    <div class="board" style="--w:${w};--h:${h}"><div class="ground">${cells}</div><div class="toks">${toks}</div><div class="fx"></div></div>
    <div class="fight-who" hidden></div>
    <ol class="fight-log"></ol>
    <div class="fight-go"><button data-do="start" title="From the start">⏮</button><button data-do="back" title="One step back">◀</button>
      <button data-do="play" class="play"></button><button data-do="step" title="One step on">▶︎|</button><button data-do="end" title="To the end">⏭</button>
      <button data-do="speed" class="speed" title="Faster"></button><span class="muted count"></span></div>`;
  fight.shown = 0;
}

// Something brief over the board at a square: a number rising, an arrow in flight, words said.
function fightFx(cls, at, html, ms) {
  const fx = document.querySelector("#fight .fx");
  if (!fx) return;
  const el = document.createElement("span");
  el.className = cls; el.innerHTML = html;
  el.style.setProperty("--x", at[0]); el.style.setProperty("--y", at[1]);
  fx.append(el);
  if (ms) setTimeout(() => el.remove(), ms);
  return el;
}

// Brings the panel to the step it stands at; `fresh`: that step was just taken, so it plays (a
// walk square by square, a lunge, an arrow, a pop), else everything simply stands where it is.
function drawFight(fresh) {
  const p = document.getElementById("fight");
  const board = p?.querySelector(".board");
  if (!board) return;
  const d = fight.e.data, fs = d.fighters, steps = fight.steps, n = steps.length, at = fight.at;
  // A walk's squares and a blow's pop still waiting belong to the step drawn before: ⏮ pressed in a
  // three-square walk set the step to 0 and the old timers still walked the fighter on (Dec 2 2026).
  fight.later.forEach(clearTimeout);
  fight.later = [];
  const later = (f, ms) => fight.later.push(setTimeout(f, ms));
  const { hp, out, pos, lines } = fightAt(d, steps, at);
  const now = fresh ? steps[at - 1] : null, blow = now?.blow, mark = now?.mark, move = now?.move;
  const toks = board.querySelectorAll(".tok");
  board.querySelector(".fx").querySelectorAll(".bubble").forEach((b) => b.remove());
  toks.forEach((el, i) => {
    const pct = Math.max(0, Math.min(100, (100 * hp[i]) / fs[i].max));
    const bar = el.querySelector(".bar i");
    bar.style.width = `${pct}%`;
    bar.style.background = pct > 50 ? "#7fae5b" : pct > 20 ? "#d9a441" : "#c9573f";
    el.querySelector(".flag").textContent = { down: "💀", fled: "🏃", yielded: "🏳️" }[out[i]] || "";
    el.classList.toggle("out", !!out[i]);
    ["down", "fled", "yielded"].forEach((k) => el.classList.toggle(k, out[i] === k));
    el.classList.toggle("chosen", fight.who === i);
    el.classList.remove("struck", "lunge");
    if (!(move && move[1] === i)) { el.style.setProperty("--x", pos[i][0]); el.style.setProperty("--y", pos[i][1]); }
  });
  if (move) {
    // Square by square, so the walk follows the ground the engine found.
    const el = toks[move[1]], path = move[2], beat = 140 / fight.speed;
    path.forEach((q, k) => later(() => { el.style.setProperty("--x", q[0]); el.style.setProperty("--y", q[1]); }, k * beat));
  }
  if (blow) {
    const [, s, t, roll, harm] = blow, a = pos[s], b = pos[t];
    const far = Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])) > 2;
    void toks[s].offsetWidth;
    if (far) {
      const arrow = fightFx("shot", a, "➶", 600);
      arrow.style.setProperty("--r", `${Math.atan2(b[1] - a[1], b[0] - a[0])}rad`);
      requestAnimationFrame(() => requestAnimationFrame(() => { arrow.style.setProperty("--x", b[0]); arrow.style.setProperty("--y", b[1]); }));
    } else {
      toks[s].style.setProperty("--dx", Math.sign(b[0] - a[0])); toks[s].style.setProperty("--dy", Math.sign(b[1] - a[1]));
      toks[s].classList.add("lunge");
    }
    later(() => {
      if (harm) toks[t].classList.add("struck");
      fightFx(`pop${harm ? "" : " miss"}${roll === 20 ? " crit" : ""}`, b, harm ? `−${harm}` : "miss", 1000);
    }, far ? 320 / fight.speed : 150 / fight.speed);
  }
  if (mark) {
    const said = /^[^:]+(, hurt)?: "/.test(mark[2]);
    fightFx(`bubble${said ? "" : " deed"}${pos[mark[1]][0] > fight.ground.field.w / 2 ? " left" : ""}`, pos[mark[1]], esc(said ? mark[2].replace(/^[^:]+: /, "").replace(/^"|"$/g, "") : mark[2]));
  }
  // The log: lines up to this step, the last one bright; the panel keeps its size and the log scrolls.
  if (at >= n) lines.push(`<span class="fight-end">${linkText(fight.e.text)}</span>`);
  const log = p.querySelector(".fight-log");
  log.innerHTML = lines.map((l, i) => `<li${i === lines.length - 1 ? ' class="now"' : ""}>${l}</li>`).join("") || `<li class="muted">They square off…</li>`;
  log.scrollTop = log.scrollHeight;
  const round = [...steps.slice(0, at)].reverse().find((s) => s.blow)?.blow[0] ?? 0;
  p.querySelector(".round").textContent = at >= n ? "The end" : round ? `Round ${round}` : at ? "The opening" : "They square off";
  p.querySelector(".play").textContent = fight.timer ? "⏸ Pause" : "▶ Play";
  p.querySelector(".speed").textContent = `${fight.speed}×`;
  p.querySelector(".count").textContent = `${steps.slice(0, at).filter((s) => s.blow).length} / ${d.blows.length} blows`;
  const who = p.querySelector(".fight-who");
  who.hidden = !fs[fight.who];
  if (fs[fight.who]) who.textContent = fighterTitle(fs[fight.who]).replace(/\n/g, " · ");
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
    const d = e.data, pvp = fightPvp(e);
    return `<li><a data-fight="${esc(fightKey(e))}">▶</a> <span class="muted">${clock(e.tick)} · ${esc(state?.places?.[e.place]?.name || "")}</span><br>
      <b>${side(d, 0)}</b> <span class="muted">vs</span> <b>${side(d, 1)}</b> <span class="muted">· ${fightLength(d)}${pvp ? " · people on both sides" : ""}</span></li>`;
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
const fightWeight = (e) => e.data.fighters.filter(fightPerson).length * 2 + e.data.fighters.length + fightRounds(e.data) / 2 + (/\bkills\b|\bslain\b|\bdies\b/.test(e.text) ? 6 : 0);
// The people fights in the log after `since`, newest first; `fid` keeps those its folk fought in.
const pvpFights = (since, fid) => events.filter((e) => e.tick > since && fightPvp(e) && (!fid || fightPeoples(e).has(fid))).reverse();

// A fight as a card: both sides with faces, where and when, how it ended, and a button to watch.
function fightCard(e) {
  const d = e.data;
  const side = (k) => d.fighters.filter((f) => f.side === k).map((f) => {
    const { col, face } = fighterLook(f), down = f.out === "Down" ? " down" : f.out === "Fled" || f.out === "Yielded" ? " gone" : "";
    return `<span class="fc-f${down}" title="${esc(fighterTitle(f))}"><span class="face" style="border-color:${col}">${face}</span>${fightPerson(f) ? esc(f.name.split(" ")[0]) : ""}</span>`;
  }).join("");
  return `<div class="fight-card"><div class="fc-sides"><div>${side(0)}</div><b class="fc-vs">⚔</b><div>${side(1)}</div></div>
    <div class="muted small">${clock(e.tick)} · ${esc(state?.places?.[e.place]?.name || "")} · ${fightLength(d)}</div>
    <div>${clip(e.text, 240, linkText)}</div>
    <button class="fc-watch" data-fight="${esc(fightKey(e))}">▶ Watch the fight</button></div>`;
}
