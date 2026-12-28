// Light mode reaches WebView2 (no drawing with the graphics card), with administrator rights and without, only inside the
// test room (room.ps1 -App light.mjs).
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { app, check, runAll, until } from "./app.mjs";

const ps = (js) => execFileSync("powershell", ["-NoProfile", "-Command", `${js}; exit 0`], { encoding: "utf8", maxBuffer: 2 ** 26 }).trim();

async function light(start) {
  const dir = mkdtempSync(join(tmpdir(), "sc-light-")), cmd = join(dir, "start.cmd");
  mkdirSync(join(dir, "app"));
  writeFileSync(join(dir, "app/settings.json"), JSON.stringify({ first_run: false, roles: {}, settings: { general: { light: "on", auto_update: false } } }));
  const set = { SC_APP_DATA: join(dir, "app"), SC_HANDS_DATA: join(dir, "hands"), WEBVIEW2_USER_DATA_FOLDER: join(dir, "web"), WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: process.env.WEBVIEW2_BROWSER_EXECUTABLE_FOLDER };
  writeFileSync(cmd, `@echo off\r\n${Object.entries(set).map(([k, v]) => `set "${k}=${v}"\r\n`).join("")}start "" "${app}"\r\n`);
  try {
    start(cmd);
    const line = await until("WebView2 to start", () => ps(`Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }`));
    console.log(`  ${line}`);
    check(line.includes("--disable-gpu"), "WebView2 was not told to leave the graphics card alone");
    check(line.includes("msWebOOUI") && line.includes("--autoplay-policy"), "the usual arguments are gone");
  } finally {
    ps("Get-Process space-command, msedgewebview2, sc-hands -ErrorAction SilentlyContinue | Stop-Process -Force");
    await until("WebView2 to end", () => !ps("Get-Process space-command, msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }"));
  }
}

await runAll({
  light_mode_works_as_administrator: () => light((cmd) => spawnSync("cmd", ["/c", cmd], { stdio: "ignore", timeout: 20000 })), // a pipe would stay open as long as the app
  light_mode_works_without_administrator_rights: () => light((cmd) => console.log(`  runas: ${spawnSync("runas", ["/trustlevel:0x20000", `cmd /c ${cmd}`], { encoding: "utf8", timeout: 20000 }).stdout.trim()}`)),
});
