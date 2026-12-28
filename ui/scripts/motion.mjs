// Frame strips of every animation, plus the frame and CPU budget. Usage:
//   node scripts/motion.mjs [base] [out]      strips, in real time
//   node scripts/motion.mjs [base] [out] perf frame timing, idle CPU, nothing runs while hidden
import { chromium } from "playwright-core";
import { mkdirSync, existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const [base = "http://localhost:5199/", out = "shots/motion", mode = "strips"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });

async function open(hash, { theme = "light", first = false, arrived = true, motion = "full", w = 1280, h = 800, dsf = 1 } = {}) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: dsf });
  await ctx.addInitScript(([theme, first, arrived, motion]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: first, settings: { motion, look: { theme, glass: true, glass_strength: 0.6, accent: "#5751DC", scale: 1, font: "Geist", density: "cosy" } }, roles: { brain: "qwen3-8b", vision: null, hear: "whisper-small", speak: null, code: null }, downloads: { "whisper-small": { done: 100, total: 100, status: "ready" }, "qwen3-8b": { done: 100, total: 100, status: "ready" } } }));
    if (arrived) localStorage.setItem("sc.arrived", "1");
  }, [theme, first, arrived, motion]);
  const page = await ctx.newPage();
  page.__dsf = dsf;
  await page.goto(base + "#" + hash);
  await page.waitForSelector("nav.side, .fr");
  return page;
}

// Frames every `step` ms of page time, side by side in one picture.
// Real time: each frame is labelled with the time it was actually taken.
async function strip(page, name, { clip, frames = 12, step = 100, before } = {}) {
  const shots = [], at = [], t0 = Date.now();
  for (let i = 0; i < frames; i++) {
    if (before) await before(page, i);
    const due = t0 + i * step - Date.now();
    if (due > 0) await page.waitForTimeout(due);
    at.push(Date.now() - t0);
    shots.push((await page.screenshot({ clip, animations: "allow" })).toString("base64"));
  }
  const p = await browser.newPage({ viewport: { width: 1900, height: 400 } });
  await p.setContent(`<body style="margin:0;background:#888"><div id=s style="display:inline-grid;grid-template-columns:repeat(${Math.min(frames, Math.max(1, Math.floor(1800 / clip.width)))}, auto);gap:2px;padding-bottom:12px">${shots.map((s, i) => `<figure style="margin:0 0 12px;position:relative"><img style="width:${clip.width * (page.__dsf || 1)}px" src="data:image/png;base64,${s}"><figcaption style="position:absolute;left:3px;bottom:-12px;font:10px sans-serif;color:#000;background:#fff8;padding:0 3px">${at[i]} ms</figcaption></figure>`).join("")}</div></body>`);
  await p.locator("#s").screenshot({ path: join(out, name + ".png") });
  await p.close();
  await page.context().close();
  console.log("strip", name);
}
const box = async (page, sel, pad = 12) => {
  const b = await page.locator(sel).first().boundingBox();
  return { x: Math.max(0, b.x - pad), y: Math.max(0, b.y - pad), width: b.width + pad * 2, height: b.height + pad * 2 };
};
const emit = (page, ev, p) => page.evaluate(([ev, p]) => window.__fake.emit(ev, p), [ev, p]);

