// Whether our own AI starts on a new Windows, which has no C++ runtime: only inside the test room, with the internet
// (room.ps1 -App runtime.mjs -Net) and a folder with qwen3.5-2b lent as -Models. The app fetches llama.cpp and
// Microsoft's three files itself, as on a person's PC. Then the same without the internet, and with it again.
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readdirSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { check, fresh, runAll, sleep, until } from "./app.mjs";

const PARTS = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"], BUILD = "b13595-vulkan", MODELS = "C:/sc-models";
const NO_PARTS = "Your model needs a part of Windows that is missing here, and I could not get it. Check your internet, then ask again.";
const settings = { first_run: false, roles: {}, settings: { control: { mode: "ask", access: "full" }, general: { auto_update: false } } };
const ps = (c) => execFileSync("powershell", ["-NoProfile", "-Command", c], { encoding: "utf8" }).trim();
const online = () => fetch("https://github.com/", { method: "HEAD", signal: AbortSignal.timeout(10000) }).then(() => true, () => false);
const have = (dir) => PARTS.filter((p) => existsSync(join(dir, p)));
const list = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true }).filter((f) => statSync(join(dir, f)).isFile()) : []);
let llama; // what the first case fetched

/** The app with the model of the folder chosen, and what it said and answered. */
async function chosen(dir) {
  if (!existsSync(MODELS)) cpSync("C:/room/models/qwen3.5-2b", MODELS, { recursive: true });
  const a = await fresh({ dir, settings });
  await a.read(`window.__ev = []; for (const e of ["reply", "toast"]) window.__TAURI_INTERNALS__.invoke("plugin:event|listen", { event: e, target: { kind: "Any" }, handler: window.__TAURI_INTERNALS__.transformCallback((x) => window.__ev.push([e, x.payload])) }); 1`);
  const said = async (what) => (await a.read("window.__ev")).filter(([e]) => e === what).map(([, x]) => x);
  const conn = async () => (await a.call("state")).connections["this-pc"];
  const top = () => a.text(".tb-idle");
  const ask = async (text) => {
    const before = (await said("reply")).length, t = Date.now();
    const refused = await a.call("ask", { text }).then(() => "", (e) => e.message);
    const reply = (await said("reply")).slice(before).findLast((r) => r.done);
    return { ms: Date.now() - t, refused, text: reply?.text ?? "", next: reply?.next, outcome: (await a.call("history", { query: "" }))[0]?.outcome };
  };
  const model = (await a.call("scan_models", { folder: MODELS })).find((m) => m.kind === "brain" && !m.why);
  check(model, "the model was not found in its folder");
  const began = Date.now();
  await a.call("use_found", { found: model });
  return { a, said, conn, top, ask, since: () => Date.now() - began };
}

async function it_fetches_them_and_answers() {
  const there = have("C:/Windows/System32");
  console.log(`  System32 has: ${there.join(", ") || "none of the three"}`);
  check(there.length === 0, "this room is not a new Windows");
  await until("the internet", online, 120000);
  const dir = mkdtempSync(join(tmpdir(), "sc-room-")), at = join(dir, "app/llama.cpp"), beside = join(at, BUILD);
  const w = await chosen(dir);
  try {
    await until("llama.cpp", () => existsSync(join(beside, ".unpacked")), 240000);
    console.log(`  llama.cpp fetched and unpacked after ${w.since()} ms`);
    await until("the three files beside it", () => have(beside).length === 3, 120000, 50);
    console.log(`  Microsoft's three files beside it after ${w.since()} ms`);
    await until("the model to be ready", async () => (await w.said("toast")).length > 0, 200000);
    console.log(`  after ${w.since()} ms it said: ${(await w.said("toast")).map((t) => `${t.kind}: ${t.text}`).join(" | ")}; at the top: "${await w.top()}"`);
    check((await w.said("toast"))[0].kind === "ok", "the model did not start");
    const r = await w.ask("What is the capital of France?");
    console.log(`  the first answer after ${r.ms} ms: ${JSON.stringify(r)}`);
    check(/Paris/.test(r.text), "no right answer");
    check(!existsSync(join(beside, "parts")), "the side folder was left");
    console.log(`  in its folder: ${list(join(at, "vclibs")).join(", ")}; runs: ${ps("@(Get-Process llama-server).Path -join ', '")}`);
    llama = beside;
  } finally {
    await w.a.close();
  }
}

async function without_then_with() {
  await sleep(2000); // its server ends with the app
  const dir = mkdtempSync(join(tmpdir(), "sc-room-")), at = join(dir, "app/llama.cpp"), beside = join(at, BUILD);
  cpSync(llama, beside, { recursive: true, filter: (f) => !PARTS.some((p) => f.endsWith(p)) }); // unpacked by an older version, without them
  check(have(beside).length === 0, "the three files were copied too");
  ps("Get-NetAdapter | Disable-NetAdapter -Confirm:$false");
  try {
    check(!(await online()), "the internet is still there");
    const w = await chosen(dir);
    try {
      const bad = await until("it to say why", async () => (await w.said("toast"))[0], 150000);
      console.log(`  without the internet, after ${w.since()} ms: ${bad.kind}: ${bad.text}`);
      check(bad.text === NO_PARTS, "another sentence");
      await until("the top to say so", async () => (await w.top()) === "Your AI needs attention", 10000);
      const r = await w.ask("What is the capital of France?");
      console.log(`  an order then, after ${r.ms} ms: ${JSON.stringify(r)}`);
      check(r.text.includes(NO_PARTS), "the order does not say why");
      console.log(`  beside it: ${have(beside).join(", ") || "none of the three"}; side folder: ${existsSync(join(beside, "parts"))}; in vclibs: ${list(join(at, "vclibs")).join(", ") || "nothing"}`);
      check(!have(beside).length && !existsSync(join(beside, "parts")) && !list(join(at, "vclibs")).length, "something half was left");
      ps("Get-NetAdapter | Enable-NetAdapter -Confirm:$false");
      await until("the internet again", online, 90000);
      const again = await w.ask("What is the capital of France?");
      console.log(`  with the internet again, after ${again.ms} ms: ${JSON.stringify(again)}`);
      check(have(beside).length === 3, "not all three are there");
      await until("the top to say Ready", async () => (await w.top()) === "Ready", 10000);
      console.log(`  all three are beside it; at the top: "${await w.top()}"`);
      if (!/Paris/.test(again.text)) {
        // Whether the failure before is what the AI repeats: the same question without the earlier talk.
        await w.ask("start over");
        console.log(`  after "start over": ${JSON.stringify(await w.ask("What is the capital of France?"))}`);
      }
      return /Paris/.test(again.text);
    } finally {
      await w.a.close();
    }
  } finally {
    ps("Get-NetAdapter | Enable-NetAdapter -Confirm:$false");
  }
}

async function without_internet_it_says_so_and_recovers() {
  if (!llama) await it_fetches_them_and_answers(); // run alone
  // Three times: a small AI does not answer the same each time.
  // Red on 28 December with 63a2211b: the first answer after the internet came back repeated our own failure sentence.
  const right = [];
  for (let n = 1; n <= 3; n++) console.log(`  round ${n}: ${right[right.push(await without_then_with()) - 1] ? "right" : "WRONG"} after the internet came back`);
  check(right.every(Boolean), `it did not recover in ${right.filter((r) => !r).length} of 3 rounds`);
}

await runAll({ it_fetches_them_and_answers, without_internet_it_says_so_and_recovers });
