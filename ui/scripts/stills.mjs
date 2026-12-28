// The three pictures of the sky for PCs that do not draw it (src/main/horizon/still-*.webp), made from the shader.
// Needs `npx vite` running. Usage: node scripts/stills.mjs [base-url]
import { chromium } from "playwright-core";
import { writeFileSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2] ?? "http://localhost:5320/";
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
const page = await browser.newPage({ viewport: { width: 1920, height: 1200 } });
await page.goto(base + "boot.js");
for (const theme of ["light", "purple", "dark"]) {
  const data = await page.evaluate(async (theme) => {
    const { Sky } = await import("/src/main/horizon/sky.ts");
    const c = document.createElement("canvas");
    c.style.cssText = "position:fixed;inset:0;width:1920px;height:1200px";
    document.body.replaceChildren(c);
    const sky = new Sky(c, theme);
    sky.build();
    sky.scale = 1;
    sky.wash = 0;
    sky.frame(0);
    return c.toDataURL("image/webp", 0.82);
  }, theme);
  const bytes = Buffer.from(data.split(",")[1], "base64");
  writeFileSync(new URL(`../src/main/horizon/still-${theme}.webp`, import.meta.url), bytes);
  console.log(theme, bytes.length);
}
await browser.close();
