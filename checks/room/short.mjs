// Windows is short of memory: the character's page and the bar's end, and come back when they are wanted. Only inside the test
// room, with little memory of its own: room.ps1 -Release -Memory 4096 -App short.mjs
import { execFileSync, spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { check, connect, fresh, mainDown, PORT, runAll, sleep, until } from "./app.mjs";

const HOLD = 180; // seconds; then the memory is free again, whatever happened
// Fills the memory until Windows gives its signal and keeps it so until both windows are gone. The windows, not the pages, are
// asked: a page that Windows itself ends for want of memory leaves its window standing.
const FILL = `Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class Fill {
  [StructLayout(LayoutKind.Sequential)] public struct M { public uint len, load; public ulong phys, freePhys, page, freePage, virt, freeVirt, ext; }
  [DllImport("kernel32.dll")] static extern bool GlobalMemoryStatusEx(ref M m);
  [DllImport("kernel32.dll")] static extern IntPtr CreateMemoryResourceNotification(int kind);
  [DllImport("kernel32.dll")] static extern bool QueryMemoryResourceNotification(IntPtr h, out bool on);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  static bool There(string t) { return FindWindow(null, t) != IntPtr.Zero; }
  public static void Run(int hold) {
    new Thread(() => { Thread.Sleep(hold * 1000); Environment.Exit(3); }) { IsBackground = true }.Start();
    var bell = CreateMemoryResourceNotification(0); var had = new List<byte[]>(); var rnd = new Random(1);
    var t = Stopwatch.StartNew(); string last = ""; int asked = 0, low = 0;
    while (true) {
      var m = new M(); m.len = (uint)Marshal.SizeOf(typeof(M)); GlobalMemoryStatusEx(ref m);
      bool on; QueryMemoryResourceNotification(bell, out on); asked++; if (on) low++;
      bool o = There("Space Command overlay"), b = There("Space Command bar");
      string now = "signal " + on + ", overlay window " + o + ", bar window " + b;
      if (now != last) { Console.WriteLine((t.ElapsedMilliseconds / 1000.0).ToString("0.0") + " s: " + now + ", free " + (m.freePhys >> 20) + " of " + (m.phys >> 20) + " MB, filled " + had.Count * 16 + " MB"); last = now; }
      if (!o && !b) { Console.WriteLine("both gone; signal on in " + low + " of " + asked + " looks"); return; }
      if (!on && (m.freePage >> 20) > 400) { var a = new byte[16 << 20]; rnd.NextBytes(a); had.Add(a); if ((m.freePhys >> 20) > 300) continue; }
      foreach (var a in had) for (int i = 0; i < a.Length; i += 4096) a[i]++;
      Thread.Sleep(200);
    }
  }
}
'@; [Fill]::Run(${HOLD})`;
const ps = (js) => execFileSync("powershell", ["-NoProfile", "-Command", `${js}; exit 0`], { encoding: "utf8", maxBuffer: 2 ** 26 }).trim();
const weigh = (what) => {
  const all = ps(`Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(space-command|sc-hands)' -or ($_.Name -like 'msedgewebview2*' -and $_.CommandLine -match 'sc-room-') } | ForEach-Object { "$($_.Name -replace '.exe') $([math]::Round($_.PrivatePageCount / 1MB))" }`).split(/\r?\n/).filter(Boolean);
  console.log(`  ${what}: ${all.reduce((s, r) => s + +r.split(" ")[1], 0)} MB = ${all.join(", ")}`);
};
const overlay = (url) => url.includes("overlay.html"), bar = (url) => url.includes("bar.html");
const pages = async () => (await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()).map((p) => p.url);

await runAll({
  async pages_end_when_memory_is_short() {
    process.env.SC_REST_S = "10";
    const settings = { first_run: false, roles: {}, settings_rev: 6, settings: { general: { auto_update: false, start_with_windows: false }, overlay: { hide_when_idle: true } } };
    const a = await fresh({ settings, args: ["--tray"], which: overlay });
    let fill;
    try {
      a.leave();
      await until("the bar made ahead", async () => (await pages()).some(bar));
      await sleep(45000); // both sleep
      weigh("both asleep");
      const file = join(tmpdir(), "fill.ps1");
      writeFileSync(file, FILL);
      fill = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", file], { stdio: ["ignore", "pipe", "inherit"] });
      const ended = new Promise((ok) => fill.on("close", ok)), told = [];
      createInterface({ input: fill.stdout }).on("line", (l) => (told.push(l), console.log(`  ${l}`)));
      const code = await ended;
      check(told.length, "the filling script did not start");
      check(told.some((l) => l.includes("signal True")), `Windows gave no signal in ${HOLD} s: nothing was tested`);
      check(code === 0, `the signal came, but after ${HOLD} s a window still stood`);
      check(process.kill(a.pid, 0), "the app itself ended");
      await sleep(5000);
      weigh("both ended, the memory free again");
      console.log(`  the web engine: ${await pages().then((p) => `still there: ${p.join(", ")}`, () => "ended too")}`);

      let t = Date.now();
      a.start([]); // the one that runs opens its main window
      const main = await connect();
      console.log(`  the main window was back after ${Date.now() - t} ms`);
      await sleep(3000);
      mainDown(); // in front, it says the answer itself and the character does not
      await sleep(1000);
      check(!(await pages()).some((u) => overlay(u) || bar(u)), "a page came back before anything asked for it");
      t = Date.now();
      await main.call("ask", { text: "dark mode" });
      const o = await connect(overlay);
      await until("the answer on the character", async () => /dark/i.test(await o.read("document.body.innerText")) && (await o.read("document.visibilityState")) === "visible", 20000, 20);
      console.log(`  the character was back with its answer ${Date.now() - t} ms after the order`);
      o.leave();
      t = Date.now();
      await main.call("open_bar");
      const b = await connect(bar);
      await until("the bar to have the keyboard", () => b.read("document.visibilityState === 'visible' && document.hasFocus()"), 20000, 20);
      console.log(`  the bar was open ${Date.now() - t} ms after it was asked for`);
      weigh("both back");
    } finally {
      fill?.kill();
      await a.close();
    }
  },
});
