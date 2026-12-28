// One loop draws the sky and flies the ship. React only sets goals. The loop runs while something happens and a few
// seconds after the last input; then the last picture stays and nothing is drawn.
import { Sky, LOOKS } from "./sky";
import { Ship, type Mood, type Light } from "./ship";

export type Theme = keyof typeof LOOKS;
type Lit = Omit<Light, "tint"> & { tint: number[] };
const LIGHTS: Record<Theme, Lit> = {
  light: { x: -0.86, y: 0.8, z: 0.42, wrap: 0.75, tint: [205, 228, 255, 0.12] },
  purple: { x: 0.62, y: 0.42, z: -0.05, wrap: 0.85, tint: [255, 134, 96, 0.2] },
  dark: { x: -0.8, y: 0.6, z: 0.3, wrap: 0.6, tint: [16, 40, 92, 0.34] },
};
const AWAKE = 4000; // lively this long after an input
const OPENING = 1.15; // seconds; every button works from the first frame
// Sharpness (of the window's pixels) and the length of a step through the clouds: down one row when frames come late.
const LEVELS = [[0.75, 1], [0.55, 1.4], [0.4, 2]];
const KEPT = "sc.sky", STALL = "sc.stall", WEEK = 7 * 24 * 3600e3;
/** The step a slow PC starts at: where it ended last time, `LEVELS.length` is the still picture. After a week, or with
 *  another graphics card (`null`: not known yet), one step better gets a try. */
export function firstStep(kept: string | null, card: string | null, now = Date.now()) {
  try {
    const { q, at, card: was } = JSON.parse(kept!);
    if (!(q >= 0 && q <= LEVELS.length)) return 0;
    return Math.max(0, (card !== null && was !== card) || !(now - at < WEEK) ? q - 1 : q);
  } catch {
    return 0; // nothing kept
  }
}
/** This start of the app; a window made again is the same start. */
const startId = () => String((window as { __start?: unknown }).__start ?? performance.timeOrigin);
const BOX = 460; // the ship's canvas, in CSS pixels
const smooth = (x: number) => { const u = Math.max(0, Math.min(1, x)); return u * u * (3 - 2 * u); };

export class Stage {
  sky: Sky | null = null;
  /** The sky is built and can draw. Until then the still picture shows, and the dawn waits. */
  private ready = false;
  ship = new Ship();
  /** Drawn frames since the start, for the checks. */
  frames = 0;
  /** A task runs or the person talks: the sky keeps moving. */
  private busy = false;
  /** Animations gentle or off, or no graphics card: everything is at its goal at once. */
  private calm = false;
  private at = { x: 0.5, y: 0.4, size: 4, vx: 0, vy: 0, vs: 0 };
  private goal = { x: 0.5, y: 0.4, size: 200 };
  private stiff = 46;
  private placed = false;
  private theme: Theme = "light";
  private day = 1;
  private light: Lit = { ...LIGHTS.light };
  private opening = -1; // seconds since the start, or -1 when open
  private onOpen = () => {};
  private onSky = (_: boolean) => {};
  private level = 0;
  private now: Mood = "idle";
  private after: Mood | null = null;
  private lv = 0;
  private look = [0, 0.05];
  private lookUntil = 0;
  private awake = 0;
  private pace = 0; // the clouds ease to a stop before the last picture
  private raf = 0;
  private last = 0;
  private late = 0; // smoothed time between frames, ms
  private seen = 0; // frames, and milliseconds, since the last step down
  private spent = 0;
  private stood = 0; // frames in a row that took longer than a quarter of a second
  private q = 0;
  private card: string | null = null;
  private again = false; // the start before this one had a stall
  private odd = false;
  private slow = false; // only the clouds drift: the sky takes at most 30 pictures a second, the ship all of them
  private owed = [0, 0]; // time and drift the sky has not drawn yet
  private rest = 0; // seconds until its next picture; what is too much or too little goes on to the one after
  private due = true; // the sky has to draw now: the loop begins, or the window has another size
  private shipC?: HTMLCanvasElement;

