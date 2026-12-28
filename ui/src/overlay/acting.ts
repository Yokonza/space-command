// Acting: turns a mood into an anticipation, a pose, a hold with small life and a return.
// Rest is the default. Life is slow, smooth noise, never jitter.
import { REST, Rig, type Key, type Live, type Pose } from "./character";
import { STILL } from "./signs";

export const MOODS = ["hidden", "idle", "arriving", "listening", "thinking", "speaking", "searching", "acting", "asking", "happy", "paused", "worried", "curious", "surprised", "sleepy", "proud", "confused", "laughing", "sad", "focused", "leaving"] as const;
/** What it does right now (event `activity`), each with a motion of its own; "thinking" and "searching" are moods too. */
export const WORK = ["typing", "clicking", "scrolling", "reading", "opening", "waiting"] as const;
export type Mood = (typeof MOODS)[number] | (typeof WORK)[number];
export type Expressive = "full" | "gentle" | "still";

type P = Partial<Pose>;
interface Act {
  pre?: P; // anticipation, held for preMs
  preMs?: number;
  pose: P;
  life?: (t: number, a: P, n: (seed: number, hz: number) => number) => void; // adds to the pose while held
  glances?: boolean; // idle glances allowed
  blinks?: boolean; // default true
  hover?: number; // hover amplitude multiplier (default 1)
  ms?: number; // returns to idle by itself after this long
}

// Smooth noise: sum of two sines at unrelated rates, in -1..1.
const noise = (seed: number, hz: number, t: number) => 0.62 * Math.sin(t * hz * 6.283 + seed * 12.9) + 0.38 * Math.sin(t * hz * 6.283 * 1.618 + seed * 4.1);

