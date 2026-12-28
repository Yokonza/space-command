import { describe, expect, it, vi } from "vitest";
import { makeFake } from "./api";
import { keyName } from "./ui";

describe("fake app", () => {
  it("rejects unknown settings and keeps known ones", async () => {
    const f = makeFake();
    await expect(f.run("set", { path: "look.nope", value: 1 })).rejects.toThrow("Unknown setting");
    await f.run("set", { path: "overlay.background", value: "none" });
    expect(((await f.run("state", {})) as { settings: { overlay: { background: string } } }).settings.overlay.background).toBe("none");
  });

  it("downloads with progress, then can be chosen", async () => {
    const f = makeFake();
    const seen: string[] = [];
    f.on("download", (d: { status: string }) => seen.push(d.status));
    await f.run("download", { id: "m" });
    await vi.waitFor(() => expect(seen.at(-1)).toBe("ready"), { timeout: 8000, interval: 50 });
    expect(seen).toContain("downloading");
  });
});

describe("keyName", () => {
  it("names shortcuts the contract way", () => {
    expect(keyName(new KeyboardEvent("keydown", { key: " ", code: "Space", ctrlKey: true, altKey: true }))).toBe("ctrl+alt+space");
    expect(keyName(new KeyboardEvent("keydown", { key: "Backspace", code: "Backspace", ctrlKey: true, altKey: true }))).toBe("ctrl+alt+backspace");
    expect(keyName(new KeyboardEvent("keydown", { key: "Control", ctrlKey: true }))).toBeNull();
  });
});
