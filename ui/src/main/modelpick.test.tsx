import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

// OpenAI is connected; no model is chosen yet.
vi.hoisted(() => {
  localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false, connections: { openai: { status: "ready", message: "Connection works" } } }));
});

import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";
import { defaultModel, speedHere } from "./pages/Connections";
import { downloads } from "./catalog";

const brain = () => invoke("state").then((s) => s.roles);

describe("a model connection needs a model", () => {
  it("prefers the provider's small, fast model, else the first listed", () => {
    expect(defaultModel("anthropic", ["claude-opus-4-1", "claude-sonnet-4-5", "claude-haiku-4-5"])).toBe("claude-haiku-4-5");
    expect(defaultModel("gemini", ["models/gemini-2.5-flash-lite", "models/gemini-2.5-flash"])).toBe("models/gemini-2.5-flash");
    expect(defaultModel("ollama", ["m:latest", "big:7b"])).toBe("m:latest");
    expect(defaultModel("openai", [])).toBe("");
  });

  it("the fake refuses a bare model connection, like the app", async () => {
    await expect(invoke("choose", { role: "brain", id: "openai" })).rejects.toThrow("Choose a model for this connection first.");
  });

  it("Connections > AI models: default chosen, another picked, one typed by hand", async () => {
    location.hash = "connections/model";
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: /^OpenAI/ }));
    const dialog = await screen.findByRole("dialog", { name: "OpenAI" });
    const select = await within(dialog).findByRole("button", { name: "OpenAI model: gpt-4.1-mini" });
    await user.click(within(dialog).getByRole("button", { name: "Think with it" }));
    await waitFor(async () => expect((await brain()).brain).toBe("openai:gpt-4.1-mini"));
    expect(await within(dialog).findByText("In use: gpt-4.1-mini")).toBeInTheDocument();

    await user.click(select);
    await user.click(await screen.findByRole("option", { name: "gpt-4.1" }));
    await user.click(within(dialog).getByRole("button", { name: "Think with it" }));
    await waitFor(async () => expect((await brain()).brain).toBe("openai:gpt-4.1"));

    await user.type(within(dialog).getByRole("textbox", { name: "Or type a model name" }), "my-model");
    await user.click(within(dialog).getByRole("button", { name: "See with it" }));
    await waitFor(async () => expect((await brain()).vision).toBe("openai:my-model"));
  });
});

describe("fits this PC", () => {
  const big = downloads.find((d) => d.ram_mb === 10240)!;
  it("uses the app's memory, not the browser's 8 GB cap, and claims nothing while unknown", () => {
    expect(speedHere(big, { ram_mb: 32768, vram_mb: 0 }).fits).toBe("Fits this PC");
    expect(speedHere(big, { ram_mb: 8192, vram_mb: 0 }).fits).toBe("Needs more memory");
    expect(speedHere(big, null).fits).toBeNull();
    // Ollama splits a model between graphics memory and RAM: Holo4 used 9.2 GB VRAM + 19.9 GB RAM on our 12 GB + 32 GB PC.
    const holo = downloads.find((d) => d.id === "ollama-holo4-35b-a3b")!;
    expect(speedHere(holo, { ram_mb: 32415, vram_mb: 12288 }).fits).toBe("Fits this PC");
    expect(speedHere(holo, { ram_mb: 32415, vram_mb: 0 }).fits).toBe("Tight on memory");
    expect(speedHere(holo, { ram_mb: 16384, vram_mb: 8192 }).fits).toBe("Needs more memory");
  });

  it("gives the graphics card speed only when the model fits in it", () => {
    expect(speedHere(big, { ram_mb: 32768, vram_mb: 12288 }).speed).toMatch(/graphics card/);
    expect(speedHere(big, { ram_mb: 32768, vram_mb: 4096 }).speed).not.toMatch(/graphics card/);
  });
});
