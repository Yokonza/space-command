// What Hands really answers for our chat pages, as files for the brain's tests (test room only):
// room.ps1 -Release -App readings.mjs, then its chat-*.json and windows-*.json go to brain/tests/readings/.
// The app is not asked: this script starts sc-hands.exe itself, as the app does, and keeps its answers to Windows and Read
// as they came. Presses, text and Enter are given to the page itself.
import { randomBytes } from "node:crypto";
import { mkdtempSync, writeFileSync } from "node:fs";
import { connect as pipe } from "node:net";
import { spawn } from "node:child_process";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { app, check, connect, fresh, mainDown, runAll, sleep, until } from "./app.mjs";
import { chat } from "./chats.mjs";

const OUT = "C:/room/out";

/** A Hands of our own: `ask` gives its raw answer. */
async function hands() {
  const name = `\\\\.\\pipe\\space-command-${randomBytes(10).toString("hex")}`, secret = randomBytes(20).toString("hex");
  const p = spawn(join(dirname(app), "sc-hands.exe"), [], { stdio: ["pipe", "inherit", "inherit"], env: { ...process.env, SC_HANDS_DATA: mkdtempSync(join(tmpdir(), "sc-hands-")) } });
  p.stdin.end(`${name}\n${secret}\n`);
  const s = await until("Hands", () => new Promise((ok, no) => { const c = pipe(name); c.once("connect", () => ok(c)); c.once("error", no); }));
  const waiting = new Map();
  let n = 0;
  createInterface({ input: s }).on("line", (l) => { const d = JSON.parse(l), a = d.reply ?? d.failed; if (a) waiting.get(a.id)?.(d); });
  const ask = async (cmd, more = {}) => {
    const id = ++n, answer = new Promise((ok) => waiting.set(id, ok));
    s.write(`${JSON.stringify({ id, cmd, ...more })}\n`);
    const d = await Promise.race([answer, sleep(20000).then(() => { throw new Error(`Hands gave no answer to ${cmd}`); })]);
    check(d.reply, `${cmd}: ${d.failed?.why}`);
    return d.reply.ok;
  };
  await ask("hello", { secret });
  await ask("settings", { stop_key: "", talk_key: "", bar_key: "", blocked_programs: [], takeover: false, mode: "act", send_screen: "window" });
  return { ask, close: () => p.kill() };
}

/** One control a line, so that a change of one shows as one. */
const keep = (name, about, reply) => {
  const { controls, ...top } = reply.controls ?? {};
  const text = controls ? `{"about": ${JSON.stringify(about)},\n"reply": {"controls": ${JSON.stringify(top).slice(0, -1)}, "controls": [\n${controls.map((c) => JSON.stringify(c)).join(",\n")}\n]}}}\n` : `${JSON.stringify({ about, reply }, null, 1)}\n`;
  JSON.parse(text);
  writeFileSync(`${OUT}/${name}.json`, text);
  console.log(`  ${name}: ${controls ? `"${top.title}", ${controls.length} controls` : `${reply.windows.length} windows`}`);
};

