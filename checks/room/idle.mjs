// A10: what the resting app costs, only inside the test room (room.ps1 -Release -App idle.mjs). The app, Hands and all their
// pages count. No voice model is in the room: the app speaks with Windows' own voice, if the room has one and speakers;
// each run says so, and where the main window is: hidden, shown behind another window, or in front. Each state is measured
// five times and takes about 9 minutes, so one room run holds two:  -Test '--exact alone_light,front_light'
import { execFileSync, spawn } from "node:child_process";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { PORT, app, check, fresh, runAll, sleep, until } from "./app.mjs";

const WATCH = 60; // seconds
const LIMIT = { core: 1, high: 2, mb: 1100 }; // percent of one core: the middle of the five and the highest; private megabytes
const MINUTES = [1, 2.5, 4, 5.5, 7]; // at rest, when each measure begins

/** Every process of the tree under `root`: processor seconds and private MB, by process id and start time. */
function tree(root) {
  const all = execFileSync("powershell", ["-NoProfile", "-Command", 'Get-CimInstance Win32_Process | ForEach-Object { "$($_.ProcessId),$($_.ParentProcessId),$($_.Name),$($_.PrivatePageCount),$($_.CreationDate.Ticks),$($_.KernelModeTime + $_.UserModeTime),$($_.CommandLine -replace \'\\s+\', \' \')" }'], { encoding: "utf8", maxBuffer: 2 ** 26 })
    .trim().split(/\r?\n/).map((l) => l.split(",")).map(([pid, ppid, name, priv, at, cpu, ...line]) => {
      const type = /--utility-sub-type=(\S+)/.exec(line)?.[1] ?? /--type=(\S+)/.exec(line)?.[1] ?? "";
      return { pid: +pid, ppid: +ppid, name: `${name} ${type}`.trim(), mb: +priv / 2 ** 20, at: +at, cpu: +cpu / 1e7 };
    });
  const out = all.filter((p) => p.pid === root);
  // A child started after its parent: Windows gives process ids out again.
  for (const p of out) for (const c of all) if (c.ppid === p.pid && c.at >= p.at && !out.includes(c)) out.push(c);
  return out;
}

const NAMES = `Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class T {
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(int a, bool b, int id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr h, out IntPtr s);
  [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr h, int what, out IntPtr at, int size, IntPtr z);
  public static string Name(int id) { IntPtr h = OpenThread(0x40, false, id), s; if (h == IntPtr.Zero) return ""; GetThreadDescription(h, out s); string n = Marshal.PtrToStringUni(s); CloseHandle(h); return n; }
  public static long At(int id) { IntPtr h = OpenThread(0x40, false, id), a; if (h == IntPtr.Zero) return 0; NtQueryInformationThread(h, 9, out a, IntPtr.Size, IntPtr.Zero); CloseHandle(h); return a.ToInt64(); }
}'; `;
/** Every thread of one process: its name, the file its code began in, processor seconds and how often it woke, by id. */
function threads(pid) {
  const text = execFileSync("powershell", ["-NoProfile", "-Command", `${NAMES} $p = Get-Process -Id ${pid}; $m = $p.Modules; $w = @{}; Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess=${pid}" | ForEach-Object { $w[[int]$_.IDThread] = $_.ContextSwitchesPersec }
    $p.Threads | ForEach-Object { $t = $_; $a = [T]::At($t.Id); $f = $m | Where-Object { $a -ge $_.BaseAddress.ToInt64() -and $a -lt $_.BaseAddress.ToInt64() + $_.ModuleMemorySize } | Select-Object -First 1; "$($t.Id),$($t.TotalProcessorTime.Ticks),$($w[$t.Id]),$($f.ModuleName)+$('{0:x}' -f ($a - $f.BaseAddress.ToInt64())),$([T]::Name($t.Id))" }; exit 0`], { encoding: "utf8" });
  return new Map(text.trim().split(/\r?\n/).map((l) => l.split(",")).map(([id, cpu, woke, at, name]) => [id, { cpu: +cpu / 1e7, woke: +woke, at, name }]));
}

