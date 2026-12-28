// r36j: every page and state of the UI on three screens, light and dark, with a small audit (contrast, cut text, small
// targets, sideways scroll, names) and a check that nothing draws while idle. Headless Edge with its own temp profile
// and our own dev server on port 5211; nothing on the desktop is shown, read or touched.
//   node checks/r36j_shots.mjs before|after [filter] [--max] [--themes=light,dark,purple] [--screens=small,mid,4k] [--reduced] [--idle] [--lang=bn,ar]
//   --lang=pseudo draws every sentence that goes through t() in ⟦ ⟧ and lists the ones without (r36m).
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2), flag = (n) => args.find((a) => a.startsWith(`--${n}`))?.split("=")[1] ?? args.includes(`--${n}`);
const [tag = "after", only = ""] = args.filter((a) => !a.startsWith("--"));
const OUT = join(process.env.SHOTS ?? "D:/build/logs/ui-shots", tag);
mkdirSync(OUT, { recursive: true });
const PORT = Number(process.env.PORT ?? 5211), URL = `http://127.0.0.1:${PORT}/`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// The work area in CSS pixels (48 px taskbar). The main window starts at 70 % of it (place_main in app/src/main.rs).
const SCREENS = { small: [1366, 720, 1], mid: [1536, 816, 1.25], "4k": [1920, 1032, 2] };

