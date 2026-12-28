import { describe, expect, it, vi } from "vitest";

const invoke = vi.fn((..._: unknown[]) => Promise.resolve());
vi.mock("../shared/api", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

import { Captions } from "./captions";

const o = { replies: true, background: "glass", text_size: 25, font: "Geist", weight: 560, color: "auto", animation: "blur", lines: 2, character_size: 64, expressive: "full", x: 0.5, y: 0.04, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: true } as const;

const failed = (next: { line: string; button: string; action: string }) => {
  const c = new Captions();
  document.body.append(c.el);
  c.style({ ...o });
  c.reply("t1", "Could not reach the AI.", true);
  c.next(next);
  return c;
};
const button = (c: Captions) => [...c.tools.querySelectorAll("button")].find((b) => !b.dataset.a)!;

describe("next step after a failure", () => {
  it("shows the line and one button, and Try again asks again", () => {
    invoke.mockClear();
    const c = failed({ line: "I could not reach the AI. Check your internet, then try again.", button: "Try again", action: "again" });
    expect(c.tools.textContent).toContain("Check your internet");
    expect(button(c).textContent).toBe("Try again");
    button(c).click();
    expect(invoke).toHaveBeenCalledWith("ask", { text: "try again" });
    expect(button(c).closest<HTMLElement>(".cap-fix")!.style.display).toBe("none");
  });

  it("a settings step opens that page of the main window", () => {
    invoke.mockClear();
    const c = failed({ line: "No AI is chosen yet. Choose one, then ask again.", button: "Choose an AI", action: "connections/model" });
    button(c).click();
    expect(invoke).toHaveBeenCalledWith("open_main", { page: "connections/model" });
  });

  it("a finished table is done once more by its one button", () => {
    invoke.mockClear();
    button(failed({ line: "These rows are all done.", button: "Do them again", action: "rows_again" })).click();
    expect(invoke.mock.calls).toEqual([["rows_again"]]);
  });

  it("a new reply clears it", () => {
    const c = failed({ line: "x", button: "Try again", action: "again" });
    c.reply("t2", "Done.", true);
    expect(button(c).closest<HTMLElement>(".cap-fix")!.style.display).toBe("none");
  });
});