/** Runs `js` in every page of the app: what it gave, by the page's file name. */
async function pages(js) {
  const all = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).filter((x) => x.type === "page" && x.url !== "about:blank");
  return Promise.all(all.map(async (x) => {
    const ws = new WebSocket(x.webSocketDebuggerUrl);
    await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = () => no(new Error("no debug connection")))));
    const said = new Promise((ok) => (ws.onmessage = (m) => ok(JSON.parse(m.data))));
    ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: js, returnByValue: true } }));
    const { result: r } = await said;
    ws.close();
    if (r.exceptionDetails) throw new Error(`${x.url}: ${r.exceptionDetails.text}`);
    return [new URL(x.url).pathname.slice(1) || "index.html", r.result.value];
  }));
}
/** From now on each page keeps the time of every frame its scripts draw. */
const COUNT = `(() => { if (!window.__drawn) { const real = window.requestAnimationFrame; window.requestAnimationFrame = (f) => real.call(window, (t) => (window.__drawn.push(performance.now()), f(t))); } window.__drawn = []; })()`;
/** What moved: frames, each movement as [start, length] in seconds (a pause of 0.3 s ends one), and CSS animations now. */
const MOVED = `(() => { const d = window.__drawn, m = []; let last = -1e9; for (const t of d) { if (t - last > 300) m.push([t, t]); m.at(-1)[1] = last = t; }
  return { frames: d.length, moves: m.map(([a, b]) => [((a - d[0]) / 1000).toFixed(1), ((b - a) / 1000).toFixed(1)]), css: document.getAnimations().filter((a) => a.playState === "running").map((a) => a.animationName ?? "transition") }; })()`;

/** Where the app's main window really is, as Windows says. */
const place = (pid) => execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class W {
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string Of(int pid) { string at = "hidden"; EnumWindows((h, l) => { int p; GetWindowThreadProcessId(h, out p); var s = new System.Text.StringBuilder(64); GetWindowText(h, s, 64);
    if (p == pid && s.ToString() == "Space Command" && IsWindowVisible(h) && !IsIconic(h)) at = h == GetForegroundWindow() ? "in front" : "shown"; return true; }, IntPtr.Zero); return at; }
}'; [W]::Of(${pid})`], { encoding: "utf8" }).trim();

async function measure(state, main, pid) {
  const at = place(pid);
  check(at === main, `${state}: the main window is ${at}, not ${main}, so this was not measured`);
  await pages(COUNT);
  const own = threads(pid);
  const before = new Map(tree(pid).map((p) => [`${p.pid}@${p.at}`, p.cpu])), t = Date.now();
  await sleep(WATCH * 1000);
  check(place(pid) === main, `${state}: the main window did not stay ${main}`);
  const moved = await pages(MOVED);
  const later = threads(pid), now = tree(pid), seconds = (Date.now() - t) / 1000;
  const rows = now.map((p) => ({ ...p, core: (100 * (p.cpu - (before.get(`${p.pid}@${p.at}`) ?? 0))) / seconds }));
  const sum = (k) => rows.reduce((s, p) => s + p[k], 0);
  console.log(`  ${state}: ${sum("core").toFixed(2)} % of a core, ${sum("mb").toFixed(0)} MB, ${rows.length} processes, ${rows.filter((p) => p.name.endsWith(" renderer")).length} of them pages`);
  for (const p of rows.sort((a, b) => b.core - a.core)) console.log(`    ${p.name} ${p.pid}: ${p.core.toFixed(2)} %, ${p.mb.toFixed(0)} MB`);
  for (const [page, m] of moved) console.log(`    ${page} drew ${m.frames} frames in ${m.moves.length} movements (at s, for s): ${m.moves.map((x) => x.join(" for ")).join(", ") || "none"}; CSS running: ${m.css.join(", ") || "none"}`);
  console.log("    threads of space-command.exe that did anything:");
  for (const [id, x] of [...later].map(([id, x]) => [id, { ...x, core: (100 * (x.cpu - (own.get(id)?.cpu ?? 0))) / seconds, woke: (x.woke - (own.get(id)?.woke ?? 0)) / seconds }]).sort((a, b) => b[1].core - a[1].core || b[1].woke - a[1].woke).filter(([, x]) => x.core || x.woke > 0.2))
    console.log(`      ${id} ${x.name || "no name"} (${x.at}): ${x.core.toFixed(2)} %, woke ${x.woke.toFixed(1)} times a second`);
  check(sum("mb") < LIMIT.mb, `${state}: ${sum("mb").toFixed(0)} MB, over ${LIMIT.mb}`);
  return sum("core");
}
const settings = (hide, theme) => ({ first_run: false, roles: {}, settings: { look: { theme }, overlay: { hide_when_idle: hide }, general: { start_with_windows: false, auto_update: false } } });
const overlay = (url) => url.includes("overlay.html");