export const ACTS: Record<Mood, Act> = {
  hidden: { pose: { alpha: 0, scale: 0.88, y: -14 }, blinks: false, hover: 0 },
  idle: { pose: {}, glances: true },
  // Travel 8 DIP from above and scale 0.88 -> 1.03 -> 1 (the springs give the overshoot).
  arriving: { pre: { alpha: 0, scale: 0.88, y: -26, open: 0.1 }, preMs: 1, pose: { flame: 0.5, open: 1 }, life: (t, a) => { a.flame = (a.flame ?? 0) - Math.min(0.5, t * 0.8); }, ms: 900 },
  listening: { pose: { open: 1.06, pitch: 0.08, eye: 1.04, bars: 1 }, life: (_t, a, n) => { a.tilt = 0.02 * n(1, 0.13); }, glances: false },
  thinking: { pre: { gy: 0, gx: 0, open: 1 }, preMs: 260, pose: { gy: -0.85, pitch: -0.28, open: 0.9, eye: 0.96 }, life: (t, a, n) => { a.gx = 0.6 * Math.sin(t * 0.9); a.x = 9 * Math.sin(t * 0.9); a.y = -7 * (1 - Math.cos(t * 1.8)) / 2; a.tilt = 0.08 * Math.sin(t * 0.9 - 0.6); a.gy = -0.85 + 0.12 * n(4, 0.23); }, glances: false },
  speaking: { pose: { curve: 0.12, open: 1 }, life: (_t, a, n) => { const nod = Math.max(0, n(5, 2.3)) * 0.12 + Math.max(0, n(6, 3.7)) * 0.06; a.pitch = nod; a.y = nod * 5; a.sy = 1 - nod * 0.15; a.sx = 1 + nod * 0.08; }, glances: true },
  searching: { pose: { y: -20, round: 0.35, eye: 1.05, flame: 0.25 }, life: (t, a) => { const s = Math.sin(t * 1.6); a.gx = 0.95 * s; a.x = 30 * s; a.yaw = 0.6 * Math.sin(t * 1.6 - 0.5); a.tilt = 0.09 * Math.cos(t * 1.6); a.gy = -0.15 + 0.2 * Math.abs(Math.cos(t * 1.6)); } },
  acting: { pre: { sy: 0.94, sx: 1.04 }, preMs: 140, pose: { open: 0.82, slant: 0.22, pitch: 0.12, flame: 0.35, yaw: 0.12 }, life: (_t, a, n) => { a.flame = 0.35 + 0.08 * n(7, 1.1); } },
  // ---- what it does right now. 200 units are the body's width, so 20 of them are 6 pixels at the usual size. ----
  // Looks down at its work and drums left, right, left, in bursts as a typist does.
  typing: { pose: { open: 0.8, gy: 0.8, pitch: 0.3, slant: 0.12, flame: 0.12 }, life: (t, a) => { const e = Math.min(1, Math.max(0.3, 0.75 + 0.6 * Math.sin(t * 1.9))), b = Math.sin(t * 10); a.tilt = 0.13 * e * b; a.y = -18 + 7 * e * Math.abs(b); a.wing = 0.35 * e * b; a.gx = 0.35 * Math.sin(t * 1.9); }, glances: false, hover: 0.3 },
  // Hovers ready with wide eyes; every click is a peck (`tap`).
  clicking: { pre: { sy: 0.93, sx: 1.05 }, preMs: 80, pose: { open: 1.05, eye: 1.1, round: 0.4, pitch: 0.16, y: -20, wing: 0.45, flame: 0.4 }, glances: false, hover: 0.6 },
  // Glides up and down as the page does, eyes ahead of it.
  scrolling: { pose: { flame: 0.25, open: 0.95 }, life: (t, a) => { const s = Math.sin(t * 2.6), c = Math.cos(t * 2.6); a.y = 28 * s; a.gy = 0.9 * c; a.pitch = 0.4 * c; a.sy = 1 + 0.07 * c * c; a.sx = 1 - 0.035 * c * c; a.flame = 0.25 + 0.45 * Math.max(0, -c); }, glances: false, hover: 0 },
  // Eyes run along a line, jump back and take the next one down.
  reading: { pose: { open: 0.88, pitch: 0.3, gy: 0.3, gx: -0.95, y: -20 }, life: (t, a) => { const u = t / 1.15, p = Math.min(1, (u % 1) / 0.84); a.gx = -0.95 + 1.9 * p; a.gy = 0.2 + 0.35 * (Math.floor(u) % 3); a.yaw = 0.6 * a.gx; a.tilt = 0.05 * a.gx; }, glances: false, hover: 0.4 },
  // Crouches, shoots up on its flame, floats back down.
  opening: { pose: { eye: 1.1, open: 1.05, round: 0.3 }, life: (t, a) => { const u = (t % 1.5) / 1.5, up = u < 0.2 ? 0 : Math.sin(Math.PI * Math.pow((u - 0.2) / 0.8, 0.6)), c = u < 0.2 ? Math.sin((Math.PI * u) / 0.2) : 0; a.y = 8 * c - 14 - 30 * up; a.sy = 1 - 0.16 * c + 0.1 * up; a.sx = 1 + 0.1 * c - 0.05 * up; a.flame = up; a.wing = 0.9 * up - 0.3 * c; a.gy = -0.7 * up; }, glances: false, hover: 0 },
  // Slow breaths and half-closed eyes over an hourglass.
  waiting: { pose: { open: 0.42, gy: 0.3, y: -16, wing: -0.3 }, life: (t, a) => { const s = Math.sin(t * 1.4); a.sy = 1 + 0.05 * s; a.sx = 1 - 0.03 * s; a.y = -16 - 3 * s; a.tilt = 0.06 * Math.sin(t * 0.7); }, glances: false, hover: 0.5 },
  // Raise one eye once, then stay still.
  asking: { pre: { sy: 0.97 }, preMs: 120, pose: { asym: 0.85, tilt: 0.1, open: 1.05, round: 0.2, gy: -0.15 }, glances: false, hover: 0.5 },
  happy: { pre: { sy: 0.86, sx: 1.1, y: 4 }, preMs: 150, pose: { curve: 1, y: -6, sy: 1.04, sx: 0.98, wing: 0.55, glow: 1.25 }, life: (t, a) => { const b = Math.abs(Math.sin(t * 4.2)) * Math.exp(-t * 1.3); a.y = -6 - 6 * b; a.wing = 0.55 + 0.4 * b; }, ms: 2200 },
  // Level short eyes, at once.
  paused: { pose: { open: 0.42, slant: 0, glow: 0.45, y: 3, flame: 0, wing: -0.15 }, glances: false, hover: 0.35, blinks: false },
  worried: { pre: { sy: 0.95 }, preMs: 120, pose: { slant: -0.85, eye: 0.88, open: 0.95, sx: 0.95, sy: 0.97, gy: 0.35, gx: -0.3, wing: -0.35, y: 2 }, life: (t, a, n) => { a.x = 0.6 * Math.sin(t * 19) * (0.6 + 0.4 * n(8, 0.4)); a.gx = -0.3 + 0.4 * Math.sign(Math.sin(t * 0.9)); }, glances: false },
  curious: { pre: { sy: 0.95, sx: 1.03 }, preMs: 130, pose: { tilt: 0.2, eye: 1.14, round: 0.5, asym: -0.9, pitch: -0.08, yaw: -0.25, open: 1.18 }, life: (_t, a, n) => { a.tilt = 0.2 + 0.05 * n(9, 0.25); a.gx = 0.25 * n(10, 0.35); } },
  surprised: { pre: { sy: 0.84, sx: 1.12, open: 0.6 }, preMs: 110, pose: { sy: 1.1, sx: 0.94, y: -10, eye: 1.32, round: 1, open: 1.12, wing: 0.9, glow: 1.4 }, life: (t, a) => { const s = Math.min(1, t / 0.6); a.sy = 1.1 - 0.08 * s; a.sx = 0.94 + 0.05 * s; a.y = -10 + 6 * s; }, ms: 2400, glances: false },
  sleepy: { pose: { open: 0.28, glow: 0.55, y: 4, wing: -0.2, sy: 0.98, flame: 0 }, life: (t, a) => { const nod = (Math.sin(t * 0.7) + 1) / 2; a.open = 0.12 + 0.28 * nod; a.tilt = 0.09 * Math.sin(t * 0.35); a.pitch = 0.3 * (1 - nod); a.y = 4 + 3 * (1 - nod); }, hover: 0.5, blinks: false },
  proud: { pre: { sy: 0.92, sx: 1.05 }, preMs: 160, pose: { sy: 1.06, sx: 1.03, pitch: -0.35, curve: 0.8, open: 0.85, slant: 0.2, eye: 0.92, wing: 0.45, y: -4, glow: 1.15 }, life: (_t, a, n) => { a.tilt = 0.03 * n(11, 0.2); } , ms: 2600 },
  confused: { pose: { asym: 0.6, open: 0.95, slant: 0.1 }, life: (t, a) => { const s = Math.sin(t * 1.25); a.tilt = 0.14 * s; a.asym = 0.6 * Math.sign(s) * Math.min(1, Math.abs(s) * 3); a.gx = 0.35 * Math.sin(t * 0.8); a.gy = -0.3; a.yaw = 0.1 * s; }, glances: false },
  laughing: { pre: { sy: 0.88, sx: 1.08 }, preMs: 120, pose: { curve: 1, open: 0.95, pitch: -0.2, wing: 0.4, glow: 1.3 }, life: (t, a) => { const b = Math.sin(t * 13) * Math.max(0.25, Math.exp(-t * 0.5)); a.sy = 1 + 0.06 * b; a.sx = 1 - 0.035 * b; a.y = -3 - 3 * Math.abs(b); a.tilt = 0.06 * Math.sin(t * 2.1); a.wing = 0.4 + 0.3 * b; }, ms: 2600, blinks: false },
  sad: { pose: { slant: -0.7, open: 0.72, gy: 0.75, pitch: 0.4, y: 6, wing: -0.75, glow: 0.6, sy: 0.96, eye: 0.94 }, life: (_t, a, n) => { a.tilt = -0.04 + 0.02 * n(12, 0.12); }, hover: 0.4, glances: false },
  focused: { pre: { sy: 0.96 }, preMs: 120, pose: { open: 0.62, slant: 0.55, pitch: 0.14, eye: 0.96, flame: 0.2 }, glances: false, hover: 0.25 },
  leaving: { pre: { sy: 0.86, sx: 1.08, y: 3 }, preMs: 140, pose: { y: -40, alpha: 0, sy: 1.08, sx: 0.95, flame: 1, open: 0.8 }, blinks: false, hover: 0 },
};

