// One small thing beside the ship for each kind of work, so a glance is enough: a keyboard, a pointer that taps, a scroll
// bar, a page under a beam, a looking glass, a window that opens, a thought, an hourglass. Dark glass, mint rim and the
// light of its eyes, as the ship itself, so they read on any desktop. Units as in character.ts: 200 is the ship's width.
import type { Mood } from "./acting";

/** `k`: how much it is there, 0..1. `t`: seconds since it began. `tap`: since the last click. */
export type Signs = Partial<Record<Mood, { k: number; t: number; tap: number }>>;

const GLASS = "#10151d", RIM = "#a9ecd6", LIGHT = "#ffe98f", PAPER = "#f3fffa", INK = "#4a6f68";
type C = CanvasRenderingContext2D;

function plate(c: C, x: number, y: number, w: number, h: number, r: number, fill = GLASS, rim = RIM) {
  c.beginPath();
  c.roundRect(x, y, w, h, r);
  c.lineWidth = 7; // a dark edge outside the light one: on white the rim alone was lost
  c.strokeStyle = "rgba(16,21,29,0.55)";
  c.stroke();
  c.fillStyle = fill;
  c.fill();
  c.lineWidth = 3.5;
  c.strokeStyle = rim;
  c.stroke();
}
const bar = (c: C, x: number, y: number, w: number, h: number, fill: string, r = 2) => {
  c.fillStyle = fill;
  c.beginPath();
  c.roundRect(x, y, w, h, r);
  c.fill();
};
const poly = (c: C, pts: number[]) => {
  c.beginPath();
  for (let i = 0; i < pts.length; i += 2) c.lineTo(pts[i], pts[i + 1]);
  c.closePath();
};

