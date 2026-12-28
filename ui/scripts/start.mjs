// Start time and what happens when the graphics card drops the picture. Built pages, headless.
// Usage: node scripts/start.mjs <dist-folder> [more folders]   (add --lose to test a lost context)
import { chromium } from "playwright-core";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
const TYPE = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".webp": "image/webp", ".svg": "image/svg+xml", ".json": "application/json", ".wasm": "application/wasm" };
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
for (const dir of process.argv.slice(2).filter((a) => !a.startsWith("--"))) {
  const srv = createServer(async (q, r) => {
    const f = normalize(join(dir, decodeURIComponent(new URL(q.url, "http://x").pathname).replace(/\/$/, "/index.html")));
    await readFile(f).then((b) => r.writeHead(200, { "content-type": TYPE[extname(f)] ?? "application/octet-stream" }).end(b), () => r.writeHead(404).end());
  }).listen(0, "127.0.0.1");
  await new Promise((d) => srv.once("listening", d));
  const url = `http://127.0.0.1:${srv.address().port}/index.html`, paint = [], use = [], outside = new Set();
  for (let i = 0; i < 9; i++) {
    const p = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
    p.on("request", (r) => r.url().startsWith("http") && !r.url().startsWith(url.slice(0, -10)) && outside.add(r.url()));
    await p.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: {} })));
    const t = Date.now();
    await p.goto(url, { waitUntil: "commit" });
    if (i === 0) await p.locator(".fr, [aria-label=\"Set up Space Command\"]").count() && console.log("setup is open: not Home");
    await p.waitForFunction(() => { const e = document.querySelector("textarea"); return e && !e.disabled && e.getBoundingClientRect().width > 0; }, null, { polling: 5 });
    use.push(Date.now() - t);
    await p.waitForTimeout(300);
    paint.push(await p.evaluate(() => performance.getEntriesByName("first-contentful-paint")[0]?.startTime ?? NaN));
    await p.context().close();
  }
  const mid = (a) => Math.round(a.sort((x, y) => x - y)[a.length >> 1]);
  console.log(dir.slice(-24), "first words", mid(paint), "ms, box ready", mid(use), "ms (middle of 9); outside requests:", outside.size);
  if (process.argv.includes("--lose")) {
    const p = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
    await p.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: {} })));
    await p.goto(url);
    await p.waitForTimeout(2500);
    const on = () => p.evaluate(() => document.querySelector(".sky").classList.contains("on"));
    const before = await on();
    await p.evaluate(() => (window.L = document.querySelector(".sky").getContext("webgl2").getExtension("WEBGL_lose_context")).loseContext());
    await p.waitForTimeout(400);
    const gone = await on();
    await p.evaluate(() => window.L.restoreContext());
    await p.waitForTimeout(1200);
    console.log("graphics lost: moving sky", before, "-> still picture", !gone, "-> moving sky again", await on());
  }
  srv.close();
}
await browser.close();