// Moods that can last for minutes or hours: they hold still after a while, so they cost no frames.
const LONG = new Set<Mood>(["idle", "listening", "paused", "asking"]);
const LOOKS = new Set<Mood>(["idle", "acting", "focused", "clicking", "opening"]);

export class Director {
  rig = new Rig();
  live: Live = { blink: 0, bars: [0, 0, 0, 0, 0, 0], t: 0, signs: {} };
  mood: Mood = "hidden";
  expressive: Expressive = "full";
  reduced = false; // reduced motion
  gaze: [number, number] | null = null; // look toward a target, -1..1
  follow = false; // gaze applies in every mood (the app's live character follows the pointer)
  extra: P | null = null; // scripted pose on top of the mood (arrival)
  restAfter = 6; // seconds of a long mood until it holds still
  private look: [number, number] | null = null; // the gaze, smoothed
  private since = 0; // seconds since the pose began
  private lively = 0; // when it last had a reason to move
  private floor = 0.3; // how loud the room is by itself
  private preUntil = 0;
  private until = 0;
  private nextBlink = 2;
  private blinkAt = -1;
  private double = false;
  private nextGlance = 4;
  private glance: [number, number, number] = [0, 0, 0]; // gx, gy, ends at
  private level = 0; // smoothed loudness
  private levelAt = 0;
  private rawLevel = 0;
  private bars = [0, 0, 0, 0, 0, 0];
  private barVel = [0, 0, 0, 0, 0, 0];
  private clock = 0;

