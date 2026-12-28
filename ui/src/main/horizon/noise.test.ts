import { expect, it } from "vitest";
import { noise } from "./sky";

it("the clouds are made of the same values as ever, byte for byte", () => {
  const { d, w8 } = noise(), sum = (a: Uint8Array) => a.reduce((h, v) => Math.imul(h ^ v, 16777619) >>> 0, 2166136261); // FNV-1a
  expect([sum(d), sum(w8)]).toEqual([1539858450, 3297337949]);
});
