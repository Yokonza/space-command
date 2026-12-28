// Overlay checks in a real browser: art comparison, every mood, frame times, reduced motion.
// Usage: node scripts/overlay-check.mjs [base-url] [what: compare|moods|frames|reduced|all]
import { chromium } from "playwright-core";
import { mkdirSync, existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2] ?? "http://localhost:4317/";
const what = process.argv[3] ?? "all";
const out = new URL("../shots/overlay/", import.meta.url).pathname.replace(/^\/(\w:)/, "$1");
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe, args: ["--enable-gpu-rasterization", "--ignore-gpu-blocklist"] });

async function lab({ dsf = 1, reduced = false } = {}) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 1000 }, deviceScaleFactor: dsf, reducedMotion: reduced ? "reduce" : "no-preference" });
  await ctx.addInitScript(() => localStorage.clear());
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("pageerror", e.message));
  await page.goto(base + "character-lab.html");
  await page.waitForTimeout(900);
  return { ctx, page };
}
const mood = (page, m, until) => page.evaluate(([m, until]) => window.__ov.setMood(m, until), [m, until]);
const big = (page, px) => page.evaluate((px) => document.getElementById("size").value = px, px).then(() => page.dispatchEvent("#size", "input"));

if (what === "compare" || what === "all") {
  const { ctx, page } = await lab({ dsf: 2 });
  await page.locator("#compare").screenshot({ path: join(out, "compare.png") });
  await ctx.close();
  console.log("compare");
}

const MOODS = ["idle", "arriving", "listening", "thinking", "speaking", "searching", "acting", "asking", "happy", "paused", "worried", "curious", "surprised", "sleepy", "proud", "confused", "laughing", "sad", "focused", "leaving"];
if (what === "moods" || what === "all") {
  const { ctx, page } = await lab({ dsf: 2 });
  await big(page, Number(process.env.SIZE ?? 150));
  await page.evaluate(() => document.querySelector("#bgs [data-v=purple]").click());
  for (const m of MOODS) {
    await mood(page, "idle");
    await page.waitForTimeout(500);
    if (m === "listening") await page.evaluate(() => { const l = document.getElementById("loud"); l.value = "0.8"; });
    await mood(page, m);
    await page.waitForTimeout(m === "leaving" ? 150 : 650);
    const b = await page.evaluate(() => { const c = document.querySelector("#stage canvas.char").getBoundingClientRect(); return { x: c.x, y: c.y, width: c.width, height: c.height }; });
    await page.screenshot({ path: join(out, `mood-${m}.png`), clip: b });
    if (m === "listening") await page.evaluate(() => (document.getElementById("loud").value = "0"));
    console.log("mood", m);
  }
  await ctx.close();
}

// Frame times per state: rAF intervals (presented frames) and our own work per frame.
if (what === "frames" || what === "all") {
  const { ctx, page } = await lab({ dsf: 1.5 });
  await big(page, Number(process.env.SIZE ?? 128));
  const rows = [];
  const states = [...MOODS.filter((m) => m !== "leaving"), "captions-glass", "control-glow"];
  for (const s of states) {
    await mood(page, "idle");
    await page.evaluate(() => { const l = document.getElementById("loud"); l.value = "0"; });
    if (s === "listening") await page.evaluate(() => (document.getElementById("loud").value = "0.8"));
    if (s === "captions-glass") { await page.click("#capbg [data-v=glass]"); await page.click("#say"); }
    else if (s === "control-glow") await page.click("#ctl");
    else await mood(page, s);
    await page.waitForTimeout(300);
    await page.evaluate(() => { window.__ov.stats.intervals.length = 0; window.__ov.stats.work.length = 0; window.__char.gpu()?.ms.splice(0); });
    await page.waitForTimeout(2000);
    const r = await page.evaluate(() => {
      const iv = [...window.__ov.stats.intervals].sort((a, b) => a - b), wk = [...window.__ov.stats.work].sort((a, b) => a - b);
      const p = (a, q) => a.length ? a[Math.min(a.length - 1, Math.floor(a.length * q))] : 0;
      const missed = window.__ov.stats.intervals.filter((x) => x > 16.7 * 1.5).length;
      const g = window.__char.gpu(), gm = g ? [...g.ms].sort((a, b) => a - b) : [];
      return { frames: iv.length, p95: p(iv, 0.95), p99: p(iv, 0.99), missed, work95: p(wk, 0.95), workMax: wk[wk.length - 1] ?? 0, gpu95: p(gm, 0.95), gpuMax: gm[gm.length - 1] ?? 0, steps: g?.steps };
    });
    if (s === "control-glow") await page.click("#ctl");
    rows.push({ state: s, ...r });
    console.log(s, JSON.stringify(r, (k, v) => (typeof v === "number" ? Math.round(v * 100) / 100 : v)));
  }
  writeFileSync(join(out, "frames.json"), JSON.stringify(rows, null, 1));
  await ctx.close();
}

