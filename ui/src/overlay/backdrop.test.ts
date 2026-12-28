import { expect, it, vi } from "vitest";

it("a caption on screen is measured again when what is behind it changes, and never on its own", async () => {
  const { fake, invoke } = await import("../shared/api"), { mountOverlay } = await import("./overlay");
  await invoke("set", { path: "overlay.background", value: "none" });
  await invoke("set", { path: "overlay.color", value: "auto" });
  let behind: number[] | null = [0.9, 0.92, 0.95];
  const real = fake.run.bind(fake), asked = vi.fn();
  const run = vi.spyOn(fake, "run").mockImplementation((async (cmd: string, a: never) => (cmd === "backdrop" ? (asked(), behind) : real(cmd as never, a))) as never);
  const root = document.createElement("div");
  document.body.append(root);
  Object.defineProperty(root, "clientWidth", { value: 1920 }); // jsdom has no sizes
  vi.stubGlobal("requestAnimationFrame", () => 0); // and no 2D canvas for the character
  const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
  const cap = root.querySelector<HTMLElement>(".cap")!, plate = () => cap.dataset.busy === "", rest = () => new Promise((done) => setTimeout(done, 400));
  try {
    await rest();
    fake.emit("front", null);
    await rest();
    expect(asked).not.toHaveBeenCalled(); // no caption, nothing to measure
    fake.emit("reply", { id: "m1", text: "Form finished for 10 rows.", done: true });
    await vi.waitFor(() => expect(cap.dataset.ink).toBe("dark"));
    expect(plate()).toBe(false);
    await rest();
    const n = asked.mock.calls.length;
    await rest();
    expect(asked).toHaveBeenCalledTimes(n); // at rest nothing ticks
    behind = [1, 0, 1, 0]; // a form with an edge comes in front
    fake.emit("front", null);
    await vi.waitFor(() => expect(plate()).toBe(true));
    behind = null; // it could not be read this time: what was known stays
    fake.emit("front", null);
    await rest();
    expect(plate()).toBe(true);
    behind = [0.9, 0.92];
    fake.emit("control", { on: true, label: "Save", area: [10, 10, 20, 20], window: [0, 0, 400, 300] }); // a step in another window
    await vi.waitFor(() => expect(plate()).toBe(false));
    behind = [1, 0];
    await invoke("set", { path: "overlay.x", value: 0.2 }); // the caption moves
    await vi.waitFor(() => expect(plate()).toBe(true));
    await invoke("set", { path: "overlay.color", value: "light" }); // no plate, and a colour the person chose
    fake.emit("front", null);
    await rest();
    expect(plate()).toBe(false);
  } finally {
    ov.destroy();
    run.mockRestore();
    vi.unstubAllGlobals();
  }
});
