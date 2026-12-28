// The lamp at work, at the same moments in the old and the new code: how far apart they are, and a strip to look at.
// Usage: node scripts/lamp.mjs <base-url of the old code> <base-url of the new code> <folder>
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
const [was, now, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe }), all = [];
for (const base of [was, now]) {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 })).newPage();
  await page.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full" } })));
  await page.goto(`${base}#home`);
  await page.waitForFunction(() => window.__fake);
  await page.waitForTimeout(2000);
  await page.evaluate(() => { document.hasFocus = () => false; dispatchEvent(new Event("blur")); __fake.emit("task", { id: "w", title: "x", status: "running", step: 1, steps: 3, detail: "x" }); });
  const box = await page.locator(".bulb.work").boundingBox(), shots = [], light = [];
  await page.waitForTimeout(1500);
  for (let t = 0; t < 1600; t += 1000 / 30) {
    light.push(await page.evaluate((t) => { const a = document.querySelector(".bulb-g").getAnimations()[0]; a.pause(); a.currentTime = t; return +getComputedStyle(document.querySelector(".bulb-g")).fillOpacity; }, t));
    shots.push((await page.screenshot({ clip: box })).toString("base64"));
  }
  all.push({ shots, light });
}
const far = all[0].light.map((v, i) => Math.abs(v - all[1].light[i])), step = (l) => Math.max(...l.slice(1).map((v, i) => Math.abs(v - l[i])));
console.log(`strength of the light, 0 to 1: at most ${Math.max(...far).toFixed(3)} apart; largest step in 1/30 s: ${step(all[0].light).toFixed(3)} before, ${step(all[1].light).toFixed(3)} now`);
const page = await browser.newPage({ viewport: { width: 1250, height: 130 } });
await page.setContent(`<body style="margin:4px;font:13px sans-serif">${all.map(({ shots }, i) => `<div>${["before", "now"][i]}</div><div>${shots.filter((_, k) => k % 2 === 0).map((s) => `<img width=40 src="data:image/png;base64,${s}">`).join("")}</div>`).join("")}`);
await page.screenshot({ path: join(out, "lamp.png") });
await browser.close();
