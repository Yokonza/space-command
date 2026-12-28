// The way of a task over the sky, from one edge of the world to the other.

/** While an AI works the app says "step n of n + 1": nobody knows the end yet. More than one step ahead, or none, is a
 *  known number. Once known it stays known. */
export const counted = (step: number, steps: number, before = false) => before || steps > step + 1 || (step > 0 && steps === step);

/** Where step n stands, 0..1. Known: its share of the way. Unknown: a little further each time, never at the end. */
export const along = (n: number, steps: number, known: boolean) => (known ? (Math.max(n, 0.5) - 0.5) / Math.max(steps, n, 1) : 0.94 * (1 - Math.exp(-(n + 0.6) / 5.5)));

/** From step `now` outwards, the steps that stand at least `gap` pixels from the last one kept: 40 steps stay readable. */
export function apart(list: number[], now: number, at: (n: number) => number, gap: number): number[] {
  const kept = [now];
  for (const side of [list.filter((n) => n < now).reverse(), list.filter((n) => n > now)]) {
    let last = at(now);
    for (const n of side) if (Math.abs(at(n) - last) >= gap) kept.push(n), (last = at(n));
  }
  return kept.sort((a, b) => a - b);
}

export interface Way { a: [number, number]; c: [number, number]; b: [number, number] }
/** A wide curve in the free part of the window (`top` to `bottom`), with the ship's room above it and words below. */
export function way(W: number, top: number, bottom: number, size: number, rtl: boolean): Way {
  const peak = top + size * 0.95, end = Math.max(peak + 8, Math.min(bottom - 74, peak + 150)), x = (u: number) => W * (rtl ? 1 - u : u);
  return { a: [x(0.12), end], c: [x(0.5), 2 * peak - end], b: [x(0.88), end] };
}
export const point = ({ a, c, b }: Way, u: number) => [0, 1].map((k) => (1 - u) ** 2 * a[k] + 2 * u * (1 - u) * c[k] + u * u * b[k]) as [number, number];

/** The line's height at x; before and after its ends, that of the end. */
const lineAt = (w: Way, x: number) => point(w, Math.max(0, Math.min(1, (x - w.a[0]) / (w.b[0] - w.a[0]))))[1];

export interface Spot { left: number; top: number; w: number; h: number }
/** Words under their points, 18 px clear of line and points. In `order`, each takes the first side where it touches no
 *  other and stays in the window; the first in the order always stands, the rest only where there is room. */
export function spots(way: Way, W: number, order: number[], at: (k: number) => [number, number], size: (k: number) => [number, number]): Map<number, Spot> {
  const kept = new Map<number, Spot>(), gap = 12;
  for (const k of order) {
    const [x] = at(k), [w, h] = size(k), mid = x - w / 2, right = x - 10, left = x - w + 10; // centred, or to one side of its point
    for (const want of x < W * 0.38 ? [right, mid, left] : x > W * 0.62 ? [left, mid, right] : [mid, right, left]) {
      const l = Math.max(gap, Math.min(W - w - gap, want)), s = { left: l, top: Math.max(lineAt(way, l), lineAt(way, l + w), at(k)[1]) + 18, w, h };
      const free = [...kept.values()].every((o) => l + w + gap <= o.left || o.left + o.w + gap <= l || s.top + h + 6 <= o.top || o.top + o.h + 6 <= s.top);
      if (!free && kept.size) continue;
      kept.set(k, s);
      break;
    }
  }
  return kept;
}
