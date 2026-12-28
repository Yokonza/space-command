// Starts the real app inside the test room (room.ps1 -App <script>) and presses in its own pages, for the scripts here.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

if (process.env.USERNAME !== "WDAGUtilityAccount") throw new Error("only inside the test room");
export const app = process.argv[2];
export const PORT = 9333;
// As the room's policy: WebView2 took no debug port from the environment in here.
execFileSync("reg", ["add", "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments", "/v", "space-command.exe", "/d", `--remote-debugging-port=${PORT}`, "/f"], { stdio: "ignore" });
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export async function until(what, ok, ms = 30000, every = 200) {
  let last;
  for (const end = Date.now() + ms; Date.now() < end; await sleep(every)) {
    try {
      const v = await ok();
      if (v) return v;
    } catch (e) {
      last = e.message;
    }
  }
  throw new Error(`waited ${ms / 1000} s for ${what}${last ? `: ${last}` : ""}`);
}
export function check(ok, what) {
  if (!ok) throw new Error(what);
}

/** The process of every page of ours, by number; only for the room, where they are ours alone. */
export const pageProcesses = () => execFileSync("powershell", ["-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -match 'sc-room-|sc-rows-' -and $_.CommandLine -match '--type=renderer' } | ForEach-Object { $_.ProcessId }; exit 0"], { encoding: "utf8" }).split(/\s+/).filter(Boolean);
/** Ends them, as Windows does when it is short of memory. */
export const endPages = () => {
  const all = pageProcesses();
  check(all.length > 0, "no page process of ours found");
  execFileSync("powershell", ["-NoProfile", "-Command", `Stop-Process -Force -Id ${all.join(",")}`]);
  return all.length;
};
export const OVERLAY = (url) => url.includes("overlay.html"), BAR = (url) => url.includes("bar.html");
/** A page that was not there before (`window.__old` is set on the one that ends) answers `js` with something true. */
export const pageAgain = (what, which, js, ms) => until(what, async () => {
  const p = await Promise.race([connect(which), sleep(3000)]);
  try {
    return p && (await Promise.race([p.read(`!window.__old && document.readyState === "complete" && (${js})`), sleep(3000)]));
  } finally {
    p?.leave();
  }
}, ms);

/** Our main window down to the taskbar. */
export const mainDown = () => execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n); [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);'; [void][W.U]::ShowWindow([W.U]::FindWindow([NullString]::Value, 'Space Command'), 6)`], { stdio: "inherit" });

const MAIN = (url) => !/bar\.html|overlay\.html|about:blank/.test(url);

/** The app with nothing of an earlier run (or with this settings file, or again in the folder `dir` of one; or another `exe`, in its own usual folders), and its page over WebView2's debug port. */
export async function fresh({ exe, settings, dir, args = [], which = MAIN } = {}) {
  dir ??= mkdtempSync(join(tmpdir(), "sc-room-"));
  if (settings) {
    mkdirSync(join(dir, "app"), { recursive: true });
    writeFileSync(join(dir, "app/settings.json"), JSON.stringify(settings));
  }
  const began = Date.now();
  const start = (args) => spawn(exe ?? app, args, {
    stdio: ["ignore", "inherit", "inherit"], // what it says stands in the log
    env: exe ? process.env : { ...process.env, SC_APP_DATA: join(dir, "app"), SC_HANDS_DATA: join(dir, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(dir, "web") },
  });
  const p = start(args);
  const close = async () => {
    p.kill();
    await until("the app to end", () => p.exitCode !== null || p.signalCode !== null);
    await until("its pages to end", () => fetch(`http://127.0.0.1:${PORT}/json`).then(() => false, () => true));
  };
  try {
    const a = await connect(which, () => check(p.exitCode === null, `the app ended with ${p.exitCode}`));
    console.log(`  the page was ready after ${Date.now() - began} ms`);
    a.call("routines").then(() => console.log(`  Hands was ready after ${Date.now() - began} ms`), () => {}); // it waits for Hands
    return { ...a, pid: p.pid, start, close };
  } catch (e) {
    console.log(execFileSync("powershell", ["-NoProfile", "-Command", "Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'space-command|webview|sc-hands' } | ForEach-Object { \"$($_.ProcessId) $($_.Name) $($_.CommandLine)\" }"], { encoding: "utf8" }));
    await close().catch(() => {});
    throw e;
  }
}

/** The page of the running app whose address `which` takes. `events`: what the page told on its own (after Runtime.enable). */
export async function connect(which = MAIN, alive = () => {}) {
  const page = await until("the app's page", async () => {
    alive();
    const all = await (await fetch(`http://127.0.0.1:${PORT}/json`)).json();
    return all.find((x) => x.type === "page" && which(x.url));
  }, 90000);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = () => no(new Error("no debug connection")))));
  let n = 0;
  const waiting = new Map(), events = [];
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data);
    if (d.method) events.push(d);
    waiting.get(d.id)?.(d);
    waiting.delete(d.id);
  };
  const send = (method, params) => new Promise((ok) => (waiting.set(++n, ok), ws.send(JSON.stringify({ id: n, method, params }))));
  // A page that sleeps never answers.
  const read = async (js) => (await Promise.race([send("Runtime.evaluate", { expression: js, returnByValue: true }), sleep(10000).then(() => { throw new Error("the page gave no answer in 10 s: it sleeps or hangs"); })])).result.result.value;
  const call = (cmd, args = {}) => send("Runtime.evaluate", { expression: `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true }).then(({ result: r }) => {
      if (r.exceptionDetails) throw new Error(`${cmd}: ${r.result.value ?? r.result.description}`);
      return r.result.value;
    });
  const button = (name) => read(`(() => { const b = [...document.querySelectorAll(".fr-try button")].find((b) => b.textContent.trim() === ${JSON.stringify(name)} && !b.disabled); if (!b) return null; const r = b.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  /** A press in the page only; the room's own mouse stays where it is. */
  const press = async (name) => {
    const [x, y] = await until(`the button ${name}`, () => button(name));
    for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, x, y, button: "left", clickCount: 1 });
  };
  const text = (sel) => read(`document.querySelector(${JSON.stringify(sel)})?.textContent.trim() ?? ""`);
  await until("the page to be ready", () => read("!!window.__TAURI_INTERNALS__ && document.readyState === 'complete'"));
  /** Off the page again: a debugger may keep it from sleeping. */
  const leave = () => ws.close();
  return { call, press, button, text, read, send, events, leave };
}

/** Runs them all, or those after --exact (a,b), and writes the results the way cargo writes them. */
export async function runAll(tests) {
  const some = (process.argv[process.argv.indexOf("--exact") + 1] ?? "").split(",").filter((name) => name in tests);
  const run = Object.entries(tests).filter(([name]) => !some.length || some.includes(name));
  const failed = [];
  for (const [name, test] of run) {
    try {
      await test();
      console.log(`test ${name} ... ok`);
    } catch (e) {
      failed.push(name);
      console.log(`test ${name} ... FAILED\n  ${e.message}`);
    }
  }
  if (failed.length) console.log(`\nfailures:\n${failed.map((f) => `    ${f}`).join("\n")}\n`);
  console.log(`test result: ${failed.length ? "FAILED" : "ok"}. ${run.length - failed.length} passed; ${failed.length} failed`);
  process.exit(failed.length ? 101 : 0);
}
