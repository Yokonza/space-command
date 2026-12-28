// The markers that the checks outside ui/ look for (checks/room/app.mjs, setup_undo.mjs, installed_ui.mjs, first_ten.mjs).
// Needs `npx vite` running. Usage: node scripts/markers.mjs [base-url]      exit 1 if one is gone
import { chromium } from "playwright-core";
import { join } from "node:path";
const base = process.argv[2] ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe });
let gone = 0;
const open = async (first, h) => {
  const p = await (await browser.newContext({ viewport: { width: 1344, height: 728 } })).newPage(); // the first size on a 1920 x 1080 screen
  await p.addInitScript((first) => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: first, settings: {}, connections: { "claude-code": { status: "installed", message: "Found on this PC" } } })), first);
  await p.goto(`${base}#${h}`);
  await p.waitForTimeout(1500);
  return p;
};
const need = async (p, ...list) => { for (const s of list) { const n = await p.locator(s).first().isVisible().catch(() => false); if (!n) gone++; console.log(n ? "ok  " : "GONE", s); } };
const press = async (p, s) => (await p.locator(s).first().click({ timeout: 3000 }).catch(() => (gone++, console.log("GONE (to press)", s))), p.waitForTimeout(500));

let p = await open(true, "home");
await need(p, '[aria-label="Set up Space Command"]', ".fr-try button", '.fr-foot button:has-text("Continue")', 'button:text-is("Set up later")');
await press(p, '.fr-foot button:has-text("Continue")');
await press(p, '.fr-foot button:has-text("Continue")');
await need(p, '[role="radio"]');
await press(p, '[role="radio"]:has-text("Coding agent on this PC")');
await need(p, '[role="group"][aria-label="Coding agents on this PC"] [role="group"][aria-label="Claude Code"]');
p = await open(false, "home");
await need(p, ...["Home", "Connections", "Work", "Memory", "History"].map((n) => `nav.side button[aria-label="${n}"]`), '.kv > div:has(span:text-is("Thinks")) span', ".bulb", 'textarea[aria-label="Ask Space Command"]', ".setup-i", '.top button[aria-label="Settings"]');
await press(p, 'nav.side button[aria-label="Connections"]');
for (const k of ["Apps", "Voice", "Agents", "AI models"]) await press(p, `[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("${k}")`);
await press(p, '[role="radiogroup"][aria-label="Where it runs"] [role="radio"]:has-text("On this PC")');
await need(p, ".srow, .row");
await press(p, '[role="radiogroup"][aria-label="Where it runs"] [role="radio"]:has-text("Services")');
await press(p, '.ccard:has-text("Ollama")');
await need(p, ".scrim", '[role="dialog"][aria-label="Ollama"], [role="dialog"]:has-text("Ollama")', "summary:has-text('More options')", '.sheet-actions button:text-is("Connect"), .sheet-actions button:text-is("Test")');
await p.keyboard.press("Escape");
await p.waitForTimeout(600);
await press(p, '[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("Agents")');
await press(p, '.ccard:has-text("Claude Code")');
await need(p, ".cs-roles button");
await p.keyboard.press("Escape");
await p.waitForTimeout(600);
await press(p, '.top button[aria-label="Settings"]');
for (const s of ["General", "Voice", "Shortcuts", "Privacy", "Limits", "About", "Look"]) await press(p, `nav[aria-label="Settings sections"] button:has-text("${s}")`);
await need(p, ...["Day", "Dusk", "Night", "System"].map((t) => `[role="radiogroup"][aria-label="Theme"] [role="radio"]:has-text("${t}")`), '[role="switch"][aria-label="Glass"]');
await press(p, 'nav[aria-label="Settings sections"] button:has-text("Character and captions")');
await need(p, 'button[aria-label^="Caption font"]', 'input[aria-label="Caption text size"]');
await press(p, 'nav[aria-label="Settings sections"] button:has-text("Control and safety")');
await need(p, '[role="radiogroup"][aria-label="Usual mode"] [role="radio"]:has-text("Act")');
await browser.close();
console.log(gone ? `${gone} gone` : "all there");
process.exit(gone ? 1 : 0);
