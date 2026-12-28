// Pictures of the window in every place and state, on made-up data. Needs `npx vite` running.
// Usage: node scripts/horizon.mjs [filter] [--base=url] [--theme=light,purple,dark] [--w=1280 --h=800 --dpr=1] [--lang=de] [--scale=1.25] [--motion=gentle] [--glass=off] [--nogpu] [--out=final]
import { chromium } from "playwright-core";
import { mkdirSync } from "node:fs";
import { join } from "node:path";

const arg = Object.fromEntries(process.argv.slice(2).filter((a) => a.startsWith("--")).map((a) => a.slice(2).split("=")));
const only = process.argv.slice(2).find((a) => !a.startsWith("--")) ?? "";
const base = arg.base ?? "http://localhost:5320/", W = +(arg.w ?? 1280), H = +(arg.h ?? 800), dpr = +(arg.dpr ?? 1);
const out = new URL(`../shots/${arg.out ?? "hz"}/`, import.meta.url).pathname.replace(/^\/(\w:)/, "$1");
mkdirSync(out, { recursive: true });
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const browser = await chromium.launch({ executablePath: exe, args: "nogpu" in arg ? ["--disable-gpu", "--disable-software-rasterizer"] : ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });

const emit = (p, ev, x) => p.evaluate(([ev, x]) => window.__fake.emit(ev, x), [ev, x]);
const ready = { done: 100, total: 100, status: "ready" }, seen = new Date().toISOString();
const FULL = {
  first_run: false,
  roles: { brain: "claude-code", vision: null, hear: "whisper-small", speak: "kokoro-82m", code: null },
  connections: { "claude-code": { status: "ready", message: "Connection works", tested: seen }, obsidian: { status: "ready", message: "Connection works", tested: seen }, github: { status: "reconnect", message: "The key was refused. Check it and try again." }, spotify: { status: "ready", message: "Connection works", tested: seen } },
  downloads: { "whisper-small": ready, "kokoro-82m": ready },
};
const LIGHT = { general: { light: "on" } }; // with --nogpu: Light mode as the app starts it
const EMPTY = { first_run: false, roles: { brain: null, vision: null, hear: null, speak: null, code: null }, connections: {}, downloads: {} };
// Found on this PC, nothing set up yet
const HERE = { ...EMPTY, connections: { "claude-code": { status: "installed", message: "Found on this PC." }, "llama-cpp": { status: "setup", message: "" } } };
const T = "Sort the photos in Holiday 2026 into folders by month";
const S = ["Opening File Explorer", "Reading the photo dates", "Making a folder for each month", "Moving 48 photos", "Checking that every photo is still there"];
const go = async (p, upTo, { steps, title = T, names = S } = {}) => {
  for (let n = 1; n <= upTo; n++) {
    await emit(p, "task", { id: "r1", title, status: "running", step: n, steps: steps ?? n + 1, detail: names[(n - 1) % names.length], proven: false });
    if (n < upTo && n % 3) await emit(p, "task", { id: "r1", title, status: "running", step: n, steps: steps ?? n + 1, detail: names[(n - 1) % names.length], proven: true });
  }
  await emit(p, "mood", { mood: "acting" });
};
const end = async (p, status, more, text) => {
  await go(p, 4);
  if (text) await emit(p, "reply", { id: "r1", text, done: true });
  await emit(p, "task", { id: "r1", title: T, status, step: 4, steps: 4, detail: "Verified", ...more });
  await emit(p, "mood", { mood: status === "done" ? "happy" : status === "failed" ? "worried" : "idle" });
};
const click = (name, role = "button") => (p) => p.getByRole(role, { name }).first().click();
/** Opens a page whose data never comes ("wait") or fails ("bad"). */
const broken = (kind, hash, then) => async (p) => {
  await p.evaluate(([kind, hash]) => {
    const real = window.__fake.run;
    window.__fake.run = (cmd, a) => (/^(state|set|get_state)/.test(cmd) ? real.call(window.__fake, cmd, a) : kind === "wait" ? new Promise(() => {}) : Promise.reject(new Error("The database is locked by another program.")));
    location.hash = hash;
  }, [kind, hash]);
  await p.waitForTimeout(700);
  if (then) await then(p);
};
const chain = (...fs) => async (p) => { for (const f of fs) (await f(p), await p.waitForTimeout(450)); };
const LONG = "Your disk C is 91 % full. These four things take the most room.\n\n1. Videos, 212 GB. Most of it is in Holiday 2026, which you copied in August.\n2. Games, 148 GB. Two of them were not opened this year.\n3. Downloads, 39 GB. 1,204 files are older than six months.\n4. Windows and its updates, 31 GB.\n\nNothing was deleted. Say \"move the holiday videos to D\" and I will do that first, or \"show me the old downloads\" to look before you decide. I can also free 6 GB from the update files, which Windows keeps only so that you can go back to the version before.\n\nThe Recycle Bin holds another 4 GB. Emptying it cannot be taken back, so I will always ask you first.";