  /** `still`: no moving sky at all (Light mode). `onSky(false)`: the picture behind the canvas shows. */
  mount(skyC: HTMLCanvasElement, shipC: HTMLCanvasElement, theme: Theme, still: boolean, card: string | null, onSky: (on: boolean) => void) {
    this.shipC = shipC;
    this.onSky = onSky;
    this.theme = theme;
    this.light = { ...LIGHTS[theme], tint: [...LIGHTS[theme].tint] };
    this.card = card;
    const stall = this.read(STALL);
    if (stall && stall !== startId()) (this.again = true), this.write(STALL, ""); // in a row: this start has to say it again
    if (!still) {
      const kept = this.read(KEPT), q = firstStep(kept, card);
      if (q > this.q) this.q = q;
      if (kept && !kept.startsWith(`{"q":${q},`)) this.keep(q); // the try counts from now
    }
    this.sky = null;
    try {
      if (!still && this.q < LEVELS.length) (this.sky = new Sky(skyC, theme)), this.step(this.q);
    } catch {
      this.sky = null; // no graphics card: the still picture
    }
    if (!this.sky) onSky(false); // Light mode was just turned on
    // built only after the first paint: the words do not wait for the clouds
    let soon = 0;
    const first = requestAnimationFrame(() => (soon = window.setTimeout(() => {
      try { this.sky?.build(); this.ready = true; this.kick(); } catch { this.dropSky(); }
    })));
    const lost = (e: Event) => { e.preventDefault(); this.onSky(false); cancelAnimationFrame(this.raf); this.raf = 0; };
    const back = () => { try { this.sky?.build(); this.kick(); } catch { this.dropSky(); } };
    const rest = () => { if (!this.allowed) this.settle(); else this.kick(); };
    const move = (e: PointerEvent) => { if (this.allowed) this.see(e); };
    const input = () => { this.open(); this.wake(); };
    const size = new ResizeObserver(() => { this.due = true; this.kick(); });
    size.observe(shipC.parentElement!);
    skyC.addEventListener("webglcontextlost", lost);
    skyC.addEventListener("webglcontextrestored", back);
    document.addEventListener("visibilitychange", rest);
    addEventListener("blur", rest);
    addEventListener("focus", rest);
    addEventListener("pointermove", move);
    addEventListener("pointerdown", input, true);
    addEventListener("keydown", input, true);
    this.wake();
    return () => {
      cancelAnimationFrame(first);
      clearTimeout(soon);
      this.ready = false;
      cancelAnimationFrame(this.raf);
      this.raf = 0;
      size.disconnect();
      skyC.removeEventListener("webglcontextlost", lost);
      skyC.removeEventListener("webglcontextrestored", back);
      document.removeEventListener("visibilitychange", rest);
      removeEventListener("blur", rest);
      removeEventListener("focus", rest);
      removeEventListener("pointermove", move);
      removeEventListener("pointerdown", input, true);
      removeEventListener("keydown", input, true);
    };
  }

  /* What React says ---------------------------------------------------------- */

  /** The dawn: a line along the horizon, then the light. */
  start(done: () => void) {
    if (!this.sky || this.calm || document.hidden) return done();
    this.onOpen = done;
    this.opening = 0;
    this.sky.open = this.sky.line = this.sky.rise = 0;
    this.kick();
  }
  setCalm(on: boolean, off: boolean) {
    this.calm = on;
    this.ship.dir.reduced = off;
    this.kick();
  }
  setBusy(on: boolean) { this.busy = on; this.kick(); }
  setTheme(t: Theme, day = 1) {
    if (t === this.theme && day === this.day) return;
    this.sky?.to(t, this.calm ? 0.25 : t === this.theme ? 1.2 : 1.8, day);
    this.theme = t;
    this.day = day;
    this.kick();
  }
  /** Where the camera looks: which page, and whether something lies over it. */
  view(yaw: number, pitch: number, high: number) {
    if (!this.sky) return;
    Object.assign(this.sky, { yawGoal: yaw, pitchGoal: pitch, highGoal: high });
    this.kick();
  }
  /** The ship's place in CSS pixels of the window; the first one is where it comes in. */
  place(x: number, y: number, size: number, stiff = 46) {
    const win = this.shipC?.parentElement ?? document.querySelector(".win"), W = win?.clientWidth || 1, H = win?.clientHeight || 1; // a page may ask before the mount
    this.goal = { x: x / W, y: y / H, size };
    this.stiff = stiff;
    if (!this.placed) Object.assign(this.at, { x: this.goal.x, y: this.goal.y + 0.1, size: size * 0.4 });
    this.placed = true;
    this.kick();
  }
  speed(v: number) { if (this.sky) this.sky.speedGoal = v; }
  mood(m: Mood) { this.now = m; this.face(); }
  /** How the task on Home ended. It shows whenever the ship has nothing else to do; `null` takes it away. */
  ended(m: Mood | null) { this.after = m; this.face(); }
  private face() {
    const own = !["idle", "happy", "worried", "confused", "proud"].includes(this.now); // listening, thinking, speaking, paused ... go first
    this.ship.dir.set(own ? this.now : (this.after ?? this.now));
    this.kick();
  }
  loud(v: number) { this.level = v; if (v) this.kick(); }
  /** Looks at a point on the page for a while. */
  see(e: { clientX: number; clientY: number }) {
    const r = this.shipC!.parentElement!.getBoundingClientRect(), a = this.at;
    this.look = [((e.clientX - r.left - a.x * r.width) / 420) * 0.8, ((e.clientY - r.top - a.y * r.height) / 320) * 0.7];
    this.lookUntil = performance.now() + 1600;
    this.wake();
  }
  wake() { this.awake = performance.now() + AWAKE; this.kick(); }

