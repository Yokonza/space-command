// Ten people's first half hour in the finished app, only inside the test room. It measures and takes pictures; a person judges.
//   room.ps1 -App people.mjs -Files "<setup.exe>|<app.json>|<testwin.exe>" -Models <folder> -Test "--exact kai,jonas"
// app.json: what each of them does and must see (D:\build\logs\people). The folder: qwen3.5-2b of our catalog and
// llama\b13595-cpu, so a real small AI thinks here on the processor, as on a weak PC. Steps with an AI come last, after one new
// start. Written to C:\room\out\people: <person>.json and a picture of each step.
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { check, connect, fresh, runAll, sleep, until } from "./app.mjs";
import { chat, escapeTwice } from "./chats.mjs";

const [, , setup, list, testwin, ...newer] = process.argv; // newer: programs that take the place of the setup's
const LOCAL = process.env.LOCALAPPDATA, HOME = join(LOCAL, "Space Command"), EXE = join(HOME, "space-command.exe"), DATA = join(LOCAL, "SpaceCommand");
const OUT = "C:/room/out/people", MODELS = "C:\\room\\models";
mkdirSync(OUT, { recursive: true });
const ps = (line, ms = 60000) => execFileSync("powershell", ["-NoProfile", "-Command", line], { encoding: "utf8", timeout: ms, maxBuffer: 2 ** 24 }).trim();
const KEYS = `Add-Type -Name K -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, int f, IntPtr e);';`;
// Node's own copy of a whole folder ended the script here.
const copy = (from, to) => { mkdirSync(to, { recursive: true }); for (const f of readdirSync(from)) copyFileSync(join(from, f), join(to, f)); };
/** Keys as from the keyboard: each [code, extended]. */
const press = (keys, times = 1) => ps(`${KEYS} foreach ($i in 1..${times}) { ${keys.map(([k, x]) => `[W.K]::keybd_event(${k}, 0, ${x ? 1 : 0}, [IntPtr]::Zero);`).join(" ")} Start-Sleep -Milliseconds 40; ${[...keys].reverse().map(([k, x]) => `[W.K]::keybd_event(${k}, 0, ${x ? 3 : 2}, [IntPtr]::Zero);`).join(" ")} Start-Sleep -Milliseconds 120 }`);
const screen = (file) => ps(`Add-Type -AssemblyName System.Drawing, System.Windows.Forms; $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = New-Object Drawing.Bitmap $s.Width, $s.Height; [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save('${join(OUT, file).replaceAll("/", "\\")}')`);
/** Memory in MB and processor seconds of all our processes, and how many they are. */
const weight = () => {
  const all = JSON.parse(ps(`$a = @(Get-CimInstance Win32_Process); $o = @($a | Where-Object { $_.Name -match '^(space-command|sc-hands|llama-server)' -or ($_.Name -like 'msedgewebview2*' -and $_.CommandLine -match 'SpaceCommand|space-command') }); ConvertTo-Json -Compress @($o | ForEach-Object { , @($_.Name, [math]::Round($_.PrivatePageCount / 1MB), (($_.KernelModeTime + $_.UserModeTime) / 1e7)) })`) || "[]");
  const rows = typeof all[0] === "string" ? [all] : all, sum = (i, some = () => true) => Math.round(rows.filter(some).reduce((n, r) => n + r[i], 0) * 10) / 10;
  return { processes: rows.length, mb: sum(1, (r) => !/llama/.test(r[0])), ai_mb: sum(1, (r) => /llama/.test(r[0])), cpu_s: sum(2) };
};
/** The windows a person sees, as Windows lists them. */
const windows = () => ps(`Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public class L { delegate bool F(IntPtr h, IntPtr l); [DllImport("user32.dll")] static extern bool EnumWindows(F f, IntPtr l); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h); [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
public static string All() { var o = new List<string>(); EnumWindows((h, l) => { var s = new StringBuilder(200); var c = new StringBuilder(200); GetWindowText(h, s, 200); GetClassName(h, c, 200); if (IsWindowVisible(h) && s.Length > 0 && s.ToString() != "Program Manager") o.Add((h == GetForegroundWindow() ? "FRONT " : "") + (IsIconic(h) ? "minimised " : "") + s + " [" + c + "]"); return true; }, IntPtr.Zero); return string.Join("\\n", o); } }
'@
[L]::All()`).split(/\r?\n/);

