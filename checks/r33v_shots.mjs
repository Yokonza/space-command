// r33v: pictures of the main windows, as someone new sees them. Headless Edge with its own temp profile;
// nothing on the desktop is shown, read or touched.   node checks/r33v_shots.mjs before|after [filter]   (LANG_UI=de: in German)
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const tag = process.argv[2] ?? "after", only = process.argv[3] ?? "";
const OUT = join(ROOT, "checks/shots/r33v", tag);
mkdirSync(OUT, { recursive: true });
const URL = "http://127.0.0.1:5198/";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const vite = spawn("npx", ["vite", "--port", "5198", "--strictPort", "--host", "127.0.0.1"], { cwd: join(ROOT, "ui"), shell: true });
for (let i = 0; i < 150; i++) {
  if (await fetch(URL).then((r) => r.ok, () => false)) break;
  await sleep(200);
}
const owner = { first_run: false, roles: { brain: "this-pc:qwen3.5-4b", vision: null, hear: "whisper-small", speak: null, code: null }, connections: {}, downloads: {} };
const fresh = { first_run: true };
const empty = { first_run: false, roles: { brain: null, vision: null, hear: null, speak: null, code: null } };

// The big button of setup, `n` times: on "Choose an AI" and "Voice" it gets what the page recommends.
async function onward(p, n) {
  for (let i = 0; i < n; i++) {
    await p.locator(".fr-foot .btn").last().click();
    await sleep(450);
  }
}

const SHOTS = [
  // Setup, every step, on the screens people have: 1366 x 768 at 100% and 200%, 1920 x 1080 at 200%.
  ...[[1366, 720, 1], [683, 340, 2], [960, 492, 2]].flatMap(([w, h, scale]) =>
    ["try", "access", "ai", "voice", "yours"].map((s, n) => [`first-run-${w}-${n + 1}-${s}`, { seed: fresh, w, h, scale, act: (p) => onward(p, n) }])),
  ["first-run-failed", { seed: { first_run: true, downloads: { "qwen3.5-2b": { done: 40, total: 100, status: "failed" } } }, w: 683, h: 340, scale: 2 }],
  ["first-run-tried", { seed: fresh, w: 683, h: 340, scale: 2, act: async (p) => { await p.getByRole("button", { name: "Do it" }).click(); await p.getByRole("button", { name: "Undo" }).waitFor({ timeout: 9000 }); } }],
  ["04-home", { seed: owner }],
  ["05-home-no-ai", { seed: empty }],
  ["06-connections-ai", { seed: owner, hash: "connections/model" }],
  ["07-connections-apps", { seed: owner, hash: "connections/app" }],
  ["08-settings-general", { seed: owner, hash: "settings/general" }],
  ["09-settings-control", { seed: owner, hash: "settings/control" }],
  ["10-history", { seed: owner, hash: "activity" }],
  ["11-routines", { seed: owner, hash: "work" }],
  ["12-memory", { seed: owner, hash: "memory" }],
  ["13-say", { seed: owner, hash: "say" }],
  ["14-home-dark-small", { seed: owner, theme: "dark", w: 720, h: 480 }],
  ["15-settings-voice-200", { seed: owner, hash: "settings/voice", scale: 2, w: 720, h: 480 }],
  ["16-bar", { url: "bar.html", w: 460, h: 260, seed: owner }],
  ["17-home-running-long", { seed: owner, act: (p) => p.evaluate(running) }],
  ["18-first-run-downloading", { seed: { first_run: true, downloads: { "qwen3.5-2b": { done: 40, total: 100, status: "downloading" } } }, act: (p) => onward(p, 2) }],
  ["19-bar-answer", { url: "bar.html", w: 460, h: 300, seed: owner, act: (p) => p.evaluate(running) }],
  ["20-home-125", { seed: owner, scale: 1.25, w: 880, h: 560 }],
  ["22-connections-voice", { seed: owner, hash: "connections/voice" }],
  ["23-connections-agents", { seed: owner, hash: "connections/agent" }],
  ["24-connections-this-pc", { seed: owner, hash: "connections/model", act: (p) => p.getByRole("radio", { name: "On this PC" }).click() }],
  ["25-rows-sheet", { seed: owner, hash: "work/rows", w: 720, h: 480, act: (p) => p.getByRole("button", { name: /: Tidy downloads$/ }).last().click() }],
  ["21-history-dark-200", { seed: owner, theme: "dark", hash: "activity", scale: 2, w: 720, h: 480 }],
];

// A running task with a long title and detail, and a streamed reply (the app's own events, in the page's fake).
function running() {
  const e = globalThis.__fake.emit, long = "Rename every screenshot on the desktop by the date it was taken and move them into Pictures";
  e("task", { id: "L", title: long, status: "running", step: 2, steps: 5, detail: "Reading the names of 214 files in C:\\Users\\you\\Desktop\\Screenshots from last year" });
  e("reply", { id: "L", text: "I found 214 screenshots. I am renaming them now, oldest first.", done: false });
}

