// What a person sees while the app works, in the real app: the aura, our pointer, the ship and its signs. Only inside the
// test room: room.ps1 -Release -App shows.mjs   (one case: -Test '--exact stop')
// Every order is a saved routine on Hands' own test window: no AI is in the room. So "thinking", "searching", "reading" and
// "waiting" are not seen here. Pass or fail is read from the overlay's page; the pictures are of the room's screen
// (C:\room\out\shows), with "show in recordings" on, as our windows are otherwise left out of every picture.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { PORT, app, check, connect, fresh, runAll, sleep, until } from "./app.mjs";

const PLACE = "C:\\room\\out\\shows";
let OUT = PLACE; // a failed test runs again: its pictures get a folder of their own
for (let n = 2; existsSync(OUT); n++) OUT = `${PLACE}-${n}`;
mkdirSync(OUT);

const testwin = join(dirname(app), "testwin.exe"), TITLE = "Shows form";
const BODY = 101, BOLD = 201; // its controls
const NEAR = 20; // pixels our pointer may be off the control
const SEEN = 600; // ms the aura must be clear to see, also for the shortest order
const LATE = 150; // ms after the order the aura's first picture may come: a quick order is over after 200 to 300
const SHORT = 10; // seconds until the overlay's page rests, for all rounds but the one with the real 3 minutes

// A remote session has Windows' animations off, so the page would keep still ("reduce motion").
execFileSync("powershell", ["-NoProfile", "-Command", "Add-Type -Name U -Namespace W -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SystemParametersInfo(uint a, uint b, System.IntPtr c, uint d);'; [void][W.U]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 3)"], { stdio: "ignore" });

