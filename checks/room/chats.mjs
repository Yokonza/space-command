// The chat pages of checks/pages in an Edge of their own, for the scripts here that need a chat (test room only).
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { until } from "./app.mjs";

const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";

/** The app takes a chat in a browser only at the address of a chat site, so our pages stand at one. Nothing goes there: every
 *  request of the page is answered here, from our own files, and the room has no network. */
const SITE = { "chat-d.html": "https://discord.com/channels/@me/1", "chat-i.html": "https://www.instagram.com/direct/t/1/" };

/** Opens `url` in the Edge at `port` and goes on answering its requests until the returned socket is closed. */
async function serve(port, url, start) {
  const page = await until("Edge", async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === "page"), 90000);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = () => no(new Error("no connection to Edge")))));
  let id = 0;
  const elsewhere = [];
  const send = (method, params = {}) => ws.send(JSON.stringify({ id: ++id, method, params }));
  ws.onmessage = (m) => {
    const { method, params } = JSON.parse(m.data);
    if (method !== "Fetch.requestPaused") return;
    const at = params.request.url, file = at.split("#")[0] === url ? start : at.endsWith("/chat.js") ? "chat.js" : "", ours = !!file;
    if (!ours && params.resourceType === "Document") elsewhere.push(at);
    send("Fetch.fulfillRequest", { requestId: params.requestId, responseCode: ours ? 200 : 404, responseHeaders: [{ name: "content-type", value: file.endsWith(".js") ? "text/javascript" : "text/html" }], body: ours ? readFileSync(join(import.meta.dirname, "../pages", file)).toString("base64") : "" });
  };
  send("Fetch.enable");
  send("Page.navigate", { url });
  return { close: () => ws.close(), send, elsewhere };
}

const POLICY = ["HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge", "/v", "FavoritesBarEnabled", "/f"];

/** The chat page in an Edge of its own. Its debug port only opens a chat before the order and reads the counter after it.
 *  `favorites`: Edge shows its favorites bar with these in it; with none, its hint "Manage favorites now" stands there. `high`: the window. */
export async function chat(file, open, url = SITE[file], port = 9444, favorites, high = 800) {
  const dir = mkdtempSync(join(tmpdir(), "sc-chat-"));
  if (favorites) {
    execFileSync("reg", ["add", ...POLICY, "/t", "REG_DWORD", "/d", "1"], { stdio: "ignore" });
    const folder = (id, children) => ({ id, name: "", type: "folder", children });
    mkdirSync(join(dir, "Default"));
    writeFileSync(join(dir, "Default/Bookmarks"), JSON.stringify({ version: 1, roots: { bookmark_bar: folder("1", favorites.map((name, i) => ({ id: `${i + 10}`, name, type: "url", url: `https://favorite.example/${name}` }))), other: folder("2", []), synced: folder("3", []) } }));
  }
  const p = spawn(EDGE, ["--app=about:blank", `--user-data-dir=${dir}`, `--remote-debugging-port=${port}`, "--edge-skip-compat-layer-relaunch", "--no-first-run", "--no-default-browser-check", "--disable-sync", `--window-size=1000,${high}`, "--window-position=120,40"], { stdio: "ignore" });
  const read = async (js) => {
    const all = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter((x) => x.type === "page"), page = all.find((x) => x.url.startsWith(url));
    if (!page) throw new Error(`the chat page is gone, Edge shows ${all.map((x) => x.url)}`);
    const ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = () => no(new Error("no connection to the chat page")))));
    try {
      return await new Promise((ok, no) => {
        setTimeout(() => no(new Error("the chat page gave no answer")), 10000);
        ws.onmessage = (m) => { const { result: r } = JSON.parse(m.data); r.exceptionDetails ? no(new Error(r.result.description)) : ok(r.result.value); };
        ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: js, returnByValue: true } }));
      });
    } finally {
      ws.close();
    }
  };
  let served;
  const close = async () => {
    served?.close();
    p.kill();
    if (favorites) execFileSync("reg", ["delete", ...POLICY], { stdio: "ignore" });
    await until("Edge to end", () => fetch(`http://127.0.0.1:${port}/json`).then(() => false, () => true));
  };
  try {
    served = await serve(port, url, file);
    await until("the chat page", () => read("typeof PEOPLE === 'object' && document.readyState === 'complete'"), 90000);
    // When each message was counted, by the title a person sees.
    await read(`window.__when = []; new MutationObserver(() => { while (__when.length < sent.length) __when.push(Date.now()); }).observe(document.querySelector("title"), { childList: true }); 1`);
    if (open) {
      await read(`[...document.querySelectorAll("nav a")].find((a) => a.textContent === ${JSON.stringify(open)}).click(), 1`);
      await until(`${open}'s chat`, () => read(`who === ${JSON.stringify(open)}`));
    }
  } catch (e) {
    await close();
    throw e;
  }
  return { read, close, send: (...a) => served.send(...a), front: () => served.send("Page.bringToFront"), elsewhere: () => served.elsewhere, state: async () => JSON.parse(await read("JSON.stringify({ sent, who, text, when: __when, title: document.title })")) };
}

