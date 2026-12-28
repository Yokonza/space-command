// 27 Dec, the owner: "sometimes it happens, sometimes it doesn't". Each test here is one reason why it did not.
// @ts-expect-error The browser tsconfig does not include Node types.
import { readFileSync } from "node:fs";
import { fake, invoke } from "../shared/api";
import { Director, WORK, type Mood } from "./acting";
import { Glow } from "./glow";
import { mountOverlay } from "./overlay";

let ov: ReturnType<typeof mountOverlay>, root: HTMLElement;
const $ = (s: string) => root.querySelector<HTMLElement>(s)!;
const on = (s: string) => $(s).classList.contains("on");
const task = (id: string, status: string) => fake.emit("task", { id, title: "T", status, step: 1, steps: 2, detail: "Working" });
const control = (area: unknown = [10, 10, 30, 30]) => fake.emit("control", { on: true, label: "Save", area, window: [0, 0, 400, 300] });
const off = () => fake.emit("control", { on: false, label: "", area: null });
let frames: ((t: number) => void)[] = [], drawn = () => {}; // `drawn`: a canvas was emptied for a new picture
/** Runs the drawing for `ms`, 60 a second, with the clock. */
const run = (ms: number) => {
  for (let t = 0; t < ms; t += 16) {
    vi.advanceTimersByTime(16);
    for (const f of frames.splice(0)) f(performance.now());
  }
};
/** The sample app answers after a timer, so the clock moves until it did. */
const app = async (p: Promise<unknown>) => (await vi.advanceTimersByTimeAsync(5), await p);
const set = (path: string, value: unknown) => app(invoke("set", { path, value } as never));
const hide = (on: boolean) => app(invoke("hide_character", { on }));