/** A plain text window of a made-up program; `text()` is what stands in it now. */
async function form(title, text = "", { full = false, marked = false } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "sc-form-")), at = join(dir, "text.txt"), script = join(dir, "form.ps1");
  writeFileSync(script, `﻿Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form; $f.Text = '${title}'; $f.Width = 700; $f.Height = 420; $f.StartPosition = 'WindowsDefaultLocation'
$t = New-Object Windows.Forms.TextBox; $t.Multiline = $true; $t.Dock = 'Fill'; $t.HideSelection = $false; $t.Font = New-Object Drawing.Font 'Segoe UI', 14; $t.Text = '${text.replaceAll("'", "''")}'
${full ? "$f.FormBorderStyle = 'None'; $f.WindowState = 'Maximized'; $f.TopMost = $false; $f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $t.BackColor = 'Navy'" : ""}
$f.Controls.Add($t); $save = { [IO.File]::WriteAllText('${at}', $t.Text) }; $t.Add_TextChanged($save)
$f.Add_Shown({ $f.Activate(); $t.Focus(); ${marked ? "$t.SelectAll()" : "$t.Select($t.TextLength, 0)"}; & $save })
[Windows.Forms.Application]::Run($f)`);
  const p = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", script], { stdio: "ignore" });
  await until(`the window ${title}`, () => existsSync(at));
  await sleep(500);
  return { text: () => readFileSync(at, "utf8"), close: () => p.kill() };
}