// ---- the room's screen, mouse and keyboard: one helper that stays, as starting one takes longer than a short order ----
const EYE = String.raw`$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes, WindowsBase -TypeDefinition @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms; using System.Windows.Automation;
public static class Eye {
  public struct R { public int L, T, Rr, B; }
  public struct P { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("shell32.dll")] static extern int SHQueryUserNotificationState(out int s);
  [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(uint m, ref Bar b);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  // Every key as Windows gives it to a hook, so also one that a program sent: who "typed" when the work stopped.
  delegate IntPtr Hook(int c, IntPtr w, IntPtr l);
  public struct Key { public uint Vk, Scan, Flags, Time; public IntPtr Extra; }
  [DllImport("user32.dll")] static extern IntPtr SetWindowsHookEx(int id, Hook f, IntPtr m, uint t);
  [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr h, int c, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandle(string n);
  static readonly StringBuilder keys = new StringBuilder();
  static readonly Hook hook = (c, w, l) => {
    if (c >= 0) { var k = (Key)Marshal.PtrToStructure(l, typeof(Key)); lock (keys) keys.Append("key " + k.Vk + ((k.Flags & 128) != 0 ? " up" : " down") + ((k.Flags & 16) != 0 ? " sent by a program, mark " + k.Extra : " from the keyboard") + ", in front " + Named(GetForegroundWindow()) + "; "); }
    return CallNextHookEx(IntPtr.Zero, c, w, l);
  };
  public static void Listen() { var t = new Thread(() => { SetWindowsHookEx(13, hook, GetModuleHandle(null), 0); Application.Run(); }); t.IsBackground = true; t.Start(); }
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out int v, int n);
  struct Bar { public int Size; public IntPtr H; public uint Call, Edge; public R Box; public IntPtr L; }
  // How much light and dark alternates along the middle of the taskbar: its buttons are seen there.
  static int Spread(Bitmap b, Rectangle w) {
    int y = (w.Bottom + b.Height) / 2, n = 0; double sum = 0, two = 0; if (y >= b.Height) return 0;
    for (int x = 0; x < b.Width; x += 3) { double l = b.GetPixel(x, y).GetBrightness() * 255; sum += l; two += l * l; n++; }
    return (int)Math.Round(Math.Sqrt(two / n - sum / n * sum / n) * 10);
  }
  static string Named(IntPtr h) { var c = new StringBuilder(80); var s = new StringBuilder(80); GetClassName(h, c, 80); GetWindowText(h, s, 80); return c + "|" + s; }
  static string Box(R r) { return "[" + r.L + "," + r.T + "," + r.Rr + "," + r.B + "]"; }
  // The middle colour of 40 points along each side, 2 pixels in: of the screen, and of the part above the taskbar.
  static string Sides(Bitmap b, Rectangle a) {
    var all = new StringBuilder("[");
    for (int side = 0; side < 4; side++) {
      long r = 0, g = 0, l = 0;
      for (int i = 0; i < 40; i++) {
        int x = side == 0 ? a.Left + 2 : side == 2 ? a.Right - 3 : a.Left + (2 * i + 1) * a.Width / 80, y = side == 1 ? a.Top + 2 : side == 3 ? a.Bottom - 3 : a.Top + (2 * i + 1) * a.Height / 80;
        var c = b.GetPixel(x, y); r += c.R; g += c.G; l += c.B;
      }
      all.Append((side > 0 ? "," : "") + "[" + r / 40 + "," + g / 40 + "," + l / 40 + "]");
    }
    return all + "]";
  }
  public static string Do(string[] a) {
    var s = Screen.PrimaryScreen.Bounds; var w = Screen.PrimaryScreen.WorkingArea; R r;
    switch (a[0]) {
      case "screen": return "{\"screen\":[" + s.Width + "," + s.Height + "],\"work\":[" + w.Left + "," + w.Top + "," + w.Right + "," + w.Bottom + "]}";
      case "shot": using (var b = new Bitmap(s.Width, s.Height)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size); b.Save(a[1]); return "{\"bar\":" + Spread(b, w) + ",\"screen\":" + Sides(b, s) + ",\"work\":" + Sides(b, w) + "}"; }
      case "control": IntPtr h = GetDlgItem(FindWindow(null, a[1]), int.Parse(a[2])); return h != IntPtr.Zero && GetWindowRect(h, out r) ? Box(r) : "null";
      case "minimise": return ShowWindow(FindWindow(null, a[1]), 6) ? "true" : "false";
      case "front": return "\"" + Named(GetForegroundWindow()).Replace("\\", "").Replace("\"", "") + "\"";
      case "under": return "\"" + Named(GetAncestor(WindowFromPoint(new P { X = int.Parse(a[1]), Y = int.Parse(a[2]) }), 2)).Replace("\\", "").Replace("\"", "") + "\"";
      // The middle of a button of the taskbar, by its id or the start of its name.
      case "button":
        var names = new StringBuilder();
        foreach (AutomationElement e in AutomationElement.FromHandle(FindWindow("Shell_TrayWnd", null)).FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button))) {
          var c = e.Current; var q = c.BoundingRectangle;
          names.Append(c.AutomationId + "=" + c.Name + "; ");
          if ((c.AutomationId == a[1] || c.Name.StartsWith(a[1])) && !q.IsEmpty) return "[" + (int)(q.X + q.Width / 2) + "," + (int)(q.Y + q.Height / 2) + "]";
        }
        throw new Exception("no such button among " + names);
      case "window": IntPtr f = FindWindow(a[1] == "" ? null : a[1], a[2] == "" ? null : a[2]); int cloaked = 0; if (f != IntPtr.Zero) DwmGetWindowAttribute(f, 14, out cloaked, 4); return f != IntPtr.Zero && cloaked == 0 && IsWindowVisible(f) && !IsIconic(f) && GetWindowRect(f, out r) ? Box(r) : "null";
      case "notices": int n; SHQueryUserNotificationState(out n); return n.ToString();
      case "autohide": var bar = new Bar { H = FindWindow("Shell_TrayWnd", null), L = (IntPtr)(a[1] == "on" ? 1 : 0) }; bar.Size = Marshal.SizeOf(bar); SHAppBarMessage(10, ref bar); return "true";
      case "point": SetCursorPos(int.Parse(a[1]), int.Parse(a[2])); mouse_event(1, 1, 0, 0, IntPtr.Zero); mouse_event(1, -1, 0, 0, IntPtr.Zero); return "true";
      case "click": SetCursorPos(int.Parse(a[1]), int.Parse(a[2])); Thread.Sleep(150); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(50); mouse_event(4, 0, 0, 0, IntPtr.Zero); return "true";
      case "keys": lock (keys) { var all = keys.ToString(); keys.Clear(); return "\"" + all.Replace("\\", "").Replace("\"", "") + "\""; }
      case "close": return PostMessage(FindWindow(null, a[1]), 16, IntPtr.Zero, IntPtr.Zero) != IntPtr.Zero ? "true" : "false";
      case "abc": foreach (byte k in new byte[] { 65, 66, 67 }) { keybd_event(k, 0, 0, IntPtr.Zero); keybd_event(k, 0, 2, IntPtr.Zero); Thread.Sleep(15); } return "true";
      case "escape": keybd_event(0x1B, 1, 0, IntPtr.Zero); Thread.Sleep(30); keybd_event(0x1B, 1, 2, IntPtr.Zero); return "true";
    }
    throw new Exception("unknown: " + a[0]);
  }
}
'@
[void][Eye]::SetProcessDPIAware()
[Eye]::Listen()
[Console]::WriteLine('ready')
while ($null -ne ($line = [Console]::In.ReadLine())) { try { [Console]::WriteLine([Eye]::Do($line.Split([char]9))) } catch { [Console]::WriteLine('{"error":"' + ($_.Exception.Message -replace '["\\\r\n]', ' ') + '"}') } }
`;
const file = join(mkdtempSync(join(tmpdir(), "sc-shows-eye-")), "eye.ps1");
writeFileSync(file, EYE);
const helper = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", file], { stdio: ["pipe", "pipe", "inherit"] });
const answers = createInterface({ input: helper.stdout })[Symbol.asyncIterator]();
await answers.next(); // ready
let last = Promise.resolve();
/** One question at a time, in order. */
const eye = (...a) => (last = last.catch(() => {}).then(async () => {
  helper.stdin.write(`${a.join("\t")}\n`);
  const { value } = await answers.next();
  check(value !== undefined, "the room's helper ended");
  const r = JSON.parse(value);
  check(!r?.error, `${a[0]}: ${r?.error}`);
  return r;
}));
const { screen, work } = await eye("screen");
const shot = (name) => eye("shot", join(OUT, `${name}.png`));

