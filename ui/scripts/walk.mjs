// Walks the window with the keyboard only, in English and Arabic, and looks for words that are cut or outside the window.
// Needs `npx vite` running. Usage: node scripts/walk.mjs [base-url]
import { chromium } from "playwright-core";
import { join } from "node:path";
const base = process.argv[2] ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const open = async (lang, w = 1280, h = 800, first = false) => {
  const page = await (await browser.newContext({ viewport: { width: w, height: h } })).newPage();
  await page.addInitScript(([lang, first]) => (localStorage.setItem("sc.lang", lang), localStorage.getItem("sc.fake.v1") || localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: first, settings: { motion: "full" } }))), [lang, first]);
  await page.goto(base + "#home");
  await page.waitForTimeout(1500);
  return page;
};
const at = (p) => p.evaluate(() => { const e = document.activeElement, s = getComputedStyle(e); return { name: e.getAttribute("aria-label") || e.textContent.trim().slice(0, 40) || e.tagName, ring: e.tagName === "TEXTAREA" || s.outlineStyle !== "none" || s.boxShadow !== "none", body: e === document.body }; });

for (const lang of ["en", "ar"]) {
  const p = await open(lang), seen = [];
  await p.evaluate(() => document.activeElement.blur());
  for (let i = 0; i < 40; i++) {
    await p.keyboard.press("Tab");
    const a = await at(p);
    if (a.body || seen[0]?.name === a.name) break;
    seen.push(a);
  }
  console.log(lang, "Tab:", seen.map((s) => s.name + (s.ring ? "" : " (NO RING)")).join(" > "));
  await p.locator("#nav-home").focus();
  await p.keyboard.press(lang === "ar" ? "ArrowLeft" : "ArrowRight");
  await p.waitForTimeout(700);
  console.log(lang, "arrow on the arc:", await p.evaluate(() => location.hash), "focus on", (await at(p)).name);
  await p.keyboard.press("Tab");
  // Settings open and close: the focus comes back to its button
  const gear = p.locator(".top .btn").nth(1);
  await gear.focus();
  await p.keyboard.press("Enter");
  await p.waitForTimeout(900);
  const inside = await p.evaluate(() => !!document.activeElement.closest("[role=dialog]"));
  for (let i = 0; i < 60; i++) await p.keyboard.press("Tab");
  const kept = await p.evaluate(() => !!document.activeElement.closest("[role=dialog]"));
  await p.keyboard.press("Escape");
  await p.waitForTimeout(700);
  console.log(lang, "settings: focus inside", inside, "stays inside", kept, "comes back", await gear.evaluate((e) => e === document.activeElement));
  await p.context().close();
}

// Words that are cut without dots, or leave the window
const LANGS = ["en", "de", "ar", "bn", "ru", "ja", "vi", "fr", "ur", "hi", "pl", "th", "ko", "pt-BR", "zh-Hans"];
for (const [w, h] of [[1280, 800], [720, 480]]) for (const lang of LANGS) {
  const bad = [];
  for (const first of [false, true]) {
    const p = await open(lang, w, h, first);
    for (const hash of first ? ["home"] : ["home", "connections/model", "work/rows", "memory", "activity", "settings/look", "settings/control", "settings/voice"]) {
      await p.evaluate((x) => (location.hash = x), hash);
      await p.waitForTimeout(first ? 300 : 650);
      bad.push(...(await p.evaluate((hash) => {
        const W = innerWidth, out = [];
        for (const e of document.querySelectorAll(".win *, .scrim *")) {
          if (![...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim()) || e.closest(".sr-only, .sr, .arc-m, [inert], option")) continue;
          const s = getComputedStyle(e), r = e.getBoundingClientRect();
          if (!r.width || s.clipPath !== "none" || e.closest(".fr-steps li:not(.on)")) continue;
          if (r.left < -1 || r.right > W + 1) out.push(`${hash}: out of the window "${e.textContent.trim().slice(0, 30)}"`);
          else if (e.scrollWidth > e.clientWidth + 1 && s.overflowX !== "visible" && s.textOverflow !== "ellipsis" && e.tagName !== "TEXTAREA") out.push(`${hash}: cut "${e.textContent.trim().slice(0, 30)}"`);
          else if (e.matches(".btn, .seg-item, .chip, .pill, .arc-b") && e.scrollWidth > e.clientWidth + 1) out.push(`${hash}: too narrow "${e.textContent.trim().slice(0, 30)}"`);
        }
        const pane = document.querySelector(".pane-b, .set-body");
        if (pane && pane.scrollWidth > pane.clientWidth + 1) out.push(`${hash}: scrolls sideways by ${pane.scrollWidth - pane.clientWidth}`);
        return out;
      }, first ? "first run" : hash)));
    }
    await p.context().close();
  }
  console.log(`${w}x${h}`, lang, bad.length ? [...new Set(bad)].slice(0, 8).join(" | ") : "nothing cut");
}
await browser.close();
