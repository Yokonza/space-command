// Review 6, #11 and #23, on the release build in target/, with its own data folders and its own debug port.
//   node checks/idle_windows.mjs memory        the section 5 states: memory of the whole tree and the next request's latency
//   node checks/idle_windows.mjs cycles 100    start -> request -> Quit, checking for orphans and a stuck lock each time
//   node checks/idle_windows.mjs stops 100     start -> real AI request -> Stop while it runs -> next request -> Quit
// Acts on no window but ours: pages are driven over CDP, and the brain is in Ask mode (it reads no screen).
// Waits while any other Space Command runs, so it never hands a start to another copy (single instance).
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const EXE = join(ROOT, "target/x86_64-pc-windows-gnullvm/release/space-command.exe");
const PORT = 9393;
const [mode, count = "100"] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (...a) => console.log(...a);
const step = (...a) => process.env.SC_STEPS && console.log("  step:", ...a);

const ps = (cmd) => execFileSync("powershell", ["-NoProfile", "-Command", cmd], { encoding: "utf8" });
/** Every process: pid, parent, name, private MB, start time. */
const procs = () =>
  ps("Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId),$($_.ParentProcessId),$($_.Name),$($_.PrivatePageCount),$($_.CreationDate.Ticks)\" }")
    .trim().split(/\r?\n/).map((l) => l.split(",")).map(([pid, ppid, name, priv, at]) => ({ pid: +pid, ppid: +ppid, name, mb: +priv / 2 ** 20, at: +at }));