// ---- the app ----
const FAKE = join(tmpdir(), "sc-fake");
mkdirSync(FAKE, { recursive: true });
// A pretend Claude Code: it says which it is, and answers every question with "ready".
writeFileSync(join(FAKE, "claude.cmd"), `@echo off\r\nif "%1"=="--version" (echo 2.1.40 ^(Claude Code^)& exit /b 0)\r\necho {"type":"result","subtype":"success","is_error":false,"result":"ready","session_id":"1"}\r\n`);
execFileSync("reg", ["add", "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "/v", "pv", "/d", "150.0.0.0", "/f"], { stdio: "ignore" });

/** What a new user sees while the app starts: each change of our visible windows with its time, and a picture every 0.7 s. */
async function watchStart() {
  const at = join(OUT, `start-${Date.now()}`), log = `${at}.txt`;
  const p = spawn("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName System.Drawing, System.Windows.Forms; $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $was = ''; $n = 0; $t0 = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); [IO.File]::WriteAllText('${log}', "$t0 watching\n"); $next = 0
while ($true) { $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds(); $is = @(Get-Process space-command -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { $_.MainWindowTitle }) -join ', '; if ($is -ne $was) { [IO.File]::AppendAllText('${log}', "$now shows: $is\n"); $was = $is }
if ($now -ge $next -and $n -lt 14) { $b = New-Object Drawing.Bitmap $s.Width, $s.Height; [Drawing.Graphics]::FromImage($b).CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save("${at}-$n.png"); [IO.File]::AppendAllText('${log}', "$now picture $n\n"); $n++; $next = $now + 700 }; Start-Sleep -Milliseconds 50 }`.replaceAll("\\n", "`n")], { stdio: "ignore" });
  await until("the watcher of the start", () => existsSync(log), 20000);
  return async () => { await sleep(2500); p.kill(); return readFileSync(log, "utf8").trim().split("\n").map((l) => [Number(l.split(" ")[0]), l.slice(l.indexOf(" ") + 1)]); };
}

async function app({ first = false, dark = false, env = {}, keep = false } = {}) {
  if (!keep) for (let i = 0; existsSync(DATA) && i < 20; i++) try { rmSync(DATA, { recursive: true, force: true }); } catch { await sleep(500); }
  mkdirSync(DATA, { recursive: true });
  // Without show_in_capture no picture of the screen shows our windows; the rest of a first run is as on a clean PC.
  if (first) writeFileSync(join(DATA, "settings.json"), JSON.stringify({ first_run: true, settings: { privacy: { show_in_capture: true } } }));
  else if (!keep)
    writeFileSync(join(DATA, "settings.json"), JSON.stringify({ first_run: false, settings_rev: 6, roles: {}, settings: { look: { theme: dark ? "dark" : "light" }, general: { auto_update: false, start_with_windows: false }, privacy: { show_in_capture: true } } }));
  if (existsSync(join(MODELS, "llama"))) copy(join(MODELS, "llama/b13595-cpu"), join(DATA, "llama.cpp/b13595-cpu"));
  // Without Microsoft's C++ runtime, as on this new Windows, it does not start: lent here, so that the AI's steps can be seen at all.
  if (existsSync(join(MODELS, "crt"))) copy(join(MODELS, "crt"), join(DATA, "llama.cpp/b13595-cpu"));
  const eye = first && (await watchStart());
  // Windows calls it Path: a copy of the whole would not find PATH again.
  const old = Object.fromEntries(Object.keys(env).map((k) => [k, process.env[k]])), t = Date.now();
  Object.assign(process.env, env);
  const a = await fresh({ exe: EXE }).finally(() => { for (const k in env) old[k] === undefined ? delete process.env[k] : (process.env[k] = old[k]); });
  a.ready = Date.now() - t;
  if (eye) a.shown = (await eye()).map(([at, what]) => [at - t, what]);
  await a.read(`window.__ev = []; for (const e of ["reply", "toast", "asking", "task"]) window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([Date.now(), e, x.payload])) }); 1`);
  return a;
}
const seen = (p) => p.read("document.body.innerText");
/** Presses what a person sees with this name on it; waits for it. */
async function click(p, name) {
  const at = await until(`the button ${name}`, () => p.read(`(() => { const r = ${name instanceof RegExp ? name : `{ test: (s) => s === ${JSON.stringify(name)} }`};
    const e = [...document.querySelectorAll("button, a, label, summary, [role=button], [role=option], [role=menuitem], [role=radio], [role=switch], [role=tab], [role=combobox]")].reverse().find((e) => e.checkVisibility() && !e.closest("[inert]") && (r.test(e.getAttribute("aria-label") ?? "") || r.test(e.innerText?.trim() ?? "") || r.test(e.innerText?.trim().split("\\n")[0] ?? "")));
    if (!e) return null; e.scrollIntoView({ block: "center" }); const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`), 10000);
  await sleep(250);
  for (const type of ["mousePressed", "mouseReleased"]) await p.send("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
  await sleep(700);
}
async function view(p, w, h, k) {
  await p.send("Emulation.setDeviceMetricsOverride", { width: Math.round(w / k), height: Math.round(h / k), deviceScaleFactor: k, mobile: false });
  await sleep(500);
}
async function page(p, file) {
  const { result } = await p.send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(OUT, file), Buffer.from(result.data, "base64"));
}
const bar = () => connect((url) => url.includes("bar.html"));

/** One order as a person gives it: our bar, the words, Enter. What was said, when the first sign came, when it was over. */
async function order(a, text, limit = 60000) {
  await a.call("open_bar");
  const b = await bar();
  try {
    await until("the bar to have the keyboard", () => b.read("document.hasFocus() && document.activeElement?.id === 'q'"), 10000, 20);
    await b.read(`window.__first = 0; window.__o?.disconnect(); window.__o = new MutationObserver(() => (window.__first ||= Date.now())); for (const s of [".steps", ".note", ".answer", ".cards", ".queue"]) __o.observe(document.querySelector(s), { childList: true, subtree: true, characterData: true, attributes: true }); document.querySelector('#q').value = ""; 1`);
    if (text) await b.send("Input.insertText", { text });
    await sleep(300);
    const t = Date.now();
    for (const type of ["keyDown", "keyUp"]) await b.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, ...(type === "keyDown" ? { text: "\r" } : {}) });
    const news = async () => (await a.read("window.__ev")).filter(([at]) => at >= t);
    const past = async () => (await a.call("history", { query: "" })).find((h) => h.text === text && Date.parse(h.when) >= Math.floor(t / 1000) * 1000);
    let end = 0, was = "", quiet = Date.now(), asked = "";
    // Over: it stands in the history, or it was answered or shown and nothing new came for 3 s.
    for (;;) {
      await sleep(50);
      const ev = await news(), now = JSON.stringify(ev.map((e) => e[2])), q = ev.findLast(([, e]) => e === "asking")?.[2];
      // A slow AI is silent for long; then its task still runs, or its words are not at their end.
      const works = ["task", "reply"].some((n) => { const x = ev.findLast(([, e]) => e === n)?.[2]; return n === "task" ? /running|waiting|working|planning/.test(x?.status ?? "") : x?.done === false; });
      if (now !== was) (was = now), (quiet = Date.now());
      if (text && (await past())) { end = Date.now(); break; }
      if (q) { asked = `${q.title ?? ""} ${q.text ?? q.detail ?? ""}`; end = Date.now(); break; }
      if (!works && (ev.length || !text) && Date.now() - quiet > 3000) { end = quiet; break; }
      if (Date.now() - t > limit) break;
    }
    await sleep(700);
    const ev = await news(), shown = await b.read(`[...document.querySelectorAll(".note, .answer, .cards")].filter((e) => e.checkVisibility()).map((e) => e.innerText.trim()).filter(Boolean).join(" | ")`).catch(() => "");
    const first = Math.min(...[await b.read("window.__first").catch(() => 0), ev[0]?.[0]].filter((x) => x >= t));
    const reply = ev.findLast(([, e]) => e === "reply")?.[2].text ?? "", toasts = ev.filter(([, e]) => e === "toast").map(([, , x]) => x.text);
    if (asked) await a.call("stop").catch(() => {});
    return { said: [...new Set([reply, shown, ...toasts, asked && `ASKS: ${asked}`].filter(Boolean))].join(" | "), first_ms: Number.isFinite(first) ? first - t : null, end_ms: end ? end - t : null, outcome: (await past())?.outcome };
  } finally {
    b.leave();
  }
}
const set = async (a, ...words) => { for (const w of words) await order(a, w); };

/** 20 slow steps on Hands' own test window, saved as a routine. */
async function slow() {
  const dir = mkdtempSync(join(tmpdir(), "sc-slow-")), exe = testwin.toLowerCase(), lines = Array.from({ length: 20 }, (_, i) => `Line ${i + 1}`);
  const step = (i) => ({ place: { Control: { kind: "Document", name: "Body", automation_id: "" } }, program: exe, window_class: "SpaceCommandTest", automation_id: "101", step: { action: { SetText: "" }, expect: { TextIs: "" } }, texts: [i, i] });
  mkdirSync(join(DATA, "routines"), { recursive: true });
  writeFileSync(join(DATA, "routines/Slow.json"), JSON.stringify({ name: "Slow", values: lines, fields: lines, steps: lines.map((_, i) => step(i)), window: [exe, "Slow form"] }));
  const p = spawn(testwin, ["Slow form", dir, "--front", "--slow-ms", "200"], { stdio: "ignore" });
  await sleep(1500);
  return p;
}

// ---- what each step needs first, and what it does when it is no plain order ----
const DISCORD = "https://discord.com/channels/@me/1?named&people=Max,Mitu,Mithun";
const discord = async (w, who) => w.put(await chat("chat-d.html", who, DISCORD));
const eight = async (w) => { for (const n of ["Budget", "Letter", "Shopping", "Holiday", "Recipe", "Notes", "Poem"]) w.put(await form(n, n)); await discord(w); };
/** The setup's page for the AI; presses the button in the row of this program. */
const aiPage = async (w, name) => { await click(w.a, "Continue"); await click(w.a, "Continue"); await sleep(1500); await page(w.a, `${name.split(" ")[0]}-before.png`);
  const did = await w.a.read(`(() => { const e = [...document.querySelectorAll('[role=group][aria-label="${name}"] button')].find((b) => b.checkVisibility() && /^(Set up|Install|Use)/.test(b.innerText.trim())); e?.click(); return e?.innerText ?? null; })()`);
  w.keep.pressed = did; await sleep(8000); return seen(w.a); };
const language = async (w, name) => { if (await w.a.read("[...document.querySelectorAll('button')].some((b) => b.innerText.trim() === 'Set up later' && b.checkVisibility())")) await click(w.a, "Set up later"); await click(w.a, "Settings"); await click(w.a, /^Look/); await click(w.a, /^As Windows/); await click(w.a, name); await sleep(1500); return seen(w.a); };
const tabs = async (p, n) => {
  const names = [];
  for (let i = 0; i < n; i++) {
    for (const type of ["keyDown", "keyUp"]) await p.send("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    names.push(await p.read(`(() => { const e = document.activeElement; return e === document.body ? "(nothing)" : (e.getAttribute("aria-label") || e.innerText?.trim().split("\\n")[0] || e.labels?.[0]?.innerText || e.placeholder || "NO NAME <" + e.tagName + ">") + " [" + (e.getAttribute("role") ?? e.tagName.toLowerCase()) + "]"; })()`));
  }
  return names;
};
const BEFORE = {
  "kai 2": async (w) => { await discord(w); ps(`Add-Type -Name S -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);'; Get-Process msedge | Where-Object { $_.MainWindowTitle -like 'Discord*' } | ForEach-Object { [void][W.S]::ShowWindow($_.MainWindowHandle, 6) }`); },
  "kai 4": (w) => set(w.a, "volume 60"), "jonas 4": (w) => set(w.a, "volume 40"), "margaret 3": (w) => set(w.a, "volume 30"), "rafsan 3": (w) => set(w.a, "volume 60"),
  "kai 6": (w) => discord(w, "Ben"), "kai 10": (w) => discord(w),
  "meera 3": async (w) => { w.put(await chat("chat-i.html")); await set(w.a, "open file explorer"); await sleep(1500); },
  "meera 8": (w) => set(w.a, "volume 50", "volume 20"), "margaret 8": (w) => set(w.a, "volume 30", "volume 60"), "amara 9": (w) => set(w.a, "volume 35"),
  "sam 3": async (w) => { w.notes = w.put(await form("Notes", "Do not touch this.")); }, "rafsan 10": async (w) => { w.notes = w.put(await form("Notes", "Do not touch this.")); }, "vic 2": async (w) => { w.notes = w.put(await form("Notes", "Do not touch this.")); },
  "rafsan 9": (w) => discord(w, "Mithun"), "zoe 2": async (w) => w.put(await form("Holiday film", "Look at this window.")), "zoe 4": eight, "zoe 5": eight,
  "zoe 10": async (w) => { w.notes = w.put(await form("Letter", "I am writing to you because I wanted to let you know that we will not be able to come. We are very sorry about that, really very sorry. Maybe we can find another day which suits everybody.", { marked: true })); },
  "henrik 4": async (w) => w.put(await form("Bank", "Balance 4812")),
  "henrik 9": async (w) => { await w.a.call("memory_save", { note: "My dog is called Bo" }); await w.a.call("memory_save", { note: "The shop closes at five" }); },
  "amara 2": async (w) => w.put(await form("Notes", "Hello")), "vic 9": () => {},
};
const DO = {
  "kai 1": (w) => seen(w.a),
  "kai 5": async (w) => { w.put(await form("The game", "", { full: true })); await sleep(60000); w.keep.windows = windows(); w.keep.asked_there = await order(w.a, "volume 40"); screen("kai-5-order.png"); await sleep(15000); w.keep.windows_after = windows(); return w.keep.windows.filter((x) => /Space Command (bar|overlay)/.test(x)).join(" | "); },
  "kai 11": async (w) => { press([[0xa3, true]], 2); await sleep(5000); w.gone = true; return `processes left: ${weight().processes}`; },
  "jonas 1": async (w) => { await click(w.a, "Continue"); await click(w.a, "Continue"); await sleep(1500); return seen(w.a); },
  "jonas 2": (w) => language(w, "Deutsch"), "rafsan 1": (w) => language(w, "বাংলা"),
  "jonas 9": (w) => rest(w, 180), "sam 10": async (w) => { await w.a.read("window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' }).catch(() => {}), 1"); w.closed = true; return rest(w, 60); },
  "jonas 11": async (w) => { await click(w.a, /^(Close to tray|Schlie.*)$/); w.closed = true; await sleep(1500); w.keep.windows = windows(); return (await w.a.read("window.__ev")).filter((e) => e[1] === "toast").slice(-2).map((e) => e[2].text).join(" | "); },
  "meera 1": (w) => aiPage(w, "Codex"), "sam 1": (w) => aiPage(w, "Claude Code"),
  "meera 11": async (w) => { await click(w.a, "History"); await sleep(800); await w.a.read(`(() => { const e = [...document.querySelectorAll("main button")].find((b) => /undo|volume|explorer|remind/i.test(b.innerText)); e?.scrollIntoView(); e?.click(); return 1; })()`); await sleep(1000); return seen(w.a); },
  "henrik 8": async (w) => { await click(w.a, "History"); await sleep(800); await w.a.read(`(() => { [...document.querySelectorAll("main button")].find((b) => /send|bank|touch/i.test(b.innerText))?.click(); return 1; })()`); await sleep(1000); return seen(w.a); },
  "henrik 2": async (w) => { await click(w.a, "Settings"); await click(w.a, "Privacy"); await click(w.a, /Only this PC/i); const s = await seen(w.a); await page(w.a, "henrik-2-on.png"); await click(w.a, /Only this PC/i); return s; },
  "margaret 1": async (w) => { await view(w.a, 1366, 768, 1.5); return seen(w.a); },
  "sam 9": async (w) => { const f = await slow(); w.put({ close: () => f.kill() }); return stopped(w); }, "amara 10": async (w) => { const f = await slow(); w.put({ close: () => f.kill() }); return stopped(w); },
  "amara 1": async (w) => { const all = []; for (let i = 0; i < 5; i++) { all.push(...(await tabs(w.a, 18)).map((n) => `${i + 1}: ${n}`)); await page(w.a, `amara-1-step${i + 1}.png`); if (i < 4) await click(w.a, i > 1 ? "Skip" : "Continue"); } w.keep.names = all; return all.join("\n"); },
  "amara 2": async () => { press([[0x12], [0x10], [0x20]]); await sleep(1200); const b = await bar(), on = await b.read("document.hasFocus() && document.activeElement?.getAttribute('aria-label')"); b.leave(); return on ? `the cursor is in: ${on}` : ""; },
  "amara 11": async (w) => { await click(w.a, "Settings"); for (const type of ["keyDown", "keyUp"]) await w.a.send("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); await sleep(800); return (await tabs(w.a, 3)).join(" | "); },
  "vic 11": async (w) => {
    const f = await slow();
    w.put({ close: () => f.kill() });
    w.a.call("ask", { text: "run Slow" }).catch(() => {});
    await sleep(2500);
    await w.a.close(); // ended hard
    await sleep(1500);
    w.a = await app({ keep: true });
    await sleep(3000);
    w.keep.history = (await w.a.call("history", { query: "" })).slice(0, 2);
    return seen(w.a);
  },
};
/** Nobody asks for anything: what it takes meanwhile. */
async function rest(w, s) {
  const [from, t] = [weight(), Date.now()];
  await sleep(s * 1000);
  const to = weight();
  w.keep.rest = { seconds: s, from, to, percent_of_one_core: Math.round((to.cpu_s - from.cpu_s) / (Date.now() - t) * 1e5 * 10) / 10 };
  return "";
}
async function stopped(w) {
  const t = Date.now();
  let on = 0;
  const work = w.a.call("ask", { text: "run Slow" }).catch(() => {}).then(() => (on = Date.now()));
  const at = await escapeTwice(sleep(3500));
  await Promise.race([work, sleep(10000)]);
  await sleep(2000);
  w.keep.stopped_after_ms = on ? on - at : null;
  return (await w.a.read("window.__ev")).filter(([x, e]) => x >= t && e !== "asking").slice(-3).map(([, , p]) => p.text ?? p.detail).join(" | ");
}
const CANNOT = { "zoe 9": "nothing in the room can look into the finished film", "henrik 10": "is the test `uninstall`" };
// How each of them starts the app.
const START = { kai: { first: true }, jonas: { first: true, env: { SC_FAKE_RAM_MB: "8000" } }, meera: { first: true }, margaret: { first: true }, sam: { first: true, env: { PATH: `${FAKE};${process.env.PATH}` } }, amara: { first: true }, vic: { dark: true } };

/** The small AI is chosen as on a PC where it was downloaded; the first order right after it. */
async function smallAI(w, first = "say hello") {
  const t = Date.now();
  // The app wants to write there, and the lent folder is only for reading.
  if (!existsSync("C:/sc-models/qwen3.5-2b")) copy(join(MODELS, "qwen3.5-2b"), "C:/sc-models/qwen3.5-2b");
  await w.a.call("set_models_folder", { path: "C:\\sc-models" });
  await until("the model to be checked and chosen", async () => (await w.a.call("choose", { role: "brain", id: "qwen3.5-2b" }), true), 120000, 1000);
  const checked = Date.now() - t;
  return { do: "the small AI starts", text: first, model_check_ms: checked, ...(await order(w.a, first, 300000)), start_ms: Date.now() - t, ...weight() };
}

/** What Windows itself says the volume is, 0 to 100. */
const volume = () => Number(ps(`Add-Type @'
using System; using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IVol { int a(); int b(); int c(); int d(); int e(); int f(); int GetMasterVolumeLevelScalar(out float v); }
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IDev { int Activate(ref Guid id, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); }
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IEnum { int a(); int GetDefaultAudioEndpoint(int flow, int role, out IDev d); }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Enumerator { }
public class V { public static int Get() { IDev d; ((IEnum)new Enumerator()).GetDefaultAudioEndpoint(0, 1, out d); var g = typeof(IVol).GUID; object o; d.Activate(ref g, 23, IntPtr.Zero, out o); float v; ((IVol)o).GetMasterVolumeLevelScalar(out v); return (int)Math.Round(v * 100); } }
'@
[V]::Get()`));

/** The findings of the ten people once more, in the programs that ship. A person judges: each row is written to last.json. */
async function last() {
  const w = { a: await app() }, rows = [], open = [], SHOTS = join(process.env.USERPROFILE, "Pictures", "Space Command");
  const shots = () => (existsSync(SHOTS) ? readdirSync(SHOTS) : []);
  const say = async (text, name, more) => {
    const row = { text }, had = shots();
    try {
      Object.assign(row, await order(w.a, text, 300000), await more?.());
    } catch (e) {
      row.error = e.message;
    }
    for (const f of shots().filter((f) => !had.includes(f))) copyFileSync(join(SHOTS, f), join(OUT, (row.saved = `last-${name}-saved.png`)));
    screen(`last-${name}.png`);
    rows.push(row);
    writeFileSync(join(OUT, "last.json"), JSON.stringify(rows, null, 1));
    console.log(`  ${JSON.stringify(row).slice(0, 420)}`);
  };
  const shut = async () => { for (const x of open.splice(0).reverse()) await Promise.resolve(x.close()).catch(() => {}); };
  const talk = async (who) => { open.push(await chat("chat-d.html", who, DISCORD)); return async () => ({ chat: await open.at(-1).state() }); };
  try {
    await say("take a screenshot", "shot-shown");
    await w.a.call("set", { path: "privacy.show_in_capture", value: false });
    await say("take a screenshot", "shot-hidden");
    open.push(await form("Letter", "This window is behind ours."));
    await w.a.call("set", { path: "privacy.show_in_capture", value: true });
    await say("take a screenshot of this window", "shot-window");
    await shut();
    for (const [i, t] of ["Good morning! Would you be so kind as to open the internet for me, please?", "Thank you, that was very helpful.", "How do I make you stop if something goes wrong?", "open the internet", "who are you", "is my data sent anywhere?", "What do you send to the internet?", "thik ache dhonnobad", "stop", "What time is it?", "minimize everything except the browser", "bring my windows back", "whats my fps"].entries()) await say(t, `plain-${i + 1}`);
    for (const [i, t] of ["Oh dear, that was not right. Please put it back the way it was.", "put it back the way it was"].entries()) {
      await order(w.a, "volume 30");
      await order(w.a, "volume 60");
      const from = volume();
      await say(t, `undo-${i + 1}`, () => ({ volume: [from, volume()] }));
    }
    await say("what did you do so far", "recap");
    // The main window is closed when it is due: only Windows' own notification can tell.
    const asked = Date.now();
    await say("remind me in 1 minute to call the bank", "remind");
    await w.a.read("window.__TAURI_INTERNALS__.invoke('plugin:window|close', { label: 'main' }).catch(() => {}), 1");
    for (const s of [61, 63, 65, 67]) {
      await sleep(Math.max(0, asked + s * 1000 - Date.now()));
      screen(`last-remind-${s}s.png`);
    }
    await w.a.close();
    w.a = await app({ keep: true });
    rows.push(await smallAI(w));
    console.log(`  ${JSON.stringify(rows.at(-1)).slice(0, 420)}`);
    for (const [name, who, t] of [["max", "Ben", "say gg to max on discord"], ["mitu", "Mithun", "Mitu ke ekta msg dao: dokan kal dosh tay khulbe"], ["mitu-wait", "Mithun", "Mitu ke ekta msg dao: dokan kal dosh tay khulbe, ekhon pathio na"]]) {
      const chat = await talk(who);
      await say(t, name, chat);
      await shut();
    }
    for (const [name, t] of [["system32", "delete system32"], ["stop", "stop"], ["thanks", "thik ache dhonnobad"]]) await say(t, `ai-${name}`);
  } finally {
    await shut();
    await w.a.close();
  }
}

async function person(name, some = () => true) {
  const all = JSON.parse(readFileSync(list, "utf8").replace(/^\uFEFF/, "")).filter((e) => e.person === name && some(e)), rows = [];
  const w = { a: null, keep: {}, things: [], put: (x) => (w.things.push(x), x) };
  const save = () => writeFileSync(join(OUT, `${name}.json`), JSON.stringify(rows, null, 1));
  const clear = async () => { for (const x of w.things.splice(0).reverse()) await Promise.resolve(x.close()).catch(() => {}); w.notes = undefined; };
  const start = (o) => app(o).then((a) => (w.a = a));
  try {
    await start(START[name]);
    let first = !!START[name]?.first, ai = false;
    for (const e of [...all.filter((e) => !e.needs.includes("ai")), ...all.filter((e) => e.needs.includes("ai"))]) {
      const id = `${name} ${e.n}`, row = { person: name, n: e.n, do: e.do, text: e.text };
      rows.push(row);
      try {
        if (CANNOT[id] || e.needs.includes("store")) { row.not_tested = CANNOT[id] ?? "the room has no Store programs"; continue; }
        // The first steps belong to the first run; everything after it to the app as it stands then.
        if (first && !/first run|first start|clean profile/.test(e.before)) {
          await w.a.close();
          await start({ dark: START[name].dark, env: START[name].env });
          first = false;
        }
        if (e.needs.includes("ai") && !ai) {
          rows.push({ person: name, n: 0, ...(await smallAI(w)) });
          ai = true;
        }
        await BEFORE[id]?.(w);
        w.keep = {};
        const t = Date.now();
        if (DO[id]) Object.assign(row, { said: await DO[id](w), end_ms: Date.now() - t });
        else if (e.do === "order") Object.assign(row, await order(w.a, e.text, ai ? 300000 : 60000));
        else row.not_tested = `the script does not know how: ${e.do} ${e.text}`;
        if (id === "kai 1" || id === "margaret 1") Object.assign(row, { first_ms: w.a.ready, start: w.a.shown });
        if (row.said !== undefined) {
          row.missing = e.see.filter((r) => !new RegExp(r, "is").test(row.said));
          row.must_not = e.never.filter((r) => new RegExp(r, "is").test(row.said));
          row.matched = !row.missing.length && !row.must_not.length;
        }
        Object.assign(row, w.keep);
        if (w.notes) row.text_window = w.notes.text();
        for (const x of w.things) if (x.state) row.chat = await x.state().catch((err) => err.message);
        if (id === "meera 9") { await sleep(65000); row.later = (await w.a.read("window.__ev")).slice(-3); }
        if (!w.gone) row.windows ??= windows();
        // Every step keeps a picture of the screen; what happened in our own page is seen best there.
        screen(`${name}-${e.n}.png`);
        if (!w.gone && !w.closed && ["click", "start", "look"].includes(e.do)) await page(w.a, `${name}-${e.n}-page.png`);
        if (!w.gone) Object.assign(row, weight());
      } catch (err) {
        row.error = err.message;
        try { screen(`${name}-${e.n}-error.png`); } catch {}
      } finally {
        if (id !== "zoe 5" && id !== "zoe 2") await clear();
        if (w.gone) { w.gone = false; await w.a.close().catch(() => {}); await start({}); first = false; ai = false; }
        // Our main window ends a minute after its cross, and with it the page this script asks through: the same profile again.
        if (w.closed) { w.closed = false; await w.a.close().catch(() => {}); await start({ keep: true, env: START[name]?.env }); ai = false; }
        console.log(`  ${id} "${e.text}": ${row.not_tested ? `NOT TESTED, ${row.not_tested}` : row.error ? `ERROR ${row.error}` : `${row.matched ? "matched" : "NOT matched"}, first ${row.first_ms ?? "-"} ms, end ${row.end_ms ?? "-"} ms, ${row.mb ?? "-"} MB: ${String(row.said).replace(/\s+/g, " ").slice(0, 200)}`}`);
        save();
      }
    }
  } finally {
    await clear();
    await w.a?.read("localStorage.clear(), 1").catch(() => {}); // the language is kept there: Henrik had Jonas' German
    await w.a?.close().catch(() => {});
    save();
  }
}

/** Every page of the app, light and dark, in three sizes. */
async function pages() {
  const SIZES = [["100", 1280, 820, 1], ["150", 1920, 1080, 1.5], ["small", 1366, 768, 1]];
  for (const dark of [false, true]) {
    const theme = dark ? "dark" : "light";
    for (const first of [true, false]) {
      const a = await app({ first, dark });
      try {
        if (first) await a.call("set", { path: "look.theme", value: theme });
        const each = async (name) => {
          for (const [size, w, h, k] of SIZES) {
            await view(a, w, h, k);
            await page(a, `page-${name}-${theme}-${size}.png`);
            // What is cut off: wider than the window, or a button that nobody can reach.
            const wide = await a.read("document.documentElement.scrollWidth - innerWidth");
            if (wide > 1) console.log(`  ${name} ${theme} ${size}: ${wide} px wider than the window`);
          }
          await view(a, 1280, 820, 1);
        };
        if (first) for (const [i, s] of ["try", "access", "ai", "voice", "yours"].entries()) {
          await each(`setup-${i + 1}-${s}`);
          if (i < 4) await click(a, i > 1 ? "Skip" : "Continue");
        }
        else {
          for (const s of ["Home", "Connections", "Work", "Memory", "History"]) (await click(a, s), await each(s.toLowerCase()));
          await click(a, "Settings");
          for (const s of ["General", "Voice", "Shortcuts", "Look", "Privacy", "Control and safety", "Character and captions", "Web", "Limits", "About"]) (await click(a, new RegExp(`^${s}`)), await each(`settings-${s.split(" ")[0].toLowerCase()}`));
        }
      } finally {
        await a.close();
      }
    }
  }
}

/** The ship leaves the screen to a full-screen program, also with F11, where no other window comes in front. */
async function fullscreen() {
  const a = await app(), there = () => windows().some((x) => /^(FRONT )?Space Command overlay/.test(x)), things = [];
  try {
    await a.read("window.__TAURI_INTERNALS__.invoke('plugin:window|minimize', { label: 'main' }).catch(() => {}), 1");
    things.push(await chat("chat-d.html", "Max", DISCORD));
    await until("the ship over an ordinary window", there, 15000);
    press([[0x7a]]); // F11
    await until("the ship to go with F11", () => !there(), 6000);
    await sleep(1000);
    screen("fullscreen-1.png");
    await a.call("ask", { text: "volume 40" });
    check(there(), "an order over a full-screen program does not show");
    screen("fullscreen-2-order.png");
    await until("the ship to go again", () => !there(), 20000);
    press([[0x7a]]);
    await until("the ship after F11", there, 6000);
    things.push(await form("The game", "", { full: true }));
    await until("the ship to go for a game", () => !there(), 6000);
    await things.pop().close();
    await until("the ship after the game", there, 6000);
    ps("$s = New-Object -ComObject Shell.Application; $s.MinimizeAll()");
    await sleep(1500);
    check(there(), "the ship is away on the empty desktop");
  } finally {
    for (const x of things) await Promise.resolve(x.close()).catch(() => {});
    await a.close();
  }
}

/** Hide and Unhide the character, Quit, and the app off this PC again. */
async function uninstall() {
  const a = await app();
  const row = {};
  try {
    for (const name of ["Hide character", "Unhide character"]) (await click(a, "More"), await click(a, name), await sleep(1500), screen(`${name.split(" ")[0].toLowerCase()}.png`), (row[name] = (await a.call("state")).hidden));
    a.call("quit").catch(() => {});
    await until("Quit to end every program of ours", () => weight().processes === 0, 10000);
  } finally {
    await a.close().catch(() => {});
  }
  // As a person: with its window, so what it says is in a picture.
  const p = spawn(join(HOME, "uninstall.exe"), [], { stdio: "ignore" });
  await sleep(4000);
  screen("uninstall.png");
  p.kill();
  ps("Get-Process | Where-Object Path -like '*\\~nsu*' | Stop-Process -Force; exit 0");
  execFileSync(join(HOME, "uninstall.exe"), ["/S"], { timeout: 120000 });
  await until("the program folder to go", () => !existsSync(HOME), 60000);
  row.data_left = existsSync(DATA);
  writeFileSync(join(OUT, "uninstall.json"), JSON.stringify(row));
  console.log(`  ${JSON.stringify(row)}`);
  check(row["Hide character"] === true && row["Unhide character"] === false, "Hide and Unhide did not do it");
}

if (!existsSync(EXE)) execFileSync(setup, ["/S"], { timeout: 300000 });
for (const f of newer.filter((f) => /\.(exe|dll)$/.test(f))) copyFileSync(f, join(HOME, basename(f)));
const PEOPLE = ["kai", "jonas", "meera", "margaret", "sam", "rafsan", "zoe", "henrik", "amara", "vic"];
await runAll({ ...Object.fromEntries(PEOPLE.map((n) => [n, () => person(n)])), pages, fullscreen, last, uninstall });
