// What each way to make the DEFAULT rest lighter (character shown, every window closed, no AI) really saves; only inside the
// test room, with this PC's graphics card, as the graphics process is most of it:  room.ps1 -Release -Gpu -App weigh.mjs
// Every line is a number for a decision; only that the page really slept is judged. WebView2 draws in software in the room, also
// with -Gpu: the graphics process and Light mode are not those of a real PC, only what changes between two lines counts.
import { execFileSync } from "node:child_process";
import { BAR, OVERLAY, check, connect, endPages, fresh, mainDown, pageAgain, pageProcesses, runAll, sleep, until } from "./app.mjs";

const ps = (js) => execFileSync("powershell", ["-NoProfile", "-Command", `${js}; exit 0`], { encoding: "utf8", maxBuffer: 2 ** 26 }).trim();
/** Every process of ours: its name and kind, private MB. The room is ours alone, but Windows' own web pages are left out. */
function ours() {
  return ps(`Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(space-command|sc-hands)' -or ($_.Name -like 'msedgewebview2*' -and $_.CommandLine -match 'sc-room-') } | ForEach-Object { "$($_.Name)|$($_.PrivatePageCount)|$($_.CommandLine -replace '\\s+', ' ')" }`)
    .split(/\r?\n/).filter(Boolean).map((l) => {
      const [name, bytes, line] = l.split("|");
      return { name: name.replace(".exe", ""), kind: /--utility-sub-type=\S*?(\w+)\s/.exec(`${line} `)?.[1] ?? /--type=(\S+)/.exec(line)?.[1] ?? "", mb: +bytes / 2 ** 20 };
    });
}
/** The middle of five looks over 10 s. */
async function weigh(what) {
  const looks = [];
  for (let i = 0; i < 5; i++) {
    looks.push(ours());
    await sleep(2000);
  }
  const sum = (r) => r.reduce((s, p) => s + p.mb, 0);
  const rows = looks.sort((a, b) => sum(a) - sum(b))[2];
  console.log(`  ${what}: ${sum(rows).toFixed(0)} MB = ${rows.map((p) => `${p.name}${p.kind ? ` ${p.kind}` : ""} ${p.mb.toFixed(0)}`).join(", ")}`);
}

const settings = { first_run: false, roles: {}, settings_rev: 6, settings: { general: { start_with_windows: false, auto_update: false } } };
/** Percent of one core over 20 s: our programs, and Windows' own window manager, which puts every frame on the screen. */
async function busy(what) {
  const look = () => ps(`Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(space-command|sc-hands|dwm)' -or ($_.Name -like 'msedgewebview2*' -and $_.CommandLine -match 'sc-room-') } | ForEach-Object { "$($_.Name)|$($_.KernelModeTime + $_.UserModeTime)" }`)
    .split(/\r?\n/).filter(Boolean).map((l) => l.split("|")).reduce((s, [n, t]) => ((s[n.startsWith("dwm") ? 1 : 0] += +t / 1e7), s), [0, 0]);
  const a = look(), t = Date.now();
  await sleep(20000);
  const b = look(), s = (Date.now() - t) / 1000;
  console.log(`  ${what}: ours ${((100 * (b[0] - a[0])) / s).toFixed(1)} %, dwm ${((100 * (b[1] - a[1])) / s).toFixed(1)} % of one core`);
}
const overlay = (url) => url.includes("overlay.html");
const start = () => fresh({ settings, args: ["--tray"], which: overlay });
// Remembers each canvas the page draws with, so its context can be given back from outside.
const WATCH = `(() => { const g = HTMLCanvasElement.prototype.getContext; window.__all = []; HTMLCanvasElement.prototype.getContext = function (k, ...a) { const c = g.call(this, k, ...a); if (c && /webgl/.test(k) && !window.__all.includes(c)) window.__all.push(c); return c; }; })()`;