if (what === "reduced" || what === "all") {
  const { ctx, page } = await lab({ dsf: 1, reduced: true });
  await mood(page, "happy");
  await page.waitForTimeout(400);
  const r = await page.evaluate(() => ({ reduced: window.__ov.dir.reduced, y: window.__ov.dir.rig.v.y, sy: window.__ov.dir.rig.v.sy, curve: window.__ov.dir.rig.v.curve }));
  console.log("reduced", JSON.stringify(r));
  await page.click("#capbg [data-v=glass]");
  await page.click("#say");
  await page.waitForTimeout(1500);
  await page.locator("#stage").screenshot({ path: join(out, "reduced-caption.png") });
  await ctx.close();
}

// Caption centring: panel centre vs character centre while a reply streams in, sampled every frame.
if (what === "captions" || what === "all") {
  const { ctx, page } = await lab({ dsf: 1 });
  await page.click("#capbg [data-v=glass]");
  await page.click("#say");
  const r = await page.evaluate(() => new Promise((done) => {
    const off = [], t0 = performance.now();
    const tick = () => {
      const c = document.querySelector("#stage canvas.char").getBoundingClientRect(), b = document.querySelector(".cap-bg").getBoundingClientRect();
      if (b.width > 0) off.push(b.left + b.width / 2 - (c.left + c.width / 2));
      if (performance.now() - t0 < 4000) requestAnimationFrame(tick); else done(off);
    };
    requestAnimationFrame(tick);
  }));
  // jitter = direction changes of the panel's left edge would show as sign flips in the offset steps
  const steps = r.slice(1).map((x, i) => x - r[i]).filter((d) => Math.abs(d) > 0.05);
  const flips = steps.slice(1).filter((d, i) => Math.sign(d) !== Math.sign(steps[i])).length;
  console.log("captions", JSON.stringify({ frames: r.length, maxOff: Math.max(...r.map(Math.abs)).toFixed(1), endOff: r[r.length - 1]?.toFixed(1), flips }));
  await ctx.close();
}

if (what === "stage" || what === "control") {
  const { ctx, page } = await lab({ dsf: 1 });
  for (const bg of what === "stage" ? ["glass", "none", "dark"] : []) {
    for (const scene of ["photo", "light", "dark"]) {
      if (bg !== "glass" && scene !== "photo") continue;
      await page.click(`#bgs [data-v=${scene}]`);
      await page.click(`#capbg [data-v=${bg}]`);
      await page.click("#say");
      await page.waitForTimeout(2600);
      await page.locator("#stage").screenshot({ path: join(out, `caption-${bg}-${scene}.png`) });
      await page.waitForTimeout(7000);
    }
  }
  await page.click("#ctl");
  await page.click("#nums");
  for (const scene of ["light", "dark", "photo"]) {
    await page.click(`#bgs [data-v=${scene}]`);
    await page.waitForTimeout(1200);
    await page.locator("#stage").screenshot({ path: join(out, `control-${scene}.png`) });
  }
  await ctx.close();
}
// Art beside the live 3D body at 64, 128 and 512 px (views from the lab), for looking with your own eyes.
if (what === "look") {
  const { ctx, page } = await lab({ dsf: 1 });
  const png = await page.evaluate(async (shape) => {
    const { draw, REST, still, VIEWS, SHAPE } = window.__char;
    Object.assign(SHAPE, shape); // SHAPE='{"domeR":0.6}' tries numbers
    const sizes = [64, 128, 512], W = 2 * sizes.reduce((a, b) => a + b + 8, 0), c = new OffscreenCanvas(W, 512 * VIEWS.length), x = c.getContext("2d");
    x.fillStyle = "#fff"; x.fillRect(0, 0, c.width, c.height);
    for (const [i, v] of VIEWS.entries()) {
      const img = await new Promise((r) => { const m = new Image(); m.onload = () => r(m); m.src = v.url; });
      let px = 0;
      for (const s of sizes) {
        x.drawImage(img, px, i * 512, s, s);
        const g = x.createLinearGradient(px + s, i * 512, px + 2 * s, i * 512 + s);
        g.addColorStop(0, "#2a0f8f"); g.addColorStop(1, "#4b1fd6");
        x.fillStyle = g; x.beginPath(); x.roundRect(px + s + s * 0.04, i * 512 + s * 0.04, s * 0.92, s * 0.92, s * 0.21); x.fill();
        draw(x, { ...REST, ...v.pose }, still, px + s * 1.5, i * 512 + s * 0.52, s * 0.82);
        px += 2 * s + 8;
      }
    }
    return Array.from(new Uint8Array(await (await c.convertToBlob()).arrayBuffer()));
  }, JSON.parse(process.env.SHAPE ?? "{}"));
  writeFileSync(join(out, "look.png"), Buffer.from(png));
  await ctx.close();
  console.log("look");
}
await browser.close();
