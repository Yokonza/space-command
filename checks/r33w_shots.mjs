// r33w: pictures of AI marks close together (labels must not overlap each other or their targets) on light, dark
// and photo backgrounds at 100, 150 and 200 %, marks at the edges and corners, and a guide step. Renders the overlay's
// own page in a headless Edge with its own temp profile, stopped by its PID: no desktop window is shown or touched.
//   node checks/r33w_shots.mjs        (starts the ui dev server on port 5199 itself)
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "checks/shots/r33w");
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const vite = spawn("npx", ["vite", "--port", "5199", "--strictPort", "--host", "127.0.0.1", "--bypass-lock"], { cwd: join(ROOT, "ui"), shell: true });
for (let i = 0; i < 150; i++) {
  if (await fetch("http://127.0.0.1:5199/character-lab.html").then((r) => r.ok, () => false)) break;
  await sleep(200);
}
const server = await chromium.launchServer({ channel: "msedge", headless: true }); // Playwright gives it a fresh temp profile
const pid = server.process().pid;
const browser = await chromium.connect(server.wsEndpoint());

// what: "row" (5 marks close together), "edges" (rows in the corners and at the edges), "guide" (a guide step)
async function shot(name, scale, bg, what) {
  const page = await browser.newPage({ viewport: { width: 900, height: 600 }, deviceScaleFactor: scale });
  await page.goto("http://127.0.0.1:5199/character-lab.html");
  await page.waitForSelector("#stage .ctl-pill");
  await page.evaluate(([bg, what]) => {
    const st = document.getElementById("stage");
    st.dataset.bg = bg;
    st.scrollIntoView();
    const e = globalThis.__fake.emit;
    const W = st.clientWidth, H = st.clientHeight;
    const words = ["Save", "Send", "Attach file", "Bold text", "Close"];
    const kinds = ["box", "circle", "underline", "box", "circle"];
    const row = (x, y) => words.map((text, i) => ({ kind: kinds[i], area: [x + i * 30, y, 24, 24], text }));
    if (what === "row") e("marks", row(W * 0.38, H * 0.5));
    if (what === "edges")
      e("marks", [...row(0, 0).slice(0, 2), ...row(W - 144, 0).slice(3), ...row(0, H - 24).slice(2, 3), ...row(W - 24, H - 24).slice(0, 1)]);
    if (what === "guide") e("guide", { area: [W * 0.4, H * 0.55, 70, 26], pointer: [W * 0.15, H * 0.85, 1, 1], label: "Click Bold", i: 2, of: 3 });
  }, [bg, what]);
  await sleep(1200);
  await page.locator("#stage").screenshot({ path: join(OUT, name) });
  console.log("shot", name);
  await page.close();
}

try {
  for (const scale of [1, 1.5, 2]) for (const bg of ["light", "dark", "photo"]) await shot(`row-${bg}-${scale * 100}.png`, scale, bg, "row");
  await shot("edges-dark-100.png", 1, "dark", "edges");
  await shot("edges-photo-200.png", 2, "photo", "edges");
  await shot("guide-light-100.png", 1, "light", "guide");
} finally {
  await browser.close().catch(() => {});
  await server.close().catch(() => {});
  spawnSync("python", ["-I", join(ROOT, "checks/end_tree.py"), String(pid)]);
  spawnSync("python", ["-I", join(ROOT, "checks/end_tree.py"), String(vite.pid)]); // the whole tree: shell, npx and vite
}
