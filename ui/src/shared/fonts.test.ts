import { expect, test } from "vitest";
import { fontWeights, nearestWeight } from "./fonts";

test("caption weight snaps to one the font really has", () => {
  expect(nearestWeight("Geist", 520)).toBe(500);
  expect(nearestWeight("Instrument Serif", 700)).toBe(400);
  expect(nearestWeight("Segoe UI", 500)).toBe(400);
  expect(nearestWeight("Arial", 600)).toBe(700);
  expect(fontWeights("Some PC font")).toEqual([400, 700]);
});
