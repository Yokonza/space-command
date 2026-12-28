// Caption contrast in the built app over our own full-screen testwin backdrops (white, black, grey, silver, photo-like).
// python -I checks/agents.py --turn-app node app/captions.mjs <out dir> [exe folder]
// Fresh temporary app data. Pictures are only of the caption's rectangle, and only after it is checked to show our
// own backdrop. For each glyph pixel: contrast of the caption's ink against what is behind it (the backdrop, through
// the caption background if any; the soft shadow around letters is not counted). Prints one JSON line; exit 1 below 4.5:1.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";

const out_dir = process.argv[2] ?? "captions-out";
const exe = process.argv[3] ?? "E:/sc-c4-target/x86_64-pc-windows-gnullvm/debug";
const port = 9372;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const py = (code, ...args) => execFileSync("python", ["-I", "-c", `import sys; sys.path.insert(0, 'checks')\n${code}`, ...args], { encoding: "utf-8" }).trim();
const tmp = mkdtempSync(join(tmpdir(), "sc-captions-"));
mkdirSync(out_dir, { recursive: true });
const out = { cases: {} };

// One case: crops of the screen (what is behind), the overlay page, and the overlay without its words; then the numbers.
const MEASURE = String.raw`
import json, sys
from PIL import Image, ImageGrab
d, name, l, t, w, h, ink, solid = sys.argv[1], sys.argv[2], *map(int, sys.argv[3:7]), sys.argv[7], sys.argv[8]
a = Image.open(f"{d}/{name}-page.png").convert("RGBA"); size = a.size
b = Image.open(f"{d}/{name}-panel.png").convert("RGBA").resize(size)
s = ImageGrab.grab(bbox=(l, t, l + w, t + h), all_screens=True).convert("RGB").resize(size)
px = list(s.getdata())
# Only our backdrop may be in the picture: one colour (solid) or flat 48 px patches (photo).
if solid != "photo":
    ours = sum(p == px[len(px) // 2] for p in px) / len(px) > 0.99
else:
    ours = sum(px[i] == px[i + 1] for i in range(len(px) - 1)) / len(px) > 0.9
if not ours:
    print(json.dumps({"error": "something other than our backdrop was behind the caption; no picture kept"})); sys.exit()
lin = lambda v: v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4
lum = lambda c: 0.2126 * lin(c[0] / 255) + 0.7152 * lin(c[1] / 255) + 0.0722 * lin(c[2] / 255)
ink = tuple(int(ink[i:i + 2], 16) for i in (1, 3, 5)); li = lum(ink)
behind = Image.alpha_composite(s.convert("RGBA"), b).convert("RGB")
seen = Image.alpha_composite(s.convert("RGBA"), a).convert("RGB")
seen.save(f"{d}/{name}.png")
for f in ("page", "panel"):
    import os; os.remove(f"{d}/{name}-{f}.png")
ratios = sorted(
    (max(li, lb) + 0.05) / (min(li, lb) + 0.05)
    for p, q in zip(a.getdata(), behind.getdata())
    if p[3] >= 230 and max(abs(p[i] - ink[i]) for i in range(3)) < 40
    for lb in [lum(q)]
)
if not ratios:
    print(json.dumps({"error": "no letters found"})); sys.exit()
print(json.dumps({"glyph_px": len(ratios), "worst_5pct": round(ratios[len(ratios) // 20], 2), "share_ok": round(sum(r >= 4.5 for r in ratios) / len(ratios), 3)}))
`;