const owner = { first_run: false, roles: { brain: "this-pc:qwen3.5-4b", vision: null, hear: "whisper-small", speak: null, code: null }, connections: {}, downloads: {} };
const busy = { ...owner, connections: { openai: { status: "ready", message: "Connection works", tested: "2026-12-22T09:12:00Z" }, gemini: { status: "reconnect", message: "The key was refused. Check it and try again." }, "claude-code": { status: "installed", message: "Found on this PC. Not tried yet." }, github: { status: "ready", message: "", tested: "2026-12-22T09:12:00Z" }, "windows-voices": { status: "ready", message: "" }, ollama: { status: "offline", message: "Ollama is not running." } } };
const got = (status, extra = {}) => ({ done: 40, total: 100, status, ...extra });
const fresh = { first_run: true };
const LONG = "Rename every screenshot on the desktop by the date it was taken, then move them into Pictures, in one folder for each month of last year";
const emit = (list) => (p) => p.evaluate((l) => l.forEach(([e, v]) => globalThis.__fake.emit(e, v)), list);
const task = (o) => ["task", { id: "L", title: LONG, status: "running", step: 1, steps: 5, detail: "Reading the names of 214 files", ...o }];
const steps = [task({}), task({ step: 2, proven: true, detail: "Sorting them by date" }), task({ step: 3, detail: "Moving C:\\Users\\you\\Desktop\\Screenshots from last year\\Screenshot 2025-02-17 at 09.41.22.png into Pictures" })];
const say = (text, done = false) => ["reply", { id: "L", text, done }];
// A button's name in the language of the page: the table's words, or ours in the brackets of --lang=pseudo.
const TABLES = {};
const inLang = (l, name) => {
  if (!l) return name;
  if (l === "pseudo") return typeof name === "string" ? name : new RegExp(name.source.replace(/\^/g, "^⟦?").replace(/\$/g, "⟧?$"));
  const table = (TABLES[l] ??= JSON.parse(readFileSync(join(ROOT, `ui/src/lang/${l}.json`), "utf8")));
  if (typeof name === "string") {
    if (table[name]) return table[name];
    for (const [k, v] of Object.entries(table)) { // "Edit Tidy downloads" is "Edit {name}" with a name in it
      const m = k.includes("{name}") && k !== "{name}" && !/\{(?!name)/.test(k) && new RegExp(`^${k.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace("{name}", "(.+)")}$`).exec(name);
      if (m) return new RegExp(v.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace("{name}", `\u2068?${m[1]}\u2069?`));
    }
    return name;
  }
  const got = Object.keys(table).filter((k) => !k.includes("{") && name.test(k)).map((k) => table[k].replace(/[.*+?^$()|[\]\\]/g, "\\$&"));
  return got.length ? new RegExp(`^(${got.join("|")})|${name.source}`, name.flags) : name;
};
const click = (role, name, o) => (p) => p.getByRole(role, { name: inLang(p.lang, name), ...o }).first().click();
const box = (p, name) => p.getByLabel(inLang(p.lang, name));
const seq = (...f) => async (p) => { for (const x of f) await x(p), await sleep(350); };
const next = (n) => seq(...Array.from({ length: n }, () => click("button", /^(Start|Continue)$/)));
const down = (sel) => (p) => p.evaluate((s) => { const e = document.querySelector(s); e.scrollTop = e.scrollHeight; }, sel);
const LONGS = { history: Array.from({ length: 14 }, (_, i) => ({ id: `h${i}`, text: i % 3 ? "What is using my disk space?" : LONG, when: new Date(Date.now() - i * 4e7).toISOString(), outcome: ["Verified", "Applied", "Explained", "Partial", "Canceled", "Unknown"][i % 6], ms: 1234 * (i + 1), usd: i % 2 ? 0 : 0.0123 * i })) };
const set = (settings) => ({ ...owner, settings });

const MAIN = [
  ["fr1-welcome", { seed: fresh }],
  ["fr2-ai", { seed: fresh, act: next(1) }],
  ["fr2-ai-cloud", { seed: fresh, act: seq(next(1), click("radio", /Online/), click("button", /Provider/), click("option", "OpenAI")) }],
  ["fr2-ai-loading", { seed: { ...fresh, downloads: { "qwen3.5-2b": got("downloading"), "qwen3.5-4b": got("downloading") } }, act: next(1) }],
  ["fr2-ai-failed", { seed: { ...fresh, connections: { "claude-code": { status: "installed", message: "" } }, downloads: { "qwen3.5-2b": got("failed", { message: "Not enough room: 3.2 GB needed, 1.1 GB free on C:." }) } }, act: seq(next(1), click("radio", /On this PC/)) }],
  ["fr3-voice", { seed: fresh, act: next(2) }],
  ["fr3-voice-note", { seed: fresh, act: seq(next(2), click("button", "Hear a sample voice"), down(".fr-stage")) }],
  ["fr4-practice", { seed: fresh, act: next(3) }],
  ["fr4-practice-guide", { seed: fresh, act: seq(next(3), click("button", /Guide/), () => sleep(700)) }],
  ["fr4-practice-done", { seed: fresh, act: seq(next(3), click("button", "Apply it"), () => sleep(1900)) }],
  ["fr5-yours", { seed: fresh, act: next(4) }],
  ["fr5-yours-ask", { seed: fresh, act: seq(next(4), click("radio", "Ask first"), down(".fr-stage")) }],
  ["home", { seed: owner }],
  ["home-no-ai", { seed: { first_run: false } }],
  ["home-running", { seed: owner, act: emit([...steps, say("I found 214 screenshots. I am renaming them now, oldest first.")]) }],
  ["home-waiting", { seed: owner, act: emit([...steps, task({ step: 3, status: "waiting", detail: "Waiting for your answer" })]) }],
  ["home-done", { seed: owner, act: seq(emit([...steps, say("Done. The 214 screenshots are renamed and in Pictures.", true), task({ step: 5, status: "done", detail: "", outcome: "Verified" })]), () => sleep(1100)) }],
  ["home-failed", { seed: owner, act: emit([...steps, task({ step: 3, status: "failed", detail: "Pictures is full: 0 bytes free on C:. Free some room, then try again." })]) }],
  ["home-stopped", { seed: owner, act: emit([...steps, task({ step: 3, status: "stopped", detail: "Stopped by you." })]) }],
  ["home-cards", { seed: owner, act: emit([["card", { title: "Codex finished: fix the login test", text: "The test failed because the clock was read twice. I read it once and the suite passes, 212 of 212." }], ["toast", { text: "Saved Morning brief.", kind: "ok" }], ["toast", { text: "Could not reach Claude. Check your internet connection, then try again.", kind: "error" }]]) }],
  ["home-paused", { seed: owner, act: click("button", "Pause") }],
  ["home-long", { seed: { ...owner, roles: { ...owner.roles, brain: "openrouter:meta-llama/llama-3.3-70b-instruct:free", speak: "piper-lessac-medium" } }, run: LONGS, act: (p) => box(p, "Ask Space Command").fill(LONG + ". " + LONG) }],
  ["home-end", { seed: owner, act: down("main.content") }],
  ["home-focus", { seed: owner, act: async (p) => { for (let i = 0; i < 2; i++) await p.keyboard.press("Tab"); } }],
  ["home-menu", { seed: owner, act: click("button", "More") }],
  ["home-say", { seed: owner, hash: "say" }],
  ["home-receipt", { seed: owner, act: click("button", /Put the links/) }],
  ["history", { seed: owner, hash: "activity" }],
  ["history-long", { seed: owner, hash: "activity", run: LONGS }],
  ["history-empty", { seed: owner, hash: "activity", run: { history: [] } }],
  ["history-loading", { seed: owner, hash: "activity", run: { history: "never" } }],
  ["history-error", { seed: owner, hash: "activity", run: { history: "!The history file is in use by another program." } }],
  ["speed", { seed: owner, hash: "activity", act: click("radio", "Speed") }],
  ["speed-empty", { seed: owner, hash: "activity", run: { usage: { today_usd: 0, month_usd: 0, days: [], speed: [], sent: [] } }, act: click("radio", "Speed") }],
  ["cost", { seed: owner, hash: "activity", act: click("radio", "Cost") }],
  ["cost-loading", { seed: owner, hash: "activity", run: { usage: "never" }, act: click("radio", "Cost") }],
  ["cost-error", { seed: owner, hash: "activity", run: { usage: "!The numbers could not be read." }, act: click("radio", "Cost") }],
  ["work", { seed: owner, hash: "work" }],
  ["work-running", { seed: owner, hash: "work", act: emit(steps) }],
  ["work-waiting", { seed: owner, hash: "work", act: seq(emit([["asking", { title: "Send Design Review to Maya?" }]]), click("radio", /Waiting/)) }],
  ["routines", { seed: owner, hash: "work", act: click("radio", "Routines") }],
  ["routine-edit", { seed: owner, hash: "work", act: seq(click("radio", "Routines"), click("button", "Edit Tidy downloads")) }],
  ["memory", { seed: owner, hash: "memory" }],
  ["memory-empty", { seed: owner, hash: "memory", run: { memory_list: [] } }],
  ["con-apps", { seed: busy, hash: "connections/app" }],
  ["con-apps-list", { seed: busy, hash: "connections/app", act: click("radio", "List") }],
  ["con-ai", { seed: busy, hash: "connections/model" }],
  ["con-ai-end", { seed: busy, hash: "connections/model", act: down("main.content") }],
  ["con-ai-pc", { seed: { ...busy, downloads: { "qwen3.5-2b": got("ready"), "qwen3.5-4b": got("downloading"), "qwen3.5-9b": got("failed", { message: "Not enough room: 6.1 GB needed, 1.1 GB free on C:." }) } }, hash: "connections/model", act: seq(click("radio", "On this PC"), down("main.content")) }],
  ["con-ai-local", { seed: { ...busy, roles: { ...busy.roles, brain: "ollama:llama3.2" } }, hash: "connections/model", run: { local_models: [{ id: "ollama:llama3.2", server: "ollama", name: "llama3.2", size: 2019393189 }, { id: "lmstudio:qwen2.5-coder-7b-instruct", server: "lmstudio", name: "qwen2.5-coder-7b-instruct" }] }, act: click("radio", "On this PC") }],
  ["con-voice", { seed: busy, hash: "connections/voice" }],
  ["con-voice-pc", { seed: busy, hash: "connections/voice", act: click("radio", "On this PC") }],
  ["con-agents", { seed: busy, hash: "connections/agent" }],
  ["con-none", { seed: busy, hash: "connections/app", act: (p) => box(p, "Search apps").fill("zzz") }],
  ["dlg-new", { seed: busy, hash: "connections/model", act: click("button", /^Anthropic Claude/) }],
  ["dlg-ready", { seed: busy, hash: "connections/model", act: click("button", /^OpenAI/) }],
  ["dlg-refused", { seed: busy, hash: "connections/model", act: click("button", /^Google Gemini/) }],
  ["dlg-screen", { seed: busy, hash: "connections/app", act: click("button", /^Obsidian/) }],
  ["dlg-unsupported", { seed: busy, hash: "connections/app", act: click("button", /^Gmail/) }],
  ["dlg-app", { seed: busy, hash: "connections/app", act: click("button", /^Notion/) }],
  ["dlg-agent", { seed: busy, hash: "connections/agent", act: click("button", /^Claude Code/) }],
  ["dlg-model", { seed: { ...busy, downloads: { "qwen3.5-4b": got("ready") } }, hash: "connections/model", act: seq(click("radio", "On this PC"), click("button", "Qwen 3.5 4B details")) }],
  ...["general", "voice", "shortcuts", "look", "privacy", "control", "character", "web", "limits", "about"].map((s) => [`set-${s}`, { seed: owner, hash: `settings/${s}` }]),
  ...["general", "privacy", "control", "voice"].map((s) => [`set-${s}-more`, { seed: owner, hash: `settings/${s}`, act: seq((p) => p.locator(".more-b").click(), down(".set-body")) }]),
  ["set-look-end", { seed: owner, hash: "settings/look", act: down(".set-body") }],
  ["set-character-end", { seed: owner, hash: "settings/character", act: down(".set-body") }],
  ["set-ask", { seed: set({ control: { access: "standard" } }), hash: "settings/control", act: click("radio", /^Full access/) }],
  ["set-select", { seed: owner, hash: "settings/voice", act: click("button", /^Language/) }],
  ["zoom-home-125", { seed: set({ look: { scale: 1.25 } }) }],
  ["zoom-menu-125", { seed: set({ look: { scale: 1.25 } }), act: click("button", "More") }],
  ["zoom-select-125", { seed: set({ look: { scale: 1.25 } }), hash: "settings/voice", act: click("button", /^Language/) }],
  ["zoom-settings-125", { seed: set({ look: { scale: 1.25 } }), hash: "settings/control" }],
];
const bar = (act, seed = owner) => ({ page: "bar.html", w: 460, h: 420, seed, act });
const BAR = [
  ["bar", bar()],
  ["bar-text", bar((p) => p.locator("#q").fill(LONG))],
  ["bar-running", bar(seq((p) => p.locator("#q").fill("What is next?"), emit([...steps, task({ step: 3, waiting: 2, detail: "Moving Screenshot 2025-02-17 at 09.41.22.png into Pictures" }), ["target", { id: "L", title: "Pictures - File Explorer" }], say("I found 214 screenshots. I am renaming them now, oldest first.")])))],
  ["bar-done", bar(seq(emit([...steps, say("Done. The 214 screenshots are renamed and in Pictures.", true), task({ step: 5, status: "done", outcome: "Verified", detail: "" })]), () => sleep(1300)))],
  ["bar-failed", bar(emit([...steps, task({ step: 3, status: "failed", detail: "Pictures is full: 0 bytes free on C:. Free some room, then try again." })]))],
  ["bar-cards", bar(emit([["card", { title: "Codex finished: fix the login test", text: "The test failed because the clock was read twice. I read it once and the suite passes, 212 of 212." }], ["mood", { mood: "listening" }]]))],
  ["bar-focus", bar(async (p) => { for (let i = 0; i < 2; i++) await p.keyboard.press("Tab"); })],
];
// The overlay page as it is, over a stand-in desktop.
const ov = (act, o = {}) => ({ page: "overlay.html", full: true, seed: o.seed ?? owner, act: seq((p) => p.evaluate((bg) => { document.body.style.background = bg; }, o.bg ?? "#f4f5f8"), act) });
const PHOTO = "radial-gradient(60% 80% at 20% 10%, #f3d9b1, transparent), radial-gradient(70% 90% at 80% 30%, #7fa6c9, transparent), linear-gradient(160deg, #d8a27a, #45607e 55%, #18222e)";
// Areas in CSS pixels, as the app sends them (overlay/main.ts).
const control = (p) => p.evaluate(() => { const W = innerWidth, H = innerHeight; globalThis.__fake.emit("control", { on: true, label: "Export", area: [W * 0.62, H * 0.6, 90, 32], window: [W * 0.15, H * 0.3, W * 0.7, H * 0.5] }); });
const marks = (p) => p.evaluate(() => { const W = innerWidth, H = innerHeight, e = globalThis.__fake.emit; e("numbers", Array.from({ length: 12 }, (_, i) => ({ n: i + 1, area: [W * 0.2 + (i % 6) * 110, H * 0.35 + Math.floor(i / 6) * 40, 80, 28] }))); e("marks", [["box", "Save", 0.2], ["circle", "Cancel", 0.35], ["underline", "Title", 0.5], ["arrow", "Send this to the whole team", 0.65]].map(([kind, text, x]) => ({ kind, text, area: [W * x, H * 0.6, 96, 30] })));
  // Every number sits on its own control.
  const off = [...document.querySelectorAll(".mark")].filter((m, i) => { m.getAnimations().forEach((a) => a.finish()); const b = m.getBoundingClientRect(); return Math.hypot(b.x - innerWidth * 0.2 - (i % 6) * 110, b.y - innerHeight * 0.35 - Math.floor(i / 6) * 40) > 2; }).length;
  if (off) throw new Error(`${off} of 12 numbers are not on their control`); });
const guide = (p) => p.evaluate(() => { const W = innerWidth, H = innerHeight; globalThis.__fake.emit("guide", { area: [W * 0.5, H * 0.5, 80, 30], pointer: [W * 0.25, H * 0.8, 1, 1], label: "Click Bold", i: 2, of: 3 }); });
const reply = emit([["mood", { mood: "speaking" }], ["reply", { id: "s", text: "I put the three newest links under Today in your brief, and saved the note.", done: true }], ["mood", { mood: "idle" }]]);
const failed = emit([["reply", { id: "s", text: "I could not reach Claude.", done: true, next: { line: "It may be your internet.", button: "Try again", action: "again" } }]]);
const cap = (background, extra = {}) => set({ overlay: { background, ...extra } });
const OVER = [
  ...[["light", "#f4f5f8"], ["dark", "#14161d"], ["photo", PHOTO]].flatMap(([n, bg]) => [
    [`ov-control-${n}`, ov(control, { bg })], [`ov-marks-${n}`, ov(marks, { bg })], [`ov-guide-${n}`, ov(guide, { bg })],
    [`ov-reply-${n}`, ov(seq(reply, () => sleep(1800)), { bg, seed: cap("none", { color: n === "light" ? "dark" : "light" }) })],
    [`ov-glass-${n}`, ov(seq(reply, () => sleep(1800)), { bg, seed: cap("glass") })],
  ]),
  ["ov-dark", ov(seq(reply, () => sleep(1800)), { bg: PHOTO, seed: cap("dark") })],
  ["ov-failed", ov(seq(failed, () => sleep(900)), { bg: "#f4f5f8", seed: cap("dark") })],
  ["ov-pinned", ov(seq(reply, () => sleep(1500), click("button", /^Pin/), click("button", /^Copy/)), { bg: PHOTO, seed: cap("glass") })],
  ["ov-sending", ov(emit([["sending", { text: "Window to Claude" }]]), { bg: PHOTO })],
  ["ov-glow", ov((p) => p.evaluate(() => globalThis.__fake.emit("control", { on: true, label: "", area: null, window: null })), { bg: PHOTO })],
  ["ov-menu", ov((p) => p.mouse.click(p.viewportSize().width / 2, p.viewportSize().height * 0.04 + 50, { button: "right" }), { bg: PHOTO })],
];

// Text under WCAG AA on the colours really behind it, text cut by its box, targets under 32 px (24 px for ones inside a
// row that itself is a target), a page that scrolls sideways, controls with no name.
function audit() {
  const cx = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgb = (c) => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = "#000"; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const [r, g, b, a] = cx.getImageData(0, 0, 1, 1).data; return [r, g, b, a / 255]; };
  const lum = ([r, g, b]) => [r, g, b].map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((a, v, i) => a + v * [0.2126, 0.7152, 0.0722][i], 0);
  const over = (t, u) => t.slice(0, 3).map((v, i) => v * t[3] + u[i] * (1 - t[3]));
  const dark = document.documentElement.dataset.theme && document.documentElement.dataset.theme !== "light";
  const bgOf = (el) => { const l = []; for (let e = el; e; e = e.parentElement) l.push(rgb(getComputedStyle(e).backgroundColor)); return l.reverse().reduce((u, c) => over(c, u), dark ? [18, 20, 27] : [243, 244, 248]); };
  const seen = (el) => { const r = el.getBoundingClientRect(), s = getComputedStyle(el); return r.width > 1 && r.height > 1 && s.visibility !== "hidden" && +s.opacity > 0.3 && !el.closest("[inert],[aria-hidden=true],.sr,.sr-only") && (el.checkVisibility?.({ opacityProperty: false }) ?? true); };
  const out = [], id = (el) => `${el.tagName.toLowerCase()}.${String(el.className?.baseVal ?? el.className).split(" ").slice(0, 2).join(".")}`;
  for (const el of document.querySelectorAll("body *")) {
    if (!seen(el)) continue;
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()), s = getComputedStyle(el), t = (el.textContent ?? "").trim().slice(0, 40), r = el.getBoundingClientRect();
    if (own && !el.closest(":disabled,[aria-disabled=true],.ov")) {
      const b = bgOf(el), [l1, l2] = [lum(over(rgb(s.color), b)), lum(b)].sort((x, y) => y - x), k = (l1 + 0.05) / (l2 + 0.05);
      const big = parseFloat(s.fontSize) >= 24 || (parseFloat(s.fontSize) >= 18.6 && +s.fontWeight >= 700);
      if (k < (big ? 3 : 4.5)) out.push(`contrast ${k.toFixed(2)} ${id(el)} "${t}"`);
    }
    if (el.matches("input") && el.placeholder && !el.value) { // a hint that does not fit its box
      const c = document.createElement("canvas").getContext("2d");
      c.font = s.font;
      if (c.measureText(el.placeholder).width > el.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) + 1) out.push(`cut hint ${id(el)} "${el.placeholder}"`);
    }
    if (own && s.overflowX !== "visible" && el.scrollWidth > el.clientWidth + 1 && !el.matches("input,textarea")) out.push(`cut ${id(el)} "${t}"`);
    if (el.matches("button,a[href],input,select,textarea,summary,[role=button],[role=radio],[role=switch]")) {
      const h = Math.min(r.width, r.height), hit = parseFloat(getComputedStyle(el, "::after").minHeight) || 0;
      if (Math.max(h, hit) < 32 && !el.matches("input[type=file]")) out.push(`small ${Math.round(r.width)}x${Math.round(r.height)} ${id(el)} "${t || el.getAttribute("aria-label")}"`);
      if (!(el.getAttribute("aria-label") || el.title || el.labels?.[0]?.textContent || t || el.getAttribute("aria-labelledby"))) out.push(`no name ${id(el)}`);
    }
    if (/auto|scroll/.test(s.overflowX) && el.scrollWidth > el.clientWidth + 1) out.push(`sideways ${id(el)} ${el.scrollWidth}>${el.clientWidth}`);
  }
  return [...new Set(out)];
}

