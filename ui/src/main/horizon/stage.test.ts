import { expect, it, vi } from "vitest";
import { Stage, firstStep } from "./stage";

it("a slow PC starts where it ended, and tries one step better after a week or with another card", () => {
  const day = 24 * 3600e3, kept = (q: unknown, at = 0) => JSON.stringify({ q, at, card: "A" });
  expect(firstStep(null, "A", day)).toBe(0);
  expect(firstStep(kept(3), "A", 6 * day)).toBe(3); // the still picture
  expect(firstStep(kept(3), "A", 8 * day)).toBe(2);
  expect(firstStep(kept(2), "B", day)).toBe(1);
  expect(firstStep(kept(0), "B", day)).toBe(0);
  for (const odd of ["", "null", "{", kept("x"), kept(9), kept(-1)]) expect(firstStep(odd, "A", day)).toBe(0);
});

/** One start of the app on a PC whose frames take `gap` ms, `n` of them. Says whether the live sky is still there. */
function start(id: string, gap: number, n: number) {
  Object.assign(window, { __start: id });
  const s = new Stage() as any, page = document.createElement("div"), ship = page.appendChild(document.createElement("canvas")); // eslint-disable-line @typescript-eslint/no-explicit-any
  s.mount(document.createElement("canvas"), ship, "light", false, "A", () => {})(); // no graphics here: the sky is put in by hand
  if (firstStep(localStorage.getItem("sc.sky"), "A") < 3) Object.assign(s, { sky: {}, ready: true });
  Object.assign(s, { kick: () => {} });
  for (let i = 0; i < n; i++) s.watch(gap);
  return !!s.sky;
}
const kept = () => localStorage.getItem("sc.sky");

it("a stall drops the live sky for this start only; two starts in a row keep it", () => {
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  localStorage.clear();
  expect([start("1", 400, 3), kept()]).toEqual([false, null]); // a game took the card
  expect([start("1", 400, 3), kept()]).toEqual([false, null]); // the window made again is the same start
  expect(start("2", 16, 200)).toBe(true); // a good start between: it counts from the beginning
  expect([start("3", 400, 3), kept()]).toEqual([false, null]);
  expect(start("4", 400, 3)).toBe(false);
  expect(JSON.parse(kept()!).q).toBe(3);
  expect(start("5", 16, 9)).toBe(false);
});

it("no frame counts while another program is in front", () => {
  const front = vi.spyOn(document, "hasFocus").mockReturnValue(false);
  localStorage.clear();
  expect([start("6", 400, 50), start("6", 60, 500), kept()]).toEqual([true, true, null]);
  front.mockReturnValue(true);
  start("7", 60, 500);
  expect(JSON.parse(kept()!).q).toBeGreaterThan(0); // slow over time is kept as before
});

it("while only the mouse moved the sky takes at most 30 pictures a second and loses no time; the ship keeps the screen's rate", () => {
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  const x = new Proxy({}, { get: () => () => {}, set: () => true });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(x as never);
  let next: ((t: number) => void) | null = null;
  vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => ((next = f), 1));
  vi.stubGlobal("cancelAnimationFrame", () => (next = null));
  for (const hz of [60, 144]) {
    const page = document.createElement("div"), ship = page.appendChild(document.createElement("canvas"));
    Object.defineProperties(page, { clientWidth: { value: 1280 }, clientHeight: { value: 800 } });
    const s = new Stage() as any, drew: number[] = []; // eslint-disable-line @typescript-eslint/no-explicit-any
    const sky = { gl: { isContextLost: () => false }, fov: 1, pitch: 0, pitchGoal: 0, yaw: 0, yawGoal: 0, high: 0, highGoal: 0, turning: false, frame: (dt: number) => drew.push(dt), land() {} };
    Object.assign(s, { shipC: ship, sky, ready: true, placed: true });
    s.at = { x: 0.5, y: 0.4, size: 200, vx: 0, vy: 0, vs: 0 };
    s.ship.draw = () => {};
    let now = performance.now();
    s.wake();
    const second = () => { drew.length = 0; const n = s.frames; for (let i = 0; i < hz; i++) next!((now += 1000 / hz)); return [drew.length, s.frames - n]; };
    s.awake = Infinity;
    second();
    const [skies, ships] = second();
    expect(ships).toBe(hz);
    expect(skies).toBeGreaterThanOrEqual(29);
    expect(skies).toBeLessThanOrEqual(31);
    expect(drew.reduce((a, b) => a + b, 0)).toBeCloseTo(1, 1);
    sky.pitchGoal = 1; // another page: the camera turns
    expect(second()[0]).toBe(hz);
    // Only a task goes on: the ship at every second frame as ever, the sky 30 a second at each rate of the screen, and no
    // left-out picture looks late to `watch`.
    sky.pitchGoal = 0;
    Object.assign(s, { awake: 0, busy: true });
    second();
    for (let i = 0; i < 5; i++) {
      const [clouds, pictures] = second();
      expect(pictures).toBe(hz / 2);
      expect(clouds).toBeGreaterThanOrEqual(29);
      expect(clouds).toBeLessThanOrEqual(31);
      expect(drew.reduce((a, b) => a + b, 0)).toBeCloseTo(1, 1);
    }
    expect([s.q, s.sky === sky]).toEqual([0, true]);
  }
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
