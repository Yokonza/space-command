// The first page of setup in the real app, only inside the test room (room.ps1 -App setup_undo.mjs): "Do it" opens a real
// program and Undo closes it; one that was open before stays open. The room has neither Calculator nor Notepad, so our
// test window stands in Start as "Notepad".
import { spawn, execFileSync } from "node:child_process";
import { copyFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { app, check, fresh, runAll, sleep, until } from "./app.mjs";

const notepad = join(dirname(app), "notepad.exe");
copyFileSync(join(dirname(app), "testwin.exe"), notepad);
execFileSync("powershell", ["-NoProfile", "-Command", "$s = (New-Object -ComObject WScript.Shell).CreateShortcut(\"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\\Notepad.lnk\"); $s.TargetPath = $env:EXE; $s.Save()"], { env: { ...process.env, EXE: notepad } });

/** The windows of Notepad, by handle. */
const windows = () =>
  execFileSync("powershell", ["-NoProfile", "-Command", "Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | ForEach-Object { $_.MainWindowHandle }; exit 0"], { encoding: "utf8" })
    .split(/\s+/)
    .filter(Boolean);

await runAll({
  async do_it_opens_the_program_and_undo_closes_it() {
    check(windows().length === 0, "Notepad is open before the test");
    const a = await fresh();
    try {
      await until("the order Open Notepad", async () => (await a.text(".fr-try strong")) === "Open Notepad");
      await a.press("Do it");
      await until("Notepad to open", () => windows().length === 1).catch(async (e) => {
        throw new Error(`${e.message}; the page says "${await a.text(".fr-heard")}"; history ${JSON.stringify(await a.call("history", { query: "" }))}`);
      });
      console.log(`  said: ${await until("an answer", () => a.text(".fr-heard"))}`);
      await a.press("Undo");
      await until("Undo to close Notepad", () => windows().length === 0);
      console.log(`  said: ${await a.text(".fr-heard")}`);
    } finally {
      await a.close();
    }
  },
  async a_program_that_was_open_stays_open() {
    const own = spawn(notepad, [], { stdio: "ignore" });
    try {
      const [mine] = await until("our own Notepad", () => (windows().length === 1 ? windows() : null));
      const a = await fresh();
      try {
        await until("the order Open Notepad", async () => (await a.text(".fr-try strong")) === "Open Notepad");
        await a.press("Do it");
        console.log(`  said: ${await until("an answer", () => a.text(".fr-heard"))}`);
        await until("the button Again", () => a.button("Again"));
        await sleep(3000); // an Undo that is offered comes with the answer
        const offered = await a.button("Undo");
        console.log(`  Undo offered: ${!!offered}`);
        if (offered) {
          await a.press("Undo");
          await sleep(5000);
          console.log(`  said: ${await a.text(".fr-heard")}`);
        }
        check(windows().includes(mine), "the Notepad that was open before is gone");
        check(windows().length === 1, `${windows().length} Notepad windows, not the one from before`);
      } finally {
        await a.close();
      }
    } finally {
      own.kill();
    }
  },
  async typed_undo_leaves_a_program_that_was_open_and_closes_one_it_opened() {
    const settings = { first_run: false, roles: {}, settings: { control: { mode: "act", access: "full" }, general: { auto_update: false } } };
    const a = await fresh({ settings });
    try {
      for (const before of [true, false]) {
        const own = before && spawn(notepad, [], { stdio: "ignore" });
        try {
          if (own) await until("our own Notepad", () => windows().length === 1);
          await a.call("ask", { text: "open notepad" });
          await until("Notepad to be open", () => windows().length === 1);
          await a.call("ask", { text: "undo that" }).catch((e) => console.log(`  undo said: ${e.message}`));
          await sleep(3000);
          console.log(`  undo: ${JSON.stringify(await a.call("receipt", { task: (await a.call("history", { query: "" }))[0].id })).slice(0, 900)}`);
          check(windows().length === (before ? 1 : 0), `${windows().length} Notepad windows after Undo; it was ${before ? "open" : "closed"} before`);
        } finally {
          if (own) {
            own.kill();
            await until("our own Notepad to end", () => windows().length === 0);
          }
        }
      }
    } finally {
      await a.close();
    }
  },
});