/** The window in front and the chat page as Windows describes them, for the cause of a red order. */
export const windowsSees = () => execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes; Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();'; $f = [Windows.Automation.AutomationElement]::FromHandle([W.U]::GetForegroundWindow()); "in front: $($f.Current.ClassName) | $($f.Current.Name)"; $all = [Windows.Automation.Condition]::TrueCondition; foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $all)) { if ($w.Current.Name -like 'Chat *') { "window: $($w.Current.Name)"; foreach ($e in $w.FindAll('Descendants', $all)) { $c = $e.Current; "$($c.ControlType.ProgrammaticName -replace 'ControlType.') | $($c.Name) | $($c.BoundingRectangle) | enabled $($c.IsEnabled) | off screen $($c.IsOffscreen)" } } }`], { encoding: "utf8", maxBuffer: 2 ** 26, timeout: 60000 });

/** Our main window down and the chat in front, as Windows lets only the program do that had the last key. For a start that failed. */
export const pushFront = (title) => execFileSync("powershell", ["-NoProfile", "-Command", `Add-Type -Name P -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h); [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, int f, IntPtr e);'; $h = @(Get-Process msedge | Where-Object { $_.MainWindowTitle -like '${title}*' })[0].MainWindowHandle; "minimised in front: $([W.P]::IsIconic([W.P]::GetForegroundWindow())); chat window: $h"; [W.P]::keybd_event(18, 0, 0, [IntPtr]::Zero); [W.P]::keybd_event(18, 0, 2, [IntPtr]::Zero); "taken: $([W.P]::SetForegroundWindow($h))"`], { encoding: "utf8", timeout: 60000 }).trim().replace(/\r?\n/g, "; ");

/** Escape twice as from the keyboard, once `at` comes; the answer is when the second one was done. Loading takes a moment, so ask early. */
export const escapeTwice = (at) => new Promise((ok, no) => {
  const p = spawn("powershell", ["-NoProfile", "-Command", `Add-Type -Name K -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, int f, IntPtr e);'; [void][Console]::In.ReadLine(); foreach ($i in 1, 2) { [W.K]::keybd_event(27, 1, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 30; [W.K]::keybd_event(27, 1, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 150 }; [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()`], { stdio: ["pipe", "pipe", "inherit"] });
  let out = "";
  p.stdout.on("data", (d) => (out += d));
  p.once("exit", (code) => (code ? no(new Error("Escape was not pressed")) : ok(+out.trim())));
  at.then(() => p.stdin.write("\n"));
});

/** From now on every change of the window in front and of our bar, as [ms, "front" | "bar", what]. `end` stops it and gives them. */
export async function watch() {
  const rows = [], file = join(mkdtempSync(join(tmpdir(), "sc-watch-")), "watch.ps1");
  writeFileSync(file, `Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Threading;
public class W {
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  public static void Run() {
    string front = null, bar = null;
    while (true) {
      var s = new StringBuilder(300); GetWindowText(GetForegroundWindow(), s, 300);
      IntPtr h = FindWindow(null, "Space Command bar"); string b = h != IntPtr.Zero && IsWindowVisible(h) ? "shown" : "hidden";
      long t = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
      if (s.ToString() != front) Console.WriteLine(t + "\tfront\t" + (front = s.ToString()));
      if (b != bar) Console.WriteLine(t + "\tbar\t" + (bar = b));
      Thread.Sleep(5);
    }
  }
}
'@
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[W]::Run()`);
  const p = spawn("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", file], { stdio: ["ignore", "pipe", "inherit"] });
  createInterface({ input: p.stdout }).on("line", (l) => { const [t, what, v] = l.split("\t"); rows.push([+t, what, v]); });
  await until("the watcher", () => rows.length > 1);
  return { end: () => (p.kill(), rows) };
}