// ---- the overlay's page, written down from its first moment on ----
/** Runs in the page: each frame it draws, and what a person sees in it. A hidden window draws none. */
const RECORD = String.raw`(() => {
  if (window.__rec || !location.href.includes("overlay.html")) return;
  const rows = [], $ = (s) => document.querySelector(s), clear = (e) => (e ? +getComputedStyle(e).opacity : 0);
  window.__rec = rows;
  window.__slept = [];
  for (const e of ["freeze", "resume"]) document.addEventListener(e, () => window.__slept.push([e, Date.now()]), true);
  const tick = () => {
    requestAnimationFrame(tick);
    const ov = window.__ov, hand = $(".hand");
    if (!ov || !hand) return;
    const m = new DOMMatrix(getComputedStyle(hand).transform), k = devicePixelRatio, v = ov.dir.rig.v.alpha;
    rows.push({
      t: Date.now(),
      aura: Math.max(ov.glow.canvas.style.display === "none" || !ov.glow.active ? 0 : Math.min(1, ov.glow.on), clear($(".glow-soft"))),
      lit: ov.glow.target > 0, hand: clear(hand), at: [(screenX + m.e) * k, (screenY + m.f) * k], kind: hand.dataset.kind,
      ripples: document.querySelectorAll(".ripple").length,
      ship: v, mood: ov.dir.mood, signs: v > 0.5 ? Object.entries(ov.dir.live.signs).filter(([, s]) => s.k > 0.9).map(([n]) => n) : [],
      line: clear($(".ctl-pill")), window: clear($(".win-line")), words: $(".cap.in .cap-text")?.textContent ?? "",
    });
    if (rows.length > 30000) rows.splice(0, 10000);
  };
  tick();
})();`;
/** The page never hears "activity": the framework finds its listeners in this object. */
const CUT = String.raw`(() => {
  if (!location.href.includes("overlay.html")) return;
  const all = Object.create(null);
  all.activity = new Proxy({}, { defineProperty: () => true });
  Object.defineProperty(window, "__internal_unstable_listeners_object_id__", { value: all });
})();`;

/** Holds each new page of the app until the recorder is in it, so nothing is missed. */
async function watch(cut, again = false) {
  const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json();
  const ws = new WebSocket(webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = () => no(new Error("no connection to the web engine")))));
  let n = 0;
  const waiting = new Map(), pages = new Set();
  const send = (method, params = {}, sessionId) => new Promise((ok, no) => (waiting.set(++n, [ok, no]), ws.send(JSON.stringify({ id: n, method, params, sessionId }))));
  const run = (s, expression) => send("Runtime.evaluate", { expression, returnByValue: true }, s).then((r) => {
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  });
  ws.onmessage = ({ data }) => {
    const d = JSON.parse(data);
    if (d.id) {
      const [ok, no] = waiting.get(d.id) ?? [];
      waiting.delete(d.id);
      return d.error ? no?.(new Error(d.error.message)) : ok?.(d.result);
    }
    const s = d.params?.sessionId;
    if (d.method === "Target.detachedFromTarget") pages.delete(s);
    if (d.method !== "Target.attachedToTarget") return;
    (async () => {
      if (d.params.targetInfo.type === "page") {
        await send("Page.enable", {}, s);
        await send("Page.addScriptToEvaluateOnNewDocument", { source: (cut ? CUT : "") + RECORD }, s);
        pages.add(s);
        if (cut && !again && d.params.targetInfo.url.includes("overlay.html")) return void (await send("Page.reload", {}, s)); // it stood before the cut
        run(s, RECORD).catch(() => {}); // one that stood already
      }
      await send("Runtime.runIfWaitingForDebugger", {}, s);
    })().catch((e) => console.log(`  a page was not watched: ${e.message}`));
  };
  await send("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });
  /** `js` in the overlay's page, or null while there is none. */
  const read = async (js) => {
    for (const s of [...pages]) if (await run(s, "!!window.__rec").catch(() => false)) return run(s, js);
    return null;
  };
  return {
    cut,
    read,
    /** What was drawn from `from` on. */
    rows: async (from) => JSON.parse((await read(`JSON.stringify(__rec.filter((r) => r.t >= ${from}))`)) ?? "[]"),
    /** When the page fell asleep and woke. */
    slept: async () => JSON.parse((await read("JSON.stringify(__slept)")) ?? "[]"),
    /** When the aura could first be seen after `from`, or 0. */
    first: async (from) => (await read(`__rec.find((r) => r.t >= ${from} && r.aura > 0.02)?.t ?? 0`)) || 0,
    close: () => ws.close(),
  };
}

// ---- orders ----
/** The routines: a short one with a new text each time, one for each kind of work, and one of many steps. */
function routines(dir) {
  const step = (kind, name, id, action, expect, texts) => ({ place: { Control: { kind, name, automation_id: "" } }, program: testwin.toLowerCase(), window_class: "SpaceCommandTest", automation_id: String(id), step: { action, expect }, texts });
  const write = (i) => step("Document", "Body", BODY, { SetText: "" }, { TextIs: "" }, [i, i]);
  const put = (name, values, fields, steps) => writeFileSync(join(dir, `hands/routines/${name}.json`), JSON.stringify({ name, values, fields, steps, window: [testwin.toLowerCase(), TITLE] }));
  mkdirSync(join(dir, "hands/routines"), { recursive: true });
  put("Short", [null], ["Text"], [write(0)]);
  put("Scroll", [], [], [step("Document", "Body", BODY, { Scroll: { down: true } }, "Nothing", [])]);
  put("Press", [], [], [step("Button", "Bold", BOLD, "Press", "Nothing", [])]);
  const lines = Array.from({ length: 12 }, (_, i) => `Line ${i + 1} of a long text`);
  put("Long", lines, lines.map((_, i) => `Line ${i + 1}`), lines.map((_, i) => write(i)));
}

