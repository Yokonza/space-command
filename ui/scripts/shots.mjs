// Screenshots of the UI in a real browser. Usage: node scripts/shots.mjs [base-url] [filter]
// Needs `npx vite` running (the shipped pages have no stand-in for the app). Saves into ui/shots/.
import { chromium } from "playwright-core";
import { mkdirSync, existsSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2] ?? "http://localhost:4317/";
const only = process.argv[3] ?? "";
const out = new URL("../shots/", import.meta.url).pathname.replace(/^\/(\w:)/, "$1");
mkdirSync(out, { recursive: true });

const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe", "chromium-1255/chrome-win64/chrome.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe });

async function shot(name, { w = 1344, h = 756, theme = "light", glass = true, first = false, hash = "home", act } = {}) {
  if (only && !name.includes(only)) return;
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1 });
  await ctx.addInitScript(([theme, glass, first]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    const s = { first_run: first, settings: { look: { theme, glass, glass_strength: 0.6, accent: "#5751DC", scale: 1, font: "Geist", density: "cosy" } }, roles: { brain: "qwen3-8b", vision: null, hear: "whisper-small", speak: null, code: null }, connections: { obsidian: { status: "ready", message: "Connection works", tested: new Date().toISOString() }, github: { status: "reconnect", message: "Token expired" } }, downloads: { "whisper-small": { done: 100, total: 100, status: "ready" }, "qwen3-8b": { done: 100, total: 100, status: "ready" } } };
    localStorage.setItem("sc.fake.v1", JSON.stringify(s));
  }, [theme, glass, first]);
  const page = await ctx.newPage();
  await page.goto(base + "#" + hash);
  await page.waitForTimeout(700);
  if (act) await act(page);
  await page.waitForTimeout(650);
  await page.screenshot({ path: join(out, name + ".png") });
  await ctx.close();
  console.log("shot", name);
}

const store = async (p) => { await p.getByRole("radio", { name: "AI models" }).click(); await p.getByRole("radio", { name: "On this PC" }).click(); };
const pages = ["home", "connections", "work", "memory", "activity"];
for (const [theme, glass] of [["light", true], ["light", false], ["dark", true], ["dark", false], ["purple", true], ["purple", false]]) {
  const tag = `${theme}-${glass ? "glass" : "solid"}`;
  await shot(`1344-${tag}-home`, { theme, glass });
  await shot(`1344-${tag}-settings-look`, { theme, glass, hash: "settings/look" });
}
for (const p of pages) await shot(`1344-light-glass-${p}`, { hash: p });
await shot("1344-light-glass-store", { hash: "connections", act: store });
await shot("1344-dark-glass-store", { theme: "dark", hash: "connections", act: store });
await shot("1344-light-glass-conn-sheet", { hash: "connections", act: (p) => p.getByRole("button", { name: /^GitHub/ }).click() });
await shot("1344-light-glass-model-sheet", { hash: "connections", act: async (p) => { await store(p); await p.getByRole("button", { name: "Kokoro 82M details" }).click().catch(() => p.locator(".srow-open").first().click()); } });
await shot("1344-light-glass-settings-character", { hash: "settings/character" });
await shot("1344-dark-glass-settings-shortcuts", { theme: "dark", hash: "settings/shortcuts" });
await shot("1344-light-glass-more-menu", { act: (p) => p.getByRole("button", { name: "More" }).click() });
await shot("1344-light-glass-select", { hash: "connections", act: (p) => p.getByRole("button", { name: /^Show:/ }).click() });
await shot("1344-dark-glass-activity-speed", { theme: "dark", hash: "activity", act: (p) => p.getByRole("radio", { name: "Speed" }).click() });
await shot("1344-purple-glass-activity-cost", { theme: "purple", hash: "activity", act: (p) => p.getByRole("radio", { name: "Cost" }).click() });
await shot("1344-light-glass-asked", { act: async (p) => { await p.getByLabel("Ask Space Command").fill("Tidy my downloads"); await p.keyboard.press("Enter"); await p.waitForTimeout(900); } });
for (let i = 0; i < 5; i++) {
  await shot(`1344-light-glass-firstrun-${i + 1}`, { first: true, act: async (p) => { for (let k = 0; k < i; k++) { await p.getByRole("button", { name: k === 0 ? "Start" : "Continue" }).click(); await p.waitForTimeout(350); } } });
}
await shot("1344-purple-glass-firstrun-1", { theme: "purple", first: true });
for (const p of [...pages, "settings/general"]) await shot(`960-light-glass-${p.replace("/", "-")}`, { w: 960, h: 640, hash: p });
await shot("960-dark-solid-home", { w: 960, h: 640, theme: "dark", glass: false });
await shot("960-light-glass-firstrun-2", { w: 960, h: 640, first: true, act: (p) => p.getByRole("button", { name: "Start" }).click() });
// First run and AI models in every theme at the two common window sizes (filter: check)
for (const theme of ["light", "dark", "purple"]) for (const [w, h] of [[1280, 800], [1920, 1080]]) {
  for (let i = 0; i < 5; i++) await shot(`check-${w}-${theme}-firstrun-${i + 1}`, { w, h, theme, first: true, act: async (p) => { for (let k = 0; k < i; k++) { await p.getByRole("button", { name: k === 0 ? "Start" : "Continue" }).click(); await p.waitForTimeout(350); } } });
  await shot(`check-${w}-${theme}-models`, { w, h, theme, hash: "connections", act: store });
}
await browser.close();
