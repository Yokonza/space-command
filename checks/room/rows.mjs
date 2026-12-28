// A8 in the real app, only inside the test room (room.ps1 -App rows.mjs): a copied table of three rows and Hands' test
// window, started by the typed order. The app ends in the middle of row 2, starts again and goes on: each row is saved once.
import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { app, check, endPages, fresh, pageAgain, runAll, sleep, until } from "./app.mjs";

const testwin = join(dirname(app), "testwin.exe"), TITLE = "Rows form", ROWS = ["Dhaka", "Khulna", "Sylhet"];
const settings = { first_run: false, roles: {}, settings: { control: { mode: "act", access: "full" }, general: { auto_update: false } } };
const json = (f) => JSON.parse(readFileSync(f, "utf8"));

/** "Form": writes the row into Body and presses Save note, proven by the file the test window writes. */
function routine(dir, note) {
  const step = (kind, name, id, action, expect, texts) => ({ place: { Control: { kind, name, automation_id: "" } }, program: testwin.toLowerCase(), window_class: "SpaceCommandTest", automation_id: id, step: { action, expect }, texts });
  const steps = [step("Document", "Body", "101", { SetText: "" }, { TextIs: "" }, [0, 0]), step("Button", "Save note", "202", "Press", { FileIs: { path: note, text: "" } }, [0])];
  mkdirSync(join(dir, "hands/routines"), { recursive: true });
  writeFileSync(join(dir, "hands/routines/Form.json"), JSON.stringify({ name: "Form", values: [null], fields: ["City"], steps, window: [testwin.toLowerCase(), TITLE] }));
}

/** Every save of the test window, in order. It writes its file anew each time, so the same text twice is two. */
function saves(note) {
  const all = [];
  let last = 0n;
  const timer = setInterval(() => {
    try {
      const at = statSync(note, { bigint: true }).mtimeNs, text = readFileSync(note, "utf8");
      if (at !== last && text) (all.push(text), (last = at));
    } catch { /* not there yet, or being written */ }
  }, 5);
  return { all, stop: () => clearInterval(timer) };
}

async function ends_in_row_2(after) {
  const dir = mkdtempSync(join(tmpdir(), "sc-rows-")), note = join(dir, "note.txt");
  routine(dir, note);
  // Each question to the window waits a little, so a row takes long enough to end the app inside it.
  const form = spawn(testwin, [TITLE, dir, "--slow-ms", "3"], { stdio: "ignore" });
  const seen = saves(note);
  let a;
  try {
    execFileSync("powershell", ["-NoProfile", "-Command", "Set-Clipboard -Value $env:TABLE"], { env: { ...process.env, TABLE: `City\tExtra\n${ROWS.map((r, i) => `${r}\t${i}`).join("\n")}` } });
    a = await fresh({ dir, settings });
    let refused = "";
    a.call("ask", { text: "run Form for each row" }).catch((e) => (refused = e.message)); // the app ends before it answers
    const list = () => json(join(dir, "app/rows.json")).lists.form;
    await until("row 2 to begin", () => list().began?.[0] === 2, 30000, 5).catch(async (e) => {
      const [first] = await a.call("history", { query: "" });
      throw new Error(`${e.message}; the order said "${refused}"; ${JSON.stringify(first && (await a.call("receipt", { task: first.id })))}; page: ${(await a.text("body")).slice(0, 700)}`);
    });
    if (after === "saved") await until("row 2 to be saved", () => seen.all.length === 2, 30000, 1);
    else await sleep(after);
    await a.close();
    a = null;
    const began = list().began?.[0]; // the end may come late: row 2 is noted as done and row 3 has begun
    a = await fresh({ dir });
    const before = [...seen.all]; // now, as Hands may have ended a step after the app was gone
    console.log(`  ended ${after === "saved" ? "just after the save of" : `${after} ms into`} row 2, saved until then: ${before.join(", ")}`);
    const state = async () => (await a.call("routines")).find((r) => r.name === "Form").rows;
    const { unsure } = await state();
    check(unsure === began && (began === 2 || (after === "saved" && began === 3)), `it asks about row ${unsure}; row ${began} had begun`);
    await a.call("ask", { text: "run Form for each row" });
    await sleep(1000);
    check(seen.all.length === before.length, "a row ran before the person answered");
    // The person looks at the form's file, answers what is true, and starts the same table again.
    await a.call("row_choose", { name: "Form", done: before.length === unsure });
    if (seen.all.length < 3) await a.call("ask", { text: "run Form for each row" });
    await until("the list to end", async () => (await state()) === null);
    await sleep(2000);
    check(seen.all.join() === ROWS.join(), `saved ${seen.all.join(", ")}`);
  } finally {
    seen.stop();
    await a?.close();
    form.kill();
  }
}

/** Every page of ours ends in row 2. The order runs in our program and goes on; each row is saved once, and the pages show it again. */
async function pages_end_in_row_2() {
  // As slow as in the other cases, but more rows: the order must still run when the page is back.
  const rows = [...ROWS, "Rajshahi", "Barishal", "Rangpur", "Comilla", "Mymensingh"];
  const dir = mkdtempSync(join(tmpdir(), "sc-rows-")), note = join(dir, "note.txt");
  routine(dir, note);
  const form = spawn(testwin, [TITLE, dir, "--slow-ms", "3"], { stdio: "ignore" });
  const seen = saves(note);
  let a;
  try {
    execFileSync("powershell", ["-NoProfile", "-Command", "Set-Clipboard -Value $env:TABLE"], { env: { ...process.env, TABLE: `City\tExtra\n${rows.map((r, i) => `${r}\t${i}`).join("\n")}` } });
    a = await fresh({ dir, settings });
    await a.read("window.__old = true");
    let refused = "";
    a.call("ask", { text: "run Form for each row" }).catch((e) => (refused = e.message)); // its page ends before it answers
    await until("row 2 to begin", () => json(join(dir, "app/rows.json")).lists.form.began?.[0] === 2, 30000, 5).catch(async (e) => {
      throw new Error(`${e.message}; the order said "${refused}"; page: ${(await a.text("body")).slice(0, 700)}`);
    });
    console.log(`  page processes ended in row 2: ${endPages()}, saved until then: ${seen.all.join(", ")}`);
    await pageAgain("the main window with the order that runs", undefined, "!!document.querySelector('.flight')", 20000);
    console.log(`  the main window shows the running order again, saved until then: ${seen.all.join(", ")}`);
    check(seen.all.length < rows.length, "the order was over before the page was back: a slower form is needed");
    await until("all rows", () => seen.all.length >= rows.length, 90000);
    await sleep(3000);
    check(seen.all.join() === rows.join(), `saved ${seen.all.join(", ")}`);
    console.log(`  each row once: ${seen.all.join(", ")}`);
  } finally {
    seen.stop();
    await a?.close();
    form.kill();
  }
}

await runAll({
  pages_end_in_row_2,
  ended_as_row_2_begins: () => ends_in_row_2(0),
  ended_early_in_row_2: () => ends_in_row_2(150),
  ended_late_in_row_2: () => ends_in_row_2(400),
  ended_just_after_row_2_was_saved: () => ends_in_row_2("saved"),
});
