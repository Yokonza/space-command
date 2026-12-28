import { act, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AppProvider } from "./store";
import { Sheet } from "./ui";

describe("r32g: a sheet closes on Escape", () => {
  it("even when what had focus inside it is gone (Connect turns into the ready view)", async () => {
    const onClose = vi.fn();
    render(
      <AppProvider>
        <Sheet open onClose={onClose} title="Ollama">
          <p>Connected.</p>
        </Sheet>
      </AppProvider>,
    );
    await screen.findByRole("dialog");
    await act(() => new Promise((r) => setTimeout(r, 10))); // its first focus has landed
    act(() => (document.activeElement as HTMLElement | null)?.blur());
    expect(document.activeElement).toBe(document.body);
    act(() => void document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
