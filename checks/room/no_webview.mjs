// The app on a PC without WebView2, only inside the test room (room.ps1 -App no_webview.mjs), which has none of its own: a
// plain box says so and the app ends without a panic; at sign-in it says so once a day. Any other failed start says why too.
import { spawn, execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { app, check, runAll, sleep, until } from "./app.mjs";

const TYPES = `Add-Type 'using System; using System.Text; using System.Runtime.InteropServices; public class Box {
  delegate bool Each(IntPtr w, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetDlgItemText(IntPtr w, int id, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
  public static string Read(uint of, bool ok) { string found = "";
    EnumWindows((w, p) => { uint pid; GetWindowThreadProcessId(w, out pid); var c = new StringBuilder(99); GetClassName(w, c, 99);
      if (pid != of || c.ToString() != "#32770") return true;
      var t = new StringBuilder(2000); GetDlgItemText(w, 65535, t, 2000); found = t.ToString();
      if (ok) PostMessage(w, 0x10, IntPtr.Zero, IntPtr.Zero);
      return false; }, IntPtr.Zero); return found; } }';`;
/** The text of the box of this process, and with `ok` the box is answered. */
const box = (pid, ok = false) => execFileSync("powershell", ["-NoProfile", "-Command", `${TYPES} [Box]::Read(${pid}, $${ok})`], { encoding: "utf8" }).trim();

function start(dir, args = [], more = {}) {
  const env = { ...process.env, SC_APP_DATA: join(dir, "app"), SC_HANDS_DATA: join(dir, "hands"), ...more };
  if (!more.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER) delete env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER;
  const p = spawn(app, args, { env, stdio: ["ignore", "inherit", "pipe"] });
  p.said = "";
  p.stderr.on("data", (d) => (p.said += d));
  return p;
}
const ended = (p) => until("the app to end", () => p.exitCode !== null).then(() => p.exitCode);

await runAll({
  async a_box_says_that_webview2_is_missing_and_at_sign_in_once_a_day() {
    const dir = mkdtempSync(join(tmpdir(), "sc-room-"));
    for (const args of [["--tray"], []]) {
      const p = start(dir, args);
      try {
        const text = await until("the box", () => box(p.pid));
        console.log(`  box: ${text}`);
        check(text.startsWith("Space Command needs WebView2"), "another box");
        box(p.pid, true);
        check((await ended(p)) === 0, `ended with ${p.exitCode}: ${p.said}`);
        check(!p.said.includes("panicked"), p.said);
      } finally {
        p.kill();
      }
    }
    const again = start(dir, ["--tray"]);
    try {
      check((await ended(again)) === 0 && !again.said, `the second sign-in: ${again.exitCode} ${again.said}`);
    } finally {
      again.kill();
    }
  },
  async another_failed_start_says_why() {
    const dir = mkdtempSync(join(tmpdir(), "sc-room-"));
    // A damaged WebView2: it is found, but its program is gone.
    const dll = "EBWebView/x64/EmbeddedBrowserWebView.dll";
    mkdirSync(join(dir, "half/EBWebView/x64"), { recursive: true });
    copyFileSync(join(process.env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER, dll), join(dir, "half", dll));
    const p = start(dir, [], { WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: join(dir, "half") });
    try {
      const text = await until("the box", () => box(p.pid)).catch((e) => {
        const seen = execFileSync("powershell", ["-NoProfile", "-Command", "Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -or $_.Name -match 'webview' } | ForEach-Object { \"$($_.Id) $($_.Name) [$($_.MainWindowTitle)]\" }"], { encoding: "utf8" });
        throw new Error(`${e.message}; the app (${p.pid}) ended: ${p.exitCode}, said: ${p.said}; open:\n${seen}`);
      });
      console.log(`  box: ${text}`);
      check(text.startsWith("Space Command could not start: "), "another box");
      box(p.pid, true);
      check((await ended(p)) === 1, `ended with ${p.exitCode}`);
      await sleep(500);
    } finally {
      p.kill();
    }
  },
});
