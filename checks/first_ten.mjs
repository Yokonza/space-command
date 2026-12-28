// The person's first ten minutes (r32g), one step per call: node checks/first_ten.mjs <port> <step> <shots dir> [arg]
// Drives only our own pages over WebView2's debug port (page input, never Windows keys). Prints one JSON line.
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";

const [port, step, shots, arg] = process.argv.slice(2);
const b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const pages = () => b.contexts().flatMap((c) => c.pages());
const main = async () => {
  for (let i = 0; i < 100; i++, await sleep(200)) {
    const p = pages().find((x) => /index\.html|tauri\.localhost\/?(#|$)/.test(x.url()) && !/bar|overlay|lab/.test(x.url()));
    if (p) return p;
  }
  throw new Error(`no main page in ${pages().map((p) => p.url())}`);
};
const call = (p, c, a = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [c, a]);
const shot = (p, name) => p.screenshot({ path: `${shots}/${name}.png` });
const until = async (ok, ms) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(300)) if (await ok()) return true;
  return false;
};
const listen = (p) =>
  p.evaluate(() => {
    window.__ev = window.__ev ?? [];
    if (window.__on) return;
    window.__on = 1;
    for (const e of ["reply", "toast", "card", "notice"])
      window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([e, x.payload])) });
  });
const events = (p) => p.evaluate(() => window.__ev);

const steps = {
  // First start: the welcome shows; setup is skipped with "Set up later".
  async skip() {
    const p = await main();
    await p.locator('[aria-label="Set up Space Command"]').waitFor({ timeout: 30000 });
    await shot(p, "1-welcome");
    await p.getByRole("button", { name: "Set up later" }).click();
    await p.locator('[aria-label="Set up Space Command"]').waitFor({ state: "detached", timeout: 5000 });
    await sleep(600);
    await shot(p, "2-home-after-skip");
    const s = await call(p, "state");
    return { first_run: s.first_run, brain: s.roles.brain, setup: await p.locator(".setup-i").allInnerTexts() };
  },
  // Connections > AI models > Ollama: its address typed, Connect; the green line, the brain, the setup tick.
  async connect() {
    const p = await main();
    await listen(p);
    await p.locator('nav.side button[aria-label="Connections"]').click();
    await p.locator('[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("AI models")').click();
    await p.locator('.ccard:has-text("Ollama")').first().click();
    const d = p.getByRole("dialog", { name: "Ollama" });
    // The address is optional, so it waits under More options, as a person finds it.
    await d.locator("summary:has-text('More options')").click();
    await d.locator("input:visible").first().fill(arg);
    await d.locator('.sheet-actions button:text-is("Connect")').click();
    const line = d.locator('p[role="status"].cs-msg');
    await line.waitFor({ timeout: 20000 });
    await sleep(800);
    await shot(p, "3-ollama-connected");
    const s = await call(p, "state");
    const green = (await line.getAttribute("class")).includes("ok"), said = await line.innerText();
    await p.keyboard.press("Escape");
    await d.waitFor({ state: "detached", timeout: 3000 }).catch(() => {});
    await sleep(300);
    await shot(p, "4-setup-card");
    const ticked = await p.locator(".setup-i.done").allInnerTexts();
    const title = await p.locator(".bulb").locator("..").innerText().catch(() => "");
    return { green, line: said, closed_by_escape: !(await d.isVisible()), brain: s.roles.brain, ticked, title, toasts: (await events(p)).filter(([e]) => e === "toast").map(([, x]) => x.text) };
  },
  // One request in the person's words; its final reply.
  async ask() {
    const p = await main();
    await listen(p);
    await p.evaluate(() => (window.__ev = []));
    await call(p, "ask", { text: arg });
    const ok = await until(async () => (await events(p)).some(([e, x]) => e === "reply" && x.done), 60000);
    await sleep(400);
    await shot(p, `5-asked-${arg.split(" ").slice(0, 3).join("-")}`);
    const ev = await events(p);
    const s = await call(p, "state");
    return { ok, replies: ev.filter(([e, x]) => e === "reply" && x.done).map(([, x]) => x.text), text_size: s.settings.overlay.text_size };
  },
  // Waits for the reminder: a card, notice or toast with its words.
  async reminder() {
    const p = await main();
    await listen(p);
    const t0 = Date.now();
    await p.evaluate(() => (window.__ev = []));
    const ok = await until(async () => (await events(p)).some(([e, x]) => e === "toast" && JSON.stringify(x).includes(`Reminder: ${arg}`)), 150000);
    await shot(p, "6-reminder");
    return { came: ok, after_s: Math.round((Date.now() - t0) / 1000), seen: (await events(p)).map(([e, x]) => `${e}: ${JSON.stringify(x).slice(0, 120)}`) };
  },
  // The tray's Quit runs the same `end` as this command.
  async quit() {
    const p = await main();
    p.evaluate(() => window.__TAURI_INTERNALS__.invoke("quit")).catch(() => {});
    await sleep(500);
    return { quit: true };
  },
  // After the second start: everything still there.
  async after() {
    const p = await main();
    await sleep(1500);
    await shot(p, "7-after-restart");
    const s = await call(p, "state");
    const sched = await call(p, "schedules_list").catch((e) => String(e));
    const hist = await call(p, "history", { query: "" }).catch((e) => String(e));
    return { first_run: s.first_run, brain: s.roles.brain, ollama: s.connections.ollama?.status, text_size: s.settings.overlay.text_size, history: Array.isArray(hist) ? hist.map((h) => h.text) : hist, schedules: sched, ticked: await p.locator(".setup-i.done").allInnerTexts() };
  },
};

let out;
try {
  out = await steps[step]();
} catch (e) {
  out = { fail: String(e.message ?? e).slice(0, 400) };
}
console.log(JSON.stringify(out));
if (step !== "quit") await b.close().catch(() => {});
process.exit(0);