/** The app with its main window put down, the test window, and the recorder; `slow`: ms the window takes for each question. */
async function room(test, { overlay = {}, slow = 0, cut = false, rest, takeover = true } = {}) {
  delete process.env.SC_REST_S; // `fresh` hands our environment on to the app
  if (rest) process.env.SC_REST_S = String(rest);
  const dir = mkdtempSync(join(tmpdir(), "sc-shows-"));
  routines(dir);
  const settings = { first_run: false, roles: {}, settings_rev: 6, settings: { control: { mode: "act", access: "full", takeover }, general: { auto_update: false, start_with_windows: false }, privacy: { show_in_capture: true }, voice: { speak_replies: false }, overlay } };
  const form = spawn(testwin, [TITLE, dir, "--front", ...(slow ? ["--slow-ms", String(slow)] : [])], { stdio: "ignore" });
  let a, seen, r;
  try {
    a = await fresh({ dir, settings });
    seen = await watch(cut);
    await until("the test window", () => eye("control", TITLE, BODY));
    await a.call("routines"); // Hands is there
    await eye("minimise", "Space Command");
    await sleep(1500);
    let n = 0;
    /** Gives an order; `took` its ms, or why it ended. */
    const order = (text = `run Short with Text: note ${++n}`) => {
      const t = Date.now();
      return { t, took: a.call("ask", { text }).then(() => Date.now() - t, (e) => e.message) };
    };
    r = { a, seen, order };
    await test(r);
  } finally {
    (r?.seen ?? seen)?.close();
    await a?.close();
    form.kill();
  }
}
const quiet = (seen) => until("the aura of before to go", async () => ((await seen.read("__rec.at(-1)?.aura ?? 0")) ?? 0) < 0.02, 20000);
const card = async (seen) => {
  const gl = await seen.read(`[false, true].map((fast) => { const g = document.createElement("canvas").getContext("webgl", { failIfMajorPerformanceCaveat: fast }), x = g?.getExtension("WEBGL_debug_renderer_info"); return (fast ? "without a slow one: " : "any: ") + (g ? g.getParameter(x ? x.UNMASKED_RENDERER_WEBGL : g.RENDERER) : "none"); }).join("; ")`);
  const cards = execFileSync("powershell", ["-NoProfile", "-Command", "(Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ', '"], { encoding: "utf8" }).trim();
  console.log(`  ${(await seen.read("__ov.glow.weak")) ? "this is the still aura in CSS, not the smoke" : "this is the smoke"}. WebGL, ${gl}. Windows' graphics cards: ${cards || "none"}`);
};

/** How the aura of one order was: its first picture, its best, and how long it was clear to see. */
function judge(rows, from) {
  const first = rows.find((r) => r.aura > 0.02);
  let ms = 0;
  rows.forEach((r, i) => { if (r.aura > 0.3 && i) ms += Math.min(500, r.t - rows[i - 1].t); });
  return { first: first ? first.t - from : null, best: Math.max(0, ...rows.map((r) => r.aura)), ms };
}
/** The work of the last order was done, not stopped; if not, what the person was told and which keys were seen since `keys` was asked last. */
async function finished(r, what) {
  const { outcome } = (await r.a.call("history", { query: "" }))[0];
  if (outcome === "Applied") return;
  const told = await r.a.read(`[...document.querySelectorAll(".toast span")].map((e) => e.textContent).join(" | ")`);
  check(false, `${what} ended the work: ${outcome}, "${told}"; keys: ${(await eye("keys")) || "none"}`);
}
const ended = (took) => check(typeof took === "number", `the order did not end well: ${took}`);

/** The first order after the overlay's page fell asleep. No debugger is attached meanwhile: it can keep a page awake. */
async function first_order(r, i, name, rest = SHORT) {
  const t0 = Date.now(), cut = r.seen.cut;
  r.seen.close();
  await sleep((rest + 10) * 1000);
  const { t, took } = r.order();
  await sleep(350);
  await shot(`${name}-${i}`);
  const ms = await took;
  await sleep(2500);
  r.seen = await watch(cut, true);
  const rows = await until("the overlay's page", async () => (await r.seen.read("true")) && r.seen.rows(t), 10000), j = judge(rows, t), slept = await r.seen.slept();
  const froze = slept.filter(([e, at]) => e === "freeze" && at > t0 && at < t).at(-1)?.[1], woke = slept.find(([e, at]) => e === "resume" && at >= t)?.[1];
  const after = (at) => (at ? Math.round(at - t) : "never");
  console.log(`  order ${i}: it took ${ms} ms, first picture of the aura ${j.first} ms after the order (${j.first < ms ? "still at work" : "the work was over"}), clear for ${j.ms} ms, strongest ${j.best.toFixed(2)}`);
  console.log(`    the page's own words, s after the rest began: ${slept.map(([e, at]) => `${e} ${((at - t0) / 1000).toFixed(1)}`).join(", ") || "none"}; ms after the order: it woke ${after(woke)}, first drawing ${after(rows[0]?.t)}, the aura was asked for ${after(rows.find((x) => x.lit)?.t)}`);
  ended(ms);
  check(woke, `order ${i}: the page did not wake for the order, so it had not slept and this proved nothing`); // only a sleeping page wakes; its "freeze" does not always come
  check(rest === SHORT || froze, "the page did not say when it fell asleep, so the real rest is not proven");
  check(rest === SHORT || froze - t0 > 120000, `the page slept after ${Math.round((froze - t0) / 1000)} s, not after the real rest`);
  check(j.best > 0.6 && j.ms >= SEEN, `order ${i}: the aura was not clear to see for ${SEEN} ms`);
  check(rows.some((x) => x.mood === "typing"), `order ${i}: the ship never showed that it types, only ${[...new Set(rows.map((x) => x.mood))].join(", ")}`);
  return j.first;
}
async function first_orders(from, to, rest) {
  await room(async (r) => {
    const all = [];
    ended(await r.order().took); // the page sleeps from the app's start on: only after work does its rest begin
    await quiet(r.seen);
    for (let i = from; i <= to; i++) {
      all.push(await first_order(r, i, "first_order_after_rest", rest));
      if (i === from) await card(r.seen);
    }
    console.log(`  first pictures: ${all.join(", ")} ms`);
    check(Math.max(...all) <= LATE, `after a rest the aura comes later than ${LATE} ms`);
  }, { overlay: { hide_when_idle: true }, rest: rest === SHORT ? SHORT : undefined });
}

