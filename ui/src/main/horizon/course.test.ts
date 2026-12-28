import { along, apart, counted, point, spots, way } from "./course";

test("a number that only runs ahead by one is not a known number", () => {
  expect(counted(3, 4)).toBe(false);
  expect(counted(1, 3)).toBe(true);
  expect(counted(3, 3)).toBe(true);
  expect(counted(2, 3, true)).toBe(true); // 3 was known before
  expect(counted(0, 0)).toBe(false);
});

test("the ship always moves on and never arrives before the end", () => {
  for (const known of [true, false]) {
    let last = -1;
    for (let n = 1; n <= 40; n++) {
      const u = along(n, known ? 40 : n + 1, known);
      expect(u).toBeGreaterThan(last);
      expect(u).toBeLessThan(1);
      last = u;
    }
  }
  expect(along(1, 1, true)).toBe(0.5);
});

test("forty steps keep room between their points, and the running one is always there", () => {
  const all = Array.from({ length: 40 }, (_, i) => i + 1), at = (n: number) => n * 10, kept = apart(all, 17, at, 25);
  expect(kept).toContain(17);
  expect(kept.slice(1).every((n, i) => at(n) - at(kept[i]) >= 25)).toBe(true);
});

test("the words show wherever they fit, touch nothing, and the first asked for always stands", () => {
  const w = way(1280, 100, 480, 128, false), size = (): [number, number] => [184, 40];
  const at = (steps: number) => (k: number) => point(w, along(k, steps, true));
  expect([...spots(w, 1280, [3, 2, 1], at(5), size).keys()].sort()).toEqual([1, 2, 3]); // 5 steps: room for all
  const many = spots(w, 1280, Array.from({ length: 22 }, (_, i) => 22 - i), at(40), size), all = [...many.values()];
  expect(many.has(22)).toBe(true);
  expect(all.length).toBeGreaterThan(1);
  all.forEach((a, i) => all.slice(i + 1).forEach((b) => expect(a.left + a.w <= b.left || b.left + b.w <= a.left || a.top + a.h <= b.top || b.top + b.h <= a.top).toBe(true)));
  for (const [, s] of many) for (let u = 0; u <= 1; u += 0.01) {
    const [x, y] = point(w, u);
    if (x >= s.left && x <= s.left + s.w) expect(s.top - y).toBeGreaterThanOrEqual(17.9); // clear of the line
  }
});