/** scripts/contrast.mjs: the words' colour against the picture without them. */
async function measure(page, name) {
  const worst = new Map();
  for (const drift of [0, 40, 95, 170]) {
    await page.evaluate((d) => window.__stage.sky?.frame(0, d), drift);
    const texts = await page.evaluate(() => {
      const list = [], walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      const top = [...document.querySelectorAll(".scrim, .fr")].at(-1);
      for (let n; (n = walk.nextNode()); ) {
        const el = n.parentElement, st = getComputedStyle(el);
        if (!n.data.trim() || el.closest("[inert], .sr-only, .sr, .arc-m, :disabled") || (top && !top.contains(el)) || st.visibility === "hidden") continue;
        let o = 1;
        for (let e = el; e; e = e.parentElement) o *= +getComputedStyle(e).opacity;
        if (o < 0.6) continue;
        const range = document.createRange();
        range.selectNodeContents(n);
        const all = [...range.getClientRects()][0], box = (el.closest(".pane, .sheet, .pane-b, .set-body, .fr-stage") ?? document.body).getBoundingClientRect();
        const own = el.getBoundingClientRect(), left = st.overflowX === "visible" || !all ? all?.x : Math.max(all.x, own.x), right = st.overflowX === "visible" || !all ? all?.right : Math.min(all.right, own.right); // a text cut with "..." is as wide as its box
        const r = all && new DOMRect(left, Math.max(all.y, box.y), right - left, Math.min(all.bottom, box.bottom) - Math.max(all.y, box.y)); // not what is cut off
        if (!r || r.width < 4 || r.height < all.height * 0.7 || r.bottom < 0 || r.top > innerHeight) continue;
        const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        // the words along the flight take no clicks: a hit test never finds them
        if (st.pointerEvents !== "none" && (!hit || !(hit.contains(el) || el.contains(hit)) || hit === document.body)) continue; // under something else
        const size = parseFloat(st.fontSize), big = size >= 24 || (size >= 18.66 && +st.fontWeight >= 700);
        list.push({ t: n.data.trim().slice(0, 50), c: st.color, r: [r.x, r.y, r.width, r.height], need: big ? 3 : 4.5 });
      }
      return list;
    });
    const off = await page.addStyleTag({ content: "*, *::placeholder { color: transparent !important; transition: none !important; text-shadow: none !important } .ship { visibility: hidden }" });
    const png = (await page.screenshot()).toString("base64");
    await off.evaluate((e) => e.remove());
    await page.waitForTimeout(350); // the colours fade back
    const got = await page.evaluate(async ([png, texts]) => {
      const im = await createImageBitmap(new Blob([Uint8Array.from(atob(png), (c) => c.charCodeAt(0))]));
      const c = new OffscreenCanvas(im.width, im.height), x = c.getContext("2d", { willReadFrequently: true });
      x.drawImage(im, 0, 0);
      const lin = (v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4), L = (r, g, b) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
      const k = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
      return texts.map((t) => {
        k.clearRect(0, 0, 1, 1), (k.fillStyle = t.c), k.fillRect(0, 0, 1, 1);
        const [r, g, b] = k.getImageData(0, 0, 1, 1).data, ink = L(r, g, b);
        const X = Math.max(0, t.r[0] | 0), Y = Math.max(0, t.r[1] | 0), w = Math.min(im.width - X, Math.ceil(t.r[2])), h = Math.min(im.height - Y, Math.ceil(t.r[3]));
        if (w < 2 || h < 2) return null;
        const d = x.getImageData(X, Y, w, h).data, all = [];
        for (let i = 0; i < d.length; i += 16) all.push(L(d[i], d[i + 1], d[i + 2]));
        all.sort((p, q) => p - q);
        const back = all[Math.floor(all.length * (ink > all[all.length >> 1] ? 0.9 : 0.1))], [hi, lo] = ink > back ? [ink, back] : [back, ink];
        return { ...t, got: (hi + 0.05) / (lo + 0.05) };
      });
    }, [png, texts]);
    for (const g of got) if (g && (worst.get(g.t)?.got ?? 99) > g.got) worst.set(g.t, g);
  }
  const bad = [...worst.values()].filter((g) => g.got < g.need).sort((a, b) => a.got - b.got);
  console.log(name, `${worst.size} texts,`, bad.length ? `${bad.length} too faint:` : "all readable", bad.slice(0, 14).map((g) => `${g.got.toFixed(1)}/${g.need} "${g.t}" ${g.c}`).join(" | "));
}

