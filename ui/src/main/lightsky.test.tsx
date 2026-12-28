import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

afterEach(() => (vi.restoreAllMocks(), vi.resetModules(), document.body.replaceChildren()));

/** How often the window asks for a graphics context on a PC with this much memory, Light mode on "auto". */
async function asks(ram_mb: number) {
  const { fake } = await import("../shared/api");
  const real = fake!.run.bind(fake);
  vi.spyOn(fake!, "run").mockImplementation(((cmd: string, a: never) => (cmd === "hardware" ? Promise.resolve({ ram_mb, gpu: "", vram_mb: 0, cpu: "", threads: 8 }) : real(cmd as never, a))) as never);
  const get = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  const { default: App } = await import("./App"), { AppProvider } = await import("../shared/store");
  const page = render(<AppProvider><App /></AppProvider>);
  await screen.findByRole("dialog", { name: "Set up Space Command" });
  await new Promise((done) => setTimeout(done, 100));
  const n = get.mock.calls.filter(([kind]) => (kind as string) === "webgl2").length;
  page.unmount();
  return n;
}

it("Light mode on auto: a PC with little memory makes no sky, one with enough does", async () => {
  expect(await asks(8192)).toBe(0);
  vi.resetModules();
  vi.restoreAllMocks();
  await waitFor(async () => expect(await asks(32768)).toBe(1));
});

it("the ship and the still picture do not wait for the answer about this PC's hardware", async () => {
  localStorage.clear();
  document.documentElement.dataset.dawn = "";
  for (const side of ["clientWidth", "clientHeight"] as const) vi.spyOn(HTMLElement.prototype, side, "get").mockReturnValue(800); // jsdom has no sizes
  const { fake } = await import("../shared/api"), real = fake!.run.bind(fake);
  let answer = (_: object) => {};
  vi.spyOn(fake!, "run").mockImplementation(((cmd: string, a: never) => (cmd === "hardware" ? new Promise((done) => (answer = done)) : real(cmd as never, a))) as never);
  const get = vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null), asked = (k: string) => get.mock.calls.filter(([kind]) => (kind as string) === k).length;
  const { default: App } = await import("./App"), { AppProvider } = await import("../shared/store");
  render(<AppProvider><App /></AppProvider>);
  await waitFor(() => expect(get.mock.contexts.includes(document.querySelector("canvas.ship"))).toBe(true)); // the ship of this page is drawn, not one a page before it left behind
  expect("dawn" in document.documentElement.dataset).toBe(false); // the picture shows
  expect(asked("webgl2")).toBe(0); // no sky yet: this may be a PC that gets none
  answer({ ram_mb: 32768, gpu: "", vram_mb: 0, cpu: "", threads: 8 });
  await waitFor(() => expect(asked("webgl2")).toBe(1));
});