// Words on the page that did not come through t(): text, names for screen readers, hints. Names of people's things stay.
function bare() {
  const out = new Set(), put = (s, e) => { s = s?.trim(); if (s && /\p{L}{2}/u.test(s) && !s.includes("⟦") && !e.closest("script,style,[inert]")) out.add(`bare "${s.slice(0, 90)}" ${e.localName}.${String(e.className?.baseVal ?? e.className).split(" ")[0]}`); };
  const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n; (n = w.nextNode()); ) { const all = n.parentElement.textContent; put(all.includes("⟦") && !n.parentElement.children.length ? "" : n.data, n.parentElement); }
  for (const e of document.querySelectorAll("*")) for (const a of ["aria-label", "title", "placeholder", "aria-valuetext"]) put(e.getAttribute(a), e);
  return [...out];
}

const vite = spawn("npx", ["vite", "--port", String(PORT), "--strictPort", "--host", "127.0.0.1"], { cwd: join(ROOT, "ui"), shell: true });
let server, browser;
const report = {};
try {
  for (let i = 0; i < 300 && !(await fetch(URL).then((r) => r.ok, () => false)); i++) await sleep(200);
  if (!(await fetch(URL).then((r) => r.ok, () => false))) throw new Error(`the page server on port ${PORT} did not start`);
  server = await chromium.launchServer({ channel: "msedge", headless: true });
  browser = await chromium.connect(server.wsEndpoint());
  const themes = String(flag("themes") || "light,dark").split(","), screens = String(flag("screens") || "small,mid,4k").split(","), langs = String(flag("lang") || "").split(",");
  const jobs = [];
  for (const [name, o] of [...MAIN, ...BAR, ...OVER])
    if (new RegExp(only).test(name)) for (const sc of screens) for (const theme of o.page ? ["dark"] : themes) for (const l of langs) jobs.push([name, o, sc, theme, l]);
  const one = async ([name, o, sc, theme, l]) => {
    const [W, H, scale] = SCREENS[sc], big = o.full || flag("max");
    const vp = { width: o.w ?? (big ? W : Math.round(W * 0.7)), height: o.h ?? (big ? H : Math.round(H * 0.7)) };
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, colorScheme: theme === "light" ? "light" : "dark", reducedMotion: flag("reduced") ? "reduce" : "no-preference" });
    await ctx.routeWebSocket(/./, () => {}); // a file saved meanwhile does not reload the page under the picture
    if (l === "pseudo") await ctx.route("**/src/lang/de.json*", (r) => r.fulfill({ contentType: "text/javascript", body: 'export default new Proxy({}, { get: (_, k) => typeof k === "string" ? `⟦${k}⟧` : undefined });' }));
    await ctx.addInitScript(([seed, theme, run, l]) => {
      if (l) localStorage.setItem("sc.lang", l === "pseudo" ? "de" : l);
      Date.prototype.getHours = () => 10; // the greeting is the same in every picture
      localStorage.setItem("sc.arrived", "1");
      localStorage.setItem("sc.fake.v1", JSON.stringify({ ...seed, settings: { ...seed.settings, look: { theme, ...seed.settings?.look } } }));
      let f;
      Object.defineProperty(globalThis, "__fake", { configurable: true, get: () => f, set: (v) => { f = v; const real = v.run; v.run = async (cmd, a) => { const r = run?.[cmd]; if (r === undefined) return real(cmd, a); if (r === "never") return new Promise(() => {}); if (typeof r === "string") throw new Error(r.slice(1)); return structuredClone(r); }; } });
    }, [o.seed, theme, o.run, l]);
    const page = await ctx.newPage();
    page.lang = l;
    page.setDefaultTimeout(8000);
    const errs = [];
    page.on("pageerror", (e) => errs.push(`page error ${e.message.slice(0, 160)}`));
    const file = `${name}-${sc}${flag("max") && !o.page ? "-max" : ""}-${theme}${flag("reduced") ? "-reduced" : ""}${l ? `-${l}` : ""}`;
    try {
      await page.goto(URL + (o.page ?? "") + (o.hash ? "#" + o.hash : ""));
      await sleep(900);
      let bad; // a failed step still leaves its picture
      if (o.act) await o.act(page).catch((e) => (bad = e));
      await sleep(900);
      if (flag("idle")) {
        // Quiet for 8 s, then 3 s in which nothing may animate or ask for a frame.
        await sleep(8000);
        const r = await page.evaluate(async () => {
          let n = 0; const raf = requestAnimationFrame; globalThis.requestAnimationFrame = (f) => (n++, raf(f));
          await new Promise((r) => setTimeout(r, 3000)); globalThis.requestAnimationFrame = raf;
          return { frames: n, running: document.getAnimations().filter((a) => a.playState === "running" && !(a.timeline instanceof ScrollTimeline)).map((a) => a.animationName ?? a.transitionProperty) };
        });
        console.log("idle", file, JSON.stringify(r));
      } else {
        const type = scale === 2 ? "jpeg" : "png";
        await page.screenshot({ path: join(OUT, `${file}.${type === "png" ? "png" : "jpg"}`), type, ...(type === "jpeg" ? { quality: 88 } : {}) });
      }
      if (bad) throw bad;
      errs.push(...(await page.evaluate(l === "pseudo" ? bare : audit)));
    } catch (e) {
      errs.push(`FAILED ${String(e.message).split("\n")[0]}`);
      console.log("failed", file, String(e.message).split("\n")[0]);
    }
    report[file] = errs;
    await ctx.close();
  };
  const all = jobs.length;
  await Promise.all(Array.from({ length: 6 }, async () => { for (let j; (j = jobs.shift()); ) await one(j); }));
  // One line per finding, with how many pictures show it.
  const seen = new Map();
  for (const [f, l] of Object.entries(report)) for (const x of l) seen.set(x, [...(seen.get(x) ?? []), f]);
  const lines = [...seen].sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([x, f]) => `${x}  [${f.length}: ${f[0]}]`);
  writeFileSync(join(OUT, `audit${flag("lang") ? "-" + flag("lang") : ""}${only ? "-" + only.replace(/\W+/g, "_") : ""}${flag("max") ? "-max" : ""}.txt`), lines.join("\n"));
  console.log(`${all} pictures in ${OUT}, ${lines.length} findings`);
} finally {
  await browser?.close().catch(() => {});
  const pid = server?.process().pid;
  await server?.close().catch(() => {});
  if (pid) spawnSync("python", ["-I", join(ROOT, "checks/end_tree.py"), String(pid)]);
  spawnSync("python", ["-I", join(ROOT, "checks/end_tree.py"), String(vite.pid)]); // shell, npx and vite
  vite.kill();
}
