// The bottom bar by coordinates: at every height of the bar a pointer going from left to right meets all five places, one
// after another, with nothing between them. Needs `npx vite`. Usage: node scripts/arc-hit.mjs [--base=url]
import { chromium } from "playwright-core";
import { join } from "node:path";

const base = process.argv.find((a) => a.startsWith("--base="))?.slice(7) ?? "http://localhost:5320/";
const browser = await chromium.launch({ executablePath: join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe") });
const ORDER = ["home", "connections", "work", "memory", "activity"].map((p) => `nav-${p}`).join(" ");
let bad = 0;
for (const [w, h, lang, scale] of [[1280, 800, "en", 1], [1919, 1079, "en", 1], [900, 560, "en", 1], [640, 480, "de", 1], [1280, 800, "ar", 1], [1280, 800, "en", 1.25]]) {
  const page = await browser.newPage({ viewport: { width: w, height: h } });
  await page.addInitScript(([lang, scale]) => {
    localStorage.setItem("sc.lang", lang);
    localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "off", look: { theme: "dark", scale } } }));
  }, [lang, scale]);
  await page.goto(base + "#memory");
  await page.waitForSelector("#nav-home");
  await page.waitForTimeout(800);
  const rows = await page.evaluate(() => {
    const r = [...document.querySelectorAll(".arc-c")].map((e) => e.getBoundingClientRect());
    const x0 = Math.min(...r.map((q) => q.left)), x1 = Math.max(...r.map((q) => q.right)), top = r[0].top, out = {};
    for (let y = Math.ceil(top) + 1; y < innerHeight; y += 3) {
      const met = [];
      for (let x = x0 + 0.5; x < x1; x += 0.5) {
        const id = document.elementFromPoint(x, y)?.closest(".arc-c")?.id ?? "nothing";
        if (met.at(-1) !== id) met.push(id);
      }
      (out[met.join(" ")] ??= []).push(y);
    }
    return { out, high: Math.round(innerHeight - top), wide: Math.round(r[0].width) };
  });
  const want = lang === "ar" ? ORDER.split(" ").reverse().join(" ") : ORDER, ok = Object.keys(rows.out).join() === want;
  bad += !ok;
  console.log(ok ? "ok " : "BAD", `${w}x${h} ${lang} ${scale}: columns ${rows.wide} px wide, ${rows.high} px high`, ok ? "" : JSON.stringify(rows.out));
  await page.close();
}
await browser.close();
process.exit(bad ? 1 : 0);