/** Whether the voice is ready: it says one word, and its speakers have closed again long before the first measure. */
async function voice(a) {
  let why = "";
  const ready = await until("the voice", () => a.call("say", { text: "Ready." }).then(() => true, (e) => ((why = e.message), false)), 60000, 1000).catch(() => false);
  return ready ? "voice ready" : `NO VOICE (${why})`;
}

/** Five minutes at rest, each measured apart. Passed: the middle one and the highest are both within the limits.
 *  `main`: hidden, shown (behind another window) or in front. */
async function resting(state, hide, main, theme = "light") {
  state += `, ${theme} theme`;
  const a = await fresh({ settings: settings(hide, theme), args: ["--tray"], which: overlay });
  let other;
  try {
    const said = await voice(a);
    if (main !== "hidden") {
      await a.call("open_main", { page: "home" });
      await until("the main window", () => place(a.pid) !== "hidden");
    }
    if (main === "shown") {
      other = spawn(join(dirname(app), "testwin.exe"), ["In front", tmpdir(), "--front"], { stdio: "ignore" });
      await until("another window to be in front", () => place(a.pid) === "shown");
    }
    const start = Date.now();
    const over = [], cost = [];
    for (const m of MINUTES) {
      await sleep(start + m * 60000 - Date.now());
      await measure(`${state}, main window ${main}, ${said}, after ${m} min`, main, a.pid).then((c) => cost.push(c), (e) => over.push(e.message));
    }
    check(!over.length, over.join("; "));
    cost.sort((x, y) => x - y);
    const middle = cost[cost.length >> 1], high = cost.at(-1);
    console.log(`  RESULT ${state}, main window ${main}, ${said}: middle ${middle.toFixed(2)} %, highest ${high.toFixed(2)} % of a core; all: ${cost.map((c) => c.toFixed(2)).join(", ")}`);
    check(middle <= LIMIT.core, `the middle one, ${middle.toFixed(2)} %, is over ${LIMIT.core} %`);
    check(high <= LIMIT.high, `not settled: the middle one is fine, but one took ${high.toFixed(2)} %, over ${LIMIT.high} %`);
  } finally {
    other?.kill();
    await a.close();
  }
}

/** Peak private MB of all our programs, looked at about ten times a second, while `work` runs. */
async function peak(name, work) {
  const p = spawn("powershell", ["-NoProfile", "-Command", "$m = 0; [Console]::Out.WriteLine('ready'); while ($true) { $s = 0; $w = @(); foreach ($p in Get-Process space-command, sc-hands, msedgewebview2 -ErrorAction SilentlyContinue) { $s += $p.PrivateMemorySize64; $w += $p.Name + ' ' + [int]($p.PrivateMemorySize64 / 1MB) }; if ($s -gt $m) { $m = $s; [Console]::Out.WriteLine([string][int]($m / 1MB) + ' = ' + ($w -join ', ')) }; Start-Sleep -Milliseconds 60 }"], { stdio: ["ignore", "pipe", "inherit"] });
  let said = "";
  p.stdout.on("data", (d) => (said += d));
  try {
    await until("the memory watch", () => /ready\s+\d+/.test(said));
    await work();
    await sleep(300);
  } finally {
    p.kill();
  }
  const most = said.trim().split(/\r?\n/).at(-1);
  console.log(`  ${name}: at most ${most.replace(" =", " MB =")}`);
  return parseInt(most);
}
/** Our own voice, as setup brings it (room.ps1 -Models: talk.wav, and small and big with one hearing model and piper-kristin-medium each), the main window
 *  in front. Each folder has one ear only: the app takes the first it finds when the chosen one is not listed as downloaded. */
