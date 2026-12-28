import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

// Ollama works; no brain is chosen yet. Never touch has an open app and a name that covers nothing.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({ settings: { control: { blocked: ["chrome.exe", "Bank"] } }, first_run: false, connections: { ollama: { status: "ready", message: "Connection works" } } }),
  );
});

import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import App from "./App";
import { bestModel } from "./pages/Connections";

const show = (hash: string) => {
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};

describe("the brain is chosen by itself", () => {
  const list = [["qwen3:32b", 20e9], ["qwen3:8b", 5.2e9], ["nomic-embed-text", 0.27e9]].map(([n, size]) => ({ id: `ollama:${n}`, name: n as string, size: size as number }));
  it("takes the biggest model that fits this PC, never an embedding model", () => {
    expect(bestModel("ollama", list, { ram_mb: 16384, vram_mb: 0 })).toBe("qwen3:8b");
    expect(bestModel("ollama", list, { ram_mb: 32768, vram_mb: 12288 })).toBe("qwen3:32b");
    expect(bestModel("ollama", list, { ram_mb: 2048, vram_mb: 0 })).toBe("qwen3:8b");
    const qwen = [["qwen3.5:9b", 6.6e9], ["qwen3.5:4b", 3.3e9]].map(([n, size]) => ({ id: `ollama:${n}`, name: n as string, size: size as number }));
    expect([8192, 12288].map((vram_mb) => bestModel("ollama", qwen, { ram_mb: 32768, vram_mb }))).toEqual(["qwen3.5:4b", "qwen3.5:4b"]);
    expect(bestModel("openai", [{ id: "openai:gpt-4.1" }, { id: "openai:gpt-4.1-mini" }].map((m) => ({ ...m, name: m.id })), null)).toBe("gpt-4.1-mini");
  });
});

describe("Settings", () => {
  it("Never touch says what each entry covers now and offers the open apps", async () => {
    const user = show("settings/control");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    expect(await within(dialog).findByText("Covers: Google Chrome")).toBeInTheDocument();
    expect(within(dialog).getByText("Nothing open now")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: /^Add an open app/ }));
    await user.click(await screen.findByRole("option", { name: /Notepad/ }));
    await waitFor(async () => expect((await invoke("state")).settings.control.blocked).toEqual(["chrome.exe", "Bank", "notepad.exe"]));
    await user.click(within(dialog).getByRole("button", { name: "Remove Bank" }));
    await waitFor(async () => expect((await invoke("state")).settings.control.blocked).toEqual(["chrome.exe", "notepad.exe"]));
  });

  it("Models folder shows the folder, changes it and opens it", async () => {
    const run = vi.spyOn(fake, "run");
    const user = show("settings/general");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    expect(await within(dialog).findByText(/SpaceCommand\\models$/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Open" }));
    expect(run).toHaveBeenCalledWith("open_models_folder", {});
    await user.click(within(dialog).getByRole("button", { name: "Change" }));
    const field = within(dialog).getByRole("textbox", { name: "New models folder" });
    await user.clear(field);
    await user.type(field, "D:\\Models{Enter}");
    expect(await within(dialog).findByText("D:\\Models")).toBeInTheDocument();
  });

  it("a saved control group missing a value shows its default, never undefined", async () => {
    const user = show("settings/control");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    // Full access lifts the limits: the real ones are said, and no slider stands there without effect.
    expect(await within(dialog).findByText("Full access allows 400 steps and 200 AI replies.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("slider", { name: "Most steps per task" })).toBeNull();
    await user.click(within(dialog).getByRole("radio", { name: /^Standard/ }));
    expect(await within(dialog).findByRole("slider", { name: "Most steps per task" })).toHaveValue("60");
    expect(dialog.textContent).not.toContain("undefined");
  });

  it("Never touch suggests Bank and Password manager when missing, with one click", async () => {
    const user = show("settings/control");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    expect(within(dialog).getByText("Bank covers bank sites and PayPal.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Password manager" }));
    await waitFor(async () => expect((await invoke("state")).settings.control.blocked).toContain("Password manager"));
  });

  it("Browse picks a folder for the models, Privacy folders and the memory vault", async () => {
    const user = show("settings/privacy");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    await user.click(within(dialog).getByRole("button", { name: "Browse" }));
    await waitFor(async () => expect((await invoke("state")).settings.privacy.folders).toContain("D:\\Picked"));
    location.hash = "settings/general";
    await within(dialog).findByRole("switch", { name: "Start with Windows" });
    await user.click(await within(dialog).findByRole("button", { name: "More", expanded: false })); // r33v: folded away on day one
    await user.click(await within(dialog).findByRole("button", { name: "Change" }));
    await user.click(within(dialog).getByRole("button", { name: "Browse" }));
    expect(await within(dialog).findByText("D:\\Picked")).toBeInTheDocument();
  });

  it("Escape in a list closes only the list, and every section has a name", async () => {
    const user = show("settings/general");
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    expect(within(dialog).getByRole("button", { name: "Privacy" })).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: /^Keep history for/ }));
    await screen.findByRole("listbox");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: /^Keep history for/ }));
  });

  it("the Voice tab looks for models already on this PC", async () => {
    const run = vi.spyOn(fake, "run");
    show("connections/voice");
    await waitFor(() => expect(run).toHaveBeenCalledWith("find_models", {}));
  });
});
