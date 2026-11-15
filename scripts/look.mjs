// Screenshots of the live site as Ossi sees it, at a desktop, a half screen and a phone, so the
// daily review can name what is clipped, hidden or cut (the user, Nov 15 2026: a fifth of his
// prompts were things on the site he had found broken by hand, some on players' phones).
// Usage: node scripts/look.mjs <out dir> [url]   (by scripts/daily.sh; needs ~/.config/hollowmark/look.env
// with LOOK_CODE=<a keeper's invite code>, and playwright-core in ~/.local/share/hollowmark-look)
import { createRequire } from "module";
import { readFileSync, mkdirSync } from "fs";
const require = createRequire(process.env.HOME + "/.local/share/hollowmark-look/");
const { chromium } = require("playwright-core");

const out = process.argv[2], url = process.argv[3] || "https://gx10-aika.tail998708.ts.net/";
const code = (readFileSync(process.env.HOME + "/.config/hollowmark/look.env", "utf8").match(/^LOOK_CODE=(.+)$/m) || [])[1]?.trim();
mkdirSync(out, { recursive: true });
const browser = await chromium.launch({
  executablePath: process.env.HOME + "/.cache/ms-playwright/chromium_headless_shell-1228/chrome-linux/headless_shell",
  args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader"],
});
const sizes = { desk: [1400, 850], half: [700, 850], phone: [390, 844] };
for (const [name, [width, height]] of Object.entries(sizes)) {
  const page = await browser.newPage({ viewport: { width, height }, isMobile: name === "phone", hasTouch: name === "phone" });
  const errors = [];
  page.on("pageerror", e => errors.push(String(e).slice(0, 200)));
  if (code) await page.addInitScript(c => { try { localStorage.setItem("hollowmark-code", c); localStorage.setItem("hollowmark-hint", "1"); } catch {} }, code);
  await page.goto(url, { waitUntil: "load", timeout: 60000 });
  await page.waitForTimeout(12000);
  const shot = async what => page.screenshot({ path: `${out}/${name}-${what}.png` }).catch(() => {});
  await shot("map");
  // A character card: the first of Ossi's own people that the page knows.
  await page.evaluate(() => {
    const s = typeof state !== "undefined" ? state : null, mine = typeof myIds !== "undefined" ? myIds : [];
    const id = (mine && mine[0]) || (s && Object.keys(s.characters || {})[0]);
    if (id && typeof cardOpen === "function") cardOpen({ person: id });
  }).catch(() => {});
  await page.waitForTimeout(1500); await shot("card");
  // The panels of the map's menu, one at a time (each click opens one and closes the last).
  await page.evaluate(() => typeof cardClose === "function" && cardClose()).catch(() => {});
  for (const [kind, t] of [["realm", "war"], ["realm", "trade"], ["realm", "economy"], ["realm", "council"], ["win", "people"], ["win", "join"]]) {
    const ok = await page.evaluate(([k, v]) => { const b = document.querySelector(`#rail button[data-${k}="${v}"]`); if (b) b.click(); return !!b; }, [kind, t]).catch(() => false);
    if (ok) { await page.waitForTimeout(2500); await shot(t); }
  }
  if (errors.length) console.log(`${name}: page errors: ${[...new Set(errors)].join(" | ")}`);
  await page.close();
}
await browser.close();
