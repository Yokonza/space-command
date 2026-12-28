// Drives the running app's main window through WebView2's debug port. Dev check only.
// Start the app with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333 first.
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
const out = process.argv[2];
const b = await chromium.connectOverCDP("http://127.0.0.1:9333");
const page = b.contexts().flatMap((c) => c.pages()).find((p) => p.url().includes("index.html") || p.url().endsWith("/"));
const call = (cmd, args = {}) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).then((r) => ({ ok: r ?? null }), (e) => ({ err: String(e) })), [cmd, args]);
await page.evaluate(() => {
  window.__ev = [];
  for (const e of ["state", "mood", "reply", "task", "toast", "heard", "control", "download", "numbers", "asking"])
    window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([e, x.payload])) });
});
const show = (name, r) => console.log(name.padEnd(14), JSON.stringify(r).slice(0, 220));
for (const [c, a] of [
  ["state", {}], ["set", { path: "overlay.background", value: "glass" }], ["set", { path: "overlay.background", value: "pink" }],
  ["set", { path: "control.mode", value: "ask" }], ["hardware", {}], ["mics", {}], ["models", { provider: "claude-code" }],
  ["test", { id: "claude-code" }], ["choose", { role: "brain", id: "claude-code:haiku" }], ["connect", { id: "obsidian", fields: {} }],
  ["memory_save", { note: "Test note from the app check" }], ["memory_list", { query: "" }],
  ["memory_delete", { id: "inbox:Test note from the app check" }], ["routines", {}], ["delete_routine", { name: "../x" }],
  ["ask", { text: "What is two plus two? Answer with one word." }], ["history", { query: "" }], ["usage", {}], ["open_docs", { url: "http://x" }],
  ["pause", { on: true }], ["ask", { text: "hello" }], ["pause", { on: false }], ["say", { text: "Hi there" }], ["talk", { down: true }],
]) show(c, await call(c, a));
await new Promise((r) => setTimeout(r, 500));
const ev = await page.evaluate(() => window.__ev);
console.log("events:", [...new Set(ev.map((e) => e[0]))].join(" "), "| replies:", JSON.stringify(ev.filter((e) => e[0] === "reply" && e[1].done).map((e) => e[1].text)));
if (out) await page.screenshot({ path: out });
await b.close();
