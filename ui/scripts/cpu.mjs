// Light mode as the app starts it (WebView2 with --disable-gpu): processor share at rest, during a task, and how even the
// ship and the menu move. Needs `npx vite` running. Usage: node scripts/cpu.mjs [base-url]
import { chromium } from "playwright-core";
import { cpus } from "node:os";
import { join } from "node:path";
const base = process.argv[2] ?? "http://localhost:5320/", cores = cpus().length;
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
for (const [name, args, light] of [["Light mode, --disable-gpu", ["--disable-gpu"], "on"], ["normal, with the graphics card", ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"], "off"]]) {
  const browser = await chromium.launch({ executablePath: exe, args }), cdp = await browser.newBrowserCDPSession();
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
  await page.addInitScript((light) => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full", general: { light } } })), light);
  await page.goto(`${base}#home`), await page.waitForTimeout(9000);
  const used = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo.reduce((n, p) => n + p.cpuTime, 0);
  /** All of the browser's processes, as a share of one core. */
  const share = async (what, secs, act) => {
    const a = await used(), t0 = Date.now(), s0 = await page.evaluate(() => window.__stage.frames);
    if (act) await act();
    await page.waitForTimeout(Math.max(0, secs * 1000 - (Date.now() - t0)));
    const secs1 = (Date.now() - t0) / 1000, one = ((await used()) - a) / secs1;
    console.log(`${name}: ${what}: ${(one * 100).toFixed(1)} % of one core, ${((one / cores) * 100).toFixed(2)} % of this PC, ${(((await page.evaluate(() => window.__stage.frames)) - s0) / secs1).toFixed(1)} pictures a second`);
  };
  const even = (js) => page.evaluate(`new Promise((done) => { const g = []; let last = 0; const end = performance.now() + 1200; (${js})(); (function f(t) { if (last) g.push(t - last); last = t; performance.now() < end ? requestAnimationFrame(f) : (g.sort((a, b) => a - b), done(g.length + " frames in 1.2 s, middle " + g[g.length >> 1].toFixed(1) + " ms, slowest " + g.at(-1).toFixed(1) + " ms")); })(performance.now()); })`);
  await share("at rest", 8);
  console.log(`${name}: Home to Work:`, await even(`() => (location.hash = "work")`)), await page.waitForTimeout(800);
  console.log(`${name}: Work to Home:`, await even(`() => (location.hash = "home")`)), await page.waitForTimeout(800);
  console.log(`${name}: the menu opens:`, await even(`() => document.querySelector('button[aria-label="More"]').click()`));
  await page.keyboard.press("Escape"), await page.waitForTimeout(5000);
  await share("a task of 4 steps in 8 s", 8, async () => {
    for (let n = 1; n < 5; n++) (await page.evaluate((n) => window.__fake.emit("task", { id: "w", title: "Sort the photos", status: "running", step: n, steps: 4, detail: "Moving photos" }), n)), await page.waitForTimeout(1900);
  });
  await page.waitForTimeout(5000);
  await share("a long step, nothing new", 8);
  console.log(`${name}: moving sky: ${await page.evaluate(() => !!window.__stage.sky)}`);
  await browser.close();
}
