// The first look at Horizon in its real window, only inside the test room (room.ps1 -App horizon.mjs -Gpu). Without a graphics
// card there is no live sky and no dawn, only the still picture: then the tests that need them fail and say so.
// The pictures are of the room's screen, not of the page: C:\room\out\pictures.
import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { PORT, app, check, connect, fresh, runAll, sleep, until } from "./app.mjs";

const PLACE = "C:\\room\\out\\pictures";
let OUT = PLACE; // a failed test runs again: its pictures get a folder of their own
for (let n = 2; existsSync(OUT); n++) OUT = `${PLACE}-${n}`;
mkdirSync(OUT);
const NIGHT = "#02040c", DAY = "#5c9fea"; // the first colours of ui/index.html: with the dawn, and the light theme

// A remote session is given Windows' software drawing first, and WebView2 takes the first card. This asks for the real one.
execFileSync("reg", ["add", "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows NT\\Terminal Services", "/v", "bEnumerateHWBeforeSW", "/t", "REG_DWORD", "/d", "1", "/f"], { stdio: "ignore" });

// A remote session has Windows' animations off, so every page would keep still ("reduce motion").
execFileSync("powershell", ["-NoProfile", "-Command", "Add-Type -Name U -Namespace W -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SystemParametersInfo(uint a, uint b, System.IntPtr c, uint d);'; [void][W.U]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 3)"], { stdio: "inherit" });