// Text under 4.5:1 against the nearest solid background, text cut by its box, controls without a name.
function audit() {
  const cx = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const rgb = (c) => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const [r, g, b, a] = cx.getImageData(0, 0, 1, 1).data; return [r, g, b, a / 255]; };
  const lum = ([r, g, b]) => [r, g, b].map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((a, v, i) => a + v * [0.2126, 0.7152, 0.0722][i], 0);
  const bgOf = (el) => {
    for (let e = el; e; e = e.parentElement) {
      const c = rgb(getComputedStyle(e).backgroundColor);
      if (c[3] > 0.6) return c;
    }
    return matchMedia("(prefers-color-scheme: dark)").matches ? [20, 20, 24] : [255, 255, 255];
  };
  const out = [];
  // Setup: nothing to scroll sideways, and the way on is in view.
  const wide = [document.documentElement, document.querySelector(".fr-stage")].find((e) => e && e.scrollWidth > e.clientWidth + 1);
  if (wide) out.push(`scrolls sideways: ${wide.scrollWidth} > ${wide.clientWidth}`);
  const on = document.querySelector(".fr-foot .btn:last-child")?.getBoundingClientRect();
  if (on && (on.bottom > innerHeight || on.right > innerWidth || on.left < 0)) out.push("the main button is out of view");
  const seen = (el) => { const r = el.getBoundingClientRect(), s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && +s.opacity > 0.3 && !el.closest("[inert],[aria-hidden=true]"); };
  for (const el of document.querySelectorAll("body *")) {
    if (!seen(el)) continue;
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    const s = getComputedStyle(el), t = (el.textContent ?? "").trim().slice(0, 40);
    if (own && !el.closest("button:disabled,[aria-disabled=true]")) {
      const c = rgb(s.color), b = bgOf(el), a = c[3] ?? 1, mix = c.slice(0, 3).map((v, i) => v * a + b[i] * (1 - a));
      const [l1, l2] = [lum(mix), lum(b)].sort((x, y) => y - x), r = (l1 + 0.05) / (l2 + 0.05);
      if (r < 4.5) out.push(`contrast ${r.toFixed(1)}: "${t}"`);
    }
    if (own && s.overflow !== "visible" && (el.scrollWidth > el.clientWidth + 1 || (s.webkitLineClamp !== "none" && el.scrollHeight > el.clientHeight + 1))) out.push(`cut: "${t}"`);
    if (el.matches("button,a,input,select,textarea,[role=button],[role=radio],[role=switch]")) {
      const name = el.getAttribute("aria-label") || el.getAttribute("title") || (el.labels?.[0]?.textContent) || el.textContent?.trim() || el.getAttribute("aria-labelledby");
      if (!name) out.push(`no name: <${el.tagName.toLowerCase()} class="${el.className}">`);
    }
  }
  return out;
}

const browser = await chromium.launch({ channel: "msedge", headless: true });
try {
  for (const [name, o0] of SHOTS) {
    if (only && !name.includes(only)) continue;
    const o = process.env.DARK ? { ...o0, theme: "dark" } : o0; // DARK=1: the same windows in the dark theme
    const ctx = await browser.newContext({ viewport: { width: o.w ?? 1100, height: o.h ?? 700 }, deviceScaleFactor: o.scale ?? 1, colorScheme: o.theme === "dark" ? "dark" : "light" });
    await ctx.addInitScript(([seed, theme, lang]) => {
      if (sessionStorage.getItem("seeded")) return;
      sessionStorage.setItem("seeded", "1");
      localStorage.clear();
      if (lang) localStorage.setItem("sc.lang", lang);
      localStorage.setItem("sc.fake.v1", JSON.stringify({ ...seed, settings: { look: { theme, glass: true, glass_strength: 0.6, accent: "#5751DC", scale: 1, font: "Geist", density: "cosy" } } }));
    }, [o.seed, o.theme ?? "light", process.env.LANG_UI]);
    const page = await ctx.newPage();
    await page.goto(URL + (o.url ?? "") + (o.hash ? "#" + o.hash : ""));
    await sleep(900);
    if (o.act) await o.act(page);
    await sleep(700);
    await page.screenshot({ path: join(OUT, name + ".png") });
    const bad = await page.evaluate(audit);
    console.log("shot", name, bad.length ? "\n  " + [...new Set(bad)].slice(0, 12).join("\n  ") : "clean");
    await ctx.close();
  }
} finally {
  await browser.close();
  spawn("python", ["-I", join(ROOT, "checks/end_tree.py"), String(vite.pid)]);
}
