// Drives the INSTALLED app's real windows over WebView2's debug port. Called by checks/installed.py, one step per call.
// node checks/installed_ui.mjs <port> <step> [text]   prints one JSON line. Mouse and keys go to the page only (CDP), never to Windows.
import { chromium } from "file:///D:/build/space-command/ui/node_modules/playwright-core/index.mjs";

const [port, step, arg] = process.argv.slice(2);
const b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
const pages = () => b.contexts().flatMap((c) => c.pages());
const find = async (part, ms = 15000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) {
    const p = pages().find((x) => x.url().includes(part));
    if (p) return p;
  }
  throw new Error(`no page ${part}`);
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const main = async () => pages().find((p) => !/bar\.html|overlay\.html|character-lab/.test(p.url()));
const call = (p, cmd, args = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
const errors = [];
const watch = (p) => {
  p.on("pageerror", (e) => errors.push(`${p.url().split("/").pop()}: ${e.message}`.slice(0, 200)));
  p.on("console", (m) => m.type() === "error" && errors.push(`${p.url().split("/").pop()}: ${m.text()}`.slice(0, 200)));
};
// Replies from the app, heard in page p.
const listen = (p) =>
  p.evaluate(() => {
    window.__ev = [];
    if (window.__on) return;
    window.__on = 1;
    for (const e of ["reply", "task", "toast"])
      window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([e, x.payload])) });
  });
const done = async (p, ms) => {
  const t0 = Date.now();
  for (; Date.now() - t0 < ms; await sleep(300)) {
    const ev = await p.evaluate(() => window.__ev);
    if (ev.some(([e, x]) => e === "reply" && x.done)) return { ms: Date.now() - t0, replies: ev.filter(([e, x]) => e === "reply" && x.done).map(([, x]) => x.text), toasts: ev.filter(([e]) => e === "toast").map(([, x]) => x.text ?? x) };
  }
  return { ms: null, replies: [], timeout: true };
};
const click = async (p, sel, ms = 5000) => {
  const l = p.locator(sel).first();
  try {
    await l.waitFor({ state: "visible", timeout: ms });
    await l.click({ timeout: ms });
  } catch {
    throw new Error(`cannot click ${sel}`);
  }
};
const has = (p, sel) => p.locator(sel).first().isVisible().catch(() => false);
// The character's middle in the overlay page, from the same numbers the overlay lays itself out with.
const logo = async (o) => {
  const s = await call(o, "state");
  return o.evaluate((ov) => ({ x: ov.x * innerWidth, y: ov.y * innerHeight + ov.character_size * 1.4 * 0.56 }), s.settings.overlay);
};
// Escape inside the open sheet, as a person would.
const shut = async (p) => {
  await p.locator('[role="dialog"]').last().press("Escape");
  await p.locator(".scrim").waitFor({ state: "detached", timeout: 3000 });
};
const nav = (p, label) => click(p, `${label === "Settings" ? ".top" : "nav.side"} button[aria-label="${label}"]`);