// A child started after its parent: an older process can name a parent id that Windows has given out again.
const tree = (root) => {
  const all = procs(), out = [], todo = all.filter((p) => p.pid === root);
  while (todo.length) {
    const p = todo.pop();
    for (const c of all) if (c.ppid === p.pid && c.at >= p.at && !out.includes(c)) (out.push(c), todo.push(c));
  }
  return [...all.filter((p) => p.pid === root), ...out];
};
const APP = /^(space-command|msedgewebview2|sc-hands)\.exe$/i;
const memory = (pid) => {
  const t = tree(pid), by = {};
  for (const p of t) by[p.name] = (by[p.name] ?? 0) + p.mb;
  const app = t.filter((p) => APP.test(p.name)).reduce((s, p) => s + p.mb, 0);
  const agent = t.filter((p) => !APP.test(p.name)).reduce((s, p) => s + p.mb, 0);
  return { app: Math.round(app), agent: Math.round(agent), n: t.length, by: Object.entries(by).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ") };
};

async function othersGone() {
  for (let i = 0; ; i++) {
    // The single-instance lock of a running copy (a copy hung while exiting holds none and is ignored).
    // And the acting lock, held by a live copy (another AI's `--run`): a start then would only say "busy".
    const free = ps(
      "$m=$null; $a=[System.Threading.Mutex]::TryOpenExisting('app.spacecommand-sim', [ref]$m); " +
        "$f=\"$env:TEMP\\SpaceCommand-acting.pid\"; $h=(Test-Path $f) -and (Get-Process -Id ([int](Get-Content $f)) -ErrorAction SilentlyContinue); " +
        "if (-not $a -and -not $h) { 'free' }",
    ).trim();
    if (free === "free") return;
    if (i % 15 === 0) log("waiting: another Space Command is running");
    await sleep(2000);
  }
}

function dataDir() {
  const d = mkdtempSync(join(tmpdir(), "sc-idle-"));
  mkdirSync(join(d, "app"));
  // Its own notes vault: "what do you remember?" must never read the owner's real notes (review 8, #19).
  mkdirSync(join(d, "vault"));
  writeFileSync(join(d, "app/settings.json"), JSON.stringify({
    first_run: false,
    roles: { brain: "claude-code:haiku" },
    settings: { control: { mode: "ask" }, voice: { speak_replies: false }, general: { start_with_windows: false }, memory: { vault: join(d, "vault") } },
  }));
  return d;
}

async function start(d) {
  await othersGone();
  const env = { ...process.env, SC_APP_DATA: join(d, "app"), SC_HANDS_DATA: join(d, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(d, "web"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` };
  const app = spawn(EXE, ["--tray"], { env, cwd: dirname(EXE), stdio: "ignore" });
  let exited = null;
  app.on("exit", (c) => (exited = c));
  process.on("exit", () => exited === null && app.kill());
  for (const end = Date.now() + 30000; Date.now() < end; await sleep(200)) {
    if (exited !== null) throw new Error(`app exited at start with ${exited} (lock held?)`);
    try {
      await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json();
      const b = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      return { app, b, exited: () => exited };
    } catch { /* not up yet */ }
  }
  app.kill();
  // Another AI's run took the acting lock between our check and our start: not a stuck lock, so try again.
  const holder = ps("$f=\"$env:TEMP\\SpaceCommand-acting.pid\"; if (Test-Path $f) { Get-Content $f }").trim();
  if (holder && +holder !== app.pid && procs().some((p) => p.pid === +holder)) throw new Error("lost the lock to another copy");
  throw new Error("debug port never came up");
}

const pages = (b) => b.contexts().flatMap((c) => c.pages());
// "main" is the page that is neither the bar nor the overlay.
const is = (x, part) => (part === "main" ? !/bar\.html|overlay\.html/.test(x.url()) : x.url().includes(part));
async function page(b, part, ms = 15000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
    const p = pages(b).find((x) => is(x, part) && !x.isClosed());
    if (p) return p;
  }
  return null;
}
const call = (p, cmd, args = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
// Replies heard in the overlay page.
const listen = (p) => p.evaluate(() => {
  window.__ev = [];
  window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: "reply", target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push(x.payload)) });
});
async function ask(p, text, ms = 120000) {
  await p.evaluate(() => (window.__ev = []));
  const t0 = Date.now();
  await call(p, "ask", { text }).catch((e) => e);
  for (; Date.now() - t0 < ms; await sleep(100)) {
    const r = (await p.evaluate(() => window.__ev)).find((x) => x.done);
    if (r) return { ms: Date.now() - t0, text: r.text };
  }
  return { ms: null, text: "(no reply)" };
}

/** Opens the bar as the bar key does; ms until its page is loaded, shown and its input focused. */
async function openBar(b, o) {
  const old = pages(b).find((x) => x.url().includes("bar.html") && !x.isClosed());
  // A kept page stays "visible" while hidden; it is ready when it gets focus again.
  if (old) await old.evaluate(() => { window.__vis = 0; const t = setInterval(() => document.hasFocus() && ((window.__vis = Date.now()), clearInterval(t)), 4); });
  const t0 = await o.evaluate(() => Date.now());
  await call(o, "open_bar");
  for (const end = Date.now() + 15000; Date.now() < end; await sleep(20)) {
    const p = pages(b).find((x) => x.url().includes("bar.html") && !x.isClosed());
    if (!p) continue;
    const at = await p.evaluate(() => {
      const nav = performance.getEntriesByType("navigation")[0];
      const ready = nav && nav.domContentLoadedEventEnd ? performance.timeOrigin + nav.domContentLoadedEventEnd : 0;
      if (window.__vis === 0) return 0; // kept page, not shown yet
      const shown = document.visibilityState === "visible" && document.activeElement?.tagName === "INPUT";
      return shown ? Math.max(ready, window.__vis || 0) : 0;
    }).catch(() => 0);
    if (at) return { ms: Math.round(at - t0), page: p, cold: !old };
  }
  return { ms: null };
}
const closeBar = (p) => p?.keyboard.press("Escape").catch(() => {});

async function quit(s) {
  const o = await page(s.b, "overlay.html", 3000);
  // A child is its PID and start time: Windows reuses PIDs, and another program on a reused one is not ours.
  const key = (p) => `${p.pid}@${p.at}`;
  const [me, ...kids] = tree(s.app.pid).map(key);
  const t0 = Date.now();
  await call(o, "quit").catch(() => {});
  await s.b.close().catch(() => {});
  for (; Date.now() - t0 < 6000; await sleep(100)) {
    const alive = new Set(procs().map(key));
    if (s.exited() !== null && !kids.some((k) => alive.has(k))) return { ms: Date.now() - t0, left: [] };
  }
  const alive = procs().filter((p) => kids.includes(key(p)) || key(p) === me);
  return { ms: null, left: alive.map((p) => `${p.name}:${p.pid}`) };
}

async function memoryRun() {
  const d = dataDir(), rows = [];
  const s = await start(d);
  const o = await page(s.b, "overlay.html");
  await listen(o);
  const at = (state, extra = "") => {
    const m = memory(s.app.pid);
    rows.push({ state, ...m, extra });
    log(`${state}: app ${m.app} MB, AI agent ${m.agent} MB ${extra}  (${m.by})`);
  };
  await sleep(15000);
  at("1. fresh, character shown (15 s)");
  await call(o, "open_main", { page: "settings" });
  const main = await page(s.b, "main");
  step("main", main?.url());
  await sleep(3000);
  await main.evaluate(() => window.__TAURI_INTERNALS__.invoke("plugin:window|close", { label: "main" }));
  await sleep(2000);
  at("2. settings opened and closed");
  const cold = await openBar(s.b, o);
  await sleep(1500);
  await closeBar(cold.page);
  await sleep(1000);
  const warm = await openBar(s.b, o);
  await closeBar(warm.page);
  await sleep(2000);
  at("3. bar opened and closed", `(bar ready: first ${cold.ms} ms, warm ${warm.ms} ms)`);
  const r1 = await ask(o, "Reply with exactly one word: ready");
  at("4. one Claude request done", `(reply ${r1.ms} ms: ${r1.text.slice(0, 30)})`);
  const t = Date.now();
  for (const sec of [30, 60, 300]) {
    await sleep(t + sec * 1000 - Date.now());
    at(`5. idle ${sec} s`);
  }
  const next = await openBar(s.b, o);
  const r2 = await ask(o, "Reply with exactly one word: ready");
  await closeBar(next.page);
  at("6. next request after 300 s", `(bar ready ${next.ms} ms ${next.cold ? "(made again)" : "(kept)"}, reply ${r2.ms} ms)`);
  const q = await quit(s);
  log(JSON.stringify({ rows, bar: { first: cold.ms, warm: warm.ms, after_rest: next.ms, remade: next.cold }, replies: [r1.ms, r2.ms], quit: q }));
  rmSync(d, { recursive: true, force: true });
}

async function cycles(n) {
  const d = dataDir(), bad = [];
  let real = 0;
  for (let i = 1; i <= n; i++) {
    try {
      const s = await start(d);
      step("started", s.app.pid);
      const o = await page(s.b, "overlay.html");
      step("overlay", !!o, pages(s.b).map((p) => p.url()));
      await listen(o);
      step("listening");
      // Most requests need no AI (instant memory reply); every 25th is a real Haiku request.
      const r = i % 25 === 0 ? (real++, await ask(o, "Reply with exactly one word: ok")) : await ask(o, "what do you remember?", 15000);
      step("reply", r.ms, r.text);
      if (r.ms === null) bad.push(`${i}: no reply`);
      const q = await quit(s);
      if (q.ms === null) bad.push(`${i}: left ${q.left.join(" ")}`);
      if (i % 10 === 0 || q.ms === null) log(`cycle ${i}: reply ${r.ms} ms, quit ${q.ms} ms ${q.left.join(" ")}`);
    } catch (e) {
      if (e.message.startsWith("lost the lock")) {
        log(`cycle ${i}: ${e.message}, trying again`);
        i--;
        continue;
      }
      bad.push(`${i}: ${e.message}`);
      log(`cycle ${i}: ${e.message}`);
    }
  }
  log(JSON.stringify({ cycles: n, real_ai_requests: real, failures: bad.length, bad }));
  rmSync(d, { recursive: true, force: true });
  process.exit(bad.length ? 1 : 0);
}

/** Review 7: each cycle stops a running Haiku request with Stop, checks it ends as stopped, that the next
 *  request still works, then Quits and checks every child is gone. */
async function stops(n) {
  const d = dataDir(), bad = [], stopMs = [];
  for (let i = 1; i <= n; i++) {
    try {
      const s = await start(d);
      const o = await page(s.b, "overlay.html");
      await listen(o);
      await o.evaluate(() => (window.__ev = []));
      call(o, "ask", { text: "Write every number from 1 to 400, separated by spaces." }).catch(() => {});
      // Stop once the answer is really streaming (numbers have arrived), not after a fixed wait (review 8).
      for (const end = Date.now() + 60000; Date.now() < end; await sleep(50)) {
        if ((await o.evaluate(() => window.__ev)).some((x) => x.done || /\d+ \d+ \d+/.test(x.text || ""))) break;
      }
      const early = (await o.evaluate(() => window.__ev)).find((x) => x.done);
      if (early) bad.push(`${i}: finished before Stop`);
      const t0 = Date.now();
      await call(o, "stop");
      let r = null;
      for (; !r && Date.now() - t0 < 3000; await sleep(20)) r = (await o.evaluate(() => window.__ev)).find((x) => x.done);
      const ms = r ? Date.now() - t0 : null;
      if (r && !early) stopMs.push(ms);
      if (!r) bad.push(`${i}: no end after Stop`);
      else if (!early && !/stop/i.test(r.text)) bad.push(`${i}: ended as "${r.text.slice(0, 40)}"`);
      const next = await ask(o, "what do you remember?", 15000);
      if (next.ms === null) bad.push(`${i}: no reply after Stop`);
      const q = await quit(s);
      if (q.ms === null) bad.push(`${i}: left ${q.left.join(" ")}`);
      if (i % 10 === 0 || !r || q.ms === null) log(`cycle ${i}: stop ${ms} ms, next ${next.ms} ms, quit ${q.ms} ms ${q.left.join(" ")}`);
    } catch (e) {
      if (e.message.startsWith("lost the lock")) {
        log(`cycle ${i}: ${e.message}, trying again`);
        i--;
        continue;
      }
      bad.push(`${i}: ${e.message}`);
      log(`cycle ${i}: ${e.message}`);
    }
  }
  const sorted = [...stopMs].sort((a, b) => a - b);
  log(JSON.stringify({ cycles: n, failures: bad.length, bad, stop_ms: { median: sorted[sorted.length >> 1], max: sorted.at(-1) } }));
  rmSync(d, { recursive: true, force: true });
  process.exit(bad.length ? 1 : 0);
}

/** The bar key's delay: kept bar against one made again after resting `REST` hidden. */
async function barRun(n) {
  const d = dataDir();
  const s = await start(d);
  const o = await page(s.b, "overlay.html");
  await sleep(8000);
  const kept = [], made = [];
  for (let i = 0; i < n; i++) {
    const c = await openBar(s.b, o);
    (c.cold ? made : kept).push(c.ms);
    await sleep(800);
    await closeBar(c.page);
    await sleep(1500);
    for (let j = 0; j < 3; j++) {
      const w = await openBar(s.b, o);
      kept.push(w.ms);
      await sleep(500);
      await closeBar(w.page);
      await sleep(1500);
    }
    if (i < n - 1) await sleep(64000);
  }
  const med = (a) => [...a].sort((x, y) => x - y)[a.length >> 1];
  log(JSON.stringify({ kept, made, kept_median: med(kept), made_median: med(made) }));
  await quit(s);
  rmSync(d, { recursive: true, force: true });
}

if (mode === "bar") await barRun(+count).catch((e) => (log(e), process.exit(1)));
else if (mode === "memory") await memoryRun().catch((e) => (log(e), process.exit(1)));
else if (mode === "cycles") await cycles(+count);
else if (mode === "stops") await stops(+count);
else log("node checks/idle_windows.mjs memory | cycles [n]");
