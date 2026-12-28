// The clouds at 60, 30 and 15 pictures a second: how far one picture is from the next, and strips of the same moments to
// look at. Needs `npx vite` running. Usage: node scripts/clouds.mjs <base-url> <folder for the strips>
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
const [base, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
for (const theme of ["light", "purple", "dark"]) {
  const page = await (await browser.newContext({ viewport: { width: 1280, height: 800 } })).newPage();
  await page.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full" } })));
  await page.goto(`${base}#home`);
  await page.waitForFunction(() => window.__stage?.sky && document.querySelector(".sky.on"));
  await page.waitForTimeout(3000);
  const got = await page.evaluate((theme) => {
    const s = window.__stage, sky = s.sky;
    cancelAnimationFrame(s.raf);
    s.raf = 1; // the page's own loop stands
    sky.to(theme, 0.001, 1);
    sky.frame(0.1, 0);
    const c = document.createElement("canvas");
    c.width = sky.canvas.width;
    c.height = sky.canvas.height;
    const x = c.getContext("2d", { willReadFrequently: true }), pic = (dt) => { sky.frame(dt, dt); x.drawImage(sky.canvas, 0, 0); return x.getImageData(0, 0, c.width, c.height).data; };
    const steps = {};
    for (const hz of [60, 30, 15]) {
      const count = new Array(256).fill(0);
      let n = 0;
      for (let i = 0; i < 10; i++) {
        pic(1.7);
        const p = pic(1 / hz).slice(), q = pic(1 / hz);
        for (let k = 0; k < p.length; k += 4) (count[Math.max(Math.abs(p[k] - q[k]), Math.abs(p[k + 1] - q[k + 1]), Math.abs(p[k + 2] - q[k + 2]))]++, n++);
      }
      const at = (part) => { let sum = 0; for (let i = 0; i < 256; i++) if ((sum += count[i]) >= n * part) return i; };
      steps[hz] = { middle: at(0.5), "99 %": at(0.99), "99.9 %": at(0.999), most: at(1) };
    }
    return steps;
  }, theme);
  console.log(theme, JSON.stringify(got));
  if (theme === "light") {
    // Eight moments 1/60 s apart, as 60 and as 30 pictures a second show them: a part of the clouds, twice as large.
    const strips = await page.evaluate(() => {
      const sky = window.__stage.sky, W = sky.canvas.width, H = sky.canvas.height, all = [];
      const put = () => { const c = document.createElement("canvas"); c.width = 220; c.height = 140; const x = c.getContext("2d"); x.drawImage(sky.canvas, W * 0.35, H * 0.55, 220, 140, 0, 0, 220, 140); return c.toDataURL(); };
      for (let i = 0; i < 6; i++) (sky.frame(1 / 60, 1 / 60), all.push(put()));
      return [all, all.map((_, i) => all[i - (i % 2)])];
    });
    const show = await browser.newPage({ viewport: { width: 1340, height: 330 } });
    await show.setContent(`<body style="margin:0;font:13px sans-serif">${strips.map((s, i) => `<div>${[60, 30][i]} a second</div><div>${s.map((u) => `<img src="${u}" style="margin-right:2px">`).join("")}</div>`).join("")}`);
    await show.screenshot({ path: join(out, "clouds.png") });
    await show.close();
  }
  await page.context().close();
}
await browser.close();