const only = process.argv[5];
const want = (n) => !only || only.split(",").includes(String(n));
let page;
if (mode === "strips") {
  if (want(1)) {
  // 1. Arrival
  page = await open("home", { arrived: false });
  await strip(page, "1-arrival-first", { clip: { x: 230, y: 20, width: 560, height: 260 }, frames: 22, step: 125 });
  page = await open("home");
  await strip(page, "1-arrival-later", { clip: { x: 230, y: 30, width: 300, height: 160 }, frames: 10, step: 50 });
  page = await open("home", { arrived: false });
  await page.waitForTimeout(500);
  await page.keyboard.press("Shift");
  await strip(page, "1-arrival-skipped", { clip: { x: 230, y: 20, width: 560, height: 260 }, frames: 4, step: 100 });

  }
  if (want(2)) {
  // 2. The character in empty states, eyes following the pointer
  for (const [hash, act, name] of [["work", null, "work"], ["work", (p) => p.getByRole("radio", { name: /Waiting for you/ }).click(), "waiting"], ["memory", (p) => p.getByRole("searchbox").fill("zzzz"), "memory-nomatch"], ["activity", (p) => p.getByRole("searchbox").fill("zzzz"), "activity-nomatch"]]) {
    page = await open(hash);
    if (act) await act(page);
    await page.waitForTimeout(1500);
    const clip = await box(page, ".empty .buddy", 6);
    await strip(page, "2-empty-" + name, { clip, frames: 10, step: 160, before: (p, i) => p.mouse.move(i < 5 ? 40 : 1240, i % 5 < 3 ? 60 : 760) });
  }
  page = await open("work", { motion: "off" });
  await strip(page, "2-empty-reduced-motion", { clip: await box(page, ".empty .buddy", 6), frames: 3, step: 500 });

  }
  if (want(3)) {
  // 3. Timeline: done folds into a receipt; failed and stopped
  page = await open("home", {});
  await page.waitForTimeout(600);
  const tl = async (p) => ({ ...(await box(p, ".composer", 0)), height: 330, y: (await box(p, ".composer", 0)).y + 100 });
  const clipT = await tl(page);
  await page.getByRole("textbox", { name: "Ask Space Command" }).fill("Tidy my downloads folder");
  await page.keyboard.press("Enter");
  await strip(page, "3-timeline-done", { clip: clipT, frames: 12, step: 300 });
  for (const end of ["failed", "stopped"]) {
    page = await open("home");
    const t = { id: "x1", title: "Rename the report", steps: 3 };
    await emit(page, "task", { ...t, status: "running", step: 1, detail: "Opening the folder" });
    await page.waitForTimeout(300);
    await emit(page, "task", { ...t, status: "running", step: 2, detail: "Renaming report.docx" });
    await page.waitForTimeout(300);
    await emit(page, "task", { ...t, status: end, step: 2, detail: end === "failed" ? "The file is open in Word, so it cannot be renamed." : "Stopped by you" });
    await strip(page, "3-timeline-" + end, { clip: await tl(page), frames: 4, step: 200 });
  }

  }
  if (want(4)) {
  // 4. Connecting: fail shakes and says why; success joins
  for (const [val, name] of [["bad", "fail"], ["sk-good", "ok"]]) {
    page = await open("connections");
    await page.getByRole("radio", { name: "AI models" }).click();
    await page.locator(".ccard", { hasText: "OpenRouter" }).first().click();
    await page.waitForTimeout(600);
    await page.locator(".sheet input").first().fill(val);
    await page.getByRole("button", { name: /^(Connect|Reconnect)$/ }).click();
    await strip(page, "4-connect-" + name, { clip: { ...(await box(page, ".sheet", 0)), y: 0, height: 800 }, frames: 12, step: 100 });
  }
  page = await open("connections");
  await page.getByRole("radio", { name: "AI models" }).click();
  await page.waitForTimeout(400);
  await page.getByRole("radio", { name: "On this PC" }).click();
  await page.waitForTimeout(400);
  const first = page.locator(".srow", { has: page.getByRole("button", { name: "Download" }) }).first();
  const row = page.locator(".srow", { hasText: (await first.locator(".srow-t").innerText()).split("\n")[0] }).first();
  await row.getByRole("button", { name: "Download" }).click();
  await page.waitForTimeout(1700);
  await strip(page, "4-download-settle", { clip: { ...(await row.boundingBox()), x: 860, width: 420 }, frames: 16, step: 120 });

  }
  if (want(5)) {
  // 5. First run: forward and back; practice
  page = await open("", { first: true });
  await page.getByRole("button", { name: "Start" }).click();
  await strip(page, "5-firstrun-forward", { clip: { x: 0, y: 60, width: 1280, height: 600 }, frames: 6, step: 60 });
  page = await open("", { first: true });
  await page.getByRole("button", { name: "Start" }).click();
  await page.waitForTimeout(800);
  await page.getByRole("button", { name: "Back" }).click();
  await strip(page, "5-firstrun-back", { clip: { x: 0, y: 60, width: 1280, height: 600 }, frames: 6, step: 60 });
  page = await open("", { first: true });
  for (const n of ["Start", "Continue", "Continue"]) await page.getByRole("button", { name: n }).click(), await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Guide: show me where" }).click();
  await strip(page, "5-practice-guide", { clip: await box(page, ".practice", 30), frames: 8, step: 120 });
  page = await open("", { first: true });
  for (const n of ["Start", "Continue", "Continue"]) await page.getByRole("button", { name: n }).click(), await page.waitForTimeout(600);
  await page.getByRole("button", { name: "Apply it" }).click();
  await strip(page, "5-practice-apply", { clip: await box(page, ".practice", 30), frames: 12, step: 150 });

  }
  if (want(6)) {
  // 6. The nine sidebar icons on hover
  const items = ["Home", "Connections", "Work", "Memory", "Activity", "Pause", "Settings", "More"];
  for (const [i, name] of [...items, "Resume"].entries()) {
    page = await open("home", { dsf: 3 });
    if (name === "Resume") await page.getByRole("button", { name: "Pause", exact: true }).click(), await page.waitForTimeout(400), await page.mouse.move(640, 700), await page.waitForTimeout(400);
    const b = page.locator("nav.side").getByRole("button", { name, exact: true });
    const bb = await b.boundingBox();
    await b.hover();
    await strip(page, `6-icon-${i + 1}-${name.toLowerCase()}`, { clip: { x: bb.x, y: bb.y, width: 40, height: bb.height }, frames: 9, step: 50 });
  }
  }
  if (want(7)) {
  // 7. Accent in all three themes
  for (const theme of ["light", "dark", "purple"]) {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    await ctx.addInitScript((theme) => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { look: { theme, glass: true, glass_strength: 0.6, accent: "#0E9F8C", scale: 1, font: "Geist", density: "cosy" } } })), theme);
    const p = await ctx.newPage();
    await p.goto(base + "#settings/look");
    await p.waitForTimeout(900);
    await p.screenshot({ path: join(out, `7-accent-teal-${theme}.png`) });
    await ctx.close();
  }
  }
} else {
  // Budget, in real time. Frame intervals over a busy stretch, idle CPU over 5 s, and frames while hidden.
  const res = {};
  const page = await open("home", { arrived: false });
  res.gpu = await page.evaluate(() => {
    const gl = document.createElement("canvas").getContext("webgl2");
    const d = gl?.getExtension("WEBGL_debug_renderer_info");
    return d ? gl.getParameter(d.UNMASKED_RENDERER_WEBGL) : "none";
  });
  const frames = (ms) => page.evaluate((ms) => new Promise((r) => {
    const t = [];
    const f = (now) => (t.push(now), now - t[0] < ms ? requestAnimationFrame(f) : r(t.slice(1).map((x, i) => x - t[i])));
    requestAnimationFrame(f);
  }), ms);
  const sum = (d) => { const s = [...d].sort((a, b) => a - b); return { frames: d.length, p50: +s[s.length >> 1].toFixed(1), p99: +s[Math.floor(s.length * 0.99)].toFixed(1), over20ms: d.filter((x) => x > 20).length, at: d.map((x, i) => [d.slice(0, i).reduce((a, b) => a + b, 0) | 0, x | 0]).filter(([, x]) => x >= 20).map(([t]) => t) }; };
  res.arrival = sum(await frames(2500));
  await page.getByRole("textbox", { name: "Ask Space Command" }).fill("Tidy my downloads folder");
  const run = frames(3000); // counting starts before Enter, so the first steps are inside it
  await page.keyboard.press("Enter");
  res.timeline = sum(await run);
  await page.mouse.move(100, 100);
  res.pointer = sum(await page.evaluate(() => new Promise((r) => { let n = 0; const t = []; const f = (now) => { t.push(now); dispatchEvent(new PointerEvent("pointermove", { clientX: 200 + 600 * Math.sin(n++ / 20), clientY: 300 })); now - t[0] < 2000 ? requestAnimationFrame(f) : r(t.slice(1).map((x, i) => x - t[i])); }; requestAnimationFrame(f); })));
  await page.waitForTimeout(9000); // past the lively window
  const cdp = await page.context().newCDPSession(page); // the profiler itself costs frames, so it starts only now
  await cdp.send("Performance.enable");
  const cpu = async (ms) => {
    const m = async () => Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
    const a = await m();
    await page.waitForTimeout(ms);
    const b = await m();
    return +((100 * (b.TaskDuration - a.TaskDuration)) / (ms / 1000)).toFixed(2);
  };
  res.idleCpuPercent = await cpu(5000);
  // count rAF callbacks the page asks for while hidden
  await page.evaluate(() => {
    window.__raf = 0;
    const raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (cb) => (window.__raf++, raf(cb));
    Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await page.evaluate(() => (location.hash = "work"));
  await page.waitForTimeout(600);
  await page.evaluate(() => (window.__raf = 0));
  await page.mouse.move(300, 300);
  await page.waitForTimeout(3000);
  res.rafWhileHidden = await page.evaluate(() => window.__raf);
  res.hiddenCpuPercent = await cpu(3000);
  writeFileSync(join(out, "budget.json"), JSON.stringify(res, null, 1));
  console.log(JSON.stringify(res));
}
await browser.close();
