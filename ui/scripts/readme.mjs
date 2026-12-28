// README pictures (docs/shots, 1360x727, fake backend, made-up text only) and the strips for
// caption tools and taken shortcuts (shots/final). Usage: node scripts/readme.mjs [base] [pics|strips]
import { chromium } from "playwright-core";
import { mkdirSync, existsSync } from "node:fs";
import { join } from "node:path";
const [base = "http://localhost:5199/", mode = "pics"] = process.argv.slice(2);
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const W = 1360, H = 727;

async function open(file, { theme = "light", first = false, overlay = {}, roles = {} } = {}) {
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, colorScheme: theme });
  await ctx.addInitScript(([theme, first, overlay, roles]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    localStorage.clear();
    localStorage.setItem("sc.arrived", "1");
    const o = { replies: true, background: "glass", text_size: 25, font: "Geist", weight: 560, color: "auto", animation: "blur", lines: 2, character_size: 80, expressive: "full", x: 0.5, y: 0.22, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: false, ...overlay };
    const s = { first_run: first, settings: { overlay: o, look: { theme, glass: true, glass_strength: 0.6, accent: "#5751DC", scale: 1, font: "Geist", density: "cosy" } }, roles: { brain: "qwen3-8b", vision: null, hear: "whisper-small", speak: "kokoro-82m", code: null, ...roles }, connections: { obsidian: { status: "ready", message: "Connection works", tested: new Date().toISOString() }, github: { status: "reconnect", message: "Token expired" } }, downloads: { "whisper-small": { done: 100, total: 100, status: "ready" }, "qwen3-8b": { done: 100, total: 100, status: "ready" }, "kokoro-82m": { done: 100, total: 100, status: "ready" } } };
    localStorage.setItem("sc.fake.v1", JSON.stringify(s));
  }, [theme, first, overlay, roles]);
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("pageerror", e.message));
  await page.goto(base + file);
  await page.waitForTimeout(900);
  return page;
}
const emit = (p, ev, x) => p.evaluate(([ev, x]) => window.__fake.emit(ev, x), [ev, x]);
const run = (p, c, a = {}) => p.evaluate(([c, a]) => window.__fake.run(c, a), [c, a]);
const T = "Sort the photos in Holiday 2026 into folders by month";
const steps = [
  [1, "Opening File Explorer", true],
  [2, "Reading the photo dates", true],
  [3, "Making a folder for each month", true],
  [4, "Moving 48 photos", false],
];
async function task(p, upTo, done) {
  for (const [n, d, pr] of steps.slice(0, upTo)) await emit(p, "task", { id: "r1", title: T, status: "running", step: n, steps: 4, detail: d, proven: pr && n < upTo });
  if (done) {
    await emit(p, "task", { id: "r1", title: T, status: "running", step: 4, steps: 4, detail: "Moving 48 photos", proven: true });
    await emit(p, "reply", { id: "a1", text: "Done. 48 photos are now in 5 month folders, from March to July. Nothing was deleted.", done: true });
    await emit(p, "task", { id: "r1", title: T, status: "done", step: 4, steps: 4, detail: "Verified", proven: true });
  }
}