async function own_voice(folder, hear) {
  const M = "C:\\room\\models";
  process.env.SC_VOICE_FILE = join(M, "talk.wav");
  const s = settings(false, "light");
  const a = await fresh({ settings: { ...s, models_dir: join(M, folder), roles: { hear, speak: "piper-kristin-medium" } } });
  try {
    const all = [];
    all.push(await peak("both models loading, 15 s", async () => {
      check((await voice(a)) === "voice ready", "our own voice did not speak");
      await sleep(15000);
    }));
    all.push(await peak("talking to it, and its spoken answer", async () => {
      await a.call("talk", { down: true });
      await until("the words to be heard", async () => (await a.call("history", { query: "" })).length, 60000, 300);
      await sleep(12000);
    }));
    const heard = (await a.call("history", { query: "" }))[0].text;
    console.log(`  it heard: ${heard}`);
    all.push(await peak("a long answer read aloud", () => a.call("say", { text: "This is a longer answer, so the voice has something to do. It has three sentences. The last one is here." }).then(() => sleep(12000))));
    // While free talk is on the ear stays loaded, so an answer comes at once. It stops by itself after a silence.
    // The order it heard opened a browser over ours.
    await a.call("open_main", { page: "home" });
    await until("the main window in front", () => place(a.pid) === "in front");
    await sleep(20000);
    await measure("our own voice, free talk on, nobody speaks", "in front", a.pid);
    await sleep(130000); // free talk stops 120 s after the last word (talk.rs QUIET_STOP), a model leaves 30 s after its last use
    await measure("our own voice at rest, free talk stopped by itself", "in front", a.pid);
    const rest = await peak("at rest", () => sleep(3000));
    // With a held key only one model is meant to be loaded at a time.
    await a.call("set", { path: "voice.mode", value: "hold" });
    const before = (await a.call("history", { query: "" })).length;
    const held = await peak("the talk key held, and the spoken answer", async () => {
      await a.call("talk", { down: true });
      await sleep(2500);
      await a.call("talk", { down: false });
      await until("the words to be heard", async () => (await a.call("history", { query: "" })).length > before, 60000, 300);
      await sleep(12000);
    });
    // Every mark missed is named, not only the first.
    const missed = [];
    if (held >= LIMIT.mb) missed.push(`${held} MB with a held key, over ${LIMIT.mb}`);
    check(/^open youtube\W*$/i.test(heard), `it heard "${heard}", not "Open YouTube"`);
    if (Math.max(...all) >= LIMIT.mb) missed.push(`${Math.max(...all)} MB, over ${LIMIT.mb}`);
    if (rest >= 300) missed.push(`${rest} MB at rest, not under 300`);
    check(!missed.length, missed.join("; "));
  } finally {
    await a.close();
  }
}

await runAll({
  own_voice_moonshine: () => own_voice("small", "moonshine-base-v2"), // 8 GB or less
  own_voice_parakeet: () => own_voice("big", "parakeet-tdt-0.6b-v3-int8"), // over 8 GB
  main_window_hidden: () => resting("character hidden", true, "hidden"),
  main_window_shown: () => resting("character hidden", true, "shown"),
  main_window_in_front: () => resting("character hidden", true, "in front"),
  // As a new person has it: the character alone on the desktop, or the main window in front and the character away.
  alone_light: () => resting("character shown", false, "hidden", "light"),
  alone_dark: () => resting("character shown", false, "hidden", "dark"),
  front_light: () => resting("character away", false, "in front", "light"),
  front_dark: () => resting("character away", false, "in front", "dark"),
});