const steps = {
  async setup() {
    const p = await main();
    watch(p);
    const seen = [];
    await p.locator('[aria-label="Set up Space Command"]').waitFor({ timeout: 20000 });
    seen.push("setup shown");
    for (let i = 0; i < 2; i++) await click(p, '.fr-foot button:has-text("Continue")'); // past Try it and Access
    // Choose AI: a coding agent found on this PC, Claude Code with haiku, picked the way a person would.
    await click(p, '[role="radio"]:has-text("Coding agent on this PC")', 10000).catch(async (e) => {
      const radios = await p.locator('[role="radio"]').allInnerTexts();
      throw new Error(`${e.message}; radios ${JSON.stringify(radios.map((r) => r.split("\n")[0]))}; found ${Object.keys((await call(p, "state")).connections)}`);
    });
    const agents = p.locator('[role="group"][aria-label="Coding agents on this PC"]');
    const cc = agents.locator('[role="group"][aria-label="Claude Code"]');
    await click(cc, 'button[aria-label^="Claude Code model"]'); // also waits for the panel to come in
    const offered = await agents.locator("strong").allInnerTexts();
    const models = await p.locator('[role="option"]').allInnerTexts();
    await p.getByRole("option", { name: "haiku", exact: true }).click({ timeout: 5000 });
    await click(cc, 'button:text-is("Use as thinking AI")');
    for (let i = 0; i < 20 && (await call(p, "state")).roles.brain !== "claude-code:haiku"; i++) await sleep(250);
    const in_use_setup = await cc.locator('span:has-text("In use:")').innerText().catch(() => "");
    await click(p, 'button:has-text("Continue")');
    await click(p, 'button:has-text("Skip")');
    await click(p, 'button:has-text("Open workspace")');
    await p.locator('[aria-label="Set up Space Command"]').waitFor({ state: "detached", timeout: 5000 });
    seen.push("setup finished");
    // Connections > Agents > Claude Code > Connect, the way a person would.
    await nav(p, "Connections");
    await click(p, '[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("Agents")');
    await click(p, '.ccard:has-text("Claude Code")');
    // Found on this PC already ("Installed, not tried yet"): a person presses Test; otherwise Connect.
    await click(p, '.sheet-actions button:text-is("Test"), .sheet-actions button:text-is("Connect")');
    for (let i = 0; i < 120 && /installed|testing/.test((await call(p, "state")).connections["claude-code"]?.status ?? "testing"); i++) await sleep(500);
    const roles = await p.locator(".cs-roles button").allInnerTexts();
    const in_use_agents = await p.locator('[role="dialog"] span:has-text("In use:")').innerText().catch(() => "");
    await shut(p);
    const s = await call(p, "state");
    return { seen, offered, models, in_use_setup, in_use_agents, claude_code_buttons: roles, brain: s.roles.brain, conn: s.connections["claude-code"], ...(await steps.home()) };
  },

  // What Home and the title bar say about the thinking AI.
  async home() {
    const p = await main();
    await nav(p, "Home");
    await sleep(400);
    const thinks = await p.locator('.kv > div:has(span:text-is("Thinks")) span').nth(1).innerText().catch(() => "");
    const title = await p.locator(".bulb").locator("..").innerText().catch(() => "");
    return { thinks, title: title.trim(), status: (await call(p, "state")).connections["claude-code"]?.status };
  },

  async pages() {
    const p = await main();
    watch(p);
    const visited = [];
    for (const n of ["Home", "Work", "Memory", "History"]) (await nav(p, n), await sleep(400), visited.push(n));
    await nav(p, "Connections");
    for (const k of ["Apps", "AI models", "Voice", "Agents"]) {
      await click(p, `[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("${k}")`);
      await sleep(300);
      visited.push(`Connections/${k}`);
      if (k === "AI models" || k === "Voice") {
        await click(p, '[role="radiogroup"][aria-label="Where it runs"] [role="radio"]:has-text("On this PC")');
        await sleep(300);
        visited.push(`Connections/${k}/library (${await p.locator(".srow, .row").count()} rows)`);
      }
    }
    await nav(p, "Settings");
    for (const sec of ["General", "Look", "Character and captions", "Voice", "Shortcuts", "Control and safety", "Privacy", "Limits", "About"]) {
      await click(p, `nav[aria-label="Settings sections"] button:has-text("${sec}")`);
      await sleep(250);
      visited.push(`Settings/${sec}`);
    }
    const s0 = await call(p, "state");
    const look = {};
    await click(p, 'nav[aria-label="Settings sections"] button:has-text("Look")');
    for (const t of ["Day", "Night", "Dusk", "System"]) {
      await click(p, `[role="radiogroup"][aria-label="Theme"] [role="radio"]:has-text("${t}")`);
      await sleep(300);
      look[t] = (await call(p, "state")).settings.look.theme;
    }
    const glass = p.locator('[role="switch"][aria-label="Glass"]');
    await glass.click();
    await sleep(300);
    look.glass_off = (await call(p, "state")).settings.look.glass;
    await glass.click();
    await sleep(300);
    look.glass_on = (await call(p, "state")).settings.look.glass;
    await click(p, 'nav[aria-label="Settings sections"] button:has-text("Character and captions")');
    for (const f of ["Georgia", "Cascadia Code", "Geist"]) {
      await click(p, 'button[aria-label^="Caption font"]');
      await click(p, `[role="option"]:has-text("${f}")`);
      await sleep(200);
      look[`font_${f}`] = (await call(p, "state")).settings.overlay.font;
    }
    const size = p.locator('input[aria-label="Caption text size"]');
    for (const v of ["16", "40", "25"]) {
      await size.fill(v);
      await sleep(200);
      look[`size_${v}`] = (await call(p, "state")).settings.overlay.text_size;
    }
    // Acting needs the Act mode; a person sets it here.
    await click(p, 'nav[aria-label="Settings sections"] button:has-text("Control and safety")');
    await click(p, '[role="radiogroup"][aria-label="Usual mode"] [role="radio"]:has-text("Act")');
    await sleep(300);
    const s1 = await call(p, "state");
    await shut(p);
    await nav(p, "Home");
    return { visited, look, mode: s1.settings.control.mode, takeover: s1.settings.control.takeover, start_with_windows: s0.settings.general.start_with_windows };
  },

  // Typed into the Home page's own text box.
  async ask() {
    const p = await main();
    watch(p);
    await nav(p, "Home");
    await listen(p);
    const box = p.locator('textarea[aria-label="Ask Space Command"]');
    await box.fill(arg);
    await box.press("Enter");
    const r = await done(p, 180000);
    await sleep(500);
    const s = (await call(p, "state")).settings;
    return { ...r, background: s.overlay.background, replies_shown: s.overlay.replies, speak: s.voice.speak_replies };
  },

  // Clicks the logo, which opens the typing bar, and types there.
  async bar() {
    const o = await find("overlay.html");
    watch(o);
    await listen(o);
    const at = await logo(o);
    await o.mouse.click(at.x, at.y);
    const bar = await find("bar.html", 8000);
    watch(bar);
    const q = bar.locator("#q");
    await q.waitFor({ state: "visible", timeout: 8000 });
    await q.fill(arg);
    await q.press("Enter");
    return done(o, 180000);
  },

  // Right-click the logo and pick a menu item by its data-a.
  async menu() {
    const o = await find("overlay.html");
    watch(o);
    const at = await logo(o);
    await o.mouse.click(at.x, at.y, { button: "right" });
    await o.locator(`[role="menu"] button[data-a="${arg.split("=")[0]}"]${arg.includes("=") ? `[data-v="${arg.split("=")[1]}"]` : ""}`).click({ timeout: 4000 });
    await sleep(500);
    if (arg === "quit") return { quit: true };
    const s = await call(o, "state");
    await o.keyboard.press("Escape");
    return { hidden: s.hidden, paused: s.paused, background: s.settings.overlay.background };
  },

  async state() {
    const s = await call(await main(), "state");
    return { hidden: s.hidden, paused: s.paused, first_run: s.first_run, roles: s.roles, settings: s.settings };
  },

  async call() {
    const [c, a] = JSON.parse(arg);
    return { ok: (await call(await main(), c, a)) ?? null };
  },
};

let out;
try {
  out = await steps[step]();
} catch (e) {
  out = { fail: String(e.message ?? e).split("\n")[0].slice(0, 300) };
}
console.log(JSON.stringify({ ...out, errors }));
if (step !== "menu" || arg !== "quit") await b.close().catch(() => {});
process.exit(0);
