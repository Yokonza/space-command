// Walks the whole first run of the dev app as a new person on a small PC would, through WebView2's debug port.
// node app/firstrun.mjs <ram_mb> [exe folder]   Uses a fresh temporary app-data and WebView2 folder; the owner's settings are not touched.
// Acts only on our own testwin ("SC Bench"), after checks/agents.py wait_turn(). Prints one JSON line; exit 1 when a check fails.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "../ui/node_modules/playwright-core/index.mjs";

const ram = process.argv[2] ?? "4096";
const exe = process.argv[3] ?? "E:/sc-c4-target/x86_64-pc-windows-gnullvm/debug";
const port = 9371;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const py = (code) => execFileSync("python", ["-I", "-c", `import sys; sys.path.insert(0, 'checks'); import agents\n${code}`], { encoding: "utf-8" }).trim();
const tmp = mkdtempSync(join(tmpdir(), "sc-firstrun-"));
const out = { ram_mb: Number(ram), checks: {}, seen: {} };
const check = (name, ok, what) => ((out.checks[name] = !!ok), what !== undefined && (out.seen[name] = what));

let app, win, b, p;
try {
  // The app holds the acting lock while it runs and ends at once when another copy got it first: then wait and start again.
  for (let tries = 0; tries < 30 && !b; tries++) {
    py("agents.wait_turn()");
    // Another copy just started (say an installer test) would get our start as "show yourself": wait it out.
    // shortcut: copies older than 3 hours are taken as stale leftovers that ignore new starts.
    while (execFileSync("powershell", ["-NoProfile", "-Command", "@(Get-Process space-command -EA 0 | ? { $_.StartTime -gt (Get-Date).AddHours(-3) }).Count"], { encoding: "utf-8" }).trim() !== "0") await sleep(10000);
    app = spawn(join(exe, "space-command.exe"), [], {
      env: { ...process.env, SC_FAKE_RAM_MB: ram, SC_APP_DATA: join(tmp, "app"), SC_HANDS_DATA: join(tmp, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(tmp, "wv"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}` },
      stdio: "ignore",
    });
    for (let i = 0; i < 60 && !b && app.exitCode === null; i++) b = await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => sleep(500).then(() => null));
    if (!b) await sleep(30000);
  }
  const pages = () => b.contexts().flatMap((c) => c.pages());
  // A window not loaded yet shows about:blank (the overlay too): wait for the main page itself.
  for (let i = 0; i < 120 && !p; i++) (p = pages().find((x) => /^http:\/\/tauri\.localhost\/(index\.html)?(#|$)/.test(x.url()))) || (await sleep(250));
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message.slice(0, 160)));
  const call = (cmd, args = {}) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  const click = (sel, ms = 8000) => p.locator(sel).first().click({ timeout: ms });
  const text = (sel) => p.locator(sel).first().innerText({ timeout: 3000 }).catch(() => "");

  // Light mode: the app started WebView2 without the graphics card.
  const info = await (await b.newBrowserCDPSession()).send("SystemInfo.getInfo");
  check("light_mode", info.gpu.featureStatus.gpu_compositing?.startsWith("disabled"), info.gpu.featureStatus.gpu_compositing);

  await p.locator('[aria-label="Set up Space Command"]').waitFor({ timeout: 20000 });
  await click('button:has-text("Start")');

  // Choose an AI: what is offered first, then Claude Code found on this PC, with haiku.
  await p.locator('[aria-label="Where the AI runs"]').waitFor();
  await sleep(600);
  out.seen.ai_default = await text('[aria-label="Where the AI runs"] [aria-checked="true"] strong');
  out.seen.ai_local = await p.locator('[aria-label="Where the AI runs"] [role="radio"]:has-text("On this computer")').click().then(() => sleep(400)).then(() => text(".fr-model"));
  check("ai_default_agent", out.seen.ai_default === "Coding agent on this PC", out.seen.ai_default);
  check("ai_local_fits", out.seen.ai_local.includes(Number(ram) <= 4096 ? "LFM" : "Qwen"), out.seen.ai_local.split("\n")[0]);
  await click('[role="radio"]:has-text("Coding agent on this PC")');
  const cc = p.locator('[role="group"][aria-label="Coding agents on this PC"] [role="group"][aria-label="Claude Code"]');
  await cc.locator('button[aria-label^="Claude Code model"]').click({ timeout: 8000 });
  await p.getByRole("option", { name: "haiku", exact: true }).click({ timeout: 5000 });
  await cc.locator('button:text-is("Use as thinking AI")').click();
  for (let i = 0; i < 20 && (await call("state")).roles.brain !== "claude-code:haiku"; i++) await sleep(250);
  check("ai_chosen", (await call("state")).roles.brain === "claude-code:haiku");
  await click('button:has-text("Continue")');

  // Voice: the suggestion, start the download, cancel it.
  const get = p.locator('.fr-sw button:has-text("Get Parakeet")');
  await get.waitFor({ timeout: 8000 });
  await sleep(500); // the hardware answer
  const offer = await get.innerText();
  check("voice_suggestion", offer.includes(Number(ram) <= 8192 ? "Piper" : "Kokoro"), offer);
  await get.click();
  await sleep(1500);
  const cancel = p.locator('.fr-sw button:text-is("Cancel")');
  check("voice_cancel_button", await cancel.isVisible());
  if (await cancel.isVisible()) await cancel.click();
  await sleep(1500);
  const dls = (await call("state")).downloads;
  check("voice_canceled", !Object.values(dls).some((d) => d.status === "downloading" || d.status === "installing"), Object.fromEntries(Object.entries(dls).map(([k, v]) => [k, v.status])));
  check("voice_offered_again", /^Get Parakeet/.test(await text(".fr-sw button")), await text(".fr-sw button"));
  await click('button:has-text("Continue")');

  // Practice on the sample note.
  await click('button:has-text("Apply it")');
  await p.locator('[aria-label="Done"]').waitFor({ timeout: 5000 });
  await click('button:has-text("Continue")');

  // Make it yours: Act mode, then the safe first request.
  await click('button[aria-label^="Mode"]');
  await p.getByRole("option", { name: "Act", exact: true }).click();
  await click('.fr-try button:has-text("Ask it")');
  for (let i = 0; i < 240 && !/Try again/.test(await text(".fr-try button")); i++) await sleep(500);
  const hello = await text(".fr-try .fr-heard");
  check("first_request", /Try again/.test(await text(".fr-try button")) && hello.length > 10, hello.slice(0, 160));
  await click('button:has-text("Open workspace")');
  await p.locator('[aria-label="Set up Space Command"]').waitFor({ state: "detached", timeout: 5000 });

  // Connections > Apps > Obsidian works through the screen: nothing to connect or type.
  await click('nav.side button[aria-label="Connections"]');
  await click('[role="radiogroup"][aria-label="Kind"] [role="radio"]:has-text("Apps")');
  await click('button[aria-label^="Obsidian"]');
  // A screen app has nothing to connect: the sheet says so plainly.
  const sheet = await p.locator('[role="dialog"]').last().innerText({ timeout: 5000 });
  check("app_works_on_screen", /nothing to connect/.test(sheet), sheet.slice(0, 120));
  await p.locator('[role="dialog"]').last().press("Escape");

  // One real, safe request on our own test window.
  win = spawn(join(exe, "testwin.exe"), ["SC Bench", tmp, "--form", "--front"], { stdio: ["ignore", "pipe", "ignore"] });
  const handle = await new Promise((r) => win.stdout.once("data", (d) => r(Number(String(d).trim()))));
  await click('nav.side button[aria-label="Home"]');
  const box = p.locator('textarea[aria-label="Ask Space Command"]');
  await box.fill("Turn on Wrap lines in SC Bench.");
  await box.press("Enter");
  let ok = false;
  for (let i = 0; i < 240 && !ok; i++) (ok = py(`print(any('Wrap' in t and on == 1 for _, t, on in agents.children(${handle})))`) === "True") || (await sleep(500));
  check("acted_on_testwin", ok);
  out.seen.errors = errors;
} catch (e) {
  out.error = String(e.message ?? e).slice(0, 300);
  out.seen.pages = b?.contexts().flatMap((c) => c.pages().map((x) => x.url()));
  out.seen.screen = await p?.evaluate(() => (document.querySelector('[aria-label="Set up Space Command"]') ?? document.body).innerText.slice(0, 400)).catch(() => "");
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
process.exit(!out.error && Object.values(out.checks).every(Boolean) ? 0 : 1);
