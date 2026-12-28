// What the drawn things cost: pictures the browser really drew (from its trace), processor time of all its processes, and
// the share of the graphics card of its drawing process. Needs `npx vite` running.
// Usage: node scripts/drawn.mjs <base-url> <ship|smoke|smoke-alone|sky|task|lamp|first|all> [1920x1080] [--steps: the lamp in 20 steps a second]
import { chromium } from "playwright-core";
import { execFile } from "node:child_process";
import { join } from "node:path";
const [base, what = "all", size = "1920x1080"] = process.argv.slice(2).filter((a) => !a.startsWith("--")), [width, height] = size.split("x").map(Number);
const exe = join(process.env.LOCALAPPDATA, "ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe");
const SECS = 10, wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function measure(name, url, ready, during = async () => {}) {
  const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
  try {
    const cdp = await browser.newBrowserCDPSession(), page = await (await browser.newContext({ viewport: { width, height } })).newPage();
    await page.addInitScript(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false, settings: { motion: "full" } })));
    await page.goto(base + url);
    await page.waitForFunction(() => window.__fake);
    await page.waitForTimeout(3000);
    await page.evaluate(ready);
    await page.waitForTimeout(2500);
    const procs = async () => (await cdp.send("SystemInfo.getProcessInfo")).processInfo, used = async () => (await procs()).reduce((n, p) => n + p.cpuTime, 0);
    const pid = (await procs()).find((p) => p.type === "GPU").id;
    let drawn = 0;
    cdp.on("Tracing.dataCollected", ({ value }) => (drawn += value.filter((e) => e.name === "Display::DrawAndSwap" && e.ph !== "E").length));
    await cdp.send("Tracing.start", { traceConfig: { includedCategories: ["viz"] }, transferMode: "ReportEvents" });
    const a = await used(), t0 = performance.now();
    const card = new Promise((ok) => execFile("powershell", ["-NoProfile", "-Command", `$s = Get-Counter '\\GPU Engine(pid_${pid}_*)\\Utilization Percentage' -SampleInterval 1 -MaxSamples 6 -ErrorAction SilentlyContinue; ($s | ForEach-Object { ($_.CounterSamples | Measure-Object CookedValue -Sum).Sum } | Measure-Object -Average).Average`], (_, out) => ok(parseFloat(out?.replace(",", ".")))));
    await during(page, t0 + SECS * 1000);
    await wait(Math.max(0, SECS * 1000 - (performance.now() - t0)));
    const secs = (performance.now() - t0) / 1000, cpu = ((await used()) - a) / secs;
    const over = new Promise((ok) => cdp.once("Tracing.tracingComplete", ok));
    await cdp.send("Tracing.end");
    await over;
    console.log(`${name} ${size}: ${(drawn / secs).toFixed(1)} pictures a second, ${(cpu * 100).toFixed(1)} % of one core, graphics card ${(await card).toFixed(2)} %`);
  } finally {
    await browser.close();
  }
}
/** The mouse goes slowly to and fro; `each` ms, as the app or Windows tells it. */
const mouse = (each, move) => async (page, end) => { for (let i = 0; performance.now() < end; i++) (await move(page, width / 2 + (width / 4) * Math.sin(i * each * 0.001), height / 2), await wait(each)); };
const work = () => { __fake.emit("control", { on: true, label: "Save", area: [600, 400, 90, 30], window: null }); __fake.emit("activity", { kind: "typing", at: [600, 400] }); setInterval(() => __fake.emit("activity", { kind: "typing", at: [600, 400] }), 500); };

/** The aura's first picture after a rest: from the order until the graphics card has it ready, 20 times. */
async function first() {
  const browser = await chromium.launch({ executablePath: exe, args: ["--use-angle=d3d11", "--enable-gpu", "--ignore-gpu-blocklist"] });
  try {
    const page = await browser.newPage({ viewport: { width, height } });
    await page.goto(`${base}overlay.html`);
    await page.waitForFunction(() => window.__ov && window.__fake);
    await page.waitForTimeout(3000);
    const all = await page.evaluate(async () => {
      const g = __ov.glow, real = g.render.bind(g), out = [], wait = (ms) => new Promise((r) => setTimeout(r, ms));
      for (let i = 0; i < 20; i++) {
        let done;
        const seen = new Promise((ok) => (done = ok));
        g.render = (...a) => { const t = performance.now(); real(...a); if (g.on > 0.003) (g.gl.readPixels(0, 0, 1, 1, g.gl.RGBA, g.gl.UNSIGNED_BYTE, new Uint8Array(4)), (g.render = real), done([performance.now(), performance.now() - t])); };
        const t0 = performance.now();
        __fake.emit("control", { on: true, label: "", area: null, window: null });
        const [at, cost] = await seen;
        out.push([at - t0, cost]);
        await wait(700);
        __fake.emit("control", { on: false, label: "", area: null });
        await wait(3500);
      }
      return { out, rest: [g.canvas.width, g.canvas.height] };
    });
    const mid = (k) => { const v = all.out.map((x) => x[k]).sort((a, b) => a - b); return `${v[10].toFixed(1)} ms in the middle, ${v[19].toFixed(1)} at most`; };
    console.log(`first picture of the aura ${size}: ${mid(0)}; the drawing itself ${mid(1)}; at rest its surface is ${all.rest.join(" x ")}`);
  } finally {
    await browser.close();
  }
}

const CASES = {
  first,
  task: () => measure("sky and ship, only a task runs", "#home", () => { setTimeout(() => __fake.emit("task", { id: "w", title: "x", status: "running", step: 1, steps: 3, detail: "x" }), 0); }, async () => {}),
  ship: () => measure("ship at rest, the mouse moves", "overlay.html", () => {}, mouse(100, (p, x, y) => p.evaluate(([x, y]) => window.__fake.emit("pointer", [x, y]), [x, y]))),
  smoke: () => measure("smoke and ship at work", "overlay.html", work),
  "smoke-alone": () => measure("smoke, the ship is hidden", "overlay.html", () => { __ov.dir.set("hidden"); __fake.emit("control", { on: true, label: "", area: null, window: null }); setInterval(() => (__ov.dir.mood === "hidden" || __ov.dir.set("hidden")), 50); }),
  sky: () => measure("sky, the mouse moves", "#home", () => {}, mouse(30, (p, x, y) => p.mouse.move(x, y))),
  lamp: () => measure(`lamp at work, window behind others${process.argv.includes("--steps") ? ", in steps" : ""}`, "#home", process.argv.includes("--steps")
    ? () => { document.head.append(Object.assign(document.createElement("style"), { textContent: ".bulb.work .bulb-g { animation-timing-function: steps(32) !important; }" })); document.hasFocus = () => false; dispatchEvent(new Event("blur")); __fake.emit("task", { id: "w", title: "x", status: "running", step: 1, steps: 3, detail: "x" }); }
    : () => { document.hasFocus = () => false; dispatchEvent(new Event("blur")); __fake.emit("task", { id: "w", title: "x", status: "running", step: 1, steps: 3, detail: "x" }); }),
};
for (const c of what === "all" ? Object.keys(CASES) : what.split(",")) await CASES[c]();
