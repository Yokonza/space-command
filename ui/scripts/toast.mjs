// Does the Undo note lie on the words or the answer? Pictures at the three window sizes, and how many pixels it covers.
// Usage: node scripts/toast.mjs <base-url> <folder> [name]   (needs `npx vite`)
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
const [base, out, name = "toast"] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe });
let bad = 0;
const asks = { hello: ["", ""], fly: ["volume 30 and then open the big spreadsheet", ""], short: ["volume 30", "Done."], long: ["Oh dear, that is far too loud now, could you please put it back the way it was before, thank you ever so much", "I can't think yet: no AI is chosen. Short commands like \"scroll down\" work now. Choose one in Connections, AI models."] };
for (const [w, h] of [[720, 480], [1276, 720], [1920, 1040]]) for (const [kind, [title, text]] of Object.entries(asks)) {
  const page = await (await browser.newContext({ viewport: { width: w, height: h } })).newPage();
  await page.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: {}, roles: { brain: null } })));
  await page.goto(`${base}#home`);
  await page.waitForFunction(() => window.__fake);
  await page.waitForTimeout(1200);
  await page.evaluate(([title, text]) => { if (title) __fake.emit("task", { id: "w", title, status: text ? "done" : "running", step: 1, steps: 3, detail: "Applied" }); if (text) __fake.emit("reply", { id: "w", text, done: true }); __fake.emit("undo", { what: "set the volume to 60%", at: 5 }); }, [title, text]);
  await page.waitForTimeout(1500);
  const r = await page.evaluate(() => {
    const a = document.querySelector(".toast").getBoundingClientRect(), over = (s) => { const b = document.querySelector(s)?.getBoundingClientRect() ?? new DOMRect(); return Math.round(Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left)) * Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top))); };
    const b = document.querySelector(".berth").getBoundingClientRect();
    return { words: over(".request") + over(".hello"), answer: over(".answer"), toast: [a.top, a.bottom].map(Math.round), room: [b.top, b.bottom].map(Math.round) };
  });
  bad += r.words + r.answer;
  console.log(`${w}x${h} ${kind}`, JSON.stringify(r));
  await page.screenshot({ path: join(out, `${name}-${w}-${kind}.png`) });
  await page.close();
}
await browser.close();
process.exit(bad ? 1 : 0);
