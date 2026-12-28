// Desktop parts against the fake backend: overlay, bar and Home. Frame strips in real time, plus budget.
// Usage: node scripts/desktop.mjs [base] [out] [strips|perf] [only: 1,2,..]
import { chromium } from "playwright-core";
import { mkdirSync, existsSync } from "node:fs";
import { join } from "node:path";
const [base = "http://localhost:5199/", out = "shots/desktop", mode = "strips", only] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const want = (n) => !only || only.split(",").includes(String(n));
const WALL = "html{background:radial-gradient(120% 90% at 30% 10%,#5b6f9a,#25304a 55%,#10141f)}";

async function open(file, { overlay = {}, w = 1280, h = 720, dsf = 1, reduced = false, settings = {} } = {}) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: dsf, reducedMotion: reduced ? "reduce" : "no-preference" });
  await ctx.addInitScript(([overlay, settings]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    localStorage.clear();
    const o = { replies: true, background: "glass", text_size: 25, font: "Geist", weight: 560, color: "auto", animation: "blur", lines: 2, character_size: 64, expressive: "full", x: 0.5, y: 0.04, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: false, ...overlay };
    localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { overlay: o, ...settings } }));
  }, [overlay, settings]);
  const page = await ctx.newPage();
  page.__dsf = dsf;
  page.on("pageerror", (e) => console.log("pageerror", e.message));
  await page.goto(base + file);
  if (file.startsWith("overlay")) await page.addStyleTag({ content: WALL });
  await page.waitForTimeout(700);
  return page;
}

// Frames every `step` ms, side by side; each labelled with when it was really taken.
async function strip(page, name, { clip, frames = 10, step = 120, before } = {}) {
  const shots = [], at = [], t0 = Date.now();
  for (let i = 0; i < frames; i++) {
    if (before) await before(page, i);
    const due = t0 + i * step - Date.now();
    if (due > 0) await page.waitForTimeout(due);
    at.push(Date.now() - t0);
    shots.push((await page.screenshot({ clip, animations: "allow" })).toString("base64"));
  }
  const cols = Math.min(frames, Math.max(1, Math.floor(1800 / (clip.width * (page.__dsf || 1)))));
  const p = await browser.newPage({ viewport: { width: 1900, height: 400 } });
  await p.setContent(`<body style="margin:0;background:#888"><div id=s style="display:inline-grid;grid-template-columns:repeat(${cols}, auto);gap:2px;padding-bottom:12px">${shots.map((s, i) => `<figure style="margin:0 0 12px;position:relative"><img style="width:${clip.width * (page.__dsf || 1)}px" src="data:image/png;base64,${s}"><figcaption style="position:absolute;left:3px;bottom:-12px;font:10px sans-serif;color:#000;background:#fff8;padding:0 3px">${at[i]} ms</figcaption></figure>`).join("")}</div></body>`);
  await p.locator("#s").screenshot({ path: join(out, name + ".png") });
  await p.close();
  console.log("strip", name);
}
const run = (page, cmd, args = {}) => page.evaluate(([c, a]) => window.__fake.run(c, a), [cmd, args]);
const emit = (page, ev, p) => page.evaluate(([ev, p]) => window.__fake.emit(ev, p), [ev, p]);
const setting = (page, path) => page.evaluate((path) => window.__fake.run("state", {}).then((s) => path.split(".").reduce((o, k) => o[k], s.settings)), path);
const TOP = { x: 240, y: 0, width: 800, height: 230 };