/** One order of `text`; what was drawn while its kind showed. */
async function kind({ seen, order }, text, want, id) {
  await quiet(seen);
  await sleep(1200);
  const { t, took } = order(text);
  await until(`${want}: its sign on the ship`, () => seen.read(`__rec.some((r) => r.t >= ${t} && r.signs.includes("${want}"))`), 15000, 30).catch(async (e) => {
    const moods = [...new Set((await seen.rows(t)).map((r) => r.mood))].join(", ");
    throw new Error(`${e.message}; the ship showed ${moods}; the order: ${await Promise.race([took, sleep(100).then(() => "still running")])}`);
  });
  await shot(`every_kind-${want}`);
  const ms = await took;
  await sleep(1000);
  const rows = await seen.rows(t);
  ended(ms);
  check(judge(rows, t).best > 0.6, `${want}: no aura`);
  const other = rows.flatMap((r) => r.signs).find((s) => s !== want && s !== "opening" && s !== "waiting"); // it may open or wait for the window first
  check(!other, `${want}: the ship also showed ${other}, which was not done`);
  if (!id) return console.log(`  ${want}: the sign showed; it has no place, so no pointer`);
  const box = await eye("control", TITLE, id), at = rows.filter((r) => r.kind === want && r.hand > 0.5).at(-1)?.at;
  check(at, `${want}: our pointer was not there`);
  const off = Math.hypot(Math.max(box[0] - at[0], 0, at[0] - box[2]), Math.max(box[1] - at[1], 0, at[1] - box[3]));
  const ripples = Math.max(...rows.map((r) => r.ripples));
  console.log(`  ${want}: the sign showed, our pointer at ${at.map(Math.round)}, ${Math.round(off)} px off its control ${box}, ${ripples} ripples at once`);
  check(off <= NEAR, `${want}: our pointer is ${Math.round(off)} px off the control`);
  check(want !== "clicking" || ripples > 0, "clicking: no ripple");
}

/** The long order, `at` ms after its aura came: `act` is done, then its end is waited for. */
async function long({ seen, order }, name, act = async () => {}) {
  await quiet(seen);
  const { t, took } = order("run Long");
  const first = await until("the aura of the long order", () => seen.first(t), 15000, 20);
  await sleep(1200);
  const sides = await shot(name);
  const did = await act();
  return { t, first, sides, did, took };
}
const lasted = (ms, first, t) => check(ms > first - t + 2500, `the long order took only ${ms} ms, too short to judge`);
/** Nothing of ours is left to see, but the ship. */
const LEFT = "(r) => r.aura >= 0.05 || r.hand >= 0.05 || r.line >= 0.05 || r.window >= 0.05";

/** What a person does with the PC while the aura shows; it proves nothing when the aura was not there at that moment. */
async function during(r, name, act) {
  const { sides, did, took } = await long(r, name, async () => {
    const aura = (await r.seen.read("__rec.at(-1)?.aura ?? 0")) ?? 0;
    return { aura, got: await act() };
  });
  check(did.aura > 0.6, `the aura was only at ${did.aura.toFixed(2)} at that moment, so this proved nothing`);
  await took; // the person's own click ends the order, so how it ended does not count here
  return { sides, got: did.got };
}
const powershell = (code) => spawn("powershell", ["-NoProfile", "-STA", "-Command", code], { stdio: "ignore" });
const TOAST = "Windows.UI.Core.CoreWindow";
const inside = ([l, t, r, b]) => [Math.round((l + r) / 2), Math.round((t + b) / 2)];

const differ = (a, b) => a.map((c, i) => Math.round(Math.hypot(...c.map((v, k) => v - b[i][k]))));

