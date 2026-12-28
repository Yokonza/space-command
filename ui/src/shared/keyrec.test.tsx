import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { KeyRecorder } from "./ui";

describe("key recorder", () => {
  it("does not take a key the app will refuse, and says so while recording", async () => {
    const set = vi.fn();
    render(<KeyRecorder label="Stop shortcut" value="ctrl+alt+backspace" onChange={set} />);
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Stop shortcut: Ctrl Alt Backspace" }));
    for (const k of ["{PrintScreen}", "{CapsLock}", "{ContextMenu}", "{MediaPlayPause}"]) await user.keyboard(`{Control>}${k}{/Control}`);
    expect(set).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent("cannot be part of a shortcut");
    await user.keyboard("{Control>}{F9}{/Control}");
    expect(set).toHaveBeenCalledWith("ctrl+f9");
  });
});