let app, win, b;
try {
  for (let tries = 0; tries < 30 && !b; tries++) {
    py("import agents; agents.wait_turn()");
    while (execFileSync("powershell", ["-NoProfile", "-Command", "@(Get-Process space-command -EA 0 | ? { $_.StartTime -gt (Get-Date).AddHours(-3) }).Count"], { encoding: "utf-8" }).trim() !== "0") await sleep(10000);
    app = spawn(join(exe, "space-command.exe"), [], {
      env: { ...process.env, SC_APP_DATA: join(tmp, "app"), SC_HANDS_DATA: join(tmp, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(tmp, "wv"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
      stdio: "ignore",
    });
    for (let i = 0; i < 60 && !b && app.exitCode === null; i++) b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => sleep(500).then(() => null));
    if (!b) await sleep(30000);
  }
  const pages = () => b.contexts().flatMap((c) => c.pages());
  let p;
  for (let i = 0; i < 120 && !p; i++) (p = pages().find((x) => /overlay\.html/.test(x.url()))) || (await sleep(250));
  await p.waitForFunction(() => window.__TAURI_INTERNALS__ && document.querySelector(".cap"), null, { timeout: 30000 });
  const call = (cmd, args = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  await call("set", { path: "first_run", value: false });
  // Middle of the screen, clear of any title bar; replies on and colour on Auto (the defaults).
  await call("set", { path: "overlay.y", value: 0.45 });
  await call("set", { path: "overlay.color", value: "auto" });
  let n = 0;
  for (const fill of ["white", "silver", "grey", "black", "photo"]) {
    win = spawn(join(exe, "testwin.exe"), ["SC Backdrop", tmp, "--backdrop", "--top", "--fill", fill], { stdio: "ignore" });
    await sleep(1500);
    for (const bg of ["none", "glass", "dark"]) {
      await call("set", { path: "overlay.background", value: bg });
      await sleep(400);
      // A new reply makes the app sample the desktop behind the caption again.
      await call("plugin:event|emit", { event: "reply", payload: { id: `c${++n}`, text: "Your report is saved in Documents.", done: true } });
      await sleep(2500);
      const box = await p.evaluate(() => {
        // The caption background's box when it shows (a hidden one measures 0 x 0 at the window's corner), else the words.
        const t = document.querySelector(".cap-text").getBoundingClientRect(), g = document.querySelector(".cap-bg").getBoundingClientRect();
        const r = g.width > 0 ? g : t;
        const x = Math.floor(Math.min(r.left, t.left)) - 4, y = Math.floor(Math.min(r.top, t.top)) - 4;
        return { x, y, width: Math.ceil(Math.max(r.right, t.right)) + 4 - x, height: Math.ceil(Math.max(r.bottom, t.bottom)) + 4 - y, ink: document.querySelector(".cap").dataset.ink, busy: "busy" in document.querySelector(".cap").dataset, color: getComputedStyle(document.querySelector(".cap-text")).color };
      });
      const pos = await call("plugin:window|outer_position", { label: "overlay" });
      const scale = await call("plugin:window|scale_factor", { label: "overlay" });
      const name = `${fill}-${bg}`;
      const clip = { x: box.x, y: box.y, width: box.width, height: box.height };
      await p.screenshot({ path: join(out_dir, `${name}-page.png`), clip, omitBackground: true, scale: "device", animations: "disabled" });
      await p.evaluate(() => (document.querySelector(".cap-text").style.visibility = "hidden"));
      await p.screenshot({ path: join(out_dir, `${name}-panel.png`), clip, omitBackground: true, scale: "device", animations: "disabled" });
      await p.evaluate(() => (document.querySelector(".cap-text").style.visibility = ""));
      const rgb = box.color.match(/\d+/g).slice(0, 3).map(Number);
      const hex = "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");
      const [l, t] = [Math.round(pos.x + box.x * scale), Math.round(pos.y + box.y * scale)];
      const m = JSON.parse(py(MEASURE, out_dir, name, String(l), String(t), String(Math.round(box.width * scale)), String(Math.round(box.height * scale)), hex, fill));
      out.cases[name] = { ink: box.ink, panel: box.busy, ...m };
    }
    win.kill();
    win = null;
    await sleep(500);
  }
} catch (e) {
  out.error = String(e.message ?? e).slice(0, 300);
} finally {
  await b?.close().catch(() => {});
  win?.kill();
  try {
    execFileSync("python", ["-I", join(import.meta.dirname, "../checks/end_tree.py"), String(app?.pid)], { stdio: "ignore" });
  } catch {
    /* already gone */
  }
  await sleep(1000);
  try {
    rmSync(tmp, { recursive: true, force: true });
  } catch {
    /* WebView2 may still hold a file */
  }
}
console.log(JSON.stringify(out));
process.exit(!out.error && Object.values(out.cases).every((c) => !c.error && c.worst_5pct >= 4.5) ? 0 : 1);
