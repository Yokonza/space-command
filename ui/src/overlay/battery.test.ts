import { mountOverlay } from "./overlay";

// r36h: on battery it saves power. 27 Dec: by resting sooner and a still aura, never by leaving the work's motions out.
it("rests sooner on battery, and still shows its work", async () => {
  const mm = window.matchMedia;
  window.matchMedia = ((q: string) => ({ ...mm(q), matches: false })) as typeof window.matchMedia;
  const stub = new Proxy({}, { get: () => () => ({}) });
  HTMLCanvasElement.prototype.getContext = (() => stub) as unknown as typeof HTMLCanvasElement.prototype.getContext;
  const bat = Object.assign(new EventTarget(), { charging: false });
  Object.defineProperty(navigator, "getBattery", { value: () => Promise.resolve(bat), configurable: true });
  const ov = mountOverlay(document.createElement("div"), { hot: () => {} });
  try {
    await vi.waitFor(() => expect(ov.dir.restAfter).toBeLessThan(2));
    expect([ov.dir.reduced, ov.glow.calm]).toEqual([false, true]);
    bat.charging = true;
    bat.dispatchEvent(new Event("chargingchange"));
    await vi.waitFor(() => expect(ov.glow.calm).toBe(false));
    expect(ov.dir.restAfter).toBe(6);
  } finally {
    ov.destroy();
    window.matchMedia = mm;
  }
});
