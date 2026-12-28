// What the app costs with every window closed, the character hidden and no AI resting, and that it comes back; only inside
// the test room (room.ps1 -Release -App rest.mjs).
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { app, check, connect, mainDown, runAll, sleep, until } from "./app.mjs";

// Private megabytes of the app, Hands and every page together, with the character hidden. Its page and the bar's stay asleep
// for the aura and the bar's first letters: 148 to 153 measured, 159 after use (decided 27 Dec; 85 was for pages that end).
const LIMIT = 165;
const SHOWN = 200; // and with it on the screen
const ps = (js) => execFileSync("powershell", ["-NoProfile", "-Command", `${js}; exit 0`], { encoding: "utf8", maxBuffer: 2 ** 26 }).trim();
const ours = () => ps(`Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(space-command|sc-hands)' -or ($_.Name -like 'msedgewebview2*' -and $_.CommandLine -match 'sc-rest-') } | ForEach-Object { "$($_.Name) $([math]::Round($_.PrivatePageCount / 1MB, 1))" }`).split(/\r?\n/).filter(Boolean);
const mb = (rows) => rows.reduce((s, r) => s + +r.split(" ")[1], 0);
const pages = (rows) => rows.filter((r) => r.startsWith("msedgewebview2")).length;

/** `rest`: seconds the pages wait before they end, instead of the real 1 and 3 minutes. */
function start(state, rest) {
  const dir = mkdtempSync(join(tmpdir(), "sc-rest-"));
  mkdirSync(join(dir, "app"));
  writeFileSync(join(dir, "app/settings.json"), JSON.stringify({ first_run: false, roles: {}, settings_rev: 6, ...state }));
  const env = { ...process.env, SC_APP_DATA: join(dir, "app"), SC_HANDS_DATA: join(dir, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(dir, "web"), ...(rest ? { SC_REST_S: String(rest) } : {}) };
  const again = (args) => spawn(app, args, { stdio: "ignore", env });
  return { p: again(["--tray"]), again };
}
const general = { start_with_windows: false, auto_update: false };

await runAll({
  // As nearly everybody has it: the character stands on the screen, every window is closed.
  async shown_at_rest() {
    const a = start({ settings: { general } });
    try {
      await until("the overlay", () => pages(ours()), 60000);
      await sleep(240000);
      const rows = ours();
      console.log(`  ${mb(rows).toFixed(0)} MB = ${rows.join(", ")}`);
      check(mb(rows) < SHOWN, `${mb(rows).toFixed(0)} MB, over ${SHOWN}`);
    } finally {
      a.p.kill();
      await until("the app to end", () => !ours().length);
    }
  },
  // Hidden before a restart: its page is made after 10 s and sleeps, and "Unhide" (the same call as the tray's) brings it back.
  async closed_and_hidden() {
    const a = start({ hidden: true, settings: { general } });
    try {
      await sleep(30000);
      const rows = ours();
      console.log(`  ${mb(rows).toFixed(0)} MB = ${rows.join(", ")}`);
      check(pages(rows), "the page for the first order was not made");
      a.again([]); // the one that runs opens its main window
      const main = await connect();
      const t = Date.now();
      await main.call("hide_character", { on: false });
      await connect((u) => u.includes("overlay.html"));
      console.log(`  the character's page was back after ${Date.now() - t} ms`);
      await main.call("hide_character", { on: true });
      const w = ps(`Get-Process space-command | ForEach-Object { $_.CloseMainWindow() }`); // to the tray
      console.log(`  closed: ${w}`);
      main.leave();
      await sleep(270000); // the main window ends after 1 minute, the character's page sleeps after 3
      console.log(`  ${ours().join(", ")}`);
      console.log(`  after use: ${mb(ours()).toFixed(0)} MB`);
      check(mb(rows) < LIMIT, `${mb(rows).toFixed(0)} MB, over ${LIMIT}`);
      check(mb(ours()) < LIMIT, `after use ${mb(ours()).toFixed(0)} MB, over ${LIMIT}`);
    } finally {
      a.p.kill();
      await until("the app to end", () => !ours().length);
    }
  },
  // "Hide when idle": the page sleeps after its rest; an order wakes it.
  async hide_when_idle() {
    const a = start({ settings: { general, overlay: { hide_when_idle: true } } }, 10);
    try {
      await until("the overlay", () => pages(ours()), 60000);
      await sleep(40000);
      const rows = ours();
      console.log(`  asleep: ${mb(rows).toFixed(0)} MB = ${rows.join(", ")}`);
      a.again([]);
      const main = await connect();
      await sleep(2000);
      mainDown(); // in front, it says the answer itself and the overlay does not
      await sleep(15000); // the page sleeps again
      await main.call("ask", { text: "dark mode" });
      const o = await connect((u) => u.includes("overlay.html"));
      const said = await until("the answer on the character", () => o.read("document.body.innerText"), 8000).catch(async (e) => {
        throw new Error(`${e.message}; the page: ${await o.read("JSON.stringify([document.visibilityState, document.documentElement.dataset, document.body.innerHTML.replace(/<svg.*?<\\/svg>/gs, '').slice(0, 1500)])")}`);
      });
      console.log(`  it shows: ${said.replace(/\s+/g, " ").slice(0, 80)}`);
      check(mb(rows) < LIMIT, `asleep ${mb(rows).toFixed(0)} MB, over ${LIMIT}`);
    } finally {
      a.p.kill();
      await until("the app to end", () => !ours().length);
    }
  },
});
