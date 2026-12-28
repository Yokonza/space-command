// The character: a mint flying-saucer ghost. The body is ray-marched in 3D (body3d.ts);
// this 2D drawing is the fallback when WebGL2 is missing, and draws the voice lines and tray icons.
// Model units: the body is 200 wide, centred on (0,0); dome top at y=-55, belly at y=52.
// Every pose value is a damped spring, so any change blends from where it is.

import { drawBody3d } from "./body3d";
import { drawSigns, type Signs } from "./signs";

export const REST = {
  x: 0, y: 0, // offset in units
  scale: 1, sx: 1, sy: 1, // overall size, squash (sx>1, sy<1) and stretch
  tilt: 0, // radians, + leans right
  yaw: 0, // -1..1, + turns to the viewer's right (visor slides and squashes)
  pitch: 0, // -1..1, + looks down
  wing: 0, // -1..1, + wing tips flex up
  flame: 0, // 0..1 thruster
  eye: 1, // eye size
  open: 1, // 0 closed .. 1 open .. 1.2 wide
  round: 0, // 0 tall ovals .. 1 circles
  curve: 0, // 0 .. 1 happy arcs
  slant: 0, // + angry-focused (inner corners down), - worried (inner corners up)
  asym: 0, // + right eye bigger and higher, - left
  gx: 0, gy: 0, // gaze -1..1
  glow: 1, // eye glow
  alpha: 1,
  bars: 0, // voice lines 0..1 (shown when > 0)
};
export type Pose = typeof REST;
export type Key = keyof Pose;
export const KEYS = Object.keys(REST) as Key[];

// Spring speed (angular frequency, rad/s) and damping ratio per value.
const TUNE: Partial<Record<Key, [number, number]>> = {
  x: [11, 0.72], y: [12, 0.62], scale: [16, 0.55], sx: [22, 0.42], sy: [22, 0.42],
  tilt: [10, 0.6], yaw: [10, 0.75], pitch: [11, 0.7], wing: [14, 0.45], flame: [9, 0.9],
  eye: [20, 0.55], open: [30, 0.8], round: [16, 0.8], curve: [18, 0.75], slant: [16, 0.8],
  asym: [14, 0.7], gx: [24, 0.85], gy: [24, 0.85], glow: [6, 1], alpha: [12, 1], bars: [14, 0.7],
};

// How far each value moves what is seen, in model units (its colour counts as if it moved).
const SHIFT: Pose = {
  x: 1, y: 1, scale: 100, sx: 100, sy: 60, tilt: 100, yaw: 40, pitch: 40, wing: 15, flame: 40, eye: 14, open: 28, round: 5,
  curve: 20, slant: 10, asym: 4, gx: 7, gy: 5, glow: 20, alpha: 80, bars: 48,
};
/** At most this many model units lie between the two poses. */
export const apart = (a: Pose, b: Pose) => KEYS.reduce((n, k) => n + Math.abs(a[k] - b[k]) * SHIFT[k], 0);

export class Rig {
  v = { ...REST };
  vel = Object.fromEntries(KEYS.map((k) => [k, 0])) as Pose;
  target = { ...REST };
  speed = 1; // multiplies spring frequency (reduced motion sets damping to 1 elsewhere)
  calm = false; // critically damped: no overshoot

  step(dt: number) {
    const n = Math.max(1, Math.ceil(dt / (1 / 240)));
    const h = dt / n;
    for (const k of KEYS) {
      const [w0, z0] = TUNE[k] ?? [14, 0.8];
      const w = w0 * this.speed;
      const z = this.calm ? Math.max(1, z0) : z0;
      let x = this.v[k], v = this.vel[k];
      const t = this.target[k];
      for (let i = 0; i < n; i++) {
        v += (-w * w * (x - t) - 2 * z * w * v) * h;
        x += v * h;
      }
      this.v[k] = x;
      this.vel[k] = v;
    }
  }

  settled() {
    return KEYS.every((k) => Math.abs(this.v[k] - this.target[k]) < 1e-3 && Math.abs(this.vel[k]) < 1e-3);
  }

  snap() {
    Object.assign(this.v, this.target);
    for (const k of KEYS) this.vel[k] = 0;
  }
}

// Extra live inputs that are not springs.
export interface Live {
  blink: number; // 0..1 lid closure from the blink curve
  bars: number[]; // voice bar heights 0..1 (six: three each side)
  t: number; // seconds, for the flame flicker
  signs?: Signs; // what it holds for its work
}