if (mode === "pics") {
  const out = "../docs/shots";
  mkdirSync(out, { recursive: true });
  const pic = async (name, file, opts, act) => {
    const p = await open(file, opts);
    if (act) await act(p);
    await p.waitForTimeout(1200);
    await p.screenshot({ path: join(out, name + ".png") });
    await p.context().close();
    console.log("pic", name);
  };
  await pic("home-light", "#home", { theme: "light" }, (p) => task(p, 4, true));
  await pic("task-running-dark", "#home", { theme: "dark" }, (p) => task(p, 3, false));
  await pic("connections-light", "#connections", { theme: "light" });
  await pic("settings-look-dark", "#settings/look", { theme: "dark" });
  await pic("first-run-light", "#home", { theme: "light", first: true });
  await pic("overlay-dark", "overlay.html", { theme: "dark", overlay: { background: "glass" } }, async (p) => {
    await p.addStyleTag({ content: "html{background:linear-gradient(160deg,#2a3350,#141927 70%)}" });
    // a plain made-up window behind the overlay, so the pointer ring has something to point at
    await p.evaluate(() => {
      const w = document.createElement("div");
      w.style.cssText = "position:fixed;left:330px;top:390px;width:700px;height:230px;border-radius:14px;background:#e9ecf3;box-shadow:0 20px 60px #0008;font:14px 'Segoe UI',sans-serif;color:#222;z-index:-1";
      w.innerHTML = `<div style="height:36px;border-bottom:1px solid #d5d9e3;padding:9px 14px;color:#555">Holiday 2026</div><div style="display:flex;gap:16px;padding:44px 26px">${["March", "April", "May", "June", "July"].map((m) => `<div style="width:112px;height:44px;border-radius:9px;background:#fff;display:grid;place-items:center;box-shadow:0 1px 3px #0002">${m}</div>`).join("")}</div>`;
      document.documentElement.append(w);
    });
    await emit(p, "control", { on: true, label: "Moving 48 photos", area: [616, 470, 112, 44] });
    await emit(p, "reply", { id: "o1", text: "Moving the photos into month folders now.", done: false });
    await p.waitForTimeout(600);
    await emit(p, "reply", { id: "o1", text: "Moving the photos into month folders now.", done: true });
  });
} else {
  const out = "shots/final";
  mkdirSync(out, { recursive: true });
  async function strip(page, name, clip, acts, step = 240) {
    const shots = [];
    for (let i = 0; i < acts.length; i++) {
      if (acts[i]) await acts[i](page);
      await page.waitForTimeout(step);
      shots.push((await page.screenshot({ clip })).toString("base64"));
    }
    const s = await browser.newPage({ viewport: { width: 1900, height: 400 } });
    await s.setContent(`<body style="margin:0;background:#888"><div id=s style="display:inline-grid;grid-template-columns:repeat(${Math.max(1, Math.floor(1800 / clip.width))}, auto);gap:2px">${shots.map((x) => `<img src="data:image/png;base64,${x}">`).join("")}</div></body>`);
    await s.locator("#s").screenshot({ path: join(out, name + ".png") });
    await s.close();
    console.log("strip", name);
  }
  // 1. Caption tools: reply, pin, wait past the reading time (still there), copy, replay, close.
  const p = await open("overlay.html", { overlay: { y: 0.04, character_size: 64 } });
  await p.addStyleTag({ content: "html{background:radial-gradient(120% 90% at 30% 10%,#5b6f9a,#25304a 55%,#10141f)}" });
  await p.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: base });
  const click = (a) => (q) => q.click(`.cap-tools [data-a="${a}"]`);
  await strip(p, "1-caption-tools", { x: 280, y: 0, width: 800, height: 260 }, [
    (q) => emit(q, "reply", { id: "c1", text: "Your next meeting is at 3 pm with the design team.", done: true }),
    null, click("pin"), (q) => q.waitForTimeout(6000), click("copy"), null, click("replay"), null, null, click("close"), null, null,
  ], 300);
  await p.context().close();
  // 1b. Without a voice there is no replay button.
  const n = await open("overlay.html", { overlay: { y: 0.04, character_size: 64 }, roles: { speak: null } });
  await n.addStyleTag({ content: "html{background:#25304a}" });
  await strip(n, "1-no-voice-no-replay", { x: 280, y: 0, width: 800, height: 260 }, [(q) => emit(q, "reply", { id: "c2", text: "No voice is chosen, so there is nothing to replay.", done: true }), null, null], 400);
  await n.context().close();
  // 2. Shortcuts: record a key another app holds, see the note, take the free one.
  for (const theme of ["light", "dark"]) {
    const k = await open("#settings/shortcuts", { theme });
    const any = k.locator(".keyrec-b").first(); // talk
    await strip(k, `2-taken-key-${theme}`, { x: 460, y: 70, width: 660, height: 420 }, [
      null,
      () => any.click(),
      () => k.keyboard.press("Control+Alt+Space"),
      null,
      () => k.locator(".keyrec-use").first().click(),
      null,
    ], 450);
    await k.context().close();
  }
}
await browser.close();
