// The finished setup and the portable zip, as a new PC gets them, only inside the test room:
//   room.ps1 -App installed.mjs -Files "<new setup>|<portable zip>|<setup of the version before>"
// The version before: people have it, and the new setup goes over it. No microphone, no network and no AI are in here.
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { check, fresh, runAll, sleep, until } from "./app.mjs";

const [, , setup, zip, before] = process.argv;
const LOCAL = process.env.LOCALAPPDATA;
const HOME = join(LOCAL, "Space Command"), EXE = join(HOME, "space-command.exe"), DATA = join(LOCAL, "SpaceCommand");
const APPS = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Space Command", RUN = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const LINKS = [join(process.env.APPDATA, "Microsoft\\Windows\\Start Menu\\Programs"), join(homedir(), "Desktop")];
const version = (file) => /_(\d+\.\d+\.\d+)_/.exec(file)[1];

const ps = (line) => execFileSync("powershell", ["-NoProfile", "-Command", line], { encoding: "utf8" }).trim();
/** A value of the registry, or nothing. */
const reg = (key, name) => ps(`(Get-ItemProperty -LiteralPath 'Registry::${key.replace("HKCU", "HKEY_CURRENT_USER")}' -ErrorAction SilentlyContinue).'${name}'; exit 0`);
const links = () => LINKS.map((d) => readdirSync(d, { recursive: true }).filter((f) => /Space Command.*\.lnk$/.test(f)).length);
const running = () => ps("(Get-Process space-command, sc-hands -ErrorAction SilentlyContinue).Count; exit 0");
// The room has no internet and WebView2 is only lent (guest.ps1), so setup is told that it is there, as on a usual PC.
execFileSync("reg", ["add", "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "/v", "pv", "/d", "150.0.0.0", "/f"], { stdio: "ignore" });

function install(file) {
  const t = Date.now();
  execFileSync(file, ["/S"], { timeout: 300000 });
  const has = ps(`(Get-Item -LiteralPath '${EXE}').VersionInfo.ProductVersion`), listed = reg(APPS, "DisplayVersion");
  check(has === version(file) && listed === has, `setup ${version(file)} left ${has}, and the Apps list says ${listed}`);
  console.log(`  setup ${has} took ${((Date.now() - t) / 1000).toFixed(1)} s`);
}
async function uninstall() {
  if (!existsSync(join(HOME, "uninstall.exe"))) return;
  execFileSync(join(HOME, "uninstall.exe"), ["/S"], { timeout: 120000 });
  await until("the program folder to go", () => !existsSync(HOME), 60000);
  // It works on from a copy in the temporary folder: shortcuts and registry go after the program folder.
  await until("the uninstaller to end", () => ps("@(Get-Process | Where-Object Path -like '*\\~nsu*').Count; exit 0") === "0", 30000);
}

/** A made-up person's routine and history, as 0.0.3 wrote them. */
function past() {
  const program = "c:\\shop\\orders.exe", step = { action: { SetText: "" }, expect: { TextIs: "" } };
  const steps = [{ place: { Control: { kind: "Edit", name: "City", automation_id: "7" } }, program, window_class: "Orders", automation_id: "7", step, texts: [0, 0] }];
  mkdirSync(join(DATA, "routines"), { recursive: true });
  writeFileSync(join(DATA, "routines/Weekly order.json"), JSON.stringify({ name: "Weekly order", values: ["Khulna"], fields: ["City"], steps, window: [program, "Orders"] }));
  const day = (n) => new Date(Date.now() - n * 86400000).toISOString().replace(/\.\d+/, "");
  const line = (id, text, n, outcome) => JSON.stringify({ id, text, when: day(n), outcome, ms: 1200, usd: 0.01, steps: [{ text: "Opened Orders", outcome: "Verified", ms: 300 }], stages: [["planned", 200]], trace: [["heard", 0], ["planned", 200]], private: false, window: [program, "Orders"] });
  writeFileSync(join(DATA, "history.jsonl"), `${line("t1", "open my orders", 3, "Verified")}\n${line("t2", "রহিমকে চিঠি লেখো", 1, "Partial")}\n`);
}
/** Everything the person has in the app, as its own pages get it. */
async function theirs(a) {
  const { settings, roles, first_run } = await a.call("state");
  return {
    settings, roles, first_run,
    routines: await a.call("routines"), routine: await a.call("routine_open", { name: "Weekly order" }),
    history: await a.call("history", { query: "" }), receipts: [await a.call("receipt", { task: "t1" }), await a.call("receipt", { task: "t2" })],
    scheduled: await a.call("schedules_list"), notes: await a.call("memory_list", { query: "" }),
  };
}
/** Where `now` lacks something `was` had, or has it otherwise. What is new in `now` is no loss. */
function lost(was, now, at = "") {
  if (was === null || typeof was !== "object") return was === now ? [] : [`${at}: ${JSON.stringify(was)} is now ${JSON.stringify(now)}`];
  if (Array.isArray(was) && was.length !== now?.length) return [`${at}: ${was.length} entries are now ${now?.length}`];
  return Object.entries(was).flatMap(([k, v]) => lost(v, now?.[k], `${at}/${k}`));
}

await runAll({
  async the_portable_zip_starts_from_an_empty_folder() {
    const dir = mkdtempSync(join(tmpdir(), "sc-portable-"));
    ps(`Expand-Archive -LiteralPath '${zip}' '${dir}\\app'`);
    const said = JSON.parse(execFileSync(join(dir, "app/space-command.exe"), ["--check"], { encoding: "utf8", timeout: 120000, env: { ...process.env, SC_APP_DATA: join(dir, "data") } }));
    for (const p of ["voice_dlls", "store", "webview2", "hands"]) check(said.parts[p].ok, `${p}: ${said.parts[p].message}`);
  },
  async setup_installs_starts_and_removes_the_app() {
    rmSync(DATA, { recursive: true, force: true });
    try {
      install(setup);
      const missing = ["sc-hands.exe", "WebView2Loader.dll", "onnxruntime.dll", "sherpa-onnx-c-api.dll", "LICENSE.txt", "THIRD-PARTY.md"].filter((f) => !existsSync(join(HOME, f)));
      check(!missing.length, `not installed: ${missing}`);
      check(links().every((n) => n === 1), `shortcuts in Start and on the desktop: ${links()}`);
      check(!reg(RUN, "Space Command"), "it starts with Windows though nobody asked");
      const a = await fresh({ exe: EXE });
      try {
        await until("the first page of setup", () => a.text(".fr-try strong"));
        await a.call("routines"); // Hands answers
        const second = spawn(EXE, [], { stdio: "ignore" });
        await until("a second start to end", () => second.exitCode !== null);
        check((await a.call("state")).first_run, "the first copy does not answer any more");
        await a.call("set", { path: "general.start_with_windows", value: true });
        await until("the start entry", () => reg(RUN, "Space Command") === `"${EXE}" --tray`);
        a.call("quit"); // it ends before it answers
        await until("Quit to end every program of ours", () => running() === "0", 8000);
      } finally {
        await a.close();
      }
      await uninstall();
      check(links().every((n) => n === 0), `shortcuts left: ${links()}`);
      check(!reg(RUN, "Space Command") && !reg(APPS, "DisplayName"), "an entry of the app is left in the registry");
      check(existsSync(join(DATA, "settings.json")), "a silent uninstall removed the person's settings");
    } finally {
      await uninstall();
    }
  },
  async setup_over_the_version_before_loses_nothing_of_the_person() {
    check(before, "no setup of the version before was given");
    rmSync(DATA, { recursive: true, force: true });
    try {
      install(before);
      past();
      let was;
      const old = await fresh({ exe: EXE });
      try {
        await old.call("set", { path: "first_run", value: false });
        await old.call("set", { path: "general.auto_update", value: false });
        await old.call("set", { path: "general.start_with_windows", value: true });
        await until("the start entry", () => reg(RUN, "Space Command"));
        await old.call("set", { path: "look.theme", value: "dark" });
        await old.call("set", { path: "voice.terms", value: ["Khulna", "রহিম"] });
        await old.call("set", { path: "keys.bar", value: "ctrl+shift+f9" });
        await old.call("memory_save", { note: "The shop closes at five" });
        await old.call("ask", { text: "remind me every monday at 9 am to call the shop" });
        was = await theirs(old);
        check(was.routines.length === 1 && was.routine.steps.length === 1 && was.history.length >= 2 && was.scheduled.length === 1 && was.notes.length === 1, `the version before does not show what it was given: ${JSON.stringify(was)}`);
        await sleep(1000); // settings are on the disk
      } finally {
        await old.close();
      }
      await until("the old app to end", () => running() === "0");
      install(setup);
      check(reg(RUN, "Space Command") === `"${EXE}" --tray`, `the start entry is now ${reg(RUN, "Space Command")}`);
      const a = await fresh({ exe: EXE });
      try {
        const gone = lost(was, await theirs(a));
        check(!gone.length, `after the update: ${gone.join("; ")}`);
      } finally {
        await a.close();
      }
    } finally {
      await uninstall();
    }
  },
});
