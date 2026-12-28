// A weak PC, made by hand: every frame of the sky waits. Shows how the sky steps down, and that it never goes back up.
// Needs `npx vite` running. Usage: node scripts/weak.mjs [base-url]
import { chromium } from "playwright-core";
import { join } from "node:path";
const base = process.argv[2] ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
// [name, milliseconds a frame waits at the best quality, does a lower quality help?]
for (const [name, ms, helps] of [["this PC", 0, true], ["2x too slow, lower quality helps", 34, true], ["10x too slow", 90, true], ["hopeless", 60, false], ["a third of a second each", 330, false]]) {
  const p = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
  await p.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full" } })));
  await p.goto(base + "#home");
  await p.waitForFunction(() => window.__stage?.sky && document.querySelector(".sky.on"));
  const slow = () => p.evaluate(([ms, helps]) => {
    const s = window.__stage, sky = s.sky, real = sky.frame.bind(sky), t0 = performance.now();
    window.LOG = [[0, `sharpness ${sky.scale}, step ${sky.coarse}`]];
    const note = (x) => window.LOG.at(-1)[1] !== x && window.LOG.push([Math.round(performance.now() - t0), x]);
    sky.frame = (...a) => { real(...a); const cost = helps ? (ms * sky.scale ** 2) / 0.5625 / sky.coarse : ms, end = performance.now() + cost; while (performance.now() < end); };
    window.__fake.emit("task", { id: "w", title: "x", status: "running", step: 1, steps: 3, detail: "x" }); // keeps the sky moving
    (function look() { note(s.sky ? `sharpness ${s.sky.scale}, step ${s.sky.coarse}` : `still picture (shown: ${!document.querySelector(".sky.on")})`); setTimeout(look, 30); })();
  }, [ms, helps]);
  await slow();
  await p.waitForTimeout(9000);
  console.log(`${name}:`, (await p.evaluate(() => window.LOG)).map(([t, x]) => `${(t / 1000).toFixed(1)} s ${x}`).join(" -> "));
  // the next start begins where this one ended; a week later one step better gets its try
  const next = async () => { await p.reload(); await p.waitForTimeout(1200); return p.evaluate(() => `${window.__stage.sky ? `sharpness ${window.__stage.sky.scale}` : "still picture"}, kept ${localStorage.getItem("sc.sky")?.replace(/"at":\d+/, "at") ?? "nothing"}`); };
  console.log(`   next start: ${await next()}`);
  if (ms > 250) { // a stall: the next start tries again, and only the second one in a row is remembered
    await p.waitForFunction(() => document.querySelector(".sky.on"));
    await slow();
    await p.waitForTimeout(4000);
    console.log(`   the same again, start after it: ${await next()}`);
  }
  await p.evaluate(() => { const k = JSON.parse(localStorage.getItem("sc.sky")); if (k) localStorage.setItem("sc.sky", JSON.stringify({ ...k, at: k.at - 8 * 864e5 })); });
  console.log(`   after a week: ${await next()}`);
  await p.context().close();
}
await browser.close();
