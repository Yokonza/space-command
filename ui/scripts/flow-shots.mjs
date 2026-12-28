// Pictures of First run, Connections "On this PC" and the overlay and typing bar, each taken only once the view it
// names is there and nothing moves. A missing heading or a view that never settles fails the run, so a frozen
// transition cannot pass as a picture.
// Usage: node scripts/flow-shots.mjs <base-url> <out-dir> <compare|look|overlay> [filter]
// compare: 1344x756, the 3 themes for each view, light for each sheet and menu. look: 720x480, 1130x850 and
// 1920x1080 in the 3 themes. overlay needs the dev server (it drives the fake backend's events).
import { chromium } from "playwright-core";
import { mkdirSync, existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [base = "http://localhost:4317/", out = "shots/flow", set = "compare", only = ""] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe", "chromium-1255/chrome-win64/chrome.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe });
const THEMES = ["light", "dark", "purple"];
const SIZES = set === "compare" ? [[1344, 756]] : [[720, 480], [1130, 850], [1920, 1080]];
const taken = [];

/** Waits for `expect` (a locator) to show and `gone` to be hidden, then for two identical frames in a row. */
async function snap(page, name, expect, { gone, still = true } = {}) {
  try {
    if (expect) await expect.first().waitFor({ state: "visible", timeout: 8000 });
    if (gone) await gone.first().waitFor({ state: "hidden", timeout: 8000 });
  } catch {
    throw new Error(`${name}: the view it names never showed (${expect ?? ""} / gone ${gone ?? ""})`);
  }
  if (only && !name.includes(only)) return page.waitForTimeout(500);
  const frame = () => page.screenshot({ animations: "disabled", caret: "hide" });
  let last = await frame(), shot = null;
  for (let i = 0; still && i < 40 && !shot; i++) {
    await page.waitForTimeout(150);
    const now = await frame();
    if (now.equals(last)) shot = now;
    last = now;
  }
  if (still && !shot) throw new Error(`${name}: still moving after 6 s`);
  writeFileSync(join(out, name + ".png"), shot ?? (await page.waitForTimeout(900), await frame()));
  taken.push(name);
}

async function open(hash, { theme, w, h, first = false }) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, reducedMotion: "no-preference" });
  await ctx.addInitScript(([theme, first]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    // A coding agent found on this PC, so First run offers all four ways.
    localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: first, settings: { look: { theme, glass: true } }, connections: { "claude-code": { status: "installed", message: "Found on this PC" } } }));
  }, [theme, first]);
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("pageerror", e.message));
  await page.goto(base + hash);
  return [ctx, page];
}
const esc = async (p) => (await p.keyboard.press("Escape"), p.waitForTimeout(50));

async function firstRun(t, size, wide) {
  const [ctx, p] = await open("#home", { ...size, theme: t, first: true });
  const H = (s) => p.getByRole("heading", { name: s });
  const tag = (n) => `fr-${n}-${t}-${size.w}`;
  await snap(p, tag("1"), H("Hello. Let's set it up, then try it on a sample note."));
  await p.getByRole("button", { name: "Start" }).click();
  await snap(p, tag("2"), H("Choose how it thinks"), { gone: H(/^Hello/) });
  const ways = { "On this computer": p.getByText(/GB download/), "Connect a provider": p.getByRole("button", { name: /^Provider/ }), "Coding agent on this PC": p.getByRole("group", { name: "Coding agents on this PC" }), "Decide later": p.getByText(/built-in sample/) };
  for (const [way, shows] of Object.entries(ways)) {
    if (!wide && way !== "Connect a provider") continue;
    await p.getByRole("radio", { name: new RegExp(`^${way}`) }).click();
    await snap(p, tag(`2-${way.split(" ")[0].toLowerCase()}`), shows);
  }
  await p.getByRole("radio", { name: /^Connect a provider/ }).click();
  await p.getByRole("button", { name: /^Provider/ }).click();
  await snap(p, tag("2-provider-menu"), p.getByRole("listbox"));
  await p.keyboard.press("End");
  await snap(p, tag("2-provider-menu-end"), p.getByRole("option").last());
  await p.keyboard.press("Home");
  await p.getByRole("option").nth(1).click();
  await snap(p, tag("2-provider-chosen"), p.getByRole("button", { name: /^Provider/ }), { gone: p.getByRole("listbox") });
  await p.getByRole("button", { name: "Continue" }).click();
  await snap(p, tag("3"), H("Set up voice"), { gone: H("Choose how it thinks") });
  if (wide) {
    await p.getByRole("button", { name: /^Microphone/ }).click();
    await snap(p, tag("3-mic-menu"), p.getByRole("listbox"));
    await esc(p);
    await p.getByRole("switch", { name: "Read replies aloud" }).click();
    await snap(p, tag("3-read-aloud"), p.getByRole("switch", { name: "Read replies aloud", checked: true }));
  }
  await p.getByRole("button", { name: "Continue" }).click();
  await snap(p, tag("4"), H("Practice safely"), { gone: H("Set up voice") });
  for (const [b, shows] of [[/^Guide/, p.locator(".nbadge")], [/^Preview/, p.getByText("+ (done)")], [/^Apply/, p.getByLabel("Done")]]) {
    if (!wide && !String(b).includes("Apply")) continue;
    await p.getByRole("button", { name: b }).click();
    await snap(p, tag(`4-${String(b).slice(2, 7).toLowerCase()}`), shows);
  }
  await p.getByRole("button", { name: "Continue" }).click();
  await snap(p, tag("5"), H("Make it yours"), { gone: H("Practice safely") });
  if (wide) {
    await p.getByRole("button", { name: /^Mode/ }).click();
    await snap(p, tag("5-mode-menu"), p.getByRole("listbox"));
    await esc(p);
    // New people have Full access; the trust choices show with Ask first.
    await p.getByRole("radio", { name: "Ask first" }).click();
    for (const card of ["Ask once per app", "Ask every time", "Ask before serious things"]) {
      await p.getByRole("radio", { name: new RegExp(`^${card}`) }).click();
      await snap(p, tag(`5-${card.split(" ")[1]}`), p.getByRole("radio", { name: new RegExp(`^${card}`), checked: true }));
    }
  }
  await p.locator(".fr-stage").evaluate((e) => e.querySelectorAll("*").forEach((x) => x.scrollHeight > x.clientHeight && x.scrollTo(0, x.scrollHeight)));
  await snap(p, tag("5-end"), p.getByText("Say: open YouTube"));
  await ctx.close();
}