  /* The loop ----------------------------------------------------------------- */

  /** Hidden, minimised or behind another window: no loop. The dawn plays also before the window has the keyboard. */
  private get allowed() { return !document.hidden && (this.opening >= 0 || document.hasFocus()); }
  private open() {
    if (this.opening < 0) return;
    this.opening = -1;
    if (this.sky) (this.sky.open = this.sky.line = this.sky.rise = 1), (this.sky.streak = 0);
    this.onOpen();
  }
  private dropSky() { this.sky = null; this.onSky(false); this.kick(); }
  private kick() {
    if (!this.shipC || this.raf) return;
    this.last = 0;
    this.due = true;
    this.raf = requestAnimationFrame(this.allowed ? this.tick : this.settle);
  }
  /** Everything at its goal, one picture. */
  private settle = () => {
    cancelAnimationFrame(this.raf);
    this.raf = this.stood = 0;
    this.slow = false;
    if (!this.shipC) return;
    this.open();
    this.sky?.land();
    this.snap();
    this.pace = this.lv = 0;
    this.light = { ...LIGHTS[this.theme], tint: [...LIGHTS[this.theme].tint] };
    this.draw(0, 0);
  };
  private snap() {
    Object.assign(this.at, this.goal, { vx: 0, vy: 0, vs: 0 });
    this.ship.dir.update(1 / 60);
    this.ship.dir.rig.snap();
  }
  private get flying() {
    const a = this.at, g = this.goal;
    return Math.abs(a.x - g.x) + Math.abs(a.y - g.y) > 0.0006 || Math.abs(a.size - g.size) > 0.3 || Math.abs(a.vx) + Math.abs(a.vy) > 0.002;
  }
  private get turning() {
    const s = this.sky;
    return !!s && (s.turning || Math.abs(s.pitch - s.pitchGoal) + Math.abs(s.yaw - s.yawGoal) + Math.abs(s.high - s.highGoal) > 0.002);
  }
  private tick = (now: number) => {
    this.raf = 0;
    if (!this.allowed) return this.settle();
    const gap = this.last ? now - this.last : 16;
    this.last = now;
    const moves = this.opening >= 0 || this.flying || this.turning, lively = this.awake > now || moves;
    this.slow = !moves && !this.calm && this.lv <= 0.01;
    this.watch(gap);
    // Only a task goes on: every second frame is enough for the ship; the sky keeps its own 30 a second (`slow`).
    this.odd = !this.odd;
    if (!lively && this.busy && this.odd) return void (this.raf = requestAnimationFrame(this.tick));
    const dt = Math.min(0.05, (lively ? gap : gap * 2) / 1000);
    if (this.calm || !this.sky) {
      if (this.opening >= 0) this.open();
      const s = this.sky;
      if (s) (s.pitch = s.pitchGoal), (s.yaw = s.yawGoal), (s.high = s.highGoal);
      this.snap();
      this.draw(dt, 0);
      if (s?.turning) this.raf = requestAnimationFrame(this.tick); // only the light fades over
      return;
    }
    const up = this.awake > now || this.busy || this.opening >= 0;
    this.pace += ((up ? 1 : 0) - this.pace) * (1 - Math.exp(-dt * (up ? 6 : 2.2)));
    this.ship.dir.expressive = up ? "full" : "still";
    this.draw(dt, dt * this.pace);
    if (up || this.pace > 0.02 || this.flying || this.turning || this.lv > 0.01 || !this.ship.dir.rig.settled()) this.raf = requestAnimationFrame(this.tick);
  };
  /** Late frames: fewer pixels and longer steps, and in the end the still picture. Never back up: that would flicker. */
  private watch(gap: number) {
    if (!this.sky || !this.ready || this.calm) return;
    if (!document.hasFocus()) return void (this.stood = this.seen = this.spent = 0); // the dawn behind another program, maybe a game
    if (gap > 250) { // once: the PC stood still. Again and again: no live sky in this start, and in the next ones only after two such starts
      this.seen = this.spent = 0;
      if (++this.stood < 3) return;
      if (this.again) return this.tooSlow();
      this.write(STALL, startId());
      this.q = LEVELS.length;
      this.dropSky();
      return;
    }
    this.stood = 0;
    this.late += (gap - this.late) * 0.08;
    this.spent += gap;
    if (++this.seen < 8 || this.spent < 700 || this.late < 26) return;
    this.seen = this.spent = 0;
    if (this.q < LEVELS.length - 1) this.step(this.q + 1), this.keep(this.q), (this.late = 16);
    else if (this.late > 40) this.tooSlow();
  }
  private tooSlow() { this.q = LEVELS.length; this.keep(this.q); this.dropSky(); }
  /** The graphics card, once the app has said it. */
  known(card: string) { this.card = card; }
  private read(key: string) { try { return localStorage.getItem(key); } catch { return null; } }
  private write(key: string, v: string) { try { localStorage.setItem(key, v); } catch { /* storage blocked: it finds out again */ } }
  private keep(q: number) { this.write(KEPT, JSON.stringify({ q, at: Date.now(), card: this.card })); }
  private step(q: number) { this.q = q; if (this.sky) [this.sky.scale, this.sky.coarse] = LEVELS[q]; }
  private draw(dt: number, drift: number) {
    const { sky, at: a, goal: g } = this, W = this.shipC!.parentElement!.clientWidth, H = this.shipC!.parentElement!.clientHeight;
    if (!W || !H) return;
    this.frames++;
    if (this.opening >= 0 && sky && this.ready) {
      const t = (this.opening += dt);
      sky.line = smooth(t / 0.4);
      sky.rise = smooth((t - 0.25) / 0.4);
      sky.open = 1 - (1 - Math.max(0, Math.min(1, (t - 0.25) / (OPENING - 0.25)))) ** 2.4;
      sky.streak = Math.max(0, 1 - t / 0.9);
      if (t >= OPENING) this.open();
    }
    const fly = this.placed && (this.opening < 0 || this.opening > 0.45);
    if (fly && dt) {
      const k = this.stiff, c = 2 * Math.sqrt(k) * 0.86;
      for (const [p, v] of [["x", "vx"], ["y", "vy"], ["size", "vs"]] as const) (a[v] += ((g[p] - a[p]) * k - a[v] * c) * dt), (a[p] += a[v] * dt);
    }
    this.lv += (this.level - this.lv) * Math.min(1, dt * 14);
    if (sky && this.ready && !sky.gl.isContextLost()) {
      const D = 4.6; // the ship stands this far away: its wind presses the clouds below it
      sky.level = this.lv;
      sky.ship = [((a.x - 0.5) * W) / (H / 2) * sky.fov * D, D];
      sky.wash = Math.min(1, a.size / 200) * (a.y > 0.2 && a.y < 0.62 ? 0.9 : 0);
      const owed = (this.owed = [this.owed[0] + dt, this.owed[1] + drift]);
      this.rest -= dt;
      if (!this.slow || this.due || this.rest < 0.002) (this.owed = [0, 0]), (this.due = false), (this.rest = Math.min(1 / 30, Math.max(0, this.rest + 1 / 30))), sky.frame(owed[0], owed[1]);
      this.onSky(true);
    }
    const to = LIGHTS[this.theme], e = this.calm ? 1 : Math.min(1, dt * 1.9), l = this.light;
    for (const k of ["x", "y", "z", "wrap"] as const) l[k] += (to[k] - l[k]) * e;
    to.tint.forEach((v, i) => (l.tint[i] += (v - l.tint[i]) * e));
    const dir = this.ship.dir, on = performance.now() < this.lookUntil && !this.calm, look = on ? this.look : [0, 0.05], k = 1 - Math.exp(-dt * 7), eye = dir.gaze!;
    this.ship.look(eye[0] + (look[0] - eye[0]) * k, eye[1] + (look[1] - eye[1]) * k);
    dir.setLevel(this.lv);
    if (dt) dir.update(dt);
    // one canvas, big enough for the largest size, moved by a transform
    const s = this.shipC!, dpr = Math.min(2, devicePixelRatio || 1), x = s.getContext("2d");
    if (!x) return;
    if (s.width !== Math.round(BOX * dpr)) s.width = s.height = Math.round(BOX * dpr);
    x.setTransform(dpr, 0, 0, dpr, 0, 0);
    x.clearRect(0, 0, BOX, BOX);
    if (fly) this.ship.draw(x, BOX / 2, BOX / 2, Math.max(3, a.size), { ...l, tint: `rgba(${l.tint.slice(0, 3).map(Math.round)},${l.tint[3].toFixed(3)})` }, dpr);
    s.style.transform = `translate(${a.x * W - BOX / 2}px, ${a.y * H - BOX / 2}px) rotate(${Math.max(-0.42, Math.min(0.42, a.vx * 0.55))}rad)`;
  }
}

/** The window has one. */
export const stage = new Stage();
// Dev only: scripts/rest.mjs and contrast.mjs measure the stage that is on the page, not a second copy of this file.
if (import.meta.env.DEV) (globalThis as { __stage?: Stage }).__stage = stage;