beforeEach(async () => {
  vi.useFakeTimers();
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => frames.push(f));
  vi.stubGlobal("cancelAnimationFrame", () => {});
  vi.spyOn(window, "matchMedia").mockReturnValue({ matches: false, addEventListener() {}, removeEventListener() {} } as unknown as MediaQueryList);
  // A 2D canvas that takes everything, and no WebGL: what Light mode has.
  const any: unknown = new Proxy(() => {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => 0 : k === "clearRect" ? () => drawn() : any), apply: () => any, set: () => true });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(((k: string) => (k === "2d" ? any : null)) as never);
  vi.stubGlobal("Path2D", class { moveTo() {} lineTo() {} bezierCurveTo() {} closePath() {} rect() {} ellipse() {} });
  root = document.createElement("div");
  document.body.append(root);
  ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
  await vi.advanceTimersByTimeAsync(50);
  run(1500);
});
afterEach(async () => {
  ov.destroy();
  root.remove();
  await set("overlay.hide_when_idle", false);
  await hide(false);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("the aura stays from the first step to the last, also between steps, and goes when the task ends", () => {
  task("a", "running");
  expect(ov.glow.target).toBe(0); // nothing touched yet
  control();
  off();
  run(5000); // the AI thinks
  expect([ov.glow.target, on(".ctl-pill")]).toEqual([1, true]);
  control();
  off();
  task("a", "done");
  run(1000);
  expect([ov.glow.target, on(".ctl-pill"), on(".win-line")]).toEqual([0, false, false]);
});

it("a second task right behind the first keeps its aura", () => {
  task("a", "running");
  control();
  off();
  task("a", "done"); // the first one's end is still waiting
  task("b", "running");
  control();
  off();
  run(3000);
  expect(ov.glow.target).toBe(1);
  task("a", "stopped"); // late news of another task
  run(1000);
  expect(ov.glow.target).toBe(1);
  task("b", "done");
  run(1000);
  expect(ov.glow.target).toBe(0);
});

it("a step of 20 ms is seen, and Stop lets go at once", () => {
  control();
  run(20);
  off();
  run(300);
  expect(ov.glow.target).toBe(1);
  run(1000);
  expect(ov.glow.target).toBe(0);
  task("a", "running");
  control();
  run(3000);
  fake.emit("mood", { mood: "idle" }); // Stop: the task's own end can come seconds later
  expect(ov.glow.target).toBe(0);
});

it("without a graphics card the aura is there all the same", () => {
  control();
  expect(ov.glow.weak).toBe(true);
  expect(on(".glow-soft")).toBe(true);
});

it("a graphics driver that starts anew gives the smoke back, with the soft light meanwhile", () => {
  const gl: unknown = new Proxy(() => {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => 1 : gl), apply: () => gl });
  vi.mocked(HTMLCanvasElement.prototype.getContext).mockImplementation((() => gl) as never);
  const g = new Glow();
  g.show(1);
  expect([g.active, g.soft.classList.contains("on")]).toEqual([true, false]);
  g.canvas.dispatchEvent(new Event("webglcontextlost"));
  expect([g.active, g.soft.classList.contains("on")]).toEqual([false, true]);
  g.canvas.dispatchEvent(new Event("webglcontextrestored"));
  expect([g.active, g.soft.classList.contains("on")]).toEqual([true, false]);
});

it("the aura comes in softly also after a long rest: the first long frame does not throw it", () => {
  const g = new Glow();
  (g as unknown as { prog: object }).prog = {};
  g.show(1);
  g.step(8);
  expect(g.on).toBeLessThan(0.3);
});

it("it moves for its work from every mood, also one that ended by itself", () => {
  for (const m of ["thinking", "happy", "leaving", "speaking", "listening"]) {
    fake.emit("mood", { mood: m, until_ms: m === "happy" ? 300 : undefined });
    run(1500);
    fake.emit("activity", { kind: "typing", at: [50, 50] });
    expect([m, ov.dir.mood]).toEqual([m, "typing"]);
    fake.emit("activity", { kind: "none" });
    run(1500);
    expect([m, ov.dir.mood]).toEqual([m, "idle"]);
  }
});

it("the joy at a task's end is seen: the idle the app sends right behind it does not cut it", () => {
  fake.emit("mood", { mood: "happy", until_ms: 1400 });
  fake.emit("mood", { mood: "idle" });
  run(500);
  expect(ov.dir.mood).toBe("happy");
  run(1500);
  expect(ov.dir.mood).toBe("idle");
});

it("a reaction ends by the clock also where nothing is drawn", async () => {
  await set("motion", "off");
  await vi.advanceTimersByTimeAsync(50);
  fake.emit("mood", { mood: "happy", until_ms: 1400 });
  run(4000);
  expect(ov.dir.mood).toBe("idle");
  await set("motion", "full");
});

it("at rest it blinks on time: the clock counts the sleep between two drawings", () => {
  const d = new Director();
  d.set("idle");
  for (let i = 0; i < 60 * 20; i++) d.update(1 / 60);
  while (d.busy) d.update(1 / 60);
  d.update(d.nextEvent + 0.01);
  d.update(1 / 60);
  expect(d.live.blink).toBeGreaterThan(0);
});

it("Hide and Unhide: it comes back each time, takes clicks at once, also with 'hide when idle'", async () => {
  for (const idle of [false, true, true]) {
    await set("overlay.hide_when_idle", idle);
    await hide(true);
    await vi.advanceTimersByTimeAsync(300); // hidden, the window draws no frame
    expect(ov.dir.visible && ov.dir.mood !== "hidden").toBe(false);
    await hide(false);
    await vi.advanceTimersByTimeAsync(10);
    expect(ov.dir.visible).toBe(true);
    expect(ov.dir.rig.v.alpha).toBeLessThan(0.1); // it comes in, it does not jump in
    run(700);
    expect(ov.dir.rig.v.alpha).toBeGreaterThan(0.95);
  }
});

it("a hidden character leaves the aura and the pointer, and shows no words", async () => {
  await hide(true);
  await vi.advanceTimersByTimeAsync(10);
  run(500);
  fake.emit("activity", { kind: "clicking", at: [50, 50] });
  fake.emit("reply", { id: "h", text: "Words", done: true });
  run(100);
  expect([ov.glow.target, on(".hand"), ov.dir.mood, ov.caps.active]).toEqual([1, true, "hidden", false]);
});

it("our pointer glides to a click and the water moves there once it arrives; no part of it takes a click", () => {
  fake.emit("activity", { kind: "clicking", at: [600, 400] });
  run(48);
  expect(root.querySelector(".ripple")).toBeNull(); // still on its way
  const x = Number(/translate\((-?[\d.]+)px/.exec($(".hand").style.transform)![1]);
  expect(x).toBeLessThan(590);
  run(800);
  expect($(".hand").style.transform).toBe("translate(600px, 400px)");
  expect($(".ripple").style.transform).toBe("translate(600px, 400px)");
  fake.emit("activity", { kind: "clicking", at: [600, 400] });
  run(48);
  expect(root.querySelectorAll(".ripple").length).toBe(2); // each click its own
  fake.emit("activity", { kind: "typing" });
  expect($(".hand").dataset.kind).toBe("typing");
  run(1500);
  expect(root.querySelectorAll(".ripple").length).toBe(0);
  fake.emit("activity", { kind: "none" });
  run(4000);
  expect(on(".hand")).toBe(false);
});

it("opening an app has no place: the aura and the ship show it, our pointer does not come back to its last spot", () => {
  fake.emit("activity", { kind: "clicking", at: [100, 100] });
  fake.emit("activity", { kind: "none" });
  run(4000);
  fake.emit("activity", { kind: "opening", at: null });
  run(100);
  expect([ov.glow.target, ov.dir.mood, on(".hand")]).toEqual([1, "opening", false]);
});

it("quick clicks at two places both show", () => {
  fake.emit("activity", { kind: "clicking", at: [100, 100] });
  fake.emit("activity", { kind: "clicking", at: [500, 300] });
  run(600);
  expect([...root.querySelectorAll<HTMLElement>(".ripple")].map((r) => r.style.transform)).toEqual(["translate(100px, 100px)", "translate(500px, 300px)"]);
});

it("the same mark asked for again has its full time again", () => {
  const m = [{ kind: "box", area: [0, 0, 40, 20], text: "Save" }];
  fake.emit("marks", m);
  run(8000);
  fake.emit("marks", m);
  run(5000);
  expect(root.querySelectorAll(".note-m:not(.bye)").length).toBe(1);
});

it("draws nothing while it listens to a silent room, and moves at a voice", () => {
  fake.emit("mood", { mood: "listening" });
  const listen = (ms: number, level: () => number) => { for (let t = 0; t < ms; t += 32) (fake.emit("level", level()), run(32)); };
  listen(9000, () => 0.22 + 0.05 * Math.random()); // its own noise
  const n = ov.stats.work.length;
  listen(3000, () => 0.22 + 0.05 * Math.random());
  expect(ov.stats.work.length - n).toBeLessThan(40); // blinks
  const v = ov.stats.work.length;
  listen(1000, () => 0.7);
  expect(ov.stats.work.length - v).toBeGreaterThan(25);
  expect(Math.max(...ov.dir.live.bars)).toBeGreaterThan(0.2);
});

it("eyes follow the mouse at rest, and stop costing once they are there", () => {
  run(8000);
  fake.emit("pointer", [900, 600]);
  run(1000);
  expect(ov.dir.rig.v.gx).toBeGreaterThan(0.8);
  const n = ov.stats.work.length;
  run(1000);
  expect(ov.stats.work.length - n).toBeLessThan(15);
});

it("each kind of work has a motion of its own, and no join jumps", () => {
  const kinds = [...WORK, "thinking", "searching"] as Mood[], d = new Director(), seen: number[][] = [];
  d.set("idle");
  for (let i = 0; i < 60; i++) d.update(1 / 60);
  for (const k of kinds) {
    d.set(k);
    const at: number[][] = [];
    let was = { ...d.rig.v };
    for (let i = 0; i < 150; i++) {
      d.update(1 / 60);
      const v = d.rig.v;
      expect(Math.abs(v.y - was.y) + Math.abs(v.x - was.x)).toBeLessThan(6); // units a frame: under 2 pixels
      expect(Math.abs(v.tilt - was.tilt)).toBeLessThan(0.05);
      was = { ...v };
      if (i > 30) at.push([v.x / 20, v.y / 20, v.tilt * 8, v.gx, v.gy, v.flame, v.open * 2, v.yaw * 2]);
    }
    // how it stands and how much each part moves
    seen.push(at[0].flatMap((_, j) => { const c = at.map((r) => r[j]), m = c.reduce((a, b) => a + b) / c.length; return [m, Math.sqrt(c.reduce((a, b) => a + (b - m) ** 2, 0) / c.length)]; }));
  }
  seen.forEach((a, i) => seen.forEach((b, j) => i < j && expect([kinds[i], kinds[j], Math.hypot(...a.map((x, k) => x - b[k])) > 0.5]).toEqual([kinds[i], kinds[j], true])));
});

it("marks and numbers fade before they go", () => {
  fake.emit("marks", [{ kind: "box", area: [0, 0, 40, 20], text: "Save" }]);
  fake.emit("numbers", [{ n: 1, area: [0, 0, 10, 10] }]);
  fake.emit("marks", null);
  fake.emit("numbers", null);
  expect(root.querySelectorAll(".bye").length).toBe(3); // the box, its label, the number
  run(250);
  expect(root.querySelectorAll(".note-m, .note-l, .mark").length).toBe(0);
});

it("over the whole screen the pill and the ship keep off the taskbar", async () => {
  const s = window.screen as Screen & { availTop?: number };
  Object.defineProperties(s, { availTop: { value: 0, configurable: true }, availHeight: { value: innerHeight - 48, configurable: true } });
  window.dispatchEvent(new Event("resize"));
  expect($(".ctl-pill").style.marginBottom).toBe("48px");
  delete s.availTop;
  window.dispatchEvent(new Event("resize"));
  expect($(".ctl-pill").style.marginBottom).toBe("0px");
});

// What Hands and the app send for one order, in their order (core 3f4df118, app/src/app/run.rs).
const order = (id: string, acts: [string, [number, number] | null, number][]) => {
  task(id, "running");
  fake.emit("mood", { mood: "thinking" });
  let least = 1;
  for (const [kind, at, ms] of acts) {
    fake.emit("activity", { kind: kind as "typing", at });
    fake.emit("control", { on: true, label: "here", area: at ? [at[0] - 9, at[1] - 9, 18, 18] : null, window: [0, 0, 900, 700] });
    run(ms);
    off();
    run(16);
    least = Math.min(least, ov.glow.target);
  }
  task(id, "done");
  fake.emit("activity", { kind: "none" });
  fake.emit("mood", { mood: "happy", until_ms: 1400 });
  fake.emit("mood", { mood: "idle" });
  return least;
};
const MESSAGE: [string, [number, number] | null, number][] = [["opening", null, 900], ["clicking", [120, 60], 60], ["typing", [120, 60], 500], ["typing", [120, 60], 20], ["clicking", [500, 640], 40], ["typing", [500, 640], 700], ["typing", [500, 640], 20]];

it("a message to two people, then ten orders in a row, one of 200 ms and one stopped: the aura shows every time", () => {
  expect(order("m", [...MESSAGE, ...MESSAGE.slice(1)])).toBe(1);
  run(4000);
  expect([ov.glow.target, ov.dir.mood, on(".hand")]).toEqual([0, "idle", false]);
  for (let i = 0; i < 10; i++) {
    expect([i, order(`o${i}`, [["clicking", [100 + i * 40, 200], 160]])]).toEqual([i, 1]);
    run(i % 2 ? 40 : 1500); // some right behind the one before
  }
  run(3000);
  expect(ov.glow.target).toBe(0);
  order("quick", [["clicking", [50, 50], 180]]);
  run(300);
  expect(ov.glow.target).toBe(1); // longer than the order itself
  run(1500);
  expect(ov.glow.target).toBe(0);
  task("s", "running");
  fake.emit("activity", { kind: "typing", at: [50, 50] });
  run(3000);
  off(); // Stop
  fake.emit("mood", { mood: "idle" });
  run(100);
  expect(ov.glow.target).toBe(0);
  task("s", "stopped");
  fake.emit("activity", { kind: "none" });
  run(1000);
  expect(order("after", [["opening", null, 100]])).toBe(1);
});

it("a page made in the middle of a task tells the app that it listens, after it knows the settings, and shows what waited", async () => {
  const told = vi.spyOn(fake, "run"), other = document.createElement("div");
  const second = mountOverlay(other, { toLocal: (r) => r, hot: () => {} });
  try {
    await vi.advanceTimersByTimeAsync(50);
    const names = told.mock.calls.map(([c]) => c as string);
    expect(names.indexOf("overlay_ready")).toBeGreaterThan(names.indexOf("state"));
    // All at once, as the app sends what waited: also an order that is over by now is seen.
    task("late", "running");
    fake.emit("activity", { kind: "clicking", at: [50, 50] });
    off();
    task("late", "done");
    fake.emit("activity", { kind: "none" });
    fake.emit("mood", { mood: "idle" });
    run(300);
    expect([second.glow.target, second.dir.mood]).toEqual([1, "clicking"]);
    run(2000);
    expect(second.glow.target).toBe(0);
  } finally {
    second.destroy();
  }
});

const KINDS: Mood[] = [...WORK, "thinking", "searching"];

it("each kind of work has a sign of its own beside the ship; the old one goes softly, and Home's ship has none", () => {
  const d = new Director(), home = new Director();
  home.follow = true;
  const step = (n: number) => { for (let i = 0; i < n; i++) (d.update(1 / 60), home.update(1 / 60)); };
  for (const k of [...KINDS, "idle"] as Mood[]) {
    (d.set(k), home.set(k));
    let was = { ...Object.fromEntries(Object.entries(d.live.signs!).map(([m, s]) => [m, s.k])) } as Record<string, number>;
    for (let i = 0; i < 20; i++) {
      step(1);
      const now = Object.fromEntries(Object.entries(d.live.signs!).map(([m, s]) => [m, s.k]));
      for (const m of new Set([...Object.keys(was), ...Object.keys(now)])) expect(Math.abs((now[m] ?? 0) - (was[m] ?? 0)), `${k}: ${m}`).toBeLessThan(0.12);
      was = now;
    }
    expect(was).toEqual(k === "idle" ? {} : { [k]: 1 });
    expect(home.live.signs).toEqual({});
  }
});

it("where nothing may move each sign is there and stands still, also at a click, and no more frames are asked for", () => {
  for (const k of KINDS) {
    const d = new Director();
    d.expressive = "still";
    d.set(k);
    for (let i = 0; i < 90; i++) d.update(1 / 60);
    const { t, k: there } = d.live.signs![k]!;
    d.tap();
    for (let i = 0; i < 20; i++) d.update(1 / 60);
    const s = d.live.signs![k]!;
    expect([there, s.t, s.tap > 0.6], k).toEqual([1, t, true]);
    for (let i = 0; i < 60 && d.busy; i++) d.update(1 / 60); // a blink may be under way
    expect(d.busy, k).toBe(false);
  }
});

it("a page just made shows the aura first and the ship once it stands; an order over by then has its 600 ms from the first picture", async () => {
  const other = document.createElement("div");
  frames = [];
  const page = mountOverlay(other, { toLocal: (r) => r, hot: () => {} });
  const late = () => {
    fake.emit("activity", { kind: "clicking", at: [50, 50] });
    off();
    fake.emit("activity", { kind: "none" });
    fake.emit("mood", { mood: "idle" });
  };
  try {
    await vi.advanceTimersByTimeAsync(20);
    late();
    await vi.advanceTimersByTimeAsync(700); // the window is not up yet: nothing is drawn
    expect(page.glow.target).toBe(1);
    run(500);
    expect(page.glow.target).toBe(1);
    run(300);
    expect(page.glow.target).toBe(0);
    late();
    await vi.advanceTimersByTimeAsync(2500); // a window that never comes up keeps nothing on
    expect(page.glow.target).toBe(0);
  } finally {
    page.destroy();
  }
  frames = [];
  const next = mountOverlay(other, { toLocal: (r) => r, hot: () => {} });
  try {
    await vi.advanceTimersByTimeAsync(20);
    task("n", "running");
    control();
    run(300);
    expect([next.glow.target, next.stats.work.length > 5, next.dir.rig.v.alpha]).toEqual([1, true, 0]);
    run(900);
    expect(next.dir.rig.v.alpha).toBeGreaterThan(0.9);
  } finally {
    next.destroy();
    task("n", "done");
  }
});

it("Esc: aura, line, pointer and window line are gone within a second, also right after a step began", () => {
  task("esc", "running");
  fake.emit("activity", { kind: "clicking", at: [50, 50] });
  control();
  run(200);
  expect([ov.glow.target, on(".hand"), on(".win-line")]).toEqual([1, true, true]);
  off();
  fake.emit("mood", { mood: "idle" }); // the task's own end comes later
  run(50);
  expect([ov.glow.target, on(".ctl-pill"), on(".hand"), on(".win-line")]).toEqual([0, false, false, false]);
  task("esc", "stopped");
  // What is left is the fade: with a graphics card, and in CSS.
  const g = new Glow();
  Object.assign(g, { on: 1, target: 0, prog: {} });
  for (let i = 0; i < 57; i++) g.step(1 / 60);
  expect(g.on).toBeLessThan(0.05);
});

it("a window brought forward is no click, and the short typing behind it still shows", () => {
  task("a", "running");
  fake.emit("control", { on: true, label: "Form", area: [7, 0, 386, 293], window: [0, 0, 400, 300] }); // Hands says no `activity` for it
  run(100);
  const first = ov.dir.mood;
  off();
  control();
  fake.emit("activity", { kind: "typing", at: [20, 20] });
  run(50);
  off();
  fake.emit("activity", { kind: "none" });
  task("a", "done");
  run(300);
  expect([first, ov.dir.mood, Object.keys(ov.dir.live.signs!)]).toEqual(["acting", "typing", ["typing"]]);
  run(2000);
  expect(ov.dir.mood).toBe("idle");
});

it("a step nobody named ends at rest too", () => {
  control();
  run(100);
  off();
  run(2000);
  expect([ov.dir.mood, ov.glow.target]).toEqual(["idle", 0]);
});

it("the aura begins when the app says it starts to act, not at Hands' first step", () => {
  order("before", [["clicking", [50, 50], 180]]); // from here on the page knows `activity`
  run(4000);
  task("a", "running");
  fake.emit("mood", { mood: "thinking" });
  run(50);
  const thinking = ov.glow.target;
  fake.emit("mood", { mood: "acting" });
  expect([thinking, ov.glow.target]).toEqual([0, 1]);
  run(230);
  task("a", "failed"); // before any step
  run(2500);
  expect([ov.glow.target, ov.dir.mood === "acting"]).toEqual([0, false]);
});

it("over our own main window only the aura and the ship stay: it has its own Stop, Undo and words", () => {
  const css = document.createElement("style");
  css.textContent = readFileSync("src/overlay/overlay.css", "utf8");
  document.head.append(css);
  const seen = () => [".hand", ".ctl-pill", ".win-line", ".cap", ".glow-soft"].map((s) => getComputedStyle($(s)).display !== "none");
  task("a", "running");
  control();
  fake.emit("undo", { what: 'changed "Body"', at: 1 });
  run(500);
  expect(seen()).toEqual([true, true, true, true, true]);
  fake.emit("front", true as never); // our main window came in front
  expect([seen(), ov.dir.visible, ov.glow.target]).toEqual([[false, false, false, false, true], true, 1]);
  fake.emit("front", false as never);
  expect(seen()).toEqual([true, true, true, true, true]);
  css.remove();
});

/** How often the ship's canvas is drawn anew while `act` runs. */
function drawings(act: () => void) {
  let n = 0;
  drawn = () => n++;
  act();
  drawn = () => {};
  return n;
}

it("at rest the ship is drawn only when a tenth of a pixel moved, and at work each time", () => {
  Object.assign(ov.glow, { gl: {} }); // as with a graphics card: 60 frames a second
  run(2000);
  let t = 0;
  // The mouse goes slowly to and fro, told 10 times a second as the app does.
  const idle = drawings(() => { for (let i = 0; i < 40; i++) (fake.emit("pointer", [400 + 200 * Math.sin((t += 0.1)), 300]), run(100)); });
  expect(idle).toBeGreaterThan(10);
  expect(idle).toBeLessThan(110); // of 240 frames
  fake.emit("activity", { kind: "typing", at: [50, 50] } as never);
  run(300);
  expect(drawings(() => run(1000))).toBeGreaterThan(58);
});

it("the ship's last picture is where it came to rest", () => {
  fake.emit("pointer", [900, 600]);
  run(9000);
  Object.assign(ov.dir, { nextBlink: Infinity }); // a blink could begin while the pictures are counted
  run(3000);
  const last = drawings(() => run(20));
  expect(last).toBeLessThanOrEqual(1);
  expect(ov.dir.busy).toBe(false);
});

it("a resting ship is drawn again when a setting changes, when its canvas was lost and when its page is seen again", async () => {
  run(9000);
  Object.assign(ov.dir, { nextBlink: Infinity }); // no blink meanwhile
  run(3000);
  expect(drawings(() => run(100))).toBe(0);
  let n = 0;
  drawn = () => n++;
  await set("overlay.voice_lines", false);
  run(100);
  drawn = () => {};
  await set("overlay.voice_lines", true);
  run(100);
  expect(n).toBeGreaterThan(0);
  expect(drawings(() => run(100))).toBe(0);
  expect(drawings(() => ($("canvas.char").dispatchEvent(new Event("contextrestored")), run(100)))).toBeGreaterThan(0);
  expect(drawings(() => run(100))).toBe(0);
  expect(drawings(() => (document.dispatchEvent(new Event("visibilitychange")), run(100)))).toBeGreaterThan(0);
});

it("the smoke is drawn 30 times a second while it comes and goes, and 20 once it stands", () => {
  Object.assign(ov.glow, { gl: {}, prog: {} }); // as with a graphics card
  const render = vi.spyOn(ov.glow, "render").mockImplementation(() => {});
  const second = () => (render.mockClear(), run(1000), render.mock.calls.length);
  control();
  run(160);
  render.mockClear();
  run(320);
  expect(render.mock.calls.length).toBeGreaterThanOrEqual(9); // still coming
  run(2000);
  for (const alone of [false, true]) {
    if (alone) (ov.dir.set("hidden"), run(1500)); // the ship is hidden: only the smoke moves
    const n = second();
    expect(n).toBeGreaterThanOrEqual(18);
    expect(n).toBeLessThanOrEqual(22);
  }
  expect(ov.glow.active).toBe(true);
});
