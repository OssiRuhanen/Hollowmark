// about.html: the live numbers, one character's mind and the chronicle's moments, from the mirror's
// showcase (/api/show, built after each session by src/show.rs).
const BASE = window.HOLLOWMARK_API || "";
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const pct = (a, b) => (b ? Math.round((100 * a) / b) : 0);
const modelName = (m) => (m || "").startsWith("local:") ? "r19, our fine-tuned Qwen3.6 (local)" : m === "gpt-6-luna" ? "GPT-6 Luna (cloud)" : m || "?";

function stats(s) {
  const l = s.last || {}, all = l.decisions || 0;
  const local = Object.entries(l.models || {}).filter(([m]) => m.startsWith("local:")).reduce((n, [, k]) => n + k, 0);
  const tiles = [
    [s.folk, "characters alive"],
    [(s.peoples || []).length, "peoples"],
    [s.session?.toLocaleString("en"), "sessions played"],
    [all, "day decisions last session"],
    [`${pct(local, all)}%`, "of them by our own model"],
    [`${pct(l.refused || 0, all)}%`, "refused by the engine"],
  ];
  $("#stats").innerHTML = tiles.map(([b, t]) => `<div><b>${esc(b)}</b><small>${esc(t)}</small></div>`).join("");
  if (all) $("#share").textContent = `Last session it made ${pct(local, all)}% of the ${all} day decisions.`;
}

// The prompt as the model read it: section heads and options marked, the chosen option lit.
function prompt(text, choice) {
  return text.split("\n").map((line) => {
    const n = /^(\d+)\. /.exec(line)?.[1];
    if (n && +n === choice) return `<span class="picked">${esc(line)}</span>`;
    if (n) return `<span class="opt">${esc(line)}</span>`;
    if (/^== .* ==$/.test(line)) return `<span class="sec">${esc(line)}</span>`;
    return esc(line);
  }).join("\n");
}

const list = (xs) => `<ul>${(xs || []).map((x) => `<li>${esc(typeof x === "string" ? x : x.text)}</li>`).join("")}</ul>`;

function mind(m) {
  if (!m) return ($("#mind-body").innerHTML = `<p class="muted">No mind to show yet: the showcase fills after the next session.</p>`);
  const r = m.reply || {}, n = m.night?.reply || {};
  const night = [
    ["Plan", n.plan && `<p>${esc(n.plan)}</p>`],
    ["Goals", n.goals?.length && list(n.goals)],
    ["Lessons", n.lessons?.length && list(n.lessons)],
    ["What they know", n.knowledge?.length && list(n.knowledge.slice(0, 5))],
    ["Belief", n.belief && `<p>${esc(n.belief)}</p>`],
  ].filter(([, v]) => v).map(([k, v]) => `<dt>${k}</dt><dd>${v}</dd>`).join("");
  const talk = m.talk?.transcript?.length ? `<h3>Then they talk <small>${esc(m.talk.when)}</small></h3><div class="talk">${m.talk.transcript.map((t) => {
    const i = t.indexOf(":");
    return `<p><b>${esc(t.slice(0, i))}</b>${esc(t.slice(i))}</p>`;
  }).join("")}</div>` : "";
  $("#mind-body").innerHTML = `
    <div class="pane">
      <h3>${esc(m.who)}, ${esc(m.when)} <small>the day prompt: ${m.prompt.length.toLocaleString("en")} characters</small></h3>
      <div class="prompt"><pre>${prompt(m.prompt, r.choice)}</pre></div>
      <p class="note">The <span style="color:var(--gold)">gold</span> line is the option they chose. Everything above it is what the engine decided this character should see now.</p>
    </div>
    <div class="pane">
      <h3>The answer <small>${esc(modelName(m.model))}</small></h3>
      ${r.why ? `<p class="why">“${esc(r.why)}”</p>` : ""}
      <div class="reply"><pre>${esc(JSON.stringify(r, null, 2))}</pre></div>
      ${talk}
      <h3>That night <small>prompt ${(m.night?.chars || 0).toLocaleString("en")} characters</small></h3>
      <p class="note">${esc((m.night?.sections || []).join(" · "))}</p>
      <dl>${night}</dl>
    </div>`;
  // The chosen line in sight, the head of the prompt just above it.
  const box = $("#mind-body .prompt"), picked = box.querySelector(".picked");
  if (picked) box.scrollTop = picked.offsetTop - box.clientHeight / 3;
}

function moments(ms) {
  $("#moments-list").innerHTML = (ms || []).length
    ? ms.map((e) => `<li><span class="when">${esc(e.when)}${e.place ? ` · ${esc(e.place)}` : ""}</span>${esc(e.text)}</li>`).join("")
    : `<li class="muted">Nothing yet.</li>`;
}

fetch(`${BASE}api/show`).then((r) => r.json()).then((s) => {
  if (!s) throw new Error("empty");
  stats(s);
  mind(s.mind);
  moments(s.moments);
}).catch(() => {
  $("#mind-body").innerHTML = `<p class="muted">The valley's mirror is out of reach just now.</p>`;
  $("#moments-list").innerHTML = "";
});