  constructor() {
    this.rig.snap();
    Object.assign(this.rig.v, ACTS.hidden.pose);
    Object.assign(this.rig.target, this.rig.v);
  }

  set(mood: Mood, untilMs?: number) {
    const a = ACTS[mood] ?? ACTS.idle;
    if (mood === this.mood && mood !== "arriving") {
      if (untilMs) this.until = this.clock + untilMs / 1000;
      return;
    }
    if (mood === "arriving" && this.rig.v.alpha > 0.5) mood = "idle"; // a quick second call changes the existing character
    this.mood = mood;
    this.since = 0;
    this.lively = this.clock;
    this.rawLevel = 0; // level streams stop between moods; never leave the lines standing
    const pre = this.reduced || this.expressive === "still" ? 0 : (a.preMs ?? 0) / 1000;
    this.preUntil = this.clock + pre;
    const ms = untilMs ?? a.ms;
    this.until = ms ? this.clock + ms / 1000 : 0;
    if (mood === "arriving" && a.pre) {
      Object.assign(this.rig.v, a.pre);
      if (this.reduced) Object.assign(this.rig.v, { y: 0, scale: 1 }); // reduced motion: fade only
    }
  }

  blink() {
    this.nextBlink = this.clock;
  }

  /** One click of its own: a quick peck downward. */
  tap() {
    if (this.reduced || this.expressive === "still") return;
    if (this.live.signs?.clicking) this.live.signs.clicking.tap = 0;
    this.rig.vel.y += 420;
    this.rig.vel.sy -= 5;
    this.rig.vel.sx += 3;
  }

  /** True when it is a voice. The microphone sends 30 a second for as long as it listens; the room's own noise moves nothing. */
  setLevel(x: number) {
    this.floor = Math.min(x, this.floor + 0.0007);
    const heard = x > this.floor + 0.1;
    if (heard) this.lively = this.clock;
    this.levelAt = this.clock;
    this.rawLevel = heard ? Math.min(1, x) : 0;
    return heard;
  }