if (mode === "strips") {
  // 1. Character at the top, replies under it in each background; glass grows line by line.
  if (want(1)) {
    for (const bg of ["none", "glass", "dark"]) {
      const page = await open("overlay.html", { overlay: { background: bg } });
      await strip(page, `1-reply-${bg}`, { clip: TOP, frames: 12, step: 260, before: (p, i) => i === 0 && void run(p, "ask", { text: "hello" }) });
      await page.context().close();
    }
    // Self-editing: each request changes the matching setting while a reply is on screen.
    const page = await open("overlay.html", { overlay: { background: "glass" } });
    const asks = { 0: "what is on my screen", 8: "hide your text background", 14: "stay as only a logo" };
    await strip(page, "1-self-edit", { clip: TOP, frames: 20, step: 300, before: (p, i) => asks[i] && void run(p, "ask", { text: asks[i] }) });
    console.log("  background:", await setting(page, "overlay.background"), "replies:", await setting(page, "overlay.replies"));
    await run(page, "set", { path: "overlay.replies", value: true });
    await run(page, "ask", { text: "do not send any texts as replies" });
    console.log("  after 'do not send any texts as replies', replies:", await setting(page, "overlay.replies"));
    await page.context().close();
  }
  // 2. Control glow on all four edges; voice lines while listening and while speaking.
  if (want(2)) {
    let page = await open("overlay.html", { w: 960, h: 540 });
    await strip(page, "2-glow", { clip: { x: 0, y: 0, width: 960, height: 540 }, frames: 8, step: 250, before: (p, i) => i === 0 && void emit(p, "control", { on: true, label: "Save", area: [600, 300, 80, 30] }) });
    await page.context().close();
    page = await open("overlay.html");
    await strip(page, "2-voice-listening", { clip: { x: 520, y: 0, width: 240, height: 110 }, frames: 10, step: 100, before: (p, i) => i === 0 && void run(p, "talk", { down: true }) });
    await run(page, "talk", { down: false });
    await page.evaluate(() => {
      window.__fake.emit("mood", { mood: "speaking" });
      let n = 0;
      const t = setInterval(() => (window.__fake.emit("speak_level", 0.3 + 0.5 * Math.abs(Math.sin(n++ / 3))), n > 45 && clearInterval(t)), 33);
    });
    await strip(page, "2-voice-speaking", { clip: { x: 520, y: 0, width: 240, height: 110 }, frames: 10, step: 200 });
    await page.context().close();
  }
  // 3. Right-click menu; drag and remember the place.
  if (want(3)) {
    const page = await open("overlay.html");
    const at = { x: 640, y: 0.04 * 720 + 64 * 1.4 * 0.56 };
    await page.mouse.click(at.x, at.y, { button: "right" });
    await strip(page, "3-menu", { clip: { x: 520, y: 0, width: 360, height: 420 }, frames: 5, step: 80 });
    await page.keyboard.press("Escape");
    await page.mouse.click(10, 700); // close the menu
    await page.mouse.move(at.x, at.y);
    await page.mouse.down();
    await strip(page, "3-hold-to-speak", { clip: { x: 520, y: 0, width: 240, height: 110 }, frames: 6, step: 150 });
    await page.mouse.up();
    await page.waitForTimeout(400);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) await page.mouse.move(at.x - 30 * i, at.y + 12 * i);
    await page.mouse.up();
    await page.waitForTimeout(300);
    console.log("  saved place:", await setting(page, "overlay.x"), await setting(page, "overlay.y"));
    await page.reload();
    await page.addStyleTag({ content: WALL });
    await page.waitForTimeout(900);
    await page.screenshot({ path: join(out, "3-drag-after-reload.png"), clip: { x: 0, y: 0, width: 1280, height: 400 } });
    console.log("strip 3-drag-after-reload");
    await page.context().close();
  }
  // 4. Caption font and size change live.
  if (want(4)) {
    const page = await open("overlay.html");
    const steps = { 0: ["ask", { text: "hello" }], 5: ["set", { path: "overlay.font", value: "Georgia" }], 8: ["set", { path: "overlay.text_size", value: 34 }] };
    await strip(page, "4-font-live", { clip: TOP, frames: 12, step: 300, before: (p, i) => steps[i] && void run(p, ...steps[i]) });
    await page.context().close();
  }
  // 5. Agent card in Home and in the bar. 6. Ticks wait for proof.
  if (want(5) || want(6)) {
    const card = { title: "Codex finished: fix the login test", text: "All 42 tests pass. I changed two files." };
    let page = await open("index.html#home", { w: 1280, h: 800 });
    await page.waitForSelector(".composer");
    await strip(page, "5-card-home", {
      clip: { x: 230, y: 40, width: 820, height: 640 },
      frames: 14,
      step: 220,
      before: (p, i) => {
        if (i === 0) void emit(p, "card", card);
        const ev = [null, ["running", 1, false], ["running", 2, false], ["running", 2, true], ["running", 3, false], ["running", 3, true], ["done", 3, true]][i - 2];
        if (ev) void emit(p, "task", { id: "p1", title: "Rename the files", status: ev[0], step: ev[1], steps: 3, detail: ["Open the folder", "Rename the first file", "Check the names"][ev[1] - 1], proven: ev[2] });
      },
    });
    await page.context().close();
    page = await open("bar.html", { w: 484, h: 420 });
    await strip(page, "6-bar-proof-and-card", {
      clip: { x: 0, y: 0, width: 484, height: 360 },
      frames: 10,
      step: 220,
      before: (p, i) => {
        if (i === 0) void emit(p, "card", card);
        const ev = [["running", 1, false], ["running", 2, false], ["running", 2, true], ["running", 3, true], ["done", 3, true]][i - 1];
        if (ev) void emit(p, "task", { id: "p1", title: "Rename the files", status: ev[0], step: ev[1], steps: 3, detail: ["Open the folder", "Rename the first file", "Check the names"][ev[1] - 1], proven: ev[2] });
      },
    });
    await page.context().close();
  }
  // 7. The bar at 100 % and 150 % display scale: typing, modes, voice, queue, stop.
  if (want(7)) {
    for (const dsf of [1, 1.5]) {
      const page = await open("bar.html", { w: 484, h: 260, dsf });
      await page.locator("#q").fill("Open my notes and find the plan");
      await page.screenshot({ path: join(out, `7-bar-${dsf * 100}-typing.png`), clip: { x: 0, y: 0, width: 484, height: 90 } });
      await page.click(".modes [data-v=act]");
      await page.click("#mic");
      await page.locator("#q").press("Enter"); // the first request runs for about 3 s
      await page.waitForTimeout(150);
      await page.locator("#q").fill("then mail it to me");
      await page.locator("#q").press("Enter");
      await page.locator("#q").fill("and close it");
      await page.locator("#q").press("Enter");
      await page.waitForTimeout(350);
      await page.screenshot({ path: join(out, `7-bar-${dsf * 100}-queue-stop.png`), clip: { x: 0, y: 0, width: 484, height: 160 } });
      console.log("strip", `7-bar-${dsf * 100}`, await page.locator(".queue").textContent());
      await page.context().close();
    }
  }
}

