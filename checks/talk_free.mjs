// r33c: watches our own app for `secs` seconds over WebView2's debug port and prints one JSON line: what was heard,
// replied, toasted, the loudest level, the moods, and the settings. node checks/talk_free.mjs <port> <secs>
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";

const [port, secs] = process.argv.slice(2);
const b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const p = b.contexts().flatMap((c) => c.pages()).find((x) => !/bar|overlay|lab/.test(x.url()));
await p.evaluate(() => {
  window.__ev = [];
  for (const e of ["reply", "toast", "heard", "mood", "level"])
    window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([e, x.payload, Date.now()])) });
});
console.error("watching");
await sleep(Number(secs) * 1000);
const ev = await p.evaluate(() => window.__ev);
const call = (c, a = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a]).catch((e) => String(e));
const s = await call("state");
const hist = await call("history", { query: "" });
const last = Array.isArray(hist) && hist[0] ? await call("receipt", { task: hist[0].id }) : null;
const of = (n) => ev.filter(([e]) => e === n).map(([, x]) => x);
const t0 = ev.find(([e, x]) => e === "level" && x > 0.02)?.[2];
// From the last sound at the microphone to the words being final (the decision): r33l.
const heardAt = ev.find(([e, x]) => e === "heard" && x.final)?.[2];
const lastSound = heardAt && ev.filter(([e, x, t]) => e === "level" && x > 0.02 && t < heardAt).pop()?.[2];
console.log(
  JSON.stringify({
    heard: of("heard").filter((h) => h.final).map((h) => h.text),
    replies: of("reply").map((r) => `${r.done ? "done" : "live"}: ${r.text}`),
    toasts: of("toast").map((t) => t.text),
    moods: [...new Set(of("mood").map((m) => m.mood))],
    peak_level: Math.max(0, ...of("level")),
    decision_ms: heardAt && lastSound ? heardAt - lastSound : null,
    first_reply_ms_after_sound: t0 ? (ev.find(([e]) => e === "reply")?.[2] ?? t0) - t0 : null,
    keys_talk: s.settings?.keys?.talk, mode: s.settings?.voice?.mode, speak_replies: s.settings?.voice?.speak_replies,
    history: Array.isArray(hist) ? hist.map((h) => h.text) : hist,
    trace: last?.trace ?? null,
  }),
);
await b.close();
