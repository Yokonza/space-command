import { describe, expect, it } from "vitest";
import { placeLabels, type Box } from "./labels";

const GAP = 3;
const hit = (a: Box, b: Box) => a[0] < b[0] + b[2] + GAP && b[0] < a[0] + a[2] + GAP && a[1] < b[1] + b[3] + GAP && b[1] < a[1] + a[3] + GAP;

function check(targets: Box[], sizes: [number, number][], W: number, H: number) {
  const pos = placeLabels(targets, sizes, [W, H]);
  const labels = pos.map(([x, y], i): Box => [x, y, sizes[i][0], sizes[i][1]]);
  labels.forEach((l, i) => {
    expect(l[0] >= 0 && l[1] >= 0 && l[0] + l[2] <= W && l[1] + l[3] <= H, `label ${i} in bounds ${l}`).toBe(true);
    targets.forEach((t, j) => expect(hit(l, t), `label ${i} on target ${j}`).toBe(false));
    labels.forEach((m, j) => j > i && expect(hit(l, m), `label ${i} on label ${j}`).toBe(false));
  });
}

const words = ["Save", "Send", "Attach file", "Bold text", "Close"];
const sizes = (s: number) => words.map((w): [number, number] => [(w.length * 7 + 20) * s, 22 * s]);

describe("placeLabels", () => {
  for (const s of [1, 1.5, 2]) {
    it(`5 small buttons 30 px apart, scale ${s}: no overlaps, also at edges and corners`, () => {
      const W = 900 * s, H = 600 * s, rw = 4 * 30 * s + 24 * s;
      const row = (x0: number, y0: number) => words.map((_, i): Box => [x0 + i * 30 * s, y0, 24 * s, 24 * s]);
      for (const [x, y] of [[300 * s, 300 * s], [W - rw, 300 * s], [300 * s, H - 24 * s], [0, 0], [W - rw, 0], [0, H - 24 * s], [W - rw, H - 24 * s]])
        check(row(x, y), sizes(s), W, H);
    });
  }
  it("5 buttons in a column 30 px apart at the right edge, and a target as wide as the screen", () => {
    check(words.map((_, i): Box => [880, 100 + i * 30, 20, 24]), sizes(1), 900, 600);
    check([[0, 200, 900, 40]], [[60, 22]], 900, 600);
  });
});
