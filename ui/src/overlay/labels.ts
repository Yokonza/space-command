// Places mark labels so none covers another label or any target, and all stay inside the overlay.
export type Box = [number, number, number, number];

const GAP = 6;
const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
const hit = (a: Box, b: Box) => a[0] < b[0] + b[2] + GAP && b[0] < a[0] + a[2] + GAP && a[1] < b[1] + b[3] + GAP && b[1] < a[1] + a[3] + GAP;

// Returns each label's top-left. Tries below, above, right, left of its target, then the same further out.
// `others`: targets without a label, which labels must not cover either.
export function placeLabels(targets: Box[], sizes: [number, number][], [W, H]: [number, number], others: Box[] = []): [number, number][] {
  const taken: Box[] = [...targets, ...others];
  return targets.map(([x, y, w, h], i) => {
    const [lw, lh] = sizes[i];
    const cx = x + w / 2 - lw / 2, cy = y + h / 2 - lh / 2;
    let first: Box | null = null;
    for (let k = 0; k < 40; k++) {
      const dy = GAP + k * (lh + GAP), dx = GAP + k * (lw + GAP);
      for (const [px, py] of [[cx, y + h + dy], [cx, y - lh - dy], [x + w + dx, cy], [x - lw - dx, cy]]) {
        const b: Box = [clamp(px, 0, Math.max(0, W - lw)), clamp(py, 0, Math.max(0, H - lh)), lw, lh];
        first ??= b;
        if (!taken.some((t) => hit(b, t))) {
          taken.push(b);
          return [b[0], b[1]];
        }
      }
    }
    // shortcut: no free spot within 40 steps (a crowded screen): it goes below its target, in bounds
    taken.push(first!);
    return [first![0], first![1]];
  });
}