if (mode === "perf") {
  // Frame times with glow and voice lines on; then idle CPU and frames while hidden.
  const page = await open("overlay.html", { w: 1920, h: 1080 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Performance.enable");
  const busy = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "TaskDuration").value;
  await emit(page, "control", { on: true, label: "Save", area: [900, 500, 80, 30] });
  await run(page, "talk", { down: true });
  await page.evaluate(() => window.__ov.stats.intervals.splice(0));
  await page.waitForTimeout(4000);
  const iv = await page.evaluate(() => window.__ov.stats.intervals.slice(5));
  iv.sort((a, b) => a - b);
  console.log(`glow + listening: ${iv.length} frames, p50 ${iv[iv.length >> 1].toFixed(1)} ms, p99 ${iv[Math.floor(iv.length * 0.99)].toFixed(1)} ms, over 20 ms: ${iv.filter((x) => x > 20).length}`);
  await run(page, "talk", { down: false });
  await emit(page, "control", { on: false, label: "", area: null });
  await emit(page, "mood", { mood: "idle" });
  await page.waitForTimeout(3000);
  let b0 = await busy();
  await page.waitForTimeout(5000);
  console.log(`idle, character showing: CPU ${(((await busy()) - b0) / 5 * 100).toFixed(2)} %`);
  await run(page, "hide_character", { on: true });
  await page.waitForTimeout(1500);
  const n0 = await page.evaluate(() => window.__ov.stats.intervals.length);
  b0 = await busy();
  await page.waitForTimeout(5000);
  console.log(`hidden: ${(await page.evaluate(() => window.__ov.stats.intervals.length)) - n0} frames, CPU ${(((await busy()) - b0) / 5 * 100).toFixed(2)} %`);
  await page.context().close();
  // Reduced motion: no springing captions, no breathing loop.
  const r = await open("overlay.html", { reduced: true });
  await run(r, "ask", { text: "hello" });
  await r.waitForTimeout(2500);
  const m0 = await r.evaluate(() => window.__ov.stats.intervals.length);
  await r.waitForTimeout(3000);
  console.log(`reduced motion, idle: ${(await r.evaluate(() => window.__ov.stats.intervals.length)) - m0} frames in 3 s`);
  await strip(r, "8-reduced-reply", { clip: TOP, frames: 3, step: 200 });
  await r.context().close();
}
await browser.close();