  // By its mood too: right after `set` no frame has moved it yet, and it must already take clicks.
  get visible() {
    return this.rig.v.alpha > 0.002 || (this.mood !== "hidden" && this.mood !== "leaving");
  }

  // Whether another frame is needed: springs moving, or life that should keep breathing.
  get busy() {
    if (!this.visible) return !this.rig.settled();
    if (this.reduced || this.expressive === "still" || this.resting) return !this.rig.settled() || this.live.blink > 0 || this.blinkAt >= 0 || this.level > 0.003 || this.looking || this.turning;
    return true;
  }

  // After a while of a long mood it holds still and only blinks, so an idle screen costs no frames.
  get resting() {
    return LONG.has(this.mood) && !this.follow && this.clock - this.lively > this.restAfter;
  }

  // The eyes are still on their way to what they look at.
  private get looking() {
    return !!this.gaze && !!this.look && Math.hypot(this.gaze[0] - this.look[0], this.gaze[1] - this.look[1]) > 0.004;
  }

  // A sign still comes or goes.
  private get turning() {
    return Object.entries(this.live.signs!).some(([m, s]) => m !== this.mood || s.k < 1);
  }

  // Seconds until the next scheduled event when idle-still (for a timer instead of frames). Infinity: nothing is due.
  get nextEvent() {
    const blink = ACTS[this.mood].blinks === false ? Infinity : this.nextBlink;
    return Math.max(0.05, Math.min(blink, this.until || Infinity) - this.clock);
  }

