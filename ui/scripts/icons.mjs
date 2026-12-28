// Renders app and tray icons from the live character into ../app/icons. Needs the dev server.
// Usage: node scripts/icons.mjs [base-url]
import { chromium } from "playwright-core";
import { mkdirSync, existsSync, writeFileSync, readFileSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2] ?? "http://localhost:4317/";
const out = new URL("../../app/icons/", import.meta.url).pathname.replace(/^\/(\w:)/, "$1");
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe });

async function render(px, mono, file) {
  const page = await (await browser.newContext({ viewport: { width: px, height: px }, deviceScaleFactor: 1 })).newPage();
  await page.goto(`${base}character-lab.html?icon=${px}${mono ? `&mono=${mono}` : ""}`);
  await page.waitForSelector("canvas");
  await page.locator("canvas").screenshot({ path: join(out, file), omitBackground: true });
  await page.close();
}

const sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024];
for (const s of sizes) await render(s, null, `${s}.png`);
for (const s of [16, 20, 24, 32]) for (const m of ["light", "dark"]) await render(s, m, `tray-${m}-${s}.png`);
await browser.close();

// ICO with PNG entries (Windows Vista and later read these).
const ico = (list, pre = "") => {
  const pngs = list.map((s) => readFileSync(join(out, `${pre}${s}.png`)));
  const head = Buffer.alloc(6 + 16 * pngs.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(pngs.length, 4);
  let off = head.length;
  pngs.forEach((p, i) => {
    const s = list[i], e = 6 + 16 * i;
    head[e] = s >= 256 ? 0 : s;
    head[e + 1] = s >= 256 ? 0 : s;
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(p.length, e + 8);
    head.writeUInt32LE(off, e + 12);
    off += p.length;
  });
  return Buffer.concat([head, ...pngs]);
};
writeFileSync(join(out, "icon.ico"), ico([16, 20, 24, 32, 40, 48, 64, 128, 256]));
for (const m of ["light", "dark"]) writeFileSync(join(out, `tray-${m}.ico`), ico([16, 20, 24, 32], `tray-${m}-`));
console.log("icons in", out);
