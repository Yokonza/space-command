// r33m 6: pictures of our own overlay (window line, numbers, marks, pill, caption) on white, dark and busy
// backgrounds, at 100 and 200 % scaling, with and without reduced motion. Renders the overlay's own page in a headless
// Edge with a temp profile: no desktop window is shown, read or touched.
//   node checks/r33m_shots.mjs        (starts the ui dev server on port 5199 itself)
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
import { spawn, spawnSync } from "node:child_process";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "checks/shots/r33m");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const vite = spawn("npx", ["vite", "--port", "5199", "--strictPort", "--host", "127.0.0.1", "--bypass-lock"], { cwd: join(ROOT, "ui"), shell: true });
for (let i = 0; i < 150; i++) {
  if (await fetch("http://127.0.0.1:5199/character-lab.html").then((r) => r.ok, () => false)) break;
  await sleep(200);
}
let browser;
try {
  browser = await chromium.launch({ channel: "msedge", headless: true });
  for (const scale of [1, 2])
    for (const motion of ["no-preference", "reduce"])
      for (const bg of ["light", "dark", "photo"]) {
        if (motion === "reduce" && scale === 2) continue;
        const page = await browser.newPage({ viewport: { width: 900, height: 600 }, deviceScaleFactor: scale, reducedMotion: motion });
        await page.goto("http://127.0.0.1:5199/character-lab.html");
        await page.waitForSelector("#stage .ctl-pill");
        await page.evaluate((bg) => {
          const st = document.getElementById("stage");
          st.dataset.bg = bg;
          st.scrollIntoView();
          const e = globalThis.__fake.emit;
          const W = st.clientWidth, H = st.clientHeight;
          e("control", { on: true, label: "Export", area: [W * 0.62, H * 0.66, 90, 32], window: [24, H * 0.3, W - 48, H * 0.56] });
          e("numbers", Array.from({ length: 4 }, (_, i) => ({ n: i + 1, area: [44 + i * (W - 100) / 4, H * 0.34, 60, 24] })));
          e("marks", [
            { kind: "box", area: [48, H * 0.46, 100, 28], text: "Save" },
            { kind: "circle", area: [W * 0.42, H * 0.46, 64, 26], text: "Cancel" },
            { kind: "underline", area: [W * 0.7, H * 0.47, 90, 20], text: "Title" },
            { kind: "arrow", area: [W * 0.3, H * 0.66, 90, 30], text: "Send" },
          ]);
          e("reply", { id: "s", text: "Here is Save.", done: true, next: { line: "I could not reach Claude.", button: "Try again", action: "again" } });
        }, bg);
        await sleep(motion === "reduce" ? 400 : 1200);
        const name = `${bg}-${scale * 100}${motion === "reduce" ? "-reduced" : ""}.png`;
        await page.locator("#stage").screenshot({ path: join(OUT, name) });
        console.log("shot", name);
        await page.close();
      }
} finally {
  await browser?.close();
  // r35t: the tree first, while its shell still lives: once the shell is gone, vite under it is found by nobody.
  spawnSync("python", ["-I", join(ROOT, "checks/end_tree.py"), String(vite.pid)]);
  vite.kill();
}
