// A fight played back blow by blow from its event (combat.rs settle): data.fighters (side, health
// at the start and end, to hit, guard, dice) and data.blows, each [round, striker, struck, d20, harm]
// by index into fighters; round 0 is a blow from hiding, harm 0 a miss.
const REPLAYS = new Map();
const fight = { e: null, at: 0, timer: 0 };

// " ▶ fight" after a combat line that carries its blows.
function fightLink(e) {
  if (!e?.data?.blows?.length || !e.data.fighters) return "";
  const k = `${e.tick}:${e.place}:${e.actors?.[0]}`;
  REPLAYS.set(k, e);
  return ` <a class="fight-link" data-fight="${esc(k)}" title="Watch the fight blow by blow">▶ fight</a>`;
}

document.addEventListener("click", (ev) => {
  const a = ev.target.closest?.("[data-fight]");
  if (!a || !REPLAYS.has(a.dataset.fight)) return;
  ev.preventDefault(); ev.stopPropagation();
  openFight(REPLAYS.get(a.dataset.fight));
});

function openFight(e) {
  let p = document.getElementById("fight");
  if (!p) {
    p = document.createElement("div");
    p.id = "fight"; p.className = "fight";
    document.body.append(p);
    p.addEventListener("click", (ev) => { const b = ev.target.closest("button[data-do]"); if (b) fightDo(b.dataset.do); });
  }
  clearInterval(fight.timer);
  Object.assign(fight, { e, at: 0, timer: 0 });
  p.hidden = false;
  fightDo("play");
}

function fightDo(what) {
  const n = fight.e.data.blows.length;
  const stop = () => { clearInterval(fight.timer); fight.timer = 0; };
  if (what === "close") { stop(); document.getElementById("fight").hidden = true; return; }
  if (what === "play") {
    if (fight.timer) stop();
    else {
      if (fight.at >= n) fight.at = 0;
      fight.timer = setInterval(() => { fight.at++; if (fight.at >= n) stop(); drawFight(); }, 900);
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

function blowLine(fs, b, hp) {
  const [r, s, t, roll, harm] = b, A = esc(fs[s].name), T = esc(fs[t].name);
  const d20 = `<span class="muted">d20 ${roll}${fs[s].hit ? ` ${fs[s].hit > 0 ? "+" : "−"}${Math.abs(fs[s].hit)}` : ""}</span>`;
  const when = r === 0 ? "From hiding" : `Round ${r}`;
  if (!harm) return `<b>${when}</b> · ${A} swings at ${T} ${d20}, and misses`;
  const telling = roll === 20 ? " — a telling blow!" : "";
  return `<b>${when}</b> · ${A} strikes ${T} ${d20}${telling} <span class="harm">−${harm}</span>${hp <= 0 ? ` · <b>${T} falls</b>` : ""}`;
}

function drawFight() {
  const e = fight.e, { fighters: fs, blows } = e.data, n = blows.length, at = fight.at;
  const hp = fightStart(fs, blows), lines = [];
  for (const b of blows.slice(0, at)) { hp[b[2]] = Math.max(0, hp[b[2]] - b[4]); lines.push(blowLine(fs, b, hp[b[2]])); }
  const last = blows[at - 1], done = at >= n;
  const OUT = { Down: "down", Fled: "fled", Yielded: "yielded" };
  const who = (f, i) => {
    const out = hp[i] <= 0 ? "down" : done ? OUT[f.out] : "";
    const pct = Math.max(0, Math.min(100, (100 * hp[i]) / f.max));
    const ability = f.ac ? `<div class="muted small">${f.hit >= 0 ? "+" : ""}${f.hit} to hit · guard ${f.ac} · ${esc(f.dice || "")}</div>` : "";
    return `<div class="fighter${last && last[2] === i && last[4] ? " struck" : ""}${last && last[1] === i ? " striking" : ""}${out ? " out" : ""}">
      <div><b>${esc(f.name)}</b>${out ? ` <span class="muted">${out}</span>` : ""}</div>
      <div class="bar"><i style="width:${pct}%;background:${pct > 50 ? "#7fae5b" : pct > 20 ? "#d9a441" : "#c9573f"}"></i></div>
      <div class="muted small">${Math.round(hp[i])} / ${Math.round(f.max)}</div>${ability}</div>`;
  };
  const side = (k) => fs.map((f, i) => (f.side === k ? who(f, i) : "")).join("");
  const p = document.getElementById("fight");
  p.innerHTML = `<div class="fight-head"><b>🗡️ ${esc(state?.places?.[e.place]?.name || "A fight")}</b> <span class="muted">${clock(e.tick)}</span>
      <button data-do="close" title="Close">✕</button></div>
    <div class="fight-sides"><div>${side(0)}</div><div class="vs">vs</div><div>${side(1)}</div></div>
    <ol class="fight-log">${lines.map((l, i) => `<li${i === at - 1 ? ' class="now"' : ""}>${l}</li>`).join("") || `<li class="muted">They square off…</li>`}</ol>
    ${done ? `<p class="fight-end">${linkText(e.text)}</p>` : ""}
    <div class="fight-go"><button data-do="start" title="From the start">⏮</button><button data-do="back" title="One blow back">◀</button>
      <button data-do="play">${fight.timer ? "⏸ Pause" : "▶ Play"}</button><button data-do="step" title="One blow on">▶︎|</button><button data-do="end" title="To the end">⏭</button>
      <span class="muted">${at} / ${n} blows</span></div>`;
  const log = p.querySelector(".fight-log");
  log.scrollTop = log.scrollHeight;
}