const SCENES = {
  home: {},
  "home-new": { state: EMPTY },
  "home-loading-ai": { state: { ...EMPTY, downloads: { "qwen3.5-2b": { done: 41, total: 100, status: "downloading" } } } },
  "l-home": { more: LIGHT }, "l-new": { state: EMPTY, more: LIGHT }, "l-fly": { more: LIGHT, act: (p) => go(p, 3) }, "l-end": { more: LIGHT, act: (p) => end(p, "done", { outcome: "Verified" }, "48 photos are in their folders.") }, "l-apps": { hash: "connections", more: LIGHT }, "l-look": { hash: "settings/look", more: LIGHT },
  "home-only": { state: { ...FULL, roles: { ...FULL.roles, brain: "openai" } }, more: { privacy: { device_only: true } } },
  "home-untried": { state: { ...FULL, connections: { ...FULL.connections, "claude-code": { status: "installed" } } } },
  "home-paused": { state: { ...FULL, paused: true } },
  "home-text": { act: (p) => p.getByRole("textbox").first().fill("Open the budget file from last month.\nCopy the totals into this month's file.\nThen write a short mail to the team with the three biggest changes and what they mean for the next quarter.") },
  "home-talk": { act: async (p) => { await emit(p, "mood", { mood: "listening" }); await p.getByRole("button", { name: /talk/i }).first().hover(); await p.mouse.down(); await p.waitForTimeout(600); } },
  "home-card": { act: (p) => emit(p, "card", { title: "Claude Code", text: "All 14 tests pass now. The login error came from an expired token in the test data." }) },
  "fly-0": { act: (p) => emit(p, "task", { id: "r1", title: T, status: "running", step: 0, steps: 1, detail: "Reading the request" }) },
  "fly-1": { act: (p) => go(p, 1, { steps: 1 }) },
  "fly-3": { act: (p) => go(p, 3) },
  "fly-3of5": { act: (p) => go(p, 3, { steps: 5 }) },
  "fly-5of5": { act: (p) => go(p, 5, { steps: 5 }) },
  "fly-40": { act: (p) => go(p, 22, { steps: 40 }) },
  "fly-long": { act: (p) => go(p, 3, { title: "Open the quarterly report, compare the numbers with last year's file, and write me a summary with the five biggest changes and one sentence about why each one happened", names: ["Opening the folder Documents, Reports, Quarterly, 2026 in File Explorer", "Reading the table on page 4 of Quarterly report 2026 final version 3.xlsx", "Comparing 212 rows with the numbers in Quarterly report 2025 final.xlsx"] }) },
  ask: { act: async (p) => { await go(p, 2); await emit(p, "task", { id: "r1", title: "Pay the electricity bill", status: "waiting", step: 3, steps: 4, detail: "Waiting for your yes" }); await emit(p, "asking", { title: "Send 1,240.00 to Dhaka Electric Supply?" }); await emit(p, "mood", { mood: "asking" }); } },
  "end-done": { act: (p) => end(p, "done", { outcome: "Verified", proven: true, checks: [{ effect: "48 photos moved", seen: "48 files", status: "checked" }] }, "Done. 48 photos are now in 5 month folders, from March to July.") },
  "end-long": { act: (p) => end(p, "done", { outcome: "Explained" }, LONG) },
  "end-failed": { act: (p) => end(p, "failed", { detail: "File Explorer closed before the photos were moved. 12 of 48 are in their folders.", outcome: "Partial" }) },
  "end-stopped": { act: (p) => end(p, "stopped", { detail: "You stopped it.", outcome: "Canceled" }) },
  "end-unsure": { act: (p) => end(p, "failed", { detail: "The photos were moved, but I could not see the result. Please check.", outcome: "Unknown" }) },
  "end-asked": { act: (p) => end(p, "asked", {}, "Which year do you mean, 2025 or 2026?") },
  "end-partly": { act: (p) => end(p, "done", { outcome: "Verified", checks: [{ effect: "48 photos moved", seen: "48 files", status: "checked" }, { effect: "The old folder is empty", seen: "it could not be read", status: "not_checked" }] }, "48 photos are in their folders.") },
  // A table that stopped, without an AI: the long answer, the note under it, and the same words in Recent.
  "end-table": { state: EMPTY, act: async (p) => {
    const of = { text: "run Form for each row", when: new Date().toISOString(), ms: 4100, usd: 0 };
    await p.evaluate((of) => { const run = __fake.run; __fake.run = (c, a) => (c === "history" ? Promise.resolve([{ ...of, id: "x1", outcome: "Partial" }, { ...of, id: "x2", text: "Sort the photos by month", outcome: "Verified", checks: [{ effect: "a", seen: "b", status: "not_checked" }] }]) : c === "usage" ? run(c, a).then((u) => (u.days.at(-1).tasks = 1, u)) : run(c, a)); }, of);
    await end(p, "failed", { outcome: "Partial", detail: "", checks: [] }, "Stopped at row 2, which may be done: Form stopped at step 2 of 2: it was stopped. Choose Continue from step 2 when ready. The steps before it are not done again. 1 of 12 rows are done.");
  } },
  "end-next": { state: EMPTY, act: async (p) => { await end(p, "done", { outcome: "Explained", detail: "" }, "All 12 rows were done on 26 December. Do them again?"); await emit(p, "reply", { id: "r1", text: "All 12 rows were done on 26 December. Do them again?", done: true, next: { button: "Do them again", action: "rows_again" } }); } },
  more: { act: click("More") },
  say: { hash: "say" },
  receipt: { act: (p) => p.locator(".recent-i, .chip[aria-haspopup]").first().click() },
  "c-apps": { hash: "connections" },
  "c-list": { hash: "connections", act: click("List", "radio") },
  "c-none": { hash: "connections", act: (p) => p.getByRole("searchbox").fill("zzzz") },
  "c-models": { hash: "connections/model" },
  "c-setup": { state: HERE, hash: "connections/model", act: (p) => p.getByRole("button", { name: "Set up: Claude Code" }).click() },
  "c-setup-fail": { state: HERE, hash: "connections/model", act: async (p) => { await p.locator(".su-row", { hasText: "llama.cpp" }).locator(".btn-primary").click(); await p.getByRole("alert").waitFor(); } },
  "c-setup-get": { state: HERE, hash: "connections/model", act: async (p) => {
    await p.evaluate(() => { const f = window.__fake, run = f.run.bind(f); f.run = async (c, a) => (c === "ai_setup" ? { ok: false, state: "stopped", say: "Setup could not be completed. There is no model on this PC yet that can do this.", can: "download:qwen3.5-4b" } : run(c, a)); });
    await p.locator(".su-row", { hasText: "llama.cpp" }).locator(".btn-primary").click();
    await p.getByRole("alert").getByRole("button").click();
    await p.waitForTimeout(500);
  } },
  "c-here-sheet": { state: HERE, hash: "connections/model", act: click(/^llama\.cpp Use/) },
  "c-here-busy": { state: HERE, hash: "connections/model", wait: 100, act: chain(click(/^llama\.cpp Use/), async (p) => { await p.getByRole("dialog").getByRole("button", { name: /^Set up/ }).click(); await p.waitForTimeout(150); }) },
  "c-here-bad": { state: HERE, hash: "connections/model", act: async (p) => { await click(/^llama\.cpp Use/)(p); await p.getByRole("dialog").getByRole("button", { name: /^Set up/ }).click(); await p.getByRole("alert").waitFor(); } },
  "c-store": { hash: "connections/model", act: click("On this PC", "radio") },
  "c-voice": { hash: "connections/voice" },
  "c-voicestore": { hash: "connections/voice", act: click("On this PC", "radio") },
  "c-agents": { hash: "connections/agent" },
  "c-sheet": { hash: "connections", act: click(/^GitHub/) },
  "c-ready-sheet": { hash: "connections", act: click(/^Obsidian/) },
  "c-model-sheet": { hash: "connections/model", act: click(/^OpenAI/) },
  "c-claude-sheet": { hash: "connections/agent", act: click(/^Claude Code/) },
  "c-down-sheet": { hash: "connections/model", act: chain(click("On this PC", "radio"), (p) => p.locator(".srow-open").last().click()) },
  "w-empty": { hash: "work" },
  "w-tasks": { hash: "work", act: async (p) => { await end(p, "done", { outcome: "Verified", proven: true }); await emit(p, "task", { id: "r2", title: "Write the brief for Friday", status: "running", step: 2, steps: 3, detail: "Reading the notes" }); } },
  "w-waiting": { hash: "work", act: async (p) => { await emit(p, "asking", { title: "Send 1,240.00 to Dhaka Electric Supply?" }); await p.getByRole("radio", { name: /Waiting/ }).click(); } },
  "w-routines": { hash: "work/rows" },
  "w-edit": { hash: "work/rows", act: (p) => p.getByRole("button", { name: /^Edit/ }).first().click() },
  "w-rows": { hash: "work/rows", act: (p) => p.getByRole("button", { name: /each row/i }).first().click() },
  "w-record": { hash: "work/rows", act: (p) => p.getByRole("button", { name: /^(Start|Show)/ }).first().click() },
  memory: { hash: "memory" },
  "m-none": { hash: "memory", act: (p) => p.getByRole("searchbox").fill("zzzz") },
  history: { hash: "activity" },
  "h-limit": { hash: "activity", more: { limits: { daily_usd: 0.1 } }, act: async (p) => { await p.getByRole("radio").nth(2).click(); await p.waitForTimeout(600); await p.locator(".col").nth(6).hover(); } },
  "h-speed": { hash: "activity", act: (p) => p.getByRole("radio").nth(1).click() },
  "h-cost": { hash: "activity", act: (p) => p.getByRole("radio").nth(2).click() },
  "wait-history": { act: broken("wait", "activity") },
  "wait-speed": { act: broken("wait", "activity", (p) => p.getByRole("radio").nth(1).click()) },
  "wait-memory": { act: broken("wait", "memory") },
  "wait-rows": { act: broken("wait", "work/rows") },
  "bad-history": { act: broken("bad", "activity") },
  "bad-speed": { act: broken("bad", "activity", (p) => p.getByRole("radio").nth(1).click()) },
  "bad-memory": { act: broken("bad", "memory") },
  "bad-rows": { act: broken("bad", "work/rows") },
  toast: { hash: "memory", act: (p) => p.getByRole("button", { name: /forget/i }).first().click() },
  "h-receipt": { hash: "activity", act: (p) => p.locator(".row-b").first().click() },
  ...Object.fromEntries(["general", "voice", "shortcuts", "look", "privacy", "control", "character", "web", "limits", "about"].map((s) => [`s-${s}`, { hash: `settings/${s}` }])),
  ...Object.fromEntries(["general", "voice", "privacy", "control"].map((s) => [`s-${s}-more`, { hash: `settings/${s}`, act: chain((p) => p.getByRole("dialog").getByRole("button", { name: "More" }).click(), (p) => p.locator(".set-body").evaluate((e) => (e.scrollTop = 420))) }])),
  "f-here": { state: { ...HERE, first_run: true }, act: async (p) => { for (let i = 0; i < 2; i++) (await p.locator(".fr-foot .btn-primary").last().click(), await p.waitForTimeout(700)); } },
  ...Object.fromEntries([0, 1, 2, 3, 4].map((k) => [`f-${k}`, { state: { ...EMPTY, first_run: true }, act: async (p) => { for (let i = 0; i < k; i++) (await p.locator(".fr-foot .btn-primary").last().click(), await p.waitForTimeout(700)); } }])),
};