await runAll({
  first_order_after_rest: () => first_orders(1, 9, SHORT),
  three_after_rest: () => first_orders(1, 3, SHORT), // the short look at where the time goes
  first_order_after_the_real_rest: () => first_orders(10, 10, 180), // the app's own time, nothing set

  // The proof of the check itself: when "activity" does not reach the page, the same test must fail, and for that reason.
  fails_without_activity: () => room(async (r) => {
    let why = "";
    await first_order(r, 0, "without_activity").catch((e) => (why = e.message));
    check(why.includes("never showed that it types") || why.includes("the aura"), `without "activity" the first test ${why ? `failed for another reason: ${why}` : "passed"}`);
    console.log(`  without "activity" it fails, as it must: ${why}`);
  }, { overlay: { hide_when_idle: true }, cut: true, rest: SHORT }),

  ten_in_a_row: () => room(async ({ seen, order }) => {
    await card(seen);
    const missed = [];
    for (let i = 1; i <= 10; i++) {
      const { t, took } = order();
      const ms = await took;
      ended(ms);
      if (i === 5) await shot("ten_in_a_row");
      await sleep(i % 2 ? 600 : 2500); // every other one comes right behind the one before
      const rows = await seen.rows(t), j = judge(rows, t);
      const lit = rows.find((r) => r.lit)?.t - t, over = rows[0]?.aura > 0.02; // the aura of the order before still fades: no start to measure
      console.log(`  order ${i}: ${ms} ms, the aura was asked for after ${lit} ms, ${over ? "the one before still showed" : `first picture after ${j.first} ms`}, strongest ${j.best.toFixed(2)}`);
      if (!rows.some((r) => r.t >= t + 500 && r.aura > 0.6)) missed.push(i); // by then the one before has faded
    }
    check(!missed.length, `no aura for order ${missed.join(", ")}`);
  }),

  every_kind: () => room(async (r) => {
    await kind(r, `run Short with Text: ${"a line of text. ".repeat(12)}`, "typing", BODY);
    await kind(r, "run Scroll", "scrolling", BODY);
    await kind(r, "run Press", "clicking", BOLD);
    await kind(r, "open file explorer", "opening");
    console.log("  not seen here, as they need an AI: thinking, searching, reading, waiting");
  }),

  main_window_in_front: () => room(async (r) => {
    // A routine brings its own window forward, so the person looks at ours again while it works.
    const { t, first, did, took } = await long(r, "main_window_before", async () => {
      await until("its first typing", async () => (await r.seen.read("__rec.at(-1)?.mood")) === "typing", 10000, 30); // from here on its window is in front already
      await eye("keys"); // those of before do not count
      r.a.start([]); // the app that runs opens its main window
      await until("the main window in front", async () => (await eye("front")).endsWith("|Space Command"));
      await sleep(800);
      await shot("main_window_in_front");
      return eye("front");
    });
    const ms = await took, rows = (await r.seen.rows(first)).filter((x) => x.t <= t + ms);
    ended(ms);
    await finished(r, "opening our window");
    lasted(ms, first, t);
    check(did.endsWith("|Space Command"), `in front was ${did}, not the main window`);
    const low = Math.min(...rows.filter((x) => x.t > first + 700).map((x) => x.aura));
    const gap = Math.max(...rows.map((x, i) => x.t - (rows[i - 1]?.t ?? first)), t + ms - rows.at(-1).t); // a hidden window draws nothing
    console.log(`  an order of ${ms} ms: the aura never under ${low.toFixed(2)}, longest time with no picture ${gap} ms`);
    check(low > 0.3 && gap < 500, "the aura went away before the order's end");
  }, { slow: 10 }),

  // The bar over another program: it has the keyboard at once, and opening it ends no work.
  bar_over_another_program: () => room(async (r) => {
    const began = Date.now(), lost = [];
    // At once the bar is still to be made; 10 s after the start it is, and sleeps.
    for (const wait of [0, 20000]) {
      await sleep(Math.max(0, wait - (Date.now() - began)));
      await eye("click", 400, 55); // the test window's title: that program is in front
      await r.a.call("open_bar");
      const t = Date.now();
      await until("the bar in front", async () => !(await eye("front")).endsWith("|" + TITLE), 10000, 10);
      const front = Date.now() - t;
      await eye("abc");
      const bar = await connect((url) => /bar\.html/.test(url)), typed = () => bar.read(`document.querySelector("#q").value`);
      await until("the letters", async () => (await typed()) === "abc", 3000, 50).catch(() => {});
      const got = await typed();
      console.log(`  opened ${wait ? "20 s after the start" : "at once"}: in front after ${front} ms, typed abc, it took "${got}"; in front is ${await eye("front")}`);
      if (got !== "abc") lost.push(wait ? "20 s after the start" : "at once");
      await bar.read(`(document.querySelector("#q").value = "", 1)`);
    }
    check(!lost.length, `letters typed into the bar were lost, opened ${lost.join(" and ")}`);
    await eye("click", 400, 55);
    const { took } = await long(r, "bar_over_another_program", async () => { await eye("keys"); await r.a.call("open_bar"); });
    ended(await took);
    await finished(r, "opening the bar");
  }, { slow: 10 }),

  // 28 Dec: what no one sees draws nothing. A page that still gets frames while its window is hidden or down runs its lamp
  // and its turning marks for nobody; the window alone does not tell it.
  unseen_pages: () => room(async (r) => {
    await r.a.call("open_bar");
    await until("the bar in front", async () => !(await eye("front")).endsWith("|" + TITLE), 10000, 10);
    const bar = await connect((url) => /bar\.html/.test(url)), bad = [];
    // Asked first: the page's own calls for a frame, without ours. Then: does it get frames at all, and which CSS runs on.
    const look = async (name, page) => {
      await page.read(`(window.__raf = requestAnimationFrame, window.__own = 0, window.requestAnimationFrame = (f) => (__own++, __raf(f)), 1)`);
      await sleep(2000);
      await page.read(`(window.requestAnimationFrame = __raf, window.__n = 0, window.__on = true, (function f() { __n++; if (__on) __raf(f); })(), 1)`);
      await sleep(1000);
      const [own, frames, runs, state] = JSON.parse(await page.read(`(window.__on = false, JSON.stringify([__own / 2, __n - 1, document.getAnimations().filter((a) => a.playState === "running" && a.effect.getComputedTiming().iterations === Infinity).map((a) => a.animationName), document.visibilityState]))`));
      console.log(`  ${name}: its own loops ask for ${own} frames a second, it would get ${frames}, CSS without end: ${runs.join(", ") || "none"}, the page says ${state}`);
      return { own, frames, runs };
    };
    const unseen = async (name, page) => { const { own, frames, runs } = await look(name, page); if (frames > 2 && (own > 2 || runs.length)) bad.push(name); };
    // `room` has put the main window down into the taskbar.
    await unseen("the main window, minimised, at rest", r.a);
    await sleep(70000); // longer than the minute after which a closed one ends
    await unseen("the main window, minimised for over a minute, at rest", r.a);
    await r.a.call("open_bar"); // a click elsewhere may have put it away
    const { took } = await long(r, "unseen_pages", async () => {
      check((await look("the bar, in front, an order runs", bar)).runs.length, "nothing turns in the bar during an order, so this proves nothing");
      await eye("click", 400, 55); // the test window: the bar goes; with "takeover" off the click ends no order
      await sleep(500);
      await unseen("the bar, hidden, an order runs", bar);
      await unseen("the main window, minimised for over a minute, an order runs", r.a);
      await eye("close", "Space Command");
      await sleep(500);
      await unseen("the main window, closed, an order runs", r.a);
      check((await bar.read(`document.querySelectorAll(".steps .run").length`)) > 0, "the order was over before the last count");
    });
    await took;
    check(!bad.length, `drawn for nobody: ${bad.join("; ")}`);
  }, { slow: 10, takeover: false }),

  order_from_the_main_window: () => room(async (r) => {
    const all = [];
    for (let i = 0; i < 5; i++) {
      await quiet(r.seen);
      r.a.start([]);
      await until("the main window in front", async () => (await eye("front")).endsWith("|Space Command"));
      await sleep(3000); // the overlay hides with it in front
      const { t, took } = r.order(), ms = await took;
      ended(ms);
      await sleep(1500);
      const j = judge(await r.seen.rows(t), t);
      check(j.best > 0.6, `order ${i + 1}: no aura`);
      all.push(j.first);
    }
    console.log(`  typed with our window in front, first pictures: ${all.join(", ")} ms after the order`);
    check(Math.max(...all) <= LATE, `the aura comes later than ${LATE} ms`);
  }),

  hidden_character: () => room(async (r) => {
    await r.a.call("hide_character", { on: true });
    await sleep(2000);
    const { t, first, took } = await long(r, "hidden_character");
    const ms = await took;
    await sleep(3000);
    const rows = await r.seen.rows(first);
    ended(ms);
    lasted(ms, first, t);
    const most = (k) => Math.max(...rows.map((x) => x[k])), words = rows.find((x) => x.words)?.words;
    console.log(`  aura ${most("aura").toFixed(2)}, pointer ${most("hand").toFixed(2)}, line ${most("line").toFixed(2)}, ship ${most("ship").toFixed(2)}, words: ${words ?? "none"}`);
    check(most("aura") > 0.6 && most("hand") > 0.6 && most("line") > 0.6, "the aura, our pointer or the line that says how to stop is missing");
    check(most("ship") < 0.02 && !words, "the ship or its words showed while hidden");
    check(!(await r.seen.read(`[__rec.at(-1)].some(${LEFT})`)), "something still shows after the order");
  }, { slow: 10 }),

  stop: () => room(async (r) => {
    const { took, did } = await long(r, "stop", async () => {
      const at = Date.now();
      await eye("escape");
      return at;
    });
    await sleep(2500);
    await shot("stop-after");
    const end = await r.seen.read(`__rec.filter((r) => r.t >= ${did}).findLast(${LEFT})?.t ?? ${did}`);
    const ms = await Promise.race([took, sleep(5000).then(() => "it still runs")]);
    console.log(`  all gone ${end - did} ms after Esc; the order: ${ms}`);
    check(ms !== "it still runs", "Esc did not stop the order");
    check(end - did <= 1000, `something still showed ${end - did} ms after Esc`);
  }, { slow: 10 }),

  edges: () => room(async (r) => {
    await card(r.seen);
    const rest = await shot("edges-rest");
    const [w, h] = await r.seen.read("[innerWidth * devicePixelRatio, innerHeight * devicePixelRatio]");
    const whole = h > work[3] - work[1] + 4 || (work[3] === screen[1] && h > screen[1] - 4);
    const bar = [Math.round(screen[0] / 4), Math.round((work[3] + screen[1]) / 2)]; // an empty place of the taskbar
    const { sides, did } = await long(r, "edges", () => eye("under", ...bar));
    const part = whole ? "screen" : "work", off = differ(sides[part], rest[part]);
    console.log(`  the overlay is ${Math.round(w)} x ${Math.round(h)} on a screen of ${screen.join(" x ")}; colour moved at left, top, right, bottom of the ${part === "work" ? "part above the taskbar" : "screen"}: ${off.join(", ")}`);
    check(Math.min(...off) > 15, "an edge has no aura");
    check(work[3] < screen[1], "the room has no taskbar at the bottom, so its clicks were not tested");
    check(whole, "the window over the whole monitor is not in this build: the aura ends above the taskbar");
    check(did.startsWith("Shell_TrayWnd|"), `a click on the taskbar would go to ${did}`);
    await eye("click", ...bar);
    await sleep(300);
    const front = await eye("front");
    check(front.startsWith("Shell_TrayWnd|"), `after a click on the taskbar ${front} is in front`);
  }, { slow: 10 }),

  // ---- what is the person's own still works under the aura; a second screen is not tested, the room has one ----
  taskbar_clicks: () => room(async (r) => {
    const rest = await shot("taskbar_clicks-rest");
    const click = async (button, name, ok) => {
      const at = await until(`${button} on the taskbar`, () => eye("button", button), 10000);
      const { sides } = await during(r, `taskbar_clicks-${name}`, () => eye("click", ...at));
      console.log(`  ${name}: the taskbar's buttons stand out by ${sides.bar / 10}, at rest ${rest.bar / 10}`);
      check(sides.bar > rest.bar / 2, "the taskbar can hardly be seen under the aura");
      await until(`the click on ${button} to do its work`, ok, 5000, 100).catch(async (e) => { throw new Error(`${e.message}; in front is ${await eye("front")}`); });
    };
    await eye("click", 400, 55); // the test window's title: it is in front, so its button puts it down
    await click("testwin", "program", async () => !(await eye("window", "", TITLE)));
    await eye("click", ...(await eye("button", "testwin")));
    await until("the test window again", () => eye("window", "", TITLE));
    await click("StartButton", "start", async () => (await eye("front")).startsWith(TOAST)); // Start is a window of that kind too
  }, { slow: 10 }),

  notification: () => room(async (r) => {
    await eye("click", 400, 55); // the test window in front: an open Start counts as an app that holds notifications back
    const state = await until("Windows to let notifications come, still without our aura", async () => ((await eye("notices")) === 5 ? 5 : 0), 15000);
    // It opens Windows' Settings when it is clicked, so an arrived click is seen.
    powershell(`$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; $null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]; $x = New-Object Windows.Data.Xml.Dom.XmlDocument; $x.LoadXml('<toast duration="long" activationType="protocol" launch="ms-settings:about"><visual><binding template="ToastGeneric"><text>Room check</text><text>Click me</text></binding></visual></toast>'); [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show((New-Object Windows.UI.Notifications.ToastNotification $x))`);
    await until("the notification, still without our aura (else the room shows none, which is no fault of ours)", () => eye("window", TOAST, "New notification"), 15000);
    const { got } = await during(r, "notification", async () => {
      const box = await eye("window", TOAST, "New notification"); // now: it slides in, so its place of before is not where it stands
      check(box, "the notification is gone before it could be clicked");
      const now = await eye("notices");
      await eye("click", ...inside(box));
      return { box, now };
    });
    console.log(`  notifications: state ${state} at rest, ${got.now} with the aura (5: they come); it stands at ${got.box}`);
    check(got.now === 5, `Windows holds notifications back while the aura shows (state ${got.now})`);
    await until("the click on the notification to open Settings", async () => /Settings/.test(await eye("front")), 15000);
    await eye("close", "Settings"); // the next case begins on a clean desktop
  }, { slow: 10 }),

  full_screen_program: () => room(async (r) => {
    const film = powershell("Add-Type -AssemblyName System.Windows.Forms; Add-Type -Name D -Namespace W -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();'; [void][W.D]::SetProcessDPIAware(); $f = New-Object Windows.Forms.Form -Property @{ Text = 'Full film'; FormBorderStyle = 'None'; StartPosition = 'Manual'; BackColor = 'DarkGreen'; Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds }; [void]$f.ShowDialog()");
    try {
      await until("the full-screen window", () => eye("window", "", "Full film"));
      await sleep(500);
      await eye("click", Math.round(screen[0] / 2), Math.round(screen[1] / 2));
      const place = [Math.round(screen[0] / 4), screen[1] - 12]; // where the taskbar would be
      const look = async () => [await eye("front"), await eye("under", ...place), String(await eye("window", "", "Full film"))];
      await sleep(1000);
      const before = await look();
      check(before[0].endsWith("|Full film") && before[1].endsWith("|Full film"), `the full-screen window did not stand before the order: ${before.join("; ")}`);
      const { got } = await during(r, "full_screen_program", look);
      await sleep(4000); // also when our window goes
      const after = await look();
      console.log(`  in front, at the taskbar's place, its size: ${got.join("; ")}; after the order: ${after.join("; ")}`);
      check(String(got) === String(before) && String(after) === String(before), "the full-screen window was disturbed");
    } finally {
      film.kill();
    }
  }, { slow: 10 }),

  hidden_taskbar: () => room(async (r) => {
    const top = async () => (await eye("window", "Shell_TrayWnd", ""))?.[1] ?? screen[1];
    const away = () => eye("point", Math.round(screen[0] / 2), Math.round(screen[1] / 2));
    const down = () => until("the taskbar to hide", async () => (await top()) > screen[1] - 10, 10000);
    const up = async () => {
      await eye("point", Math.round(screen[0] / 4), screen[1] - 1);
      const t = Date.now();
      return until("the taskbar to come up", async () => (await top()) < screen[1] - 25, 3000, 50).then(() => Date.now() - t, () => null);
    };
    await eye("autohide", "on");
    try {
      await away();
      await down();
      const alone = await up();
      check(alone !== null, "the room's taskbar does not come up without our aura either, so nothing was tested");
      await away();
      await down();
      const { got } = await during(r, "hidden_taskbar", up);
      await shot("hidden_taskbar-up");
      console.log(`  the hidden taskbar came up after ${alone} ms without the aura, ${got ?? "never"} ms with it`);
      check(got !== null, "the hidden taskbar does not come up under the aura");
    } finally {
      await eye("autohide", "off");
    }
  }, { slow: 10 }),
});
