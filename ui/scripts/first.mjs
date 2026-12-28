// How soon the main window shows its first picture, and what a click made at that very moment does. The shipped files,
// with the stand-in for the app put back in, as a browser has no app. No window opens.
//   node scripts/first.mjs <ui folder> [<ui folder> ...] [--slow=6] [--runs=3]     several folders take turns
import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { build } from "vite";

const opt = (k, d) => +(process.argv.find((a) => a.startsWith(`--${k}=`))?.split("=")[1] ?? d);
const dirs = process.argv.slice(2).filter((a) => !a.startsWith("--")), slow = opt("slow", 6), runs = opt("runs", 3);
const TYPE = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".webp": "image/webp", ".png": "image/png", ".svg": "image/svg+xml" };
const keepFake = { name: "keep-fake", enforce: "pre", transform: (c, id) => (/shared\/api\.ts$/.test(id) ? c.replace("import.meta.env.PROD ? (null as never) : makeFake()", "makeFake()") : undefined) };

async function serve(dir) {
  const out = mkdtempSync(join(tmpdir(), "sc-first-"));
  await build({ root: resolve(dir), configFile: join(resolve(dir), "vite.config.ts"), logLevel: "error", plugins: [keepFake], build: { outDir: out, emptyOutDir: true } });
  const server = createServer((q, a) => { // as Tauri does: whole, and without a word about keeping it
    const f = join(out, new URL(q.url, "http://x").pathname.replace(/\/$/, "/index.html"));
    try { a.writeHead(200, { "content-type": TYPE[extname(f)] ?? "text/plain" }).end(readFileSync(f)); } catch { a.writeHead(404).end(); }
  });
  await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
  return { url: `http://127.0.0.1:${server.address().port}/`, end: () => (server.close(), rmSync(out, { recursive: true, force: true })) };
}
// Each picture: does the page have words? And the click on Connections in the first picture that has.
const LOOK = `localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false }));
  window.__l = { empty: 0 };
  const look = () => {
    const c = document.querySelector("main.content"), l = window.__l, now = performance.now(), words = !!c?.innerText.trim();
    if (words && !l.first) { l.first = now; if (!location.hash) document.getElementById("nav-connections").click(); }
    if (l.first && !l.there && !words) l.empty++;
    if (!l.there && document.querySelector("main.content .page")) l.there = now;
    requestAnimationFrame(look);
  }; requestAnimationFrame(look);`;

const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const sites = [];
try {
  for (const d of dirs) sites.push({ d, ...(await serve(d)), all: {} });
  for (let i = 0; i <= runs; i++)
    for (const s of sites)
      for (const hash of ["", "#connections/model"]) {
        const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 } }), p = await ctx.newPage(), cdp = await ctx.newCDPSession(p);
        await cdp.send("Performance.enable");
        await cdp.send("Emulation.setCPUThrottlingRate", { rate: slow });
        await p.addInitScript(LOOK);
        await p.goto(s.url + hash);
        await p.waitForFunction("window.__l?.there", null, { timeout: 20000 });
        const l = await p.evaluate("window.__l"), m = Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
        const row = { [`${hash || "Home"}: first words, ms`]: l.first, [`${hash || "Home, clicked at once"}: Connections there, ms`]: l.there, [`${hash || "Home"}: empty pictures after the first`]: l.empty, [`${hash || "Home"}: script in all, ms`]: m.ScriptDuration * 1000 };
        if (i) for (const [k, v] of Object.entries(row)) (s.all[k] ??= []).push(Math.round(v)); // the first round only warms up
        await ctx.close();
      }
  for (const s of sites) {
    console.log(s.d);
    for (const [k, v] of Object.entries(s.all)) console.log(`  ${k}: ${v.toSorted((a, b) => a - b)[v.length >> 1]}   (${v.join(", ")})`);
  }
} finally {
  sites.forEach((s) => s.end());
  await browser.close();
}
