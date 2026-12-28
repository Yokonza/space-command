// What the window costs: frames drawn in 10 s of rest on each page, at work and out of focus, and the time of one frame.
// Needs `npx vite` running. Usage: node scripts/rest.mjs [base-url] [--work: only the part with a task]
import { chromium } from "playwright-core";
import { join } from "node:path";
const base = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } });
await ctx.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full" } })));
const page = await ctx.newPage();
const raf = () => page.evaluate(() => new Promise((done) => {
  // every page that runs a loop asks for frames: count the asks, not only the sky's own
  let n = 0; const real = window.requestAnimationFrame;
  window.requestAnimationFrame = (f) => (n++, real.call(window, f));
  setTimeout(() => ((window.requestAnimationFrame = real), done({ asked: n, css: document.getAnimations().filter((a) => a.playState === "running").map((a) => a.animationName ?? "transition") })), 10000);
}));
const stage = (js) => page.evaluate(`(() => { const stage = window.__stage; if (!stage.sky) throw new Error("no moving sky: nothing to measure"); ${js} })()`);
if (!process.argv.includes("--work")) for (const h of ["home", "connections", "work", "memory", "activity", "settings/look"]) {
  await page.goto("about:blank");
  await page.goto(`${base}#${h}`);
  await page.waitForTimeout(9000);
  const a = await stage("return stage.frames"), r = await raf(), b = await stage("return stage.frames");
  console.log(h, "sky frames in 10 s:", b - a, "animation frames asked:", r.asked, "css:", r.css.join(",") || "none");
}
await page.goto("about:blank");
await page.goto(`${base}#home`);
await page.waitForTimeout(3000);
await page.evaluate(() => window.__fake.emit("task", { id: "r1", title: "x", status: "running", step: 1, steps: 2, detail: "x" }));
await page.waitForTimeout(2000);
let a = await stage("return stage.frames"); await page.waitForTimeout(3000); let b = await stage("return stage.frames");
console.log("at work: frames a second", ((b - a) / 3).toFixed(1));
await page.evaluate(() => ((document.hasFocus = () => false), dispatchEvent(new Event("blur")))); // headless always says it has the focus
await page.waitForTimeout(1500);
a = await stage("return stage.frames"); await page.waitForTimeout(5000); b = await stage("return stage.frames");
console.log("at work, window not in front: frames in 5 s", b - a);
await page.evaluate(() => (delete document.hasFocus, dispatchEvent(new Event("focus"))));
await page.waitForTimeout(1000);
a = await stage("return stage.frames"); await page.waitForTimeout(3000); b = await stage("return stage.frames");
console.log("in front again: frames a second", ((b - a) / 3).toFixed(1));
console.log("one sky frame, drawn and read back:", await stage(`const s = stage.sky, g = s.gl ?? s.canvas.getContext("webgl2"), p = new Uint8Array(4), t = []; for (let i = 0; i < 40; i++) { const t0 = performance.now(); s.frame(0.016, 1); g.readPixels(0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, p); t.push(performance.now() - t0); } t.sort((x, y) => x - y); return t[20].toFixed(2) + " ms (middle), " + t[37].toFixed(2) + " ms (slow)"`));
await browser.close();
