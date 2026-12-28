// The ship never rests on something one can click, never catches a click, and flies past in under a second; the dawn plays
// once for each start of the app and ends with the first key or click. Needs `npx vite` running. Usage: node scripts/ship.mjs [base-url]
import { chromium } from "playwright-core";
import { join } from "node:path";
const base = process.argv[2] ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
let bad = 0;
const say = (ok, ...x) => (ok || bad++, (!ok || process.argv.includes("--all")) && console.log(ok ? "ok  " : "BAD ", ...x));
const open = async (width, height, lang, init) => {
  const ctx = await browser.newContext({ viewport: { width, height } });
  await ctx.addInitScript(([lang, first_run]) => (localStorage.setItem("sc.lang", lang), localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run, settings: { motion: "full" } }))), [lang, init === "setup"]);
  return ctx;
};
/** What one can click under drawn pixels of the ship. */
const under = (page) => page.evaluate(() => {
  const c = document.querySelector("canvas.ship"), b = c.getBoundingClientRect(), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data, hit = new Set();
  const top = [...document.querySelectorAll(".scrim, .fr")].at(-1);
  for (const e of document.querySelectorAll("button, a, input, textarea, select, [role=button], [role=radio], [role=switch], [tabindex='0']")) {
    const r = e.getBoundingClientRect();
    if (e.closest("[inert]") || (top && !top.contains(e) && document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) !== e && !e.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))) || !e.checkVisibility({ opacityProperty: true })) continue;
    for (let y = Math.max(r.top, b.top) + 1; y < Math.min(r.bottom, b.bottom); y += 3) for (let x = Math.max(r.left, b.left) + 1; x < Math.min(r.right, b.right); x += 3) {
      if (d[(((y - b.top) / b.height * c.height | 0) * c.width + ((x - b.left) / b.width * c.width | 0)) * 4 + 3] > 60 && e.contains(document.elementFromPoint(x, y))) hit.add(e.getAttribute("aria-label") || e.textContent.trim().slice(0, 40) || e.tagName);
    }
  }
  return { hit: [...hit], catches: getComputedStyle(c).pointerEvents !== "none" };
});
const rest = (page) => page.waitForFunction(() => window.__stage?.placed && !window.__stage.flying, null, { timeout: 9000 });
for (const [w, h] of [[1280, 800], [1920, 1080], [2560, 1300], [1536, 864], [1280, 720], [960, 540], [720, 480]]) for (const lang of ["en", "ar"]) {
  const ctx = await open(w, h, lang), page = await ctx.newPage();
  await page.goto(`${base}#home`);
  for (const p of ["home", "connections", "connections/model", "work", "work/rows", "memory", "activity", "settings/look", "say", "home"]) {
    await page.evaluate((p) => (location.hash = p), p);
    const t0 = Date.now();
    await page.waitForTimeout(150);
    await rest(page);
    const took = Date.now() - t0, u = (await page.waitForTimeout(250), await under(page));
    say(!u.hit.length && !u.catches, `${w}x${h} ${lang} ${p}: at rest over`, u.hit.join(", ") || "nothing", u.catches ? "and catches clicks" : "");
    say(took < 2500, `${w}x${h} ${lang} ${p}: flew ${took} ms`);
  }
  await ctx.close();
  const first = await open(w, h, lang, "setup"), q = await first.newPage();
  await q.goto(base);
  for (let i = 0; i < 5; i++) {
    await q.waitForTimeout(500), await rest(q);
    const u = await under(q);
    say(!u.hit.length, `${w}x${h} ${lang} setup ${i + 1}: at rest over`, u.hit.join(", ") || "nothing");
    if (i < 4) await q.locator(".fr-foot .btn-primary").last().click();
  }
  await first.close();
}
for (const lang of ["bn", "de", "es", "fr", "hi", "id", "it", "ja", "ko", "pl", "pt-BR", "ru", "th", "tr", "uk", "ur", "vi", "zh-Hans", "zh-Hant"]) {
  const ctx = await open(720, 480, lang, "setup"), page = await ctx.newPage();
  await page.goto(base), await page.waitForTimeout(500), await rest(page);
  const u = await under(page);
  say(!u.hit.length, `720x480 ${lang} setup 1: at rest over`, u.hit.join(", "));
  await ctx.close();
}
// how long a passing ship lies over something: Home to each page
{
  const ctx = await open(1280, 800, "en"), page = await ctx.newPage();
  for (const p of ["connections", "work", "memory", "activity"]) {
    await page.goto("about:blank"), await page.goto(`${base}#home`), await page.waitForTimeout(3500), await rest(page);
    await page.evaluate((p) => (location.hash = p), p);
    let first = 0, last = 0, looks = 0;
    for (const t0 = Date.now(); Date.now() - t0 < 2500; ) if (looks++, (await under(page)).hit.length) (last = Date.now() - t0), (first ||= last);
    say(last - first < 1000, `Home to ${p}: over something for ${last - first} ms`), console.log(`Home to ${p}: over something clickable for ${last - first} ms, from ${first} ms (${looks} looks)`);
  }
  await ctx.close();
}
for (const [name, end] of [["key", (p) => p.keyboard.press("a")], ["click", (p) => p.mouse.click(640, 200)]]) {
  const ctx = await open(1280, 800, "en");
  await ctx.addInitScript(() => (window.__start = localStorage.getItem("next") ?? "one"));
  const dawn = (p) => p.evaluate(() => "dawn" in document.documentElement.dataset);
  const page = await ctx.newPage();
  await page.goto(`${base}#home`), await page.waitForTimeout(400);
  say(await dawn(page), "a real start opens with the dawn");
  await end(page), await page.waitForTimeout(120);
  say(!(await dawn(page)), `the first ${name} ends it`);
  await page.close();
  const again = await ctx.newPage(); // the window is made again in the same start
  await again.goto(`${base}#home`), await again.waitForTimeout(400);
  say(!(await dawn(again)), "a window made again has no dawn");
  await again.evaluate(() => localStorage.setItem("next", "two")), await again.close();
  const next = await ctx.newPage();
  await next.goto(`${base}#home`), await next.waitForTimeout(400);
  say(await dawn(next), "the next start has it");
  await ctx.close();
}
{
  const ctx = await open(1280, 800, "en"), page = await ctx.newPage();
  await page.goto(`${base}#home`), await page.waitForTimeout(300);
  say(!(await page.evaluate(() => "dawn" in document.documentElement.dataset)), "without a known start there is no dawn");
}
console.log(bad ? `${bad} bad` : "all good");
await browser.close();
