// Does it look the same? The largest difference, of 255, between what stands on the screen and what a drawing at that very
// moment would show, for every picture that is left out. And strips of the smoke to look at. Needs `npx vite` running.
// Usage: node scripts/same.mjs <base-url> <folder for the strips>
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
const [base, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
await page.goto(`${base}overlay.html`);
await page.waitForFunction(() => window.__ov);
// 1. The ship at rest, eyes on a mouse that moves, over a dark and a white desktop: how far the picture that stays is from
// the one left out, and the steps from picture to picture as the person sees them, all drawn or only the needed ones.
console.log("ship:", await page.evaluate(async () => {
  const { Director } = await import("/src/overlay/acting.ts"), { apart, draw } = await import("/src/overlay/character.ts");
  const res = [];
  for (const flat of [false, true]) for (const back of ["#101418", "#ffffff"]) {
    const c = Object.assign(document.createElement("canvas"), { width: 109, height: 90 }).getContext("2d", { willReadFrequently: true });
    const seen = Object.assign(document.createElement("canvas"), { width: 109, height: 90 }).getContext("2d", { willReadFrequently: true });
    const put = (v, live) => { c.clearRect(0, 0, 109, 90); draw(c, v, live, 54.5, 50.4, 64, { flat }); seen.fillStyle = back; seen.fillRect(0, 0, 109, 90); seen.drawImage(c.canvas, 0, 0); return seen.getImageData(0, 0, 109, 90).data.slice(); };
    const far = (p, q) => { let m = 0, sum = 0; for (let k = 0; k < p.length; k++) { const d = Math.abs(p[k] - q[k]); (sum += d), (m = Math.max(m, d)); } return [m, sum / p.length]; };
    const all = { left_out: [], steps_all_drawn: [], steps_now: [] }, d = new Director();
    d.set("idle");
    for (let i = 0; i < 90; i++) d.update(1 / 60);
    let last = null, was = null, before = null, blink = 0;
    for (let i = 0; i < 900; i++) {
      if (i % 6 === 0) d.gaze = [Math.sin(i * 0.02), 0.6 * Math.cos(i * 0.013)];
      d.update(1 / 60);
      const { v } = d.rig, live = d.live, now = put(v, live), eyes = live.blink !== blink;
      if (before && !eyes) all.steps_all_drawn.push(far(before, now));
      before = now;
      if (!last || eyes || v.flame > 0.01 || v.bars > 0.01 || Object.keys(live.signs).length || apart(v, last) * 0.32 > 0.1) { if (was && !eyes) all.steps_now.push(far(was, now)); (was = now), (last = { ...v }), (blink = live.blink); }
      else all.left_out.push(far(was, now));
    }
    for (const [k, v] of Object.entries(all)) { const m = v.map((x) => x[0]).sort((a, b) => a - b); res.push(`${flat ? "flat" : "3D"} on ${back}, ${k}: ${v.length} times, largest pixel difference: middle ${m[m.length >> 1]}, 99 % ${m[Math.floor(m.length * 0.99)]}, most ${m.at(-1)}; mean over the picture ${(v.reduce((n, x) => n + x[1], 0) / v.length).toFixed(3)}`); }
  }
  return "\n  " + res.join("\n  ");
}));
// 2. The smoke once it stands: the same moments drawn 30, 24 and 20 times a second.
const got = await page.evaluate(async () => {
  const { Glow } = await import("/src/overlay/glow.ts"), g = new Glow(), W = 1920, H = 1080, res = {}, strips = [];
  g.show(1);
  g.on = 1;
  const at = (t) => { g.t = t; g.render(W, H); const c = document.createElement("canvas"); c.width = W / 2; c.height = H / 2; const x = c.getContext("2d", { willReadFrequently: true }); x.fillStyle = "#101418"; x.fillRect(0, 0, W, H); x.drawImage(g.canvas, 0, 0); return x; };
  for (const [name, ms] of [["30", 1000 / 30], ["24", 1000 / 24], ["20", 50]]) {
    const all = [];
    let most = 0;
    for (let i = 0; i < 20; i++) {
      const p = at(5 + i * 3).getImageData(0, 0, 960, 540).data.slice(), q = at(5 + i * 3 + ms / 1000).getImageData(0, 0, 960, 540).data;
      for (let k = 0; k < p.length; k += 4) { const m = Math.max(Math.abs(p[k] - q[k]), Math.abs(p[k + 1] - q[k + 1]), Math.abs(p[k + 2] - q[k + 2])); if (k % 16 === 0) all.push(m); most = Math.max(most, m); }
    }
    res[name] = { largest_step: most, more_than_1: `${((100 * all.filter((m) => m > 1).length) / all.length).toFixed(3)} %` };
    const s = document.createElement("canvas"); // 12 moments, 100 ms apart, as this rate shows them, of the upper edge
    s.width = 480; s.height = 12 * 66;
    for (let i = 0; i < 12; i++) s.getContext("2d").drawImage(at(5 + (Math.floor((i * 100) / ms) * ms) / 1000).canvas, 240, 0, 480, 64, 0, i * 66, 480, 64);
    strips.push([name, s.toDataURL()]);
  }
  return { res, strips };
});
console.log("smoke:", JSON.stringify(got.res));
await page.setViewportSize({ width: 1480, height: 830 });
await page.setContent(`<body style="margin:0;background:#fff;font:14px sans-serif;display:flex;gap:10px">${got.strips.map(([n, s]) => `<div>${n} a second<br><img src="${s}"></div>`).join("")}`);
await page.screenshot({ path: join(out, "smoke.png") });
await browser.close();