/** Hands' reading of the chat page, which stands in front. */
const read = async (h, name, about) => {
  const front = (await h.ask("windows")).windows.find((w) => w.front);
  check(front?.title.startsWith("Chat "), `"${front?.title}" is in front, not the chat`);
  keep(name, about, await h.ask("read", { window: front.window }));
};
const press = (c, row) => c.read(`[...document.querySelectorAll("nav a")].find((a) => a.textContent === ${JSON.stringify(row)}).click(), 1`);
const front = async (c) => {
  c.front();
  await until("the chat in front", () => c.read("document.hasFocus()"), 10000);
  await sleep(500);
};
const page = (file, body) => async () => {
  const h = await hands();
  let c;
  try {
    c = await chat(file);
    await front(c);
    await body(h, c);
  } finally {
    await c?.close();
    h.close();
  }
};
/** Text and Enter as from the keyboard, and a reading after each. */
const writes = async (h, c, name, who) => {
  await c.read("document.querySelector('[role=textbox]').focus(), 1");
  c.send("Input.insertText", { text: "hello" });
  await until("the text", () => c.read("text === 'hello'"), 5000);
  await sleep(300);
  await read(h, `${name}-text`, `${who}'s chat open, "hello" in the box`);
  for (const type of ["keyDown", "keyUp"]) c.send("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, ...(type === "keyDown" ? { text: "\r" } : {}) });
  await until("the message", () => c.read("sent.length === 1"), 5000);
  await sleep(300);
  await read(h, `${name}-sent`, `${who}'s chat open, right after Enter: "hello" was sent`);
};
const opens = async (h, c, row, name) => {
  await press(c, row);
  await until(`${row}'s chat`, () => c.read(`who === ${JSON.stringify(row)}`));
  await sleep(500);
  await read(h, name, `${row}'s chat open`);
};

await runAll({
  chat_i: page("chat-i.html", async (h, c) => {
    await read(h, "chat-i-ben", "Ben's chat open, nothing pressed yet");
    await press(c, "Mia");
    await read(h, "chat-i-mia-pressed", "right after Mia's row was pressed: her chat comes after 2 s, Ben's still shows");
    await sleep(3000);
    await read(h, "chat-i-mia", "3 s later: Mia's chat open");
    await writes(h, c, "chat-i-mia", "Mia");
    await opens(h, c, "Crew", "chat-i-crew");
    await opens(h, c, "Mia Lopez", "chat-i-mia-lopez");
  }),
  // Her row is the last one, cut off by the window's edge: a real press scrolls the page to it, and the head with it.
  chat_i_scrolled: page("chat-i.html", async (h, c) => {
    await opens(h, c, "Mia", "chat-i-before-scroll");
    await c.read(`[...document.querySelectorAll("nav a")].at(-1).scrollIntoView({ block: "nearest" }), 1`);
    await opens(h, c, "Mia Lopez", "chat-i-mia-lopez-scrolled");
  }),
  chat_d: page("chat-d.html", async (h, c) => {
    await read(h, "chat-d-ben", "Ben's chat open, nothing pressed yet");
    await opens(h, c, "N1E6", "chat-d-n1e6");
    await writes(h, c, "chat-d-n1e6", "N1E6");
  }),
  windows: page("chat-i.html", async (h, c) => {
    const a = await fresh({ settings: { first_run: false, settings_rev: 6, settings: { general: { auto_update: false, start_with_windows: false } } } });
    // Hands leaves out the windows of the program that started it: here this script, in the app the app.
    const windows = async (name, about) => {
      const { windows: all } = await h.ask("windows"), ours = all.filter((w) => /space-command\.exe$/i.test(w.program));
      keep(name, `${about}. Taken out by the script, as Hands does for the app that started it: ${JSON.stringify(ours.map((w) => [w.title, w.front]))}`, { windows: all.filter((w) => !ours.includes(w)) });
    };
    try {
      mainDown();
      await front(c);
      await windows("windows-chat-in-front", "the chat in front, our main window minimised");
      await a.call("open_bar");
      const bar = await connect((url) => url.includes("bar.html"));
      await until("the bar to have the keyboard", () => bar.read("document.hasFocus()"), 10000, 20);
      await sleep(300);
      await windows("windows-bar-in-front", "our bar in front, the chat behind it");
      for (const type of ["keyDown", "keyUp"]) await bar.send("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
      await sleep(1000);
      await windows("windows-bar-hidden", "1 s after Escape closed our bar");
      await a.call("open_main", { page: "home" });
      await until("the main window in front", () => a.read("document.hasFocus()"), 10000);
      await sleep(300);
      await windows("windows-main-in-front", "our main window in front, the chat behind it");
    } finally {
      await a.close();
    }
  }),
});