for (const theme of (arg.theme ?? "light").split(",")) for (const [name, sc] of Object.entries(SCENES)) {
  if (only && !only.split(",").some((o) => (o.endsWith("*") ? name.startsWith(o.slice(0, -1)) : name === o))) continue;
  const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: dpr, colorScheme: theme === "dark" ? "dark" : "light" });
  await ctx.addInitScript(([theme, state, a, dawn]) => {
    if (sessionStorage.getItem("seeded")) return;
    sessionStorage.setItem("seeded", "1");
    localStorage.clear();
    localStorage.setItem("sc.theme", theme);
    if (a.lang) localStorage.setItem("sc.lang", a.lang);
    if (dawn) window.__start = "1";
    localStorage.setItem("sc.fake.v1", JSON.stringify({ ...state, settings: { ...a.more, motion: a.motion ?? "full", look: { theme, glass: a.glass !== "off", glass_strength: +(a.strength ?? 0.6), accent: a.accent ?? "#5751DC", scale: +(a.scale ?? 1), font: "Geist", density: "cosy" } } }));
  }, [theme, sc.state ?? FULL, { ...arg, more: sc.more }, "dawn" in arg]);
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("  pageerror", name, e.message));
  page.on("console", (m) => m.type() === "error" && console.log("  console", name, m.text().slice(0, 300)));
  await page.goto(`${base}#${sc.hash ?? "home"}`);
  await page.waitForTimeout(+(arg.wait ?? 1100));
  try {
    if (sc.act) await sc.act(page), await page.waitForTimeout(sc.wait ?? 1500);
  } catch (e) {
    console.log("  act", name, e.message.split("\n")[0]);
  }
  const tag = ["w", "h", "lang", "scale", "dpr", "motion", "glass", "accent"].filter((k) => k in arg).map((k) => `-${k}${arg[k].replace("#", "")}`).join("") + ("nogpu" in arg ? "-nogpu" : "");
  // the ship stands before the picture is taken
  await page.waitForFunction(() => !window.__stage?.placed || !window.__stage.flying, null, { timeout: 8000 }).catch(() => console.log("the ship never arrived"));
  if (process.argv.includes("--ship")) console.log(name, theme, await page.evaluate(() => { const { x, y, size } = window.__stage.at; return `ship ${Math.round(x * innerWidth)},${Math.round(y * innerHeight)} size ${Math.round(size)}, mood ${window.__stage.ship.dir.mood ?? "?"}`; }));
  // words, ship and box may not lie on each other, the ship not on the window's buttons
  const over = await page.evaluate(() => {
    const box = (q) => document.querySelector(q)?.getBoundingClientRect(), deck = box(".deck"), out = [];
    const last = Math.max(0, ...[...document.querySelectorAll(".answer > *, .home-top > *")].map((e) => e.getBoundingClientRect().bottom));
    if (deck && last > deck.top + 1) out.push(`the answer lies ${Math.round(last - deck.top)} px over the box`);
    const arc = box("#nav-work"), low = box(".deck > :last-child");
    if (arc && low && low.bottom > arc.top) out.push("the box reaches the arc");
    const pane = box(".answer"), row = [...document.querySelectorAll(".answer-b .btn")].map((e) => e.getBoundingClientRect());
    if (row.some((r) => r.left < pane.left + 8 || r.right > pane.right - 8)) out.push("the buttons are wider than the answer");
    if (innerHeight <= 720 && row.some((r) => Math.abs(r.top - row[0].top) > 2)) out.push("the buttons stand in two rows");
    for (const e of document.querySelectorAll(".fr-stage")) if (e.scrollHeight > e.clientHeight) out.push(`the step scrolls ${e.scrollHeight - e.clientHeight} px`);
    return out.join(", ");
  });
  if (over) console.log("LOOK", `${name}-${theme}${tag}`, over);
  if (process.argv.includes("--measure")) await measure(page, `${theme} ${name}`);
  else await page.screenshot({ path: join(out, `${name}-${theme}${tag}.png`) });
  await ctx.close();
}
await browser.close();
