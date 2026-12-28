import { configure } from "@testing-library/react";
import "@testing-library/jest-dom/vitest";
// jsdom lacks a few browser APIs the UI uses.
Object.defineProperty(window, "matchMedia", {
  writable: true, // a test may ask with "reduce" off (battery.test.ts)
  value: (q: string) => ({ matches: q.includes("reduce"), media: q, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }),
});
class RO {
  observe() {}
  unobserve() {}
  disconnect() {}
}
(globalThis as unknown as { ResizeObserver: typeof RO }).ResizeObserver = RO;
// Chromium returns a Promise from scrollTo; match it so effects that leak it fail here too.
Element.prototype.scrollTo = (() => Promise.resolve()) as unknown as typeof Element.prototype.scrollTo;

// A PC full of builds is about eight times slower: a step of 0.5 s then took longer than 4 s (28 Dec). A step that is done ends
// the wait at once, so green tests are no slower; what never comes still fails, only later.
configure({ asyncUtilTimeout: 15_000 });