  // `dt` is the real time since the last frame, also after a sleep: blinks and moods end by the clock, the springs
  // take small steps.
  update(dt: number) {
    this.clock += dt;
    const slept = dt;
    dt = Math.min(dt, 1 / 20);
    this.live.t = this.clock;
    if (this.until && this.clock > this.until) {
      this.until = 0;
      this.set(this.mood === "leaving" ? "hidden" : "idle");
    }
    const a = ACTS[this.mood];
    const amp = this.reduced || this.expressive === "still" ? 0 : this.expressive === "gentle" ? 0.5 : 1;
    const inPre = this.clock < this.preUntil && a.pre;
    if (!inPre) this.since += slept;

    // Base pose: rest, then the mood's pose scaled by expressiveness (eyes always fully).
    const t: Pose = { ...REST };
    const src: P = inPre ? { ...a.pose, ...a.pre } : { ...a.pose };
    if (!inPre && a.life && amp > 0 && !this.resting) a.life(this.since, src, (s, hz) => noise(s, hz, this.since));
    for (const k of Object.keys(src) as Key[]) {
      const v = src[k]!;
      t[k] = EYES.has(k) || k === "alpha" || k === "bars" || k === "flame" ? v : REST[k] + (v - REST[k]) * (amp || (BODY_STILL.has(k) ? 0 : 1));
    }

    // Idle life: hover, tiny drift.
    const hov = this.resting ? 0 : (a.hover ?? 1) * amp;
    t.y += hov * (1.6 * Math.sin(this.clock * 1.45) + 0.5 * Math.sin(this.clock * 0.61));
    t.tilt += hov * 0.012 * Math.sin(this.clock * 0.83 + 1);

    // Glances at uneven times.
    if (a.glances && amp > 0 && !this.resting) {
      if (this.clock > this.nextGlance) {
        const r = Math.random();
        this.glance = r < 0.5 ? [(Math.random() * 2 - 1) * 0.7, (Math.random() * 2 - 1) * 0.35, this.clock + 0.5 + Math.random() * 1.1] : [0, 0, this.clock];
        this.nextGlance = this.clock + 3 + Math.random() * 7;
      }
      if (this.clock < this.glance[2]) {
        t.gx += this.glance[0];
        t.gy += this.glance[1];
        t.yaw += this.glance[0] * 0.12;
      }
    }
    if (this.extra) Object.assign(t, this.extra);
    // Eased, so eyes that follow a mouse told of 10 to 30 times a second do not step.
    const e = this.follow ? 1 : 1 - Math.exp(-dt / 0.09);
    this.look = this.gaze && [0, 1].map((i) => { const from = this.look?.[i] ?? 0; return from + (this.gaze![i] - from) * e; }) as [number, number] | null;
    if (this.look && (this.follow || LOOKS.has(this.mood))) {
      t.gx = this.look[0];
      t.gy = this.look[1];
      t.yaw += this.look[0] * (this.follow ? 0.5 : 0.15) * amp;
      if (this.follow) t.pitch += this.look[1] * 0.35 * amp; // the in-app character turns its whole head
    }

    // Listening: eye height up to +12 %, body up to +3 % with 45 ms attack, 160 ms release.
    const k = this.rawLevel > this.level ? 1 - Math.exp(-dt / 0.045) : 1 - Math.exp(-dt / 0.16);
    this.level += (this.rawLevel - this.level) * k;
    if (this.mood === "listening") {
      t.open += 0.12 * this.level;
      t.scale *= 1 + 0.03 * this.level * (amp ? 1 : 0);
    }
    // Voice lines: the microphone while listening, the spoken reply while speaking (only while sound comes).
    if (this.clock - this.levelAt > 0.25) this.rawLevel = 0; // the stream (30 a second) stopped
    const voice = this.mood === "listening" || (this.mood === "speaking" && this.rawLevel > 0);
    if (this.mood === "speaking") t.bars = voice ? 1 : 0;
    this.stepBars(dt, voice ? this.level : 0);

    // Blink at uneven times, sometimes twice.
    if (a.blinks !== false) {
      if (this.blinkAt < 0 && this.clock > this.nextBlink) {
        this.blinkAt = this.clock;
        this.double = Math.random() < 0.18;
      }
    }
    if (this.blinkAt >= 0) {
      const e = this.clock - this.blinkAt;
      const one = (x: number) => (x < 0.07 ? x / 0.07 : x < 0.16 ? 1 - (x - 0.07) / 0.09 : 0);
      this.live.blink = Math.max(one(e), this.double ? one(e - 0.2) : 0);
      if (e > (this.double ? 0.38 : 0.18)) {
        this.blinkAt = -1;
        this.live.blink = 0;
        this.nextBlink = this.clock + 1.8 + Math.random() * 4.5 + (Math.random() < 0.2 ? 3 : 0);
      }
    }

    // The new sign grows as the old one shrinks; one that comes back goes on from where it was.
    const signs = this.live.signs!;
    if (this.mood in STILL && !this.follow) signs[this.mood] ??= { k: 0, t: 0, tap: 9 };
    for (const m of Object.keys(signs) as Mood[]) {
      const s = signs[m]!, on = m === this.mood;
      s.k = Math.max(0, Math.min(1, s.k + (on ? dt / 0.22 : -dt / 0.16)));
      s.tap += dt;
      s.t = amp ? (on ? this.since : s.t + dt) : STILL[m]!;
      if (!on && s.k === 0) delete signs[m];
    }

    this.rig.calm = this.reduced;
    Object.assign(this.rig.target, t);
    this.rig.step(dt);
  }

  private stepBars(dt: number, lvl: number) {
    for (let i = 0; i < 6; i++) {
      const j = i % 3;
      const shape = [1, 0.74, 0.48][j];
      const wob = 0.55 + 0.45 * (0.5 + 0.5 * noise(i * 1.7, 2.1 + i * 0.37, this.clock));
      const target = lvl > 0.02 ? Math.min(1, lvl * 1.35 * shape * wob) : 0;
      const w = 34, z = 0.62;
      const x = this.bars[i];
      this.barVel[i] += (-w * w * (x - target) - 2 * z * w * this.barVel[i]) * dt;
      this.bars[i] = x + this.barVel[i] * dt;
      this.live.bars[i] = Math.max(0, this.bars[i]);
    }
  }
}

const EYES = new Set<Key>(["open", "curve", "slant", "asym", "gx", "gy", "glow", "round", "eye"]);
const BODY_STILL = new Set<Key>(["y", "x", "tilt", "yaw", "pitch", "sx", "sy", "wing", "scale"]);