const eye = join(mkdtempSync(join(tmpdir(), "sc-eye-")), "eye.ps1");
writeFileSync(eye, `param($what, $name, $a, $b)
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Drawing; using System.Runtime.InteropServices; using System.Text; using System.Threading; using System.Windows.Forms;
public static class Eye {
  public struct R { public int L, T, Rr, B; }
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern int GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out R r, int size);
  /// The app's main window, while it can be seen.
  public static IntPtr Win() {
    IntPtr found = IntPtr.Zero; var ids = new HashSet<int>();
    foreach (var p in Process.GetProcessesByName("space-command")) ids.Add(p.Id);
    EnumWindows((h, l) => { int pid; GetWindowThreadProcessId(h, out pid); if (!ids.Contains(pid) || !IsWindowVisible(h)) return true; var s = new StringBuilder(64); GetWindowText(h, s, 64); if (s.ToString() == "Space Command") found = h; return true; }, IntPtr.Zero);
    return found;
  }
  /// Which windows of the app can be seen, each time that changes, for so many milliseconds; a picture of the screen with each.
  public static void Watch(string start, int ms) {
    var t = Stopwatch.StartNew(); string last = ""; Console.WriteLine("ready " + (DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds.ToString("0"));
    while (t.ElapsedMilliseconds < ms) {
      var ids = new HashSet<int>(); foreach (var p in Process.GetProcessesByName("space-command")) ids.Add(p.Id); var all = new List<string>();
      EnumWindows((h, l) => { int pid; GetWindowThreadProcessId(h, out pid); if (!ids.Contains(pid) || !IsWindowVisible(h)) return true; var s = new StringBuilder(64); GetWindowText(h, s, 64); if (s.Length > 0) all.Add(s + (h == GetForegroundWindow() ? " (in front)" : "")); return true; }, IntPtr.Zero);
      IntPtr f = GetForegroundWindow(); int of; GetWindowThreadProcessId(f, out of);
      var mine = new StringBuilder(80); GetWindowText(f, mine, 80); // a window of ours that has a name and can be seen stands in the list already
      if (f == IntPtr.Zero) all.Add("[in front: nothing]");
      else if (!ids.Contains(of) || !IsWindowVisible(f) || mine.Length == 0) { var c = new StringBuilder(80); var s = new StringBuilder(80); GetClassName(f, c, 80); GetWindowText(f, s, 80); string who = "gone"; try { who = Process.GetProcessById(of).ProcessName; } catch (Exception) { } all.Add("[in front: " + who + ", class " + c + ", " + (char)39 + s + (char)39 + "]"); }
      all.Sort(); string now = string.Join(", ", all); if (now != last) { Console.WriteLine(t.ElapsedMilliseconds + " ms: " + now); last = now; if (!now.Contains("Space Command")) continue; Thread.Sleep(250); All(start + "-" + t.ElapsedMilliseconds.ToString("00000") + "ms.png"); }
      Thread.Sleep(20);
    }
  }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  static Bitmap Picture(IntPtr h) {
    R r; DwmGetWindowAttribute(h, 9, out r, 16);
    var b = new Bitmap(Math.Max(1, r.Rr - r.L), Math.Max(1, r.B - r.T));
    using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size);
    return b;
  }
  public static void All(string file) { var s = Screen.PrimaryScreen.Bounds; using (var b = new Bitmap(s.Width, s.Height)) { using (var g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size); b.Save(file); } }
  public static void Shot(string file) { using (var b = Picture(Win())) b.Save(file); }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int how);
  [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, byte[] m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(byte[] m, int f);
  /// Another size of the screen (DEVMODEW as bytes: its size at 68, the fields at 72, width and height at 172); 0 is done.
  public static int Screen_(int w, int t) {
    var m = new byte[220]; BitConverter.GetBytes((short)220).CopyTo(m, 68); if (!EnumDisplaySettingsW(null, -1, m)) return -99;
    BitConverter.GetBytes(0x180000).CopyTo(m, 72); BitConverter.GetBytes(w).CopyTo(m, 172); BitConverter.GetBytes(t).CopyTo(m, 176); int r = ChangeDisplaySettingsW(m, 0); Thread.Sleep(2500); return r;
  }
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint f, out int p, out int m);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint f, ref int p, byte[] ps, ref int m, byte[] ms, IntPtr t);
  [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(byte[] b);
  [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(byte[] b);
  /// The screen's scale as the Settings app sets it, so many steps above the one it has (types -3 and -4, not in the documentation).
  public static string Scale(int up) {
    int p, m; GetDisplayConfigBufferSizes(2, out p, out m); var ps = new byte[72 * p]; var ms = new byte[64 * m]; int q = QueryDisplayConfig(2, ref p, ps, ref m, ms, IntPtr.Zero); if (q != 0 || p == 0) return "no screen to ask: " + q;
    var g = new byte[32]; BitConverter.GetBytes(-3).CopyTo(g, 0); BitConverter.GetBytes(32).CopyTo(g, 4); Array.Copy(ps, 0, g, 8, 12); int a = DisplayConfigGetDeviceInfo(g); int was = BitConverter.ToInt32(g, 24), most = BitConverter.ToInt32(g, 28);
    var s = new byte[24]; BitConverter.GetBytes(-4).CopyTo(s, 0); BitConverter.GetBytes(24).CopyTo(s, 4); Array.Copy(ps, 0, s, 8, 12); BitConverter.GetBytes(Math.Min(most, was + up)).CopyTo(s, 20); int b = DisplayConfigSetDeviceInfo(s); Thread.Sleep(2500);
    return "asked " + a + ", set " + b + ", step " + was + " to " + Math.Min(most, was + up) + " of " + most + "; the window is at " + GetDpiForWindow(Win()) + " dpi";
  }
  [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint a, bool i, int id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr t, out IntPtr s);
  /// Every thread of the app's programs with its name and the time it has worked, in ms.
  public static string Threads() {
    var all = new List<string>();
    foreach (var n in new[] { "space-command", "sc-hands", "msedgewebview2" }) foreach (var p in Process.GetProcessesByName(n)) foreach (ProcessThread t in p.Threads) try {
      IntPtr h = OpenThread(0x800, false, t.Id), s = IntPtr.Zero; string name = ""; if (h != IntPtr.Zero) { if (GetThreadDescription(h, out s) >= 0) name = Marshal.PtrToStringUni(s); CloseHandle(h); }
      all.Add((char)34 + n + " " + p.Id + ", thread " + t.Id + " " + name.Replace((char)34, ' ').Replace((char)92, ' ') + (char)34 + ":" + t.TotalProcessorTime.TotalMilliseconds.ToString(System.Globalization.CultureInfo.InvariantCulture));
    } catch (Exception) { } // a thread that ended meanwhile
    return "{" + string.Join(",", all) + "}";
  }
  /// The window and the screen's work area, in the screen's pixels.
  public static string Outer() { Thread.Sleep(900); R r; DwmGetWindowAttribute(Win(), 9, out r, 16); var a = Screen.PrimaryScreen.WorkingArea; return "[" + (r.Rr - r.L) + "," + (r.B - r.T) + "," + a.Width + "," + a.Height + "]"; }
  public static string Snap() { keybd_event(0x5B, 0, 0, IntPtr.Zero); keybd_event(0x25, 0, 1, IntPtr.Zero); keybd_event(0x25, 0, 3, IntPtr.Zero); keybd_event(0x5B, 0, 2, IntPtr.Zero); Thread.Sleep(600); keybd_event(0x1B, 0, 0, IntPtr.Zero); keybd_event(0x1B, 0, 2, IntPtr.Zero); return Outer(); }
  /// The room's own mouse and keyboard, as a person's: the right button at a place of the screen, or one key.
  public static void Right(int x, int y) { SetCursorPos(x, y); Thread.Sleep(400); mouse_event(8, 0, 0, 0, IntPtr.Zero); Thread.Sleep(60); mouse_event(16, 0, 0, 0, IntPtr.Zero); Thread.Sleep(700); }
  public static void Press(int k) { keybd_event((byte)k, 0, k >= 0x25 && k <= 0x28 ? 1u : 0u, IntPtr.Zero); Thread.Sleep(40); keybd_event((byte)k, 0, k >= 0x25 && k <= 0x28 ? 3u : 2u, IntPtr.Zero); Thread.Sleep(400); }
  public static void With(int hold, int k) { keybd_event((byte)hold, 0, 0, IntPtr.Zero); Press(k); keybd_event((byte)hold, 0, 2, IntPtr.Zero); Thread.Sleep(500); }
  /// Covers the screen for so many ms: one light colour, or half black and half white.
  public static void Cover(string what, int ms) {
    var f = new Form { FormBorderStyle = FormBorderStyle.None, ShowInTaskbar = false, BackColor = what == "halves" ? Color.White : ColorTranslator.FromHtml("#b8d0f0"), StartPosition = FormStartPosition.Manual, Bounds = Screen.PrimaryScreen.Bounds };
    if (what == "halves") f.Controls.Add(new Panel { BackColor = Color.Black, Bounds = new Rectangle(0, 0, f.Width / 2, f.Height) });
    f.Show(); f.Activate(); Console.WriteLine("ready"); var t = Stopwatch.StartNew(); while (t.ElapsedMilliseconds < ms) { Application.DoEvents(); Thread.Sleep(10); } f.Close();
  }
  /// 6 minimise, 9 restore, 3 maximise.
  public static string State(int how) { IntPtr h = Win(); ShowWindow(h, how); return Outer(); }
  static string Inside(IntPtr h) { Thread.Sleep(700); R r; GetClientRect(h, out r); double k = GetDpiForWindow(h) / 96.0; return "[" + (int)Math.Round(r.Rr / k) + "," + (int)Math.Round(r.B / k) + "]"; }
  /// Gives the page this size, in its own pixels; what it then is.
  public static string Size(int w, int t) {
    IntPtr h = Win(); R c, o; GetClientRect(h, out c); GetWindowRect(h, out o); double k = GetDpiForWindow(h) / 96.0;
    SetWindowPos(h, IntPtr.Zero, 40, 40, (int)(w * k) + o.Rr - o.L - c.Rr, (int)(t * k) + o.B - o.T - c.B, 0x14); return Inside(h);
  }
  /// Drags the lower right corner far up and left with the room's mouse, as a person makes a window small.
  public static string Drag() {
    IntPtr h = Win(); SetWindowPos(h, IntPtr.Zero, 40, 40, 0, 0, 0x15); Thread.Sleep(300); R r; DwmGetWindowAttribute(h, 9, out r, 16);
    SetCursorPos(r.Rr + 3, r.B + 3); Thread.Sleep(200); mouse_event(2, 0, 0, 0, IntPtr.Zero); Thread.Sleep(100);
    for (int i = 1; i <= 40; i++) { SetCursorPos(r.Rr + 3 - (r.Rr - 240) * i / 40, r.B + 3 - (r.B - 200) * i / 40); Thread.Sleep(15); }
    mouse_event(4, 0, 0, 0, IntPtr.Zero); return Inside(h);
  }
  /// Films the window from the moment it can be seen, for so many milliseconds. Behind it stands one plain colour,
  /// so nothing else of the screen can be taken for a flash. Each row: ms, brightness 0-255, how many of the 96 points are white.
  public static void Film(string start, string colour, int ms) {
    var back = new Form { FormBorderStyle = FormBorderStyle.None, ShowInTaskbar = false, BackColor = ColorTranslator.FromHtml(colour), StartPosition = FormStartPosition.Manual, Bounds = Screen.PrimaryScreen.Bounds };
    back.Show(); SetWindowPos(back.Handle, new IntPtr(1), 0, 0, 0, 0, 0x13); Application.DoEvents(); Thread.Sleep(400); Application.DoEvents();
    using (var one = new Bitmap(1, 1)) { using (var g = Graphics.FromImage(one)) g.CopyFromScreen(back.Width / 2, back.Height / 2, 0, 0, one.Size); if (one.GetPixel(0, 0).ToArgb() != back.BackColor.ToArgb()) { Console.WriteLine("covered"); return; } }
    Console.WriteLine("ready");
    var wait = Stopwatch.StartNew(); IntPtr h;
    while ((h = Win()) == IntPtr.Zero) { if (wait.ElapsedMilliseconds > 120000) { Console.WriteLine("[]"); return; } Application.DoEvents(); Thread.Sleep(2); }
    Console.WriteLine("seen " + (DateTime.UtcNow - new DateTime(1970, 1, 1)).TotalMilliseconds.ToString("0"));
    var t = Stopwatch.StartNew(); var rows = new List<string>(); var kept = new List<KeyValuePair<long, Bitmap>>(); double last = -99; long was = 0;
    while (t.ElapsedMilliseconds < ms) {
      long at = t.ElapsedMilliseconds; var b = Picture(h); double sum = 0; int white = 0;
      for (int i = 0; i < 12; i++) for (int j = 0; j < 8; j++) { var c = b.GetPixel((int)((i + .5) * b.Width / 12), (int)((j + .5) * b.Height / 8)); sum += .2126 * c.R + .7152 * c.G + .0722 * c.B; if (c.R > 251 && c.G > 251 && c.B > 251) white++; }
      double l = sum / 96; rows.Add("[" + at + "," + l.ToString("0.0", System.Globalization.CultureInfo.InvariantCulture) + "," + white + "]");
      if ((Math.Abs(l - last) > 8 || at < 2500 && at - was >= 120) && kept.Count < 40) { kept.Add(new KeyValuePair<long, Bitmap>(at, b)); last = l; was = at; } else b.Dispose();
      Application.DoEvents();
    }
    foreach (var k in kept) k.Value.Save(start + "-" + k.Key.ToString("00000") + "ms.png");
    Console.WriteLine("[" + string.Join(",", rows) + "]");
  }
}
'@
[void][Eye]::SetProcessDPIAware()
switch ($what) {
  'seen' { if ([Eye]::Win() -ne [IntPtr]::Zero) { 'yes' } else { 'no' } }
  'shot' { [Eye]::Shot($name) }
  'all' { [Eye]::All($name) }
  'watch' { [Eye]::Watch($name, $a) }
  'windows' { [Eye]::Watch((Join-Path $env:TEMP 'now'), 60) }
  'drag' { [Eye]::Drag() }
  'cpu' { (Get-Process space-command, sc-hands, msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object { $_.TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum.ToString([Globalization.CultureInfo]::InvariantCulture) }
  'size' { [Eye]::Size($a, $b) }
  'screen' { [Eye]::Screen_($a, $b) }
  'right' { [Eye]::Right($a, $b) }
  'press' { [Eye]::Press($a) }
  'cover' { [Eye]::Cover($name, $a) }
  # Win+B, the arrows to our icon (behind the arrow that shows more, if it stands there), Shift+F10, up to the last entry; each stop is written down.
  'tray' {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    function At { Start-Sleep -Milliseconds 300; $e = [System.Windows.Automation.AutomationElement]::FocusedElement; if ($e) { $e.Current.Name -replace '\\s+', ' ' } else { 'nothing' } }
    $way = @(); $found = $false
    # In a session just begun Win+B can still land on Start: then once more.
    for ($i = 0; $i -lt 6; $i++) { [Eye]::With(0x5B, 0x42); $n = At; if ($n -notmatch '^Start') { break }; $way += $n; [Eye]::Press(0x1B); Start-Sleep -Milliseconds 700 }
    for ($i = 0; $i -lt 20 -and -not $found; $i++) {
      $n = At; $way += $n
      if ($n -match 'Space Command') { $found = $true } elseif ($n -match 'hidden icons' -and $i -lt 3) { [Eye]::Press(0x0D); Start-Sleep -Milliseconds 700 } else { [Eye]::Press(0x27) }
    }
    if ($found) { [Eye]::With(0x10, 0x79); Start-Sleep -Milliseconds 500; $way += 'menu: ' + (At); [Eye]::All($name); [Eye]::Press(0x26); $way += 'up: ' + (At) }
    "$found | $($way -join ' > ')"
  }
  'scale' { [Eye]::Scale($a) }
  'threads' { [Eye]::Threads() }
  'snap' { [Eye]::Snap() }
  'state' { [Eye]::State($a) }
  'cpus' { '{' + ((Get-Process space-command, sc-hands, msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object { $k = if ($_.Name -eq 'msedgewebview2') { [regex]::Match((Get-CimInstance Win32_Process -Filter "ProcessId=$($_.Id)").CommandLine, '--type=([a-z-]+)').Groups[1].Value } else { '' }; '"' + "$($_.Name) $k $($_.Id)" + '":' + $_.TotalProcessorTime.TotalMilliseconds.ToString([Globalization.CultureInfo]::InvariantCulture) }) -join ',') + '}' }
  'born' { $z = [DateTime]'1970-01-01'; '[' + ((@('space-command', 'msedgewebview2') | ForEach-Object { (Get-Process $_ | ForEach-Object { ($_.StartTime.ToUniversalTime() - $z).TotalMilliseconds } | Measure-Object -Minimum).Minimum.ToString('0') }) -join ',') + ']' }
  'film' { [Eye]::Film($name, $a, $b) }
}
`);
const PS = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", eye];
const look = (...a) => execFileSync("powershell", [...PS, ...a.map(String)], { encoding: "utf8" }).trim();
const shot = (name) => look("shot", join(OUT, `${name}.png`));
/** All programs of the app together, in percent of one core, over `ms`. */
async function share(ms) {
  const was = +look("cpu"), t = Date.now();
  await sleep(ms);
  return ((100 * (+look("cpu") - was)) / (Date.now() - t)).toFixed(1);
}
/** What still moves while the app rests: each program's share, and what each page draws and works, for 60 s; every thread that worked, by name. */
async function ticks(a) {
  const over = connect((u) => /overlay\.html/.test(u)).catch(() => null);
  const all = [["main", a], ["character", await over]].filter((x) => x[1]);
  const numbers = async (p) => Object.fromEntries((await p.send("Performance.getMetrics")).result.metrics.map((m) => [m.name, m.value]));
  for (const [, p] of all) await p.send("Performance.enable");
  const threads = JSON.parse(look("threads")), was = JSON.parse(look("cpus")), t = Date.now(), first = await Promise.all(all.map(([, p]) => numbers(p)));
  await sleep(60000);
  const last = await Promise.all(all.map(([, p]) => numbers(p))), s = (Date.now() - t) / 1000, now = JSON.parse(look("cpus")), after = JSON.parse(look("threads"));
  console.log(`  threads that worked, ms in ${s.toFixed(0)} s: ${Object.entries(after).map(([k, v]) => [k, v - (threads[k] ?? 0)]).filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1]).map(([k, v]) => `${k}: ${v.toFixed(0)}`).join("; ") || "none"}`);
  console.log(`  programs, % of a core: ${Object.entries(now).filter(([k]) => k in was).map(([k, v]) => `${k}: ${((v - was[k]) / s / 10).toFixed(2)}`).join(", ")}`);
  for (const [i, [name, p]] of all.entries()) {
    const d = (k) => ((last[i][k] - first[i][k]) / s).toFixed(2);
    console.log(`  the page ${name}, each second: ${d("RecalcStyleCount")} styles, ${d("LayoutCount")} layouts, ${(d("ScriptDuration") * 1000).toFixed(1)} ms script, ${(d("TaskDuration") * 1000).toFixed(1)} ms work; ${await p.read(`document.visibilityState + "; moving: " + (document.getAnimations().filter((x) => x.playState === "running").map((x) => (x.animationName ?? x.transitionProperty) + " on " + (x.effect.target?.className || x.effect.target?.tagName) + (x.effect.pseudoElement ?? "")).join(", ") || "nothing")`)}`);
  }
}
/** The page itself, also where another window covers it. */
async function page(a, name) {
  const { result } = await a.send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(OUT, `${name}.png`), Buffer.from(result.data, "base64"));
}
const key = async (a, key, code, n) => { for (const type of ["keyDown", "keyUp"]) await a.send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode: n, ...(key === "Enter" && type === "keyDown" ? { text: "\r" } : {}) }); };
const BOX = 'textarea[aria-label="Ask Space Command"]';
/** An order typed into the box on Home, sent with Enter. */
async function order(a, text) {
  await click(a, BOX);
  await a.send("Input.insertText", { text });
  await key(a, "Enter", "Enter", 13);
}
/** Copies a table of `n` rows. */
function clip(n, word) {
  execFileSync("powershell", ["-NoProfile", "-Command", "Set-Clipboard -Value $env:TABLE"], { env: { ...process.env, TABLE: `City\tExtra\n${Array.from({ length: n }, (_, i) => `${word} ${i + 1}\t${i}`).join("\n")}` } });
}
/** A routine "Form" of two steps in our test window, and a copied table of `n` rows for it: a long task without an AI. */
function table(dir, n) {
  const exe = join(dirname(app), "testwin.exe"), program = exe.toLowerCase(), step = (kind, name, id, action, expect, texts) => ({ place: { Control: { kind, name, automation_id: "" } }, program, window_class: "SpaceCommandTest", automation_id: id, step: { action, expect }, texts });
  const steps = [step("Document", "Body", "101", { SetText: "" }, { TextIs: "" }, [0, 0]), step("Button", "Save note", "202", "Press", { FileIs: { path: join(dir, "note.txt"), text: "" } }, [0])];
  mkdirSync(join(dir, "hands/routines"), { recursive: true });
  writeFileSync(join(dir, "hands/routines/Form.json"), JSON.stringify({ name: "Form", values: [null], fields: ["City"], steps, window: [program, "Rows form"] }));
  clip(n, "City");
  return spawn(exe, ["Rows form", dir, "--slow-ms", "3"], { stdio: "ignore" });
}