const MINT_TOP = "#d9fbef", MINT = "#b4ecda", MINT_DEEP = "#86cdb8", MINT_SHADE = "#5fae99";
const clamp = (x: number, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const mix = (a: number, b: number, t: number) => a + (b - a) * t;

type Seg = [number, number, number, number, number, number]; // c1x c1y c2x c2y x y

// Bank in flight (+ when the right wing is high) and the x of the belly and thruster port.
function flight(p: Pose) {
  const sw = p.flame * clamp(-3 * p.tilt, -1, 1);
  return { sw, fx: 21 * p.yaw - 60 * sw };
}

// Right half of the outline, from the dome top down to the belly, for side s (+1 right, -1 left).
// Traced from the owner's art (scripts/iou.mjs): one soft S from the dome into a thick, round,
// slightly upturned wing tip. Turning shortens the near wing and slides the dome and belly with it.
function half(p: Pose, s: number): { start: [number, number]; segs: Seg[] } {
  const near = clamp(s * p.yaw, -1, 1); // + the visor turns toward this side
  // flying (art 00): banked toward the low wing, which stretches and droops; the high wing curls up
  const { sw, fx } = flight(p), hi = Math.max(0, s * sw), lo = Math.max(0, -s * sw);
  const L = (1 - 0.17 * Math.max(0, near) - 0.04 * Math.max(0, -near)) * (1 + 0.26 * lo - 0.32 * hi); // wing length
  const d = 2 * p.yaw - 50 * sw; // dome peak
  const f = -p.wing * 9 * (1 + 0.15 * s * Math.sin(p.tilt)) - 25 * hi + 23 * lo; // wing tip flex, - is up
  const g = -24 * Math.abs(sw); // whole wing lift in flight
  const X = (x: number, k = 1) => s * x * (1 + (L - 1) * k);
  return {
    start: [d, -58],
    segs: [
      [d + X(18, 0.2), -58, d + X(34, 0.3), -47, d * 0.6 + X(45, 0.5), -31],
      [d * 0.5 + X(51.6, 0.6), -21.4, d * 0.2 + X(62, 0.8), -4 + f * 0.1 + g * 0.3, X(72, 0.9), -3 + f * 0.25 + g * 0.5],
      [X(80), -1.5 + f * 0.45 + g * 0.7, X(90), -4.5 + f * 0.8 + g * 0.9, X(98), -3 + f + g],
      [X(105), -2 + f + g, X(106), 14 + f + g, X(97), 20 + f * 0.9 + g],
      [X(91), 24 + f * 0.6 + g * 0.9, X(65, 0.6), 34 + f * 0.1 + g * 0.4, fx * 0.3 + X(50, 0.4), 38],
      [fx * 0.4 + X(36, 0.3), 42.5, fx + X(18), 52, fx, 52],
    ],
  };
}

function bodyPath(p: Pose) {
  const r = half(p, 1), l = half(p, -1);
  const path = new Path2D();
  path.moveTo(...r.start);
  for (const s of r.segs) path.bezierCurveTo(...s);
  // left side back up: reverse the segments
  const pts: [number, number][] = [l.start, ...l.segs.map((s) => [s[4], s[5]] as [number, number])];
  for (let i = l.segs.length - 1; i >= 0; i--) {
    const s = l.segs[i];
    path.bezierCurveTo(s[2], s[3], s[0], s[1], pts[i][0], pts[i][1]);
  }
  path.closePath();
  return path;
}

function visorPath(cx: number, cy: number, w: number, h: number, skew: number) {
  // A wide lens: arched top, flatter bottom. skew > 0 makes the right side the far (narrow) side.
  const a = 56 * w * (1 + 0.25 * skew), b = 56 * w * (1 - 0.25 * skew);
  const top = -31 * h, bot = 17 * h;
  const p = new Path2D();
  p.moveTo(cx - a, cy + 3);
  p.bezierCurveTo(cx - a, cy + top * 0.62, cx - a * 0.62, cy + top, cx, cy + top);
  p.bezierCurveTo(cx + b * 0.62, cy + top, cx + b, cy + top * 0.62, cx + b, cy + 3);
  p.bezierCurveTo(cx + b, cy + bot * 0.95, cx + b * 0.75, cy + bot, cx, cy + bot);
  p.bezierCurveTo(cx - a * 0.75, cy + bot, cx - a, cy + bot * 0.95, cx - a, cy + 3);
  p.closePath();
  return p;
}

export interface DrawOpts {
  bars?: string; // voice bar colour
  mono?: "light" | "dark"; // flat tray icon
  flat?: boolean; // force the 2D drawing (used when WebGL2 is missing anyway)
}

// Draws the character centred at (cx, cy) with the body `width` CSS pixels wide.
export function draw(ctx: CanvasRenderingContext2D, p: Pose, live: Live, cx: number, cy: number, width: number, o: DrawOpts = {}) {
  if (p.alpha <= 0.002) return;
  const k = (width / 200) * p.scale;
  ctx.save();
  ctx.globalAlpha = clamp(p.alpha);
  ctx.translate(cx + p.x * k, cy + p.y * k);
  ctx.scale(k, k);

  if (live.signs) drawSigns(ctx, live.signs, p.y);
  if (p.bars > 0.01 && o.bars) drawBars(ctx, p, live, o.bars);
  if (!o.mono && !o.flat && drawBody3d(ctx, p, live, k)) return ctx.restore();

  // squash and stretch around the belly so it looks planted, then tilt
  ctx.translate(0, 40);
  ctx.rotate(p.tilt);
  ctx.scale(p.sx, p.sy);
  ctx.translate(0, -40);

  const { fx } = flight(p);
  const body = bodyPath(p);

  if (o.mono) {
    drawMono(ctx, p, body, fx, o.mono);
    ctx.restore();
    return;
  }

  if (p.flame > 0.01) drawFlame(ctx, p, live, fx, k);

  // soft contact shadow so it reads on white
  ctx.save();
  ctx.shadowColor = "rgba(10,20,40,0.28)";
  ctx.shadowBlur = 10 * k;
  ctx.shadowOffsetY = 3 * k;
  ctx.fillStyle = MINT;
  ctx.fill(body);
  ctx.restore();

  // one continuous matte body: lit from the upper left, darker underneath, soft rim, no seams
  ctx.save();
  ctx.clip(body);
  let g = ctx.createLinearGradient(0, -58, 0, 54);
  g.addColorStop(0, MINT_TOP);
  g.addColorStop(0.45, MINT);
  g.addColorStop(0.8, MINT_DEEP);
  g.addColorStop(1, MINT_SHADE);
  ctx.fillStyle = g;
  ctx.fillRect(-115, -62, 230, 124);
  g = ctx.createRadialGradient(-38 - 8 * p.yaw, -46, 2, -30, -30, 150);
  g.addColorStop(0, "rgba(255,255,255,0.62)");
  g.addColorStop(0.4, "rgba(255,255,255,0.12)");
  g.addColorStop(1, "rgba(20,80,70,0.2)");
  ctx.fillStyle = g;
  ctx.fillRect(-115, -62, 230, 124);
  // underside: the lower half of the wings and belly turn away from the light
  g = ctx.createLinearGradient(0, 2, 0, 40);
  g.addColorStop(0, "rgba(25,90,78,0)");
  g.addColorStop(1, "rgba(25,90,78,0.3)");
  ctx.fillStyle = g;
  ctx.fillRect(-115, 2, 230, 60);
  g = ctx.createRadialGradient(fx, 62, 4, fx, 54, 95);
  g.addColorStop(0, "rgba(30,96,84,0.42)");
  g.addColorStop(1, "rgba(30,96,84,0)");
  ctx.fillStyle = g;
  ctx.fillRect(-115, -10, 230, 72);
  // warm light from the thruster on the underside
  if (p.flame > 0.01) {
    ctx.save();
    ctx.globalCompositeOperation = "lighter";
    ctx.translate(fx, 46);
    ctx.scale(1, 0.3);
    g = ctx.createRadialGradient(0, 0, 0, 0, 0, 115);
    g.addColorStop(0, `rgba(255,150,80,${0.6 * clamp(p.flame)})`);
    g.addColorStop(0.65, `rgba(255,140,75,${0.38 * clamp(p.flame)})`);
    g.addColorStop(1, "rgba(255,120,60,0)");
    ctx.fillStyle = g;
    ctx.fillRect(-115, -110, 230, 220);
    ctx.restore();
  }
  // the round top of each wing catches the light: a broad soft oval, no edge
  for (const s of [-1, 1]) {
    const L = 1 - 0.17 * Math.max(0, s * p.yaw);
    ctx.save();
    ctx.translate(s * 78 * L, 5 - p.wing * 5 - 12 * Math.abs(flight(p).sw));
    ctx.rotate(s * 0.12);
    ctx.scale(1, 0.3);
    g = ctx.createRadialGradient(0, 0, 0, 0, 0, 26);
    g.addColorStop(0, `rgba(255,255,255,${s < 0 ? 0.34 : 0.22})`);
    g.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = g;
    ctx.fillRect(-26, -26, 52, 52);
    ctx.restore();
  }
  // soft rim light: wide faint strokes, stronger along the lower edge
  g = ctx.createLinearGradient(0, -20, 0, 54);
  g.addColorStop(0, "rgba(235,255,248,0)");
  g.addColorStop(1, "rgba(220,255,245,0.14)");
  ctx.strokeStyle = g;
  ctx.lineWidth = 8;
  ctx.stroke(body);
  ctx.restore();
  ctx.lineWidth = 0.7;
  ctx.strokeStyle = "rgba(40,100,90,0.22)";
  ctx.stroke(body);

  // dome sheen: one soft oval, upper left
  ctx.save();
  const sw = flight(p).sw;
  ctx.translate(-26 + 6 * p.yaw - 40 * sw, -45 - 2 * p.pitch);
  ctx.rotate(-0.42);
  ctx.scale(1, 0.4);
  g = ctx.createRadialGradient(0, 0, 0, 0, 0, 15);
  g.addColorStop(0, "rgba(255,255,255,0.8)");
  g.addColorStop(0.5, "rgba(255,255,255,0.35)");
  g.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = g;
  ctx.fillRect(-15, -15, 30, 30);
  ctx.restore();

  drawPort(ctx, p, fx);

  // visor: slides with the turn and wraps round the dome (the far side narrows), kept inside the body
  const turn = 17 * p.yaw - 20 * sw;
  const w = 1 - 0.22 * Math.abs(p.yaw);
  const vy = 6 * p.pitch;
  const visor = visorPath(turn, vy, w, 1 - 0.08 * Math.abs(p.pitch), p.yaw);
  ctx.save();
  ctx.clip(body);
  // in flight the lens leans with the bank
  ctx.translate(turn, vy);
  ctx.rotate(-0.4 * sw);
  ctx.translate(-turn, -vy);
  g = ctx.createRadialGradient(turn, vy - 8, 10, turn, vy, 70);
  g.addColorStop(0, "rgba(40,110,96,0.32)");
  g.addColorStop(1, "rgba(40,110,96,0)");
  ctx.fillStyle = g;
  ctx.fill(visorPath(turn, vy + 1.2, w * 1.05, 1.08, p.yaw)); // shallow recess
  g = ctx.createRadialGradient(turn - 10, vy - 12, 4, turn, vy, 64);
  g.addColorStop(0, "#14151b");
  g.addColorStop(0.6, "#08090c");
  g.addColorStop(1, "#020203");
  ctx.fillStyle = g;
  ctx.fill(visor);
  ctx.clip(visor);
  drawEyes(ctx, p, live, turn, vy, w);
  // tiny soft highlight on the glass, upper left
  const rx = turn - 56 * w * (1 + 0.25 * p.yaw);
  ctx.strokeStyle = "rgba(255,255,255,0.3)";
  ctx.lineWidth = 2.2;
  ctx.lineCap = "round";
  ctx.beginPath();
  ctx.moveTo(rx + 9, vy - 8);
  ctx.quadraticCurveTo(rx + 12, vy - 24, rx + 30 * w, vy - 28);
  ctx.stroke();
  g = ctx.createRadialGradient(rx + 15, vy - 20, 0, rx + 15, vy - 20, 4.5);
  g.addColorStop(0, "rgba(255,255,255,0.85)");
  g.addColorStop(1, "rgba(255,255,255,0)");
  ctx.fillStyle = g;
  ctx.fillRect(rx + 10, vy - 25, 10, 10);
  ctx.restore();

  ctx.restore();
}

function drawEyes(ctx: CanvasRenderingContext2D, p: Pose, live: Live, vx: number, vy: number, w: number) {
  const open = clamp(p.open * (1 - live.blink), 0, 1.3);
  for (const s of [-1, 1]) {
    const far = s * p.yaw; // + this eye is on the far side
    const sizeA = 1 + 0.14 * p.asym * s;
    // eyes slide further than the lens and crowd toward the far edge; the far one becomes a sliver
    const ex = vx + 19 * p.yaw + s * 18.6 * w * (1 - 0.15 * Math.abs(p.yaw)) + p.gx * 7 * w;
    const ey = vy - 3 + p.gy * 5 - 2.2 * p.asym * s;
    const base = p.eye * sizeA;
    let rx = 9.3 * base * (1 - 0.5 * Math.max(0, far)) * w;
    let ry = 14 * base * (1 - 0.06 * Math.max(0, far));
    const r = (rx + ry) / 2;
    rx = mix(rx, r * 1.02, p.round);
    ry = mix(ry, r * 1.02, p.round);
    const glow = clamp(p.glow, 0, 2);

    // a small, clean glow (no brown haze on the black glass)
    if (glow > 0.01) {
      const g = ctx.createRadialGradient(ex, ey, ry * 0.6, ex, ey, ry * 1.3);
      g.addColorStop(0, `rgba(255,236,150,${0.28 * glow * Math.min(1, open + 0.2) * (1 - 0.75 * clamp(p.curve))})`);
      g.addColorStop(1, "rgba(255,236,150,0)");
      ctx.fillStyle = g;
      ctx.fillRect(ex - ry * 1.4, ey - ry * 1.4, ry * 2.8, ry * 2.8);
    }

    ctx.save();
    // lids: the upper lid is a slanted line, the lower lid follows the openness
    const lidY = ey - ry + (1 - Math.min(open, 1)) * ry * 1.85;
    const sl = p.slant * s * 0.6; // + inner corner (toward centre) down
    const lid = new Path2D();
    lid.moveTo(ex - rx * 2, lidY - sl * rx * 2 * -1);
    lid.lineTo(ex + rx * 2, lidY - sl * rx * 2);
    lid.lineTo(ex + rx * 2, ey + ry * 2);
    lid.lineTo(ex - rx * 2, ey + ry * 2);
    lid.closePath();
    ctx.clip(lid);
    if (open < 1) {
      // lower lid rises a little as the eye closes, so a blink meets in the middle
      const low = ey + ry - (1 - open) * ry * 0.15;
      const cut = new Path2D();
      cut.rect(ex - rx * 2, ey - ry * 2, rx * 4, low - (ey - ry * 2));
      ctx.clip(cut);
    }
    if (p.curve > 0.01) {
      // happy arcs: remove an ellipse from below so only the top arch is left
      const c = clamp(p.curve);
      const cut = new Path2D();
      cut.rect(ex - rx * 3, ey - ry * 3, rx * 6, ry * 6);
      cut.ellipse(ex, ey + ry * mix(2.3, 0.78, c), rx * mix(1, 1.12, c), ry * mix(1, 0.92, c), 0, 0, Math.PI * 2);
      ctx.clip(cut, "evenodd");
    }
    const sy = open > 1 ? open : 1;
    const g = ctx.createRadialGradient(ex - rx * 0.2, ey - ry * 0.25, 0, ex, ey, ry * sy);
    g.addColorStop(0, "#fff8c4");
    g.addColorStop(0.65, "#fbe78c");
    g.addColorStop(1, "#f2cf62");
    ctx.fillStyle = g;
    ctx.beginPath();
    ctx.ellipse(ex, ey, rx * (open > 1 ? 1 + (open - 1) * 0.5 : 1), ry * sy, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

function drawPort(ctx: CanvasRenderingContext2D, p: Pose, fx: number) {
  // a hollow opening set into the belly: dark inside, lit lower lip in the body colour
  const cy = 45 - 2 * p.pitch, rx = 25 * (1 - 0.1 * Math.abs(p.yaw)), ry = 5.5 + 2.5 * clamp(-p.pitch);
  let g = ctx.createLinearGradient(0, cy - ry, 0, cy + ry);
  g.addColorStop(0, "#3a7f6f");
  g.addColorStop(0.7, "#5aa592");
  g.addColorStop(1, "#78bfac");
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.ellipse(fx, cy, rx, ry, 0, 0, Math.PI * 2);
  ctx.fill();
  g = ctx.createRadialGradient(fx, cy + ry * 0.4, 0, fx, cy, rx);
  g.addColorStop(0, `rgba(120,255,230,${0.15 + 0.6 * p.flame})`);
  g.addColorStop(1, "rgba(120,255,230,0)");
  ctx.fillStyle = g;
  ctx.fill();
  ctx.strokeStyle = "rgba(225,255,248,0.45)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.ellipse(fx, cy + 0.6, rx, ry, 0, 0.15, Math.PI - 0.15);
  ctx.stroke();
}

// Flame straight out of the port along the body's axis: soft teal edge, bright core.
function drawFlame(ctx: CanvasRenderingContext2D, p: Pose, live: Live, fx: number, k: number) {
  const f = clamp(p.flame, 0, 1.4);
  const flick = 1 + 0.07 * Math.sin(live.t * 31) + 0.04 * Math.sin(live.t * 47 + 1);
  const len = 32 * f * flick, wid = 12.5 * Math.min(1, f * 1.5), top = 47;
  const drop = (wd: number, ln: number) => {
    const d = new Path2D();
    d.moveTo(fx - wd, top);
    d.bezierCurveTo(fx - wd * 1.1, top + ln * 0.4, fx - wd * 0.35, top + ln * 0.8, fx, top + ln);
    d.bezierCurveTo(fx + wd * 0.35, top + ln * 0.8, fx + wd * 1.1, top + ln * 0.4, fx + wd, top);
    d.closePath();
    return d;
  };
  ctx.save();
  ctx.globalCompositeOperation = "lighter";
  let g = ctx.createRadialGradient(fx, top + len * 0.35, 0, fx, top + len * 0.35, len * 0.95);
  g.addColorStop(0, `rgba(70,255,215,${0.32 * f})`);
  g.addColorStop(1, "rgba(70,255,215,0)");
  ctx.fillStyle = g;
  ctx.fillRect(fx - len, top - len * 0.6, len * 2, len * 2);
  ctx.restore();
  ctx.save();
  ctx.shadowColor = "rgba(60,240,210,0.9)";
  ctx.shadowBlur = 7 * k; // soft edge
  g = ctx.createLinearGradient(0, top, 0, top + len);
  g.addColorStop(0, "rgba(150,255,235,0.95)");
  g.addColorStop(0.55, "rgba(60,230,200,0.92)");
  g.addColorStop(1, "rgba(30,200,185,0.6)");
  ctx.fillStyle = g;
  ctx.fill(drop(wid, len));
  ctx.restore();
  g = ctx.createLinearGradient(0, top, 0, top + len * 0.6);
  g.addColorStop(0, "rgba(240,255,252,0.95)");
  g.addColorStop(1, "rgba(200,255,245,0)");
  ctx.fillStyle = g;
  ctx.fill(drop(wid * 0.5, len * 0.6)); // bright core
}

// Voice lines: three slim rounded bars on each side of the body, like sound leaving the ears.
function drawBars(ctx: CanvasRenderingContext2D, p: Pose, live: Live, color: string) {
  const a = clamp(p.bars);
  ctx.save();
  ctx.globalAlpha *= a;
  ctx.fillStyle = color;
  ctx.shadowColor = color;
  ctx.shadowBlur = 6;
  for (let i = 0; i < 6; i++) {
    const s = i < 3 ? -1 : 1;
    const j = i % 3;
    const h = mix(7, 48, clamp(live.bars[i] ?? 0)) * (0.55 + 0.45 * a);
    const x = s * (117 + j * 13 * (0.7 + 0.3 * a));
    const bw = 7.5;
    ctx.beginPath();
    ctx.roundRect(x - bw / 2, -6 - h / 2, bw, h, bw / 2);
    ctx.fill();
  }
  ctx.restore();
}

// Flat one-colour version for tray icons: silhouette with the lens and eyes cut out.
function drawMono(ctx: CanvasRenderingContext2D, _p: Pose, body: Path2D, fx: number, tone: "light" | "dark") {
  const ink = tone === "light" ? "#1b1d26" : "#f4f6fb";
  ctx.fillStyle = ink;
  ctx.fill(body);
  ctx.globalCompositeOperation = "destination-out";
  ctx.fill(visorPath(fx, 0, 1.02, 1.04, 0));
  ctx.globalCompositeOperation = "source-over";
  ctx.fillStyle = ink;
  for (const s of [-1, 1]) {
    ctx.beginPath();
    ctx.ellipse(fx + s * 19, -3, 9.5, 14, 0, 0, Math.PI * 2);
    ctx.fill();
  }
}