/** The app with "Hide when idle" and a rest of 10 s; `end`: its page ends there as before (needs a build with SC_TRY_END). */
async function resting({ end = false, args = ["--tray"], which = overlay } = {}) {
  const s = structuredClone(settings);
  s.settings.overlay = { hide_when_idle: true };
  process.env.SC_REST_S = "10"; // `fresh` hands them on
  if (end) process.env.SC_TRY_END = "1";
  try {
    return await fresh({ settings: s, args, which });
  } finally {
    delete process.env.SC_REST_S;
    delete process.env.SC_TRY_END;
  }
}
// The page notes when it went on after a sleep, and its first drawing after that.
const NOTES = `(() => { window.__notes = []; const n = (k) => window.__notes.push([k, Date.now()]); document.addEventListener("resume", () => { n("woke"); requestAnimationFrame(() => n("drew")); }); })()`;
const middle = (l) => l.toSorted((a, b) => a - b)[l.length >> 1];

await runAll({
  // At rest with nothing to show: the page asleep, and ended.
  async asleep_or_ended() {
    for (const [end, bar] of [[false, true], [false, false], [true, false]]) {
      if (!bar) process.env.SC_TRY_NOBAR = "1"; // needs a build that knows it
      const a = await resting({ end });
      delete process.env.SC_TRY_NOBAR;
      try {
        a.leave();
        await sleep(45000);
        await weigh(end ? "the page ended" : `the page asleep, ${bar ? "and the bar" : "no bar"}, after 45 s`);
        if (bar) {
          await sleep(180000);
          await weigh("the page asleep, and the bar, after 4 min");
        }
      } finally {
        await a.close();
      }
    }
  },
  // From an order to the first drawing of a page that slept, 20 times.
  async wakes_20_times() {
    const a = await resting({ args: [] });
    a.leave();
    const main = await connect(); // never through the page that sleeps: an order given there waits until it wakes
    try {
      mainDown();
      await main.call("ask", { text: "dark mode" }); // a page that sleeps answers nothing, so it is woken first; the room has no AI
      console.log("  woken for the first time");
      let o = await connect(overlay);
      await o.read(NOTES);
      console.log("  the page takes notes");
      o.leave();
      const all = { woke: [], drew: [] };
      let slept = 0;
      for (let i = 0; i < 20; i++) {
        await sleep(20000);
        const t = Date.now();
        await main.call("ask", { text: i % 2 ? "dark mode" : "light mode" });
        await sleep(1500);
        o = await connect(overlay);
        const notes = await o.read("window.__notes.splice(0)");
        o.leave();
        slept += notes.some(([k, when]) => k === "woke" && when >= t); // only a page that slept wakes; its "freeze" does not always come
        for (const k of ["woke", "drew"]) {
          const at = notes.find(([n, when]) => n === k && when >= t)?.[1];
          if (at) all[k].push(at - t);
        }
      }
      console.log(`  slept ${slept} of 20 times`);
      for (const [k, l] of Object.entries(all)) console.log(`  ${k}, ms after the order: ${l.join(", ")}; middle ${middle(l)}, longest ${Math.max(...l)}`);
      check(slept === 20, "Windows did not always let the page sleep");
    } finally {
      await a.close();
    }
  },
  // The spaceship's and the bar's page end, twice right after each other: both load again by themselves, the bar with its draft.
  async ended_pages_come_back() {
    const a = await start();
    try {
      a.leave();
      await sleep(25000); // the bar is made some seconds after the start
      for (const [which, js] of [[OVERLAY, ""], [BAR, "const q = document.querySelector('#q'); q.value = 'half a sen'; q.dispatchEvent(new Event('input'));"]]) {
        const o = await connect(which);
        await o.read(`{ window.__old = true; ${js} }`);
        o.leave();
      }
      const back = async (ms) => {
        const t = Date.now();
        await pageAgain("the bar with its draft", BAR, "document.querySelector('#q')?.value === 'half a sen'", ms);
        console.log(`    the bar after ${Date.now() - t} ms, what was typed is there`);
        await pageAgain("the spaceship", OVERLAY, "!!window.__ov", ms);
        console.log(`    the spaceship after ${Date.now() - t} ms`);
      };
      console.log(`  page processes ended: ${endPages()}`);
      await back(15000);
      console.log(`  page processes ended again at once: ${endPages()}`);
      await back(30000);
      console.log(`  page processes now: ${pageProcesses().length}`);
      await sleep(5000);
      await busy("after both came back");
    } finally {
      await a.close();
    }
  },
  async default_rest() {
    console.log(`  graphics: ${ps("(Get-CimInstance Win32_VideoController).Name")}`);
    const a = await start();
    try {
      await sleep(60000);
      await weigh("as it is, after 1 min");
      await sleep(180000);
      await weigh("as it is, after 4 min");
    } finally {
      await a.close();
    }
  },
  // Needs a build in which SC_TRY_LOW asks for Low 20 s after the page is made; any other build measures the same as above.
  async low_while_it_shows() {
    process.env.SC_TRY_LOW = "1"; // `fresh` hands it on
    const a = await start();
    delete process.env.SC_TRY_LOW;
    try {
      await sleep(60000);
      await weigh("Low level asked for, after 1 min");
      await sleep(180000);
      await weigh("Low level asked for, after 4 min");
    } finally {
      await a.close();
    }
  },
  async contexts_given_back() {
    const a = await start();
    try {
      await a.send("Page.enable");
      await a.send("Page.addScriptToEvaluateOnNewDocument", { source: WATCH });
      await a.send("Page.reload");
      await until("the ship", () => a.read("!!window.__ov && window.__all.length > 0"));
      await sleep(60000);
      await weigh("page loaded again");
      console.log(`  WebGL contexts: ${await a.read("window.__all.length")}`);
      await a.read("window.__all.forEach((c) => c.getExtension('WEBGL_lose_context')?.loseContext())");
      await sleep(30000);
      await weigh("its WebGL contexts given back");
      await a.read("document.body.replaceChildren()");
      await sleep(30000);
      await weigh("nothing on the page");
    } finally {
      await a.close();
    }
  },
  // The least a visible page can cost: nothing on it, nothing ever drawn by the graphics card for it.
  async an_empty_page() {
    const a = await start();
    try {
      await a.send("Page.enable");
      await a.send("Page.addScriptToEvaluateOnNewDocument", { source: "HTMLCanvasElement.prototype.getContext = () => null; document.addEventListener('DOMContentLoaded', () => document.body.replaceChildren());" });
      await a.send("Page.reload");
      await sleep(60000);
      await weigh("an empty page (the graphics process had drawn the ship before)");
    } finally {
      await a.close();
    }
  },
  // Light mode while it works, drawn by the processor (as it is) and by the graphics card (needs a build with SC_TRY_GPU).
  async light_at_work() {
    for (const gpu of [false, true]) {
      if (gpu) process.env.SC_TRY_GPU = "1"; // `fresh` hands it on
      const s = structuredClone(settings);
      s.settings.general.light = "on";
      const a = await fresh({ settings: s, args: ["--tray"], which: overlay });
      delete process.env.SC_TRY_GPU;
      try {
        const line = ps("Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -match 'sc-room-' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { $_.CommandLine }");
        const name = `Light, ${line.includes("--disable-gpu") ? "WITHOUT the graphics card" : "with the graphics card"}`;
        await sleep(30000);
        await busy(`${name}, at rest`);
        await weigh(`${name}, at rest`);
        // Told to the page every second, as a long text does; it draws the aura as in a real order.
        await a.read(`window.__work = setInterval(() => { const e = (event, payload) => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event, payload }).catch((x) => (window.__no = String(x))); e("control", { on: true, label: "Typing", area: [300, 300, 400, 60] }); e("activity", { kind: "typing", at: [500, 330] }); }, 1000), 1`);
        await sleep(5000);
        const no = await a.read("window.__no ?? ''");
        if (no) throw new Error(`the page could not be told to work: ${no}`);
        await busy(`${name}, aura at work`);
        await weigh(`${name}, aura at work`);
      } finally {
        await a.close();
      }
    }
  },
});