/** Films what `act` brings on the screen; gives [ms, brightness, white points] of every frame. */
async function film(name, colour, act, ms = 6000) {
  const p = spawn("powershell", [...PS, "film", join(OUT, name), colour, String(ms)], { stdio: ["ignore", "pipe", "inherit"] });
  let said = "";
  p.stdout.on("data", (d) => (said += d));
  try {
    await until("the film to begin", () => /ready|covered/.test(said) || p.exitCode !== null);
    check(said.includes("ready"), "something covers the plain colour behind the window, so nothing was filmed");
    const gave = await act();
    await until("the film to end", () => p.exitCode !== null, 150000);
    const rows = JSON.parse(said.trim().split(/\r?\n/).at(-1));
    check(rows.length > 20, `only ${rows.length} frames of the window`);
    const short = rows.filter(([, l], i) => !i || Math.abs(l - rows[i - 1][1]) > 4);
    console.log(`  ${name}: ${rows.length} frames in ${rows.at(-1)[0]} ms; brightness ${short.slice(0, 40).map(([t, l]) => `${t}:${l}`).join(" ")}`);
    return [rows, gave, +/seen (\d+)/.exec(said)[1]];
  } finally {
    p.kill();
  }
}
/** A flash: a white picture, or a brightness that comes and goes, or goes and comes back, within 400 ms. */
function noFlash(name, rows) {
  const white = rows.find((r) => r[2] > 80);
  check(!white, `${name}: a white picture after ${white?.[0]} ms`);
  for (let j = 1; j < rows.length - 1; j++) {
    const [t, l] = rows[j], near = (r) => Math.abs(r[0] - t) <= 200;
    const was = rows.slice(0, j).filter(near).map((r) => r[1]), then = rows.slice(j + 1).filter(near).map((r) => r[1]);
    if (!was.length || !then.length) continue;
    const up = l - Math.max(Math.min(...was), Math.min(...then)), down = Math.min(Math.max(...was), Math.max(...then)) - l;
    check(up < 25 && down < 25, `${name}: a flash after ${t} ms (${Math.max(up, down).toFixed(0)} of 255)`);
  }
}