const DRAW: Partial<Record<Mood, (c: C, t: number, tap: number) => void>> = {
  // Keys light up one after the other, never the same twice running.
  typing(c, t) {
    plate(c, -58, 64, 116, 50, 9);
    const n = Math.floor(t * 8), f = (t * 8) % 1;
    for (let i = 0; i < 9; i++) {
      const row = i < 5 ? 0 : 1, x = row ? -38 + (i - 5) * 20 : -48 + i * 20;
      bar(c, x, 70 + row * 15, 16, 11, "#5d857b", 3);
      const lit = i === (n * 4) % 9 ? 1 : i === ((n - 1) * 4) % 9 ? 1 - f : 0;
      if (lit) (c.globalAlpha *= lit, bar(c, x - 1, 69 + row * 15, 18, 13, LIGHT, 3), (c.globalAlpha /= lit));
    }
    bar(c, -26, 100, 52, 8, "#5d857b", 3);
  },
  // The pointer dips, and rings run out from under its tip.
  clicking(c, _t, tap) {
    const u = Math.min(1, tap / 0.6), dip = tap < 0.24 ? Math.sin((Math.PI * tap) / 0.24) : 0;
    for (const [r, a] of [[14 + 34 * u, 1 - u], [16, 0.5]]) {
      c.beginPath();
      c.ellipse(-8, 76, r, r * 0.62, 0, 0, 7);
      for (const [w, s] of [[8, `rgba(16,21,29,${0.4 * a})`], [4.5, `rgba(255,233,143,${a})`]] as const) (c.lineWidth = w, (c.strokeStyle = s), c.stroke());
    }
    c.save();
    c.translate(-8, 72 + 7 * dip);
    c.scale(1.75 - 0.25 * dip, 1.75 - 0.25 * dip);
    poly(c, [0, 0, 0, 22, 5.5, 17, 9.5, 25, 14, 23, 10, 15, 17, 15]);
    c.lineJoin = "round";
    c.lineWidth = 5;
    c.strokeStyle = GLASS;
    c.stroke();
    c.fillStyle = PAPER;
    c.fill();
    c.restore();
  },
  // The thumb goes with the ship, the arrow it moves toward is lit.
  scrolling(c, t) {
    const s = Math.sin(t * 2.6), down = Math.cos(t * 2.6) > 0;
    plate(c, 121, -58, 32, 112, 16);
    bar(c, 129, -19 + 17 * s, 16, 34, LIGHT, 8);
    for (const d of [-1, 1]) {
      c.fillStyle = (d > 0) === down ? LIGHT : "#5d857b";
      poly(c, [137, -2 + d * 48, 129, -2 + d * 39, 145, -2 + d * 39]);
      c.fill();
    }
  },
  // The same beat as its eyes (acting.ts): along a line, back, the next one.
  reading(c, t) {
    const u = t / 1.15, p = Math.min(1, (u % 1) / 0.84), line = Math.floor(u) % 3;
    plate(c, -50, 62, 100, 54, 6, PAPER, "#7fcab4");
    for (let i = 0; i < 3; i++) {
      const w = [84, 84, 56][i], y = 71 + i * 14;
      bar(c, -42, y, w, 6, INK, 3);
      if (i === line) bar(c, -42, y - 2, w * p, 10, "#f0b429", 4);
    }
    const x = -42 + [84, 84, 56][line] * p, y = 74 + line * 14;
    const g = c.createLinearGradient(0, 44, 0, y);
    g.addColorStop(0, "rgba(255,225,110,0.75)");
    g.addColorStop(1, "rgba(255,225,110,0.3)");
    c.fillStyle = g;
    poly(c, [-9, 44, 9, 44, x + 9, y, x - 9, y]);
    c.fill();
  },
  // The light out of its hull ends in a looking glass that swings from side to side.
  searching(c, t) {
    const s = Math.sin(t * 1.6), x = 46 * s, y = 84 - 5 * Math.abs(s);
    c.fillStyle = "rgba(255,225,110,0.45)";
    poly(c, [-10, 40, 10, 40, x + 20, y, x - 20, y]);
    c.fill();
    c.lineCap = "round";
    for (const [w, col] of [[15, GLASS], [8, RIM]] as const) {
      c.lineWidth = w;
      c.strokeStyle = col;
      c.beginPath();
      c.moveTo(x + 16, y + 15);
      c.lineTo(x + 31, y + 29);
      c.stroke();
    }
    for (const [w, col] of [[14, GLASS], [7, RIM]] as const) {
      c.lineWidth = w;
      c.strokeStyle = col;
      c.beginPath();
      c.arc(x, y, 21, 0, 7);
      c.stroke();
    }
    c.fillStyle = "rgba(255,240,175,0.85)";
    c.fill();
  },
  // A window grows out of the light under it as it shoots up.
  opening(c, t) {
    const u = (t % 1.5) / 1.5, o = Math.max(0.12, Math.min(1, (u - 0.15) / 0.3)), e = 1 - (1 - o) ** 3, a = u > 0.88 ? (1 - u) / 0.12 : 1;
    const w = 124 * e, h = 60 * e, y = 117 - h;
    c.globalAlpha *= a;
    plate(c, -w / 2, y, w, h, 8 * e + 1);
    if (e > 0.4) {
      const g = c.createLinearGradient(0, y + 15 * e, 0, y + h);
      g.addColorStop(0, "#fffbe0");
      g.addColorStop(1, LIGHT);
      c.fillStyle = g;
      c.beginPath();
      c.roundRect(-w / 2 + 5, y + 16 * e, w - 10, h - 21 * e, 4);
      c.fill();
      for (const i of [0, 1, 2]) bar(c, -w / 2 + 9 + i * 12, y + 5 * e, 7, 7, ["#ff8f7a", LIGHT, RIM][i], 4);
      bar(c, w / 2 - 38, y + 6 * e, 28, 5, "#5d857b", 2);
    }
  },
  // Three stars of a thought light up in turn.
  thinking(c, t) {
    for (const [x, y, r] of [[45, -61, 5], [55, -76, 8]]) plate(c, x - r, y - r, r * 2, r * 2, r);
    plate(c, 34, -138, 104, 48, 24);
    for (let i = 0; i < 3; i++) {
      const b = Math.max(0, Math.sin(t * 4.2 - i * 0.9)), r = 8 + 5 * b, x = 60 + i * 26, y = -114 - 3 * b;
      c.fillStyle = b > 0.15 ? LIGHT : "#8bb8ab";
      const p: number[] = [];
      for (let k = 0; k < 8; k++) (p.push(x + Math.cos((k * Math.PI) / 4) * (k % 2 ? r * 0.5 : r)), p.push(y + Math.sin((k * Math.PI) / 4) * (k % 2 ? r * 0.5 : r)));
      poly(c, p);
      c.fill();
    }
  },
  // The sand runs for four seconds, then the glass turns over.
  waiting(c, t) {
    const u = (t % 4.6) / 4.6, run = Math.min(1, u / 0.87), turn = Math.max(0, (u - 0.87) / 0.13);
    c.save();
    c.translate(0, 88);
    c.rotate(Math.PI * turn * turn * (3 - 2 * turn));
    c.lineJoin = "round";
    poly(c, [-19, -22, 19, -22, 3, 0, 19, 22, -19, 22, -3, 0]);
    for (const [w, col] of [[10, GLASS], [4, RIM]] as const) (c.lineWidth = w, (c.strokeStyle = col), c.stroke());
    c.fillStyle = GLASS;
    c.fill();
    const top = 17 * (1 - run), low = 17 * run;
    c.fillStyle = LIGHT;
    poly(c, [(-15 * top) / 19 - 1, -3 - top, (15 * top) / 19 + 1, -3 - top, 0, -1]);
    c.fill();
    poly(c, [-15, 20, 15, 20, 15 - 0.6 * low, 20 - low, -15 + 0.6 * low, 20 - low]);
    c.fill();
    if (!turn) bar(c, -1.5, -2, 3, 21, LIGHT, 1);
    for (const y of [-29, 21]) (bar(c, -26, y - 2, 52, 12, GLASS, 5), bar(c, -23, y + 1, 46, 6, RIM, 3));
    c.restore();
  },
};

/** The kinds with a sign, and the moment each shows best: where nothing may move it stands still there. */
export const STILL: Partial<Record<Mood, number>> = { typing: 0.3, clicking: 0, scrolling: 0.3, reading: 0.6, searching: 0.55, opening: 0.8, thinking: 0.6, waiting: 2 };

/** Drawn behind the ship, at its place. `y`: how far the ship has moved from its place, which some do not follow. */
export function drawSigns(c: C, signs: Signs, y: number) {
  for (const m of Object.keys(signs) as Mood[]) {
    const { k, t, tap } = signs[m]!;
    if (k < 0.01) continue;
    c.save();
    c.globalAlpha *= k;
    c.translate(0, m === "thinking" ? 0 : -y);
    const at = m === "thinking" ? [60, -70] : m === "scrolling" ? [110, 0] : [0, 55]; // it grows out of the ship
    c.translate(at[0], at[1]);
    c.scale(0.5 + 0.5 * k, 0.5 + 0.5 * k);
    c.translate(-at[0], -at[1]);
    DRAW[m]!(c, t, tap);
    c.restore();
  }
}