async function connections(t, size, wide) {
  for (const kind of ["model", "voice", "agent"]) {
    const [ctx, p] = await open(`#connections/${kind}`, { ...size, theme: t });
    const tag = (n) => `conn-${kind}${n ? "-" + n : ""}-${t}-${size.w}`;
    await p.getByRole("heading", { name: "Connections" }).waitFor();
    if (kind !== "agent") {
      await p.getByRole("radio", { name: "On this PC" }).click();
      await snap(p, tag(""), p.locator(".srow").first(), { gone: p.locator(".ccard, .row-b") });
    } else await snap(p, tag(""), p.locator(".ccard").first());
    if (wide) {
      await p.getByRole("button", { name: /^Show/ }).click();
      await snap(p, tag("filter-menu"), p.getByRole("listbox"));
      await esc(p);
      const opens = kind === "agent" ? p.locator(".ccard") : p.locator(".srow-open");
      const n = await opens.count();
      for (let i = 0; i < n; i++) {
        const label = (await opens.nth(i).getAttribute("aria-label")).split(",")[0].replace(/ details$/, "");
        await opens.nth(i).scrollIntoViewIfNeeded();
        await opens.nth(i).click();
        const sheet = p.getByRole("dialog", { name: label });
        await snap(p, tag(`sheet-${label.replace(/[^\w]+/g, "_")}`), sheet);
        await esc(p);
        await sheet.waitFor({ state: "hidden" });
      }
    }
    if (kind !== "agent") {
      // Add your own model: the fake folder holds a GGUF that can act, one that cannot, and a Piper voice.
      await p.getByRole("button", { name: "Choose a folder" }).click();
      const find = p.getByRole("button", { name: kind === "model" ? "Use Qwen3.5-4B-Q4_K_M" : "Use en_US-lessac-medium" });
      await find.scrollIntoViewIfNeeded();
      await snap(p, tag("own"), find);
    }
    await ctx.close();
  }
}

async function overlay(size) {
  const ctx = await browser.newContext({ viewport: { width: size.w, height: size.h } });
  for (const [page, bg] of [["overlay.html", "#2c3442"], ["overlay.html", "#e9edf3"], ["bar.html", "#2c3442"], ["bar.html", "#e9edf3"]]) {
    const p = await ctx.newPage();
    await p.goto(base + page);
    await p.addStyleTag({ content: `html { background: ${bg} !important; }` });
    await p.waitForTimeout(1200);
    const emit = (ev, x) => p.evaluate(([ev, x]) => globalThis.__fake.emit(ev, x), [ev, x]);
    const name = (n) => `${page.split(".")[0]}-${n}-${bg === "#2c3442" ? "dark" : "light"}-${size.w}`;
    const texts = {
      short: "Done.",
      long: "I found three design notes from last week, put the links under Today in your brief, and moved the two old drafts into the Archive folder so the list stays short.",
      ask2: "Which file should I send?\n1. Report final.docx\n2. Report draft.docx",
      ask4: "Where should I save it?\n1. Documents\n2. Desktop\n3. Downloads\n4. The Projects folder on D:",
    };
    let i = 0;
    for (const [k, text] of Object.entries(texts)) {
      await emit("mood", { mood: k.startsWith("ask") ? "asking" : "speaking" });
      await emit("reply", { id: `r${++i}`, text, done: true });
      await snap(p, name(k), p.getByText(text.split("\n")[0], { exact: false }), { still: false });
    }
    if (page === "overlay.html")
      for (const m of ["idle", "listening", "thinking", "speaking", "searching", "acting", "asking", "happy", "paused", "worried", "curious", "surprised", "sleepy", "proud", "confused", "laughing", "sad", "focused"]) {
        await emit("mood", { mood: m });
        await snap(p, name(`mood-${m}`), null, { still: false });
      }
    else {
      await emit("task", { id: "t1", title: "Rename the screenshots on the desktop by date", status: "running", step: 2, steps: 4, detail: "Looking at the screen" });
      await snap(p, name("task"), p.getByText("Looking at the screen"), { still: false });
      await emit("card", { title: "Needs your yes", text: "Send the email to Ann with the report attached?" });
      await snap(p, name("card"), p.getByText("Needs your yes"), { still: false });
    }
    await p.close();
  }
  await ctx.close();
}

for (const [w, h] of SIZES)
  for (const t of set === "overlay" ? ["-"] : THEMES) {
    const size = { w, h }, wide = set === "look" || t === "light";
    if (set === "overlay") await overlay(size);
    else {
      await firstRun(t, size, wide);
      await connections(t, size, wide);
    }
  }
await browser.close();
console.log(taken.length, "pictures in", out);