const settings = (more = {}) => ({ first_run: false, roles: {}, settings: { look: { theme: "light" }, control: { mode: "act", access: "full" }, privacy: { show_in_capture: true }, general: { start_with_windows: false, auto_update: false }, ...more } });
const sky = (a) => a.read(`document.querySelector("canvas.sky")?.classList.contains("on") ?? false`);
/** A press in the middle of `sel`, after a look whether anything lies over it. */
async function click(a, sel) {
  const at = await until(sel, () => a.read(`(() => { const b = document.querySelector(${JSON.stringify(sel)}); if (!b) return null; const r = b.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; return b.contains(document.elementFromPoint(x, y)) ? [x, y] : null; })()`), 8000);
  for (const type of ["mousePressed", "mouseReleased"]) await a.send("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
}
/** Every page and the settings, by their own buttons: each comes, fits the window, and has its picture. */
async function pages(a, name) {
  const bad = [];
  for (const label of ["Connections", "Work", "Memory", "History", "Home", "Settings"]) {
    try {
      const set = label === "Settings";
      await click(a, set ? '.top button[aria-label="Settings"]' : `nav.side button[aria-label="${label}"]`);
      await until(`the page ${label}`, () => a.read(set ? `!!document.querySelector('nav[aria-label="Settings sections"]')` : `document.querySelector("main")?.getAttribute("aria-label") === "${label}"`), 5000);
      await sleep(1200); // it has risen
      const wide = await a.read("document.documentElement.scrollWidth - document.documentElement.clientWidth");
      check(wide <= 0, `it is ${wide} px wider than the window`);
      check(await a.read(`[...document.querySelectorAll(".tb-win button")].every((b) => { const r = b.getBoundingClientRect(); return r.width && r.right <= innerWidth && r.top >= 0; })`), "the window's buttons are not all inside");
      shot(`${name}-${label.toLowerCase()}`);
      if (set) await a.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      if (set) await until("the settings to close", () => a.read(`!document.querySelector('nav[aria-label="Settings sections"]')`), 5000);
    } catch (e) {
      bad.push(`${name} ${label}: ${e.message}`);
    }
  }
  return bad;
}
/** What the pages complained about since Runtime.enable. */
const complaints = (a) => a.events.flatMap(({ method, params: p }) => (method === "Runtime.exceptionThrown" ? [p.exceptionDetails.exception?.description ?? p.exceptionDetails.text] : method === "Runtime.consoleAPICalled" && p.type === "error" ? [p.args.map((x) => x.value ?? x.description).join(" ")] : [])).map((s) => `the page said: ${s.slice(0, 200)}`);

await runAll({
  async start_opens_dark_with_the_dawn_and_no_flash() {
    let began, box, ours = "";
    const windows = spawn("powershell", [...PS, "watch", join(OUT, "start-windows"), "20000"], { stdio: ["ignore", "pipe", "inherit"] });
    windows.stdout.on("data", (d) => (ours += d));
    await until("the watch to begin", () => ours.includes("ready"));
    const [rows, a, seen] = await film("start", NIGHT, async () => {
      began = Date.now();
      const a = await fresh({ settings: settings() });
      const t = Date.now();
      a.call("hardware").then(() => console.log(`  hardware, asked right after the first page: ${Date.now() - t} ms`));
      box = await until("the box to take words", () => a.read(`(() => { const b = document.querySelector('${BOX}'); if (!b) return false; const r = b.getBoundingClientRect(); return b.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)); })()`).then((ok) => ok && Date.now()), 30000, 20);
      return a;
    }, 9000);
    try {
      const words = rows.find((r) => r[1] > 100)?.[0];
      console.log(`  from the start of the program: the window after ${seen - began} ms, its first words after ${seen - began + words} ms, the box takes words after at most ${box - began} ms`);
      console.log(`  fonts, ms after the page began: ${await a.read(`performance.getEntriesByType("resource").filter((e) => /woff2/.test(e.name)).map((e) => e.name.split("/").at(-1) + " " + Math.round(e.startTime) + "-" + Math.round(e.responseEnd)).join(", ")`)}`);
      console.log(`  drawing: ${await a.read(`["plain", "fast only"].map((w) => { const g = document.createElement("canvas").getContext("webgl2", { failIfMajorPerformanceCaveat: w !== "plain" }), x = g?.getExtension("WEBGL_debug_renderer_info"); return w + ": " + (g ? g.getParameter(x ? x.UNMASKED_RENDERER_WEBGL : g.RENDERER) : "none"); }).join("; ")`)}; the room's cards: ${execFileSync("powershell", ["-NoProfile", "-Command", "(Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ', '"], { encoding: "utf8" }).trim()}`);
      const [us, web] = JSON.parse(look("born")), born = Math.round(await a.read("performance.timeOrigin"));
      console.log(`  the first start in parts: Windows starts our program ${us - began} ms, ours until the web engine starts ${web - us} ms, the engine until our page begins ${born - web} ms, the page until it takes words ${box - born} ms; the window could be seen ${seen - web} ms after the engine started`);
      await until("the watch to end", () => windows.exitCode !== null, 30000);
      console.log(`  our windows, the program began ${us - +/ready (\d+)/.exec(ours)[1]} ms after the watch, reduce motion is ${await a.read(`matchMedia("(prefers-reduced-motion: reduce)").matches`)}:\n${ours.trim().replace(/^/gm, "    ")}`);
      check(!ours.includes("overlay (in front)"), "the character took the keyboard");
      const live = await sky(a);
      console.log(`  the sky: ${live ? "live" : "still picture"}`);
      check(rows[0][1] < 20, `the first frame is not dark: ${rows[0][1]}`);
      noFlash("start", rows);
      check(live, "no live sky here, so the dawn was not seen");
      const light = rows.find((r) => r[1] > 100)?.[0];
      check(light > 300, `there was no dawn: it was light after ${light} ms`);
      check(!(await a.read(`"dawn" in document.documentElement.dataset`)), "the dawn never ended");
    } finally {
      await a.close();
    }
  },
  /** The same person starts it again: its own data and the web engine's profile are there already. */
  async a_later_start_in_parts() {
    const dir = mkdtempSync(join(tmpdir(), "sc-hz-"));
    await (await fresh({ dir, settings: settings() })).close();
    await sleep(3000);
    const eye = spawn("powershell", [...PS, "watch", join(OUT, "later"), "8000"], { stdio: ["ignore", "pipe", "inherit"] });
    let said = "";
    eye.stdout.on("data", (d) => (said += d));
    await until("the watch to begin", () => said.includes("ready"));
    const a = await fresh({ dir });
    try {
      const ready = Date.now(), [us, web] = JSON.parse(look("born"));
      await until("the watch to end", () => eye.exitCode !== null, 30000);
      const zero = +/ready (\d+)/.exec(said)[1] - us, at = (what) => +(new RegExp(`(\\d+) ms: .*${what}`).exec(said)?.[1] ?? NaN) + zero;
      console.log(`  a later start, ms after our program began: the web engine ${web - us}, the name ${at("Space Command starts")}, the main window ${at("Space Command(?! starts| overlay)")}, the page ready ${ready - us}`);
    } finally {
      await a.close();
    }
  },
  /** The character's own menu: the right button opens it, the arrows move in it, Esc closes it, and the program before has the keyboard again. */
  async the_characters_menu_by_keyboard() {
    const a = await fresh({ settings: settings() });
    const other = spawn(join(dirname(app), "testwin.exe"), ["Has the keyboard", tmpdir(), "--front"], { stdio: "ignore" });
    try {
      await sleep(3000);
      await click(a, ".tb-win .x");
      await sleep(1500);
      const o = await connect((u) => /overlay\.html/.test(u)), bad = [];
      await o.read(`(() => { window.__fronts = 0; const t = window.__TAURI_INTERNALS__; t.invoke("plugin:event|listen", { event: "front", target: { kind: "Any" }, handler: t.transformCallback(() => window.__fronts++) }).catch((e) => (window.__fronts = String(e))); })()`);
      const front = () => /\[in front: [^\]]*\]|[^,\n]*\(in front\)/.exec(look("windows"))?.[0].trim() ?? "unknown";
      const was = front();
      const [x, y] = await o.read(`(() => { const r = [...document.querySelectorAll("canvas")].map((c) => c.getBoundingClientRect()).find((r) => r.width); return [(r.x + r.width / 2) * devicePixelRatio, (r.y + r.height / 2) * devicePixelRatio].map(Math.round); })()`);
      look("right", "none", x, y);
      const open = () => o.read(`!!document.querySelector('[role="menu"].open')`), on = () => o.read(`document.hasFocus() + " " + (document.activeElement?.textContent.trim() ?? "")`);
      const opened = await open(), first = await on();
      look("all", join(OUT, "menu.png"));
      look("press", "none", 0x28);
      const second = await on();
      look("press", "none", 0x26);
      const third = await on();
      look("press", "none", 0x1b);
      await sleep(500);
      const closed = !(await open()), then = front();
      console.log(`  in front before: ${was}; open: ${opened}; on: ${first} | down: ${second} | up: ${third}; Esc closed it: ${closed}; in front after: ${then}; the event front came ${await o.read("window.__fronts")} times`);
      // "Hide" by keyboard, and a second right click while it is open: the program before gets the keyboard back each time.
      for (const twice of [true, false]) {
        look("right", "none", x, y);
        if (twice) look("right", "none", x, y);
        look("press", "none", twice ? 0x1b : 0x0d);
        await sleep(700);
        const now = front();
        console.log(`  after ${twice ? "a second right click and Esc" : "Hide with Enter"}: ${now}; hidden: ${(await o.call("state")).hidden}`);
        if (now !== was) bad.push(`after ${twice ? "a second right click" : "Hide"} the keyboard is with ${now}`);
      }
      if (!(await o.call("state")).hidden) bad.push("Hide did not hide it");
      if (!opened) bad.push("the menu did not open");
      if (!first.startsWith("true")) bad.push("the menu has no keyboard");
      if (second === first || third !== first) bad.push("the arrows do not move in it");
      if (!closed) bad.push("Esc does not close it");
      if (!was.includes("testwin")) bad.push(`with the main window closed the keyboard is with ${was}`);
      if (then !== was) bad.push(`the keyboard did not go back: ${then}`);
      if (!((await o.read("window.__fronts")) > 0)) bad.push("the page never heard that the front changed");
      check(!bad.length, bad.join("; "));
    } finally {
      other.kill();
      await a.close();
    }
  },
  /** Nothing chosen, signed in or downloaded, and no network in here: setup's own first order, pressed as soon as it can be.
   *  First as the room is, without that program: a plain answer, soon. Then with a stand-in where Windows looks for it. */
  async the_first_order_before_any_download() {
    const paths = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\notepad.exe", exe = join(mkdtempSync(join(tmpdir(), "sc-stand-in-")), "notepad.exe");
    for (const there of [false, true]) {
      if (there) {
        copyFileSync(join(dirname(app), "testwin.exe"), exe);
        execFileSync("reg", ["add", paths, "/ve", "/d", exe, "/f"], { stdio: "ignore" });
      }
      // A new person's settings; only the picture may show our window.
      const t = Date.now(), a = await fresh({ settings: { first_run: true, settings_rev: 5, settings: { privacy: { show_in_capture: true } } } });
      try {
        // The page asks which program it is; a person is never faster than that answer.
        await until("the order's name", async () => (await a.text(".fr-try strong")) === (await a.call("first_order")));
        await until("the first order's button", () => a.button("Do it"));
        const seen = Date.now() - t, order = await a.text(".fr-try strong");
        check(order === "Open Notepad", `the order is ${order}`);
        await a.press("Do it");
        const pressed = Date.now(), first = await until("a word to it", () => a.text(".fr-heard"), 40000, 30), after = Date.now() - pressed;
        // The end of the task, whatever it says: its button is no longer busy.
        const said = await until("the answer", async () => (await a.button("Again")) && a.text(".fr-heard"), 40000, 30), ended = Date.now() - pressed;
        const running = () => /"notepad\.exe"/i.test(execFileSync("tasklist", ["/FO", "CSV", "/NH"], { encoding: "utf8" }));
        if (there) await until("the stand-in to run", running, 10000, 50);
        const opened = Date.now() - pressed;
        await sleep(1500);
        look("shot", join(OUT, `first-order-${there ? "there" : "missing"}.png`));
        const buttons = await a.read(`[...document.querySelectorAll("button")].filter((b) => !b.disabled && b.offsetWidth).map((b) => b.textContent.trim() || b.ariaLabel).join(" | ")`);
        console.log(`  the program ${there ? "is there" : "is missing"}: the button ${seen} ms after our start; the first word "${first}" ${after} ms after the press, the answer "${said}" after ${ended} ms${there ? `, the program runs after at most ${opened} ms` : ""}; buttons: ${buttons}`);
        const state = await a.call("state");
        check(!state.roles?.brain && !Object.keys(state.downloads ?? {}).length, `not without an AI and downloads: ${JSON.stringify(state.roles)}`);
        check(ended < 5000, `the answer took ${ended} ms`);
        check(/\bno Notepad on this PC\b/i.test(said) === !there, `it says "${said}"`);
      } finally {
        await a.close();
      }
    }
  },
  /** A caption over one even colour has no plate; when another window makes it half black and half white behind it, the plate comes. */
  async a_caption_gets_its_plate_when_what_is_behind_it_changes() {
    const a = await fresh({ settings: settings() }), covers = [];
    const cover = async (what) => {
      const p = spawn("powershell", [...PS, "cover", what, "25000"], { stdio: ["ignore", "pipe", "inherit"] });
      covers.push(p);
      let said = "";
      p.stdout.on("data", (d) => (said += d));
      await until(`the cover ${what}`, () => said.includes("ready"));
    };
    try {
      await sleep(2000);
      await click(a, ".tb-win .x");
      await cover("even");
      await sleep(1000);
      const o = await connect((u) => /overlay\.html/.test(u));
      await o.call("plugin:event|emit", { event: "reply", payload: { id: "plate", text: "This is a caption that stays for about ten seconds, so that a window with an edge can come behind it while it still can be read by the person.", done: true } });
      const plate = () => o.read(`(() => { const d = document.querySelector(".cap").dataset; return (d.busy === undefined ? "no plate" : "plate") + ", " + d.ink + " words"; })()`);
      await sleep(1500);
      const even = await plate();
      look("all", join(OUT, "caption-even.png"));
      await cover("halves");
      const t = Date.now();
      const came = await until("the plate", async () => (await plate()).startsWith("plate"), 4000, 50).then(() => Date.now() - t, () => null);
      look("all", join(OUT, "caption-halves.png"));
      console.log(`  over one colour: ${even}; over an edge: ${await plate()}${came === null ? "" : `, ${came} ms after the window came`}`);
      check(even.startsWith("no plate"), "a plate over one even colour");
      check(came !== null, "no plate over an edge");
    } finally {
      covers.forEach((p) => p.kill());
      await a.close();
    }
  },
  /** Only with the keyboard: the tray's menu, its last entry Quit, and then nothing of the app is left. */
  async quit_from_the_tray_by_keyboard() {
    const a = await fresh({ settings: settings() });
    try {
      await sleep(3000);
      const said = look("tray", join(OUT, "tray-menu.png"));
      console.log(`  ${said}`);
      check(said.startsWith("True"), "the arrows never came to our icon");
      check(/up: Quit$/.test(said), "the menu's last entry is not under the keyboard");
      const left = () => execFileSync("powershell", ["-NoProfile", "-Command", "(Get-Process space-command, sc-hands, msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object Name) -join ' '; exit 0"], { encoding: "utf8" }).trim();
      check(left().includes("space-command"), "the app was gone before Quit");
      const t = Date.now();
      look("press", "none", 0x0d);
      const gone = await until("every program of ours to end", () => !left(), 10000, 100).then(() => Date.now() - t, () => null);
      console.log(`  Quit: ${gone === null ? `still there: ${left()}` : `nothing left after at most ${gone} ms`}`);
      check(gone !== null, "Quit left programs behind");
    } finally {
      await a.close();
    }
  },
  async closed_and_opened_again_without_a_second_dawn() {
    const a = await fresh({ settings: settings() });
    try {
      await until("the dawn to end", () => a.read(`!("dawn" in document.documentElement.dataset)`));
      const main = async () => (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).some((x) => x.type === "page" && !/bar\.html|overlay\.html|about:blank/.test(x.url));
      let page = a;
      for (const [name, gone] of [["again-kept", false], ["again-remade", true]]) {
        await click(page, ".tb-win .x");
        await until("the window to close", () => look("seen") === "no");
        if (gone) await until("the page to be given up after its rest", async () => !(await main()), 100000, 1000);
        const [rows, now] = await film(name, DAY, () => (a.start([]), connect()));
        page = now;
        noFlash(name, rows);
        const dark = rows.find((r) => r[1] < 100);
        check(!dark, `${name}: a second dawn, dark after ${dark?.[0]} ms`);
        shot(name);
      }
    } finally {
      await a.close();
    }
  },
  async every_page_in_three_themes_and_glass_switched_live() {
    const a = await fresh({ settings: settings() });
    try {
      await a.send("Runtime.enable");
      await a.read("window.__same = 1");
      const bad = [];
      for (const theme of ["light", "purple", "dark"]) {
        await a.call("set", { path: "look.theme", value: theme });
        await until(`the theme ${theme}`, () => a.read(`document.documentElement.dataset.theme === "${theme}"`));
        await sleep(2500); // the light goes over
        bad.push(...(await pages(a, theme)));
      }
      const windows = execFileSync("reg", ["query", "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"], { encoding: "utf8" }).match(/AppsUseLightTheme\s+REG_DWORD\s+0x0/) ? "dark" : "light";
      await a.call("set", { path: "look.theme", value: "system" });
      await until(`the theme of Windows, ${windows}`, () => a.read(`document.documentElement.dataset.theme === "${windows}"`)).catch((e) => bad.push(e.message));
      await click(a, 'nav.side button[aria-label="Memory"]');
      const glass = () => a.read(`getComputedStyle(document.querySelector(".pane.glass")).backdropFilter`);
      for (const on of [false, true]) {
        await a.call("set", { path: "look.glass", value: on });
        await until(`the glass ${on ? "on" : "off"}`, async () => (await a.read("document.documentElement.dataset.glass")) === (on ? "on" : "off"));
        await sleep(600);
        console.log(`  glass ${on ? "on" : "off"}: backdrop-filter ${await glass()}`);
        // Where no live sky runs, the page leaves the blur out on purpose (theme.css, data-still).
        if (((await glass()) !== "none") !== (on && !(await a.read(`"still" in document.documentElement.dataset`)))) bad.push(`glass ${on ? "on" : "off"}: the pane's backdrop-filter is ${await glass()}`);
        shot(`glass-${on ? "on" : "off"}`);
      }
      await click(a, '.tb-win button[aria-label="Maximise"]');
      await sleep(1000);
      console.log(`  maximised: ${await a.read("innerWidth + ' x ' + innerHeight")}`);
      bad.push(...(await pages(a, "maximised")));
      if ((await a.read("window.__same")) !== 1) bad.push("a theme or the glass loaded the page again");
      bad.push(...new Set(complaints(a)));
      check(!bad.length, bad.join("; "));
    } finally {
      await a.close();
    }
  },
  async the_smallest_window_still_shows_everything() {
    const a = await fresh({ settings: settings() });
    try {
      await sleep(3000);
      const size = JSON.parse(look("drag"));
      console.log(`  dragged as small as it goes: ${size.join(" x ")}`);
      const bad = await pages(a, "smallest");
      if (size[0] !== 720 || size[1] !== 480) bad.push(`the smallest size is ${size.join(" x ")}, not 720 x 480`);
      // Not by a person's drag: a program sets it, Win+Left on a small screen, and minimise, restore and maximise still work.
      const set = JSON.parse(look("size", "none", 284, 191));
      if (set[0] < 720 || set[1] < 480) bad.push(`a program made it ${set.join(" x ")}`);
      const small = look("screen", "none", 1366, 768), snap = JSON.parse(look("snap"));
      console.log(`  the screen made 1366 x 768: ${small}; after Win+Left the window is ${snap.slice(0, 2).join(" x ")} of ${snap.slice(2).join(" x ")}`);
      shot("snapped");
      const scale = look("scale", "none", 4), big = JSON.parse(look("snap")), ratio = +/at (\d+) dpi/.exec(scale)?.[1] / 96;
      console.log(`  the scale: ${scale}; after Win+Left the window is ${big.slice(0, 2).join(" x ")} of ${big.slice(2).join(" x ")}`);
      look("all", join(OUT, "snapped-scaled.png"));
      if (big[0] < Math.floor(720 * ratio)) bad.push(`Win+Left at ${ratio * 100} % made it ${big[0]} px wide, less than 720 of the page's`);
      look("scale", "none", -4);
      if (snap[0] < 720 || snap[1] < 480) bad.push(`Win+Left made it ${snap.slice(0, 2).join(" x ")}`);
      look("state", "none", 9);
      const before = look("state", "none", 9), least = look("state", "none", 6), back = look("state", "none", 9), full = JSON.parse(look("state", "none", 3));
      console.log(`  as it was ${before}, minimised ${least}, again ${back}, maximised ${full}`);
      if (before !== back) bad.push(`minimised and back it is ${back}, not ${before}`);
      if (full[0] < full[2] || full[1] < full[3]) bad.push(`maximised it is ${full.slice(0, 2).join(" x ")} of ${full.slice(2).join(" x ")}`);
      check(!bad.length, bad.join("; "));
    } finally {
      await a.close();
    }
  },
  async light_mode_shows_the_still_sky() {
    const [rows, a] = await film("light-mode", NIGHT, () => fresh({ settings: settings({ general: { light: "on", start_with_windows: false, auto_update: false } }) }));
    try {
      check(!(await sky(a)), "the live sky draws in light mode");
      check(rows[0][1] < 20, `the first frame is not dark: ${rows[0][1]}`);
      noFlash("light mode", rows);
      const bad = await pages(a, "light-mode");
      check(!bad.length, bad.join("; "));
    } finally {
      await a.close();
    }
  },
  /** Setup from its first page to the end. Nothing is downloaded: the room has no network, so Skip is pressed where it stands. */
  ...Object.fromEntries(["light", "purple"].map((theme) => [`setup_from_start_to_end_${theme}`, async () => {
    const a = await fresh({ settings: { ...settings({ look: { theme } }), first_run: true } });
    try {
      const said = () => a.read(`document.querySelector(".fr-steps [aria-current]")?.childNodes[0].textContent`);
      const press = (name) => until(`the button ${name}`, () => a.read(`(() => { const b = [...document.querySelectorAll(".fr-foot button")].find((b) => b.textContent.trim() === "${name}"); b?.click(); return !!b; })()`));
      const bad = [];
      for (const step of ["Try it", "Access", "Choose an AI", "Voice", "Make it yours"]) {
        await until(`the step ${step}`, async () => (await said()) === step);
        for (const [w, h] of [[720, 480], [1280, 800]]) {
          const size = JSON.parse(look("size", "none", w, h));
          if (size[0] !== w || size[1] !== h) bad.push(`asked for ${w} x ${h}, it is ${size.join(" x ")}`);
          await sleep(1500);
          shot(`setup-${theme}-${step.toLowerCase().replaceAll(" ", "-")}-${w}x${h}`);
          const [over, foot] = await a.read(`(() => { const e = document.querySelector(".fr-stage"), b = [...document.querySelectorAll(".fr-foot button")].every((b) => { const r = b.getBoundingClientRect(); return r.bottom <= innerHeight && r.right <= innerWidth && r.left >= 0; }); return [e.scrollHeight - e.clientHeight, b]; })()`);
          if (over > 1) console.log(`  ${theme} ${step} ${w} x ${h}: the step scrolls ${over} px`);
          if (!foot) bad.push(`${step} ${w} x ${h}: a button at the bottom is cut off`);
        }
        await press(step === "Make it yours" ? "Open workspace" : step === "Choose an AI" || step === "Voice" ? "Skip" : "Continue");
      }
      await until("Home after setup", () => a.read(`!document.querySelector(".fr") && !!document.querySelector('${BOX}')`));
      await sleep(1500);
      shot(`setup-${theme}-over`);
      check((await a.call("state")).first_run === false, "setup is not over for the app");
      check(!bad.length, bad.join("; "));
    } finally {
      await a.close();
    }
  }])),
  /** Orders typed on Home, in full and in light mode: their flight, their end, and Stop in the middle. */
  ...Object.fromEntries(["off", "on"].map((light) => [`an_order_flies_ends_and_stops_light_mode_${light}`, async () => {
    const dir = mkdtempSync(join(tmpdir(), "sc-hz-")), name = `task-light-${light}`;
    const form = table(dir, 12);
    let a;
    try {
      a = await fresh({ dir, settings: settings({ general: { light, start_with_windows: false, auto_update: false } }) });
      await sleep(20000);
      console.log(`  light mode ${light}, Home in front, at rest: ${await share(20000)} % of a core`);
      await ticks(a);
      const task = async () => (await a.call("history", { query: "" }))[0];
      for (const stop of [true, false]) {
        await order(a, "run Form for each row");
        await until("the flight", () => a.read(`!!document.querySelector(".composer .btn-danger, .composer button svg") && [...document.querySelectorAll(".composer button")].some((b) => b.textContent.trim() === "Stop")`), 15000, 50);
        await sleep(1500);
        await page(a, `${name}-flight`);
        look("all", join(OUT, `${name}-flight-screen.png`));
        if (stop) {
          const t = Date.now();
          await a.read(`[...document.querySelectorAll(".composer button")].find((b) => b.textContent.trim() === "Stop").click()`);
          await until("the task to stop", () => a.read(`!!document.querySelector(".answer.is-end.stopped")`), 15000, 20);
          console.log(`  Stop: the page says stopped after ${Date.now() - t} ms`);
        } else {
          console.log(`  light mode ${light}, during a task: ${await share(4000)} % of a core`);
          await until("the task to end", () => a.read(`!!document.querySelector(".answer.is-end")`), 90000);
        }
        await sleep(1500);
        await page(a, `${name}-${stop ? "stopped" : "end"}`);
        console.log(`  the end says: ${(await a.text(".answer.is-end")).slice(0, 200)}; history: ${(await task())?.outcome}`);
        if (stop) {
          // Row 2 may be done; this answer lets the rest of the table run to its end. Then a new table for the second flight.
          await a.call("row_choose", { name: "Form", done: true });
          clip(12, "Town");
        }
      }
    } catch (e) {
      if (a) await page(a, `${name}-failed`).catch(() => {});
      throw new Error(`${e.message}; the page: ${a ? (await a.text("body")).slice(0, 500) : "none"}`);
    } finally {
      await a?.close();
      form.kill();
    }
  }])),
  /** The main window has the ship; the character's own window is there only beside another program, or alone. */
  async one_ship_at_a_time() {
    const dir = mkdtempSync(join(tmpdir(), "sc-hz-"));
    const a = await fresh({ dir, settings: settings() }), bad = [], more = [];
    const seen = async (name, want, act, ms = 5000) => {
      const eye = spawn("powershell", [...PS, "watch", join(OUT, name), String(ms)], { stdio: ["ignore", "pipe", "inherit"] });
      let said = "";
      eye.stdout.on("data", (d) => (said += d));
      await until("the watch to begin", () => said.includes("ready"));
      await act?.();
      await until("the watch to end", () => eye.exitCode !== null, 60000);
      console.log(`  ${name}\n${said.trim().replace(/^/gm, "    ")}`);
      if (said.includes("overlay (in front)")) bad.push(`${name}: the character took the keyboard`);
      const lines = said.trim().split(/\r?\n/).slice(1), there = (l = "") => l.includes("overlay");
      if (there(lines.at(-1)) !== want) bad.push(`${name}: the character is ${want ? "away" : "there"}`);
      return lines.some(there);
    };
    try {
      await sleep(3000);
      await seen("ship-main-in-front", false);
      await seen("ship-another-program", true, () => more.push(spawn(join(dirname(app), "testwin.exe"), ["In front", tmpdir(), "--front"], { stdio: "ignore" })));
      await seen("ship-main-again", false, () => a.call("open_main", { page: "home" }));
      await seen("ship-main-minimised", true, () => look("state", "none", 6));
      await seen("ship-main-restored", false, () => a.call("open_main", { page: "home" }));
      more.push(table(dir, 12));
      await sleep(1500);
      await a.call("open_main", { page: "home" });
      await sleep(1000);
      if (!(await seen("ship-during-a-task", true, () => order(a, "run Form for each row"), 40000))) bad.push("the character never came while the task worked in another program");
      await seen("ship-main-closed", true, () => click(a, ".tb-win .x"));
      check(!bad.length, bad.join("; "));
    } finally {
      await a.close();
      more.forEach((p) => p.kill());
    }
  },
  async character_bar_and_captions_beside_it() {
    const a = await fresh({ settings: settings() });
    try {
      await sleep(3000);
      a.call("say", { text: "This is a caption beside the main window." }).catch((e) => console.log(`  say: ${e.message}`));
      await sleep(1500);
      look("all", join(OUT, "beside-caption.png"));
      const bar = async (name, act = () => a.call("open_bar"), stays = true) => {
        const eye = spawn("powershell", [...PS, "watch", join(OUT, name), "5000"], { stdio: ["ignore", "pipe", "inherit"] });
        let said = "";
        eye.stdout.on("data", (d) => (said += d));
        await until("the watch to begin", () => said.includes("ready"));
        await sleep(1000);
        await act();
        await until("the watch to end", () => eye.exitCode !== null);
        console.log(`  ${name}\n${said.trim().replace(/^/gm, "    ")}`);
        if (said.includes("overlay (in front)")) return [`${name}: the character took the keyboard`];
        return said.trim().split(/\r?\n/).at(-1).includes("Space Command bar") === stays ? [] : [`${name}: the bar ${stays ? "did not stay" : "stayed"}`];
      };
      const bad = await bar("bar-made-over-main");
      if (look("windows").includes("overlay")) bad.push("two ships while the bar is over the main window");
      await click(a, BOX);
      bad.push(...(await bar("bar-again-over-main")));
      const b = await connect((u) => /bar\.html/.test(u));
      await b.read(`document.querySelector("#q").focus()`);
      await b.send("Input.insertText", { text: "Write me a long plan for a week in the mountains with friends" });
      await key(b, "Enter", "Enter", 13);
      await sleep(3000);
      look("all", join(OUT, "bar-long-answer.png"));
      const page = await b.read(`[innerWidth - document.documentElement.clientWidth, document.documentElement.scrollHeight - innerHeight, innerHeight, document.body.innerText.trim().slice(0, 200)]`);
      console.log(`  the bar with an answer: ${JSON.stringify(page)}`);
      if (page[0] > 0 || page[1] > 0) bad.push("the bar with an answer has a scroll bar or is cut");
      let next;
      const other = spawn(join(dirname(app), "testwin.exe"), ["In front", tmpdir(), "--front"], { stdio: "ignore" });
      try {
        await sleep(1500);
        bad.push(...(await bar("bar-over-another-program")));
        const front = () => (next = spawn(join(dirname(app), "testwin.exe"), ["Another", tmpdir(), "--front"], { stdio: "ignore" }));
        bad.push(...(await bar("bar-when-another-program-comes", front, false)));
      } finally {
        other.kill();
        next?.kill();
      }
      check(!bad.length, bad.join("; "));
      const urls = (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).map((x) => x.url).join(" ");
      check(/bar\.html/.test(urls) && /overlay\.html/.test(urls), `not all windows are there: ${urls}`);
    } finally {
      await a.close();
    }
  },
});
