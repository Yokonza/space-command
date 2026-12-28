import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

// OpenAI (a model that sees) and Codex (an agent) are ready; DeepSeek, which cannot see, thinks.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({
      settings: {},
      first_run: false,
      roles: { brain: "deepseek:fast", vision: null, hear: null, speak: null, code: null },
      connections: { openai: { status: "ready", message: "" }, codex: { status: "ready", message: "" }, "windows-voices": { status: "ready", message: "" } },
    }),
  );
});

import { AppProvider } from "../shared/store";
import { invoke, type AppState } from "../shared/api";
import App from "./App";
import { missingNotes } from "./pages/Connections";

const none: AppState["roles"] = { brain: null, vision: null, hear: null, speak: null, code: null };

const start = (hash: string) => {
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};

describe("missing abilities", () => {
  // With no role chosen, the app hears with a downloaded model if there is one, and speaks only when replies are read aloud.
  const app = (roles: Partial<AppState["roles"]>, o: { speak?: boolean; heard?: string } = {}) => ({
    roles: { ...none, ...roles },
    downloads: o.heard ? { [o.heard]: { done: 1, total: 1, status: "ready" as const } } : {},
    settings: { voice: { speak_replies: !!o.speak } } as AppState["settings"],
  });
  it("says what is off and what to choose", () => {
    expect(missingNotes(app({ hear: "deepgram" }, { speak: true }))).toEqual([]);
    const n = missingNotes(app({}));
    expect(n).toHaveLength(2);
    expect(n[0]).toMatch(/To talk to it/);
    expect(n[1]).toMatch(/To hear replies.*Answer aloud when I speak/);
    expect(missingNotes(app({}, { speak: true, heard: "moonshine-tiny-int8" }))).toEqual([]);
    expect(missingNotes(app({}, { speak: true, heard: "kokoro-multi-lang-v1_1" }))).toHaveLength(1);
    const all = (brain: string, vision: string | null = null) => missingNotes(app({ hear: "deepgram", brain, vision }, { speak: true }));
    // A brain that cannot see, and nothing chosen to see: it reads controls only.
    expect(all("deepseek:fast")).toEqual([expect.stringMatching(/^DeepSeek \(fast\) cannot see pictures.*controls only.*AI models/)]);
    expect(all("deepseek:fast", "openai:fast")).toEqual([]);
    expect(all("openai:fast")).toEqual([]);
    expect(all("gemini-cli")).toHaveLength(1);
    expect(all("claude-code:haiku")).toEqual([]);
    expect(all("ollama-qwen3.5-4b")).toEqual([]);
    expect(all("kokoro-multi-lang-v1_1")).toHaveLength(1);
  });
});

describe("Connections", () => {
  it("shows the notes, and only apps that can be used", async () => {
    start("connections/app");
    expect(await screen.findByText(/To talk to it/)).toBeInTheDocument();
    expect(screen.getByText(/cannot see pictures/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Gmail/ })).toBeNull();
  });

  it("an access key field links to where you make one", async () => {
    const user = start("connections/app");
    await user.click(await screen.findByRole("button", { name: /^GitHub/ }));
    const dialog = await screen.findByRole("dialog", { name: "GitHub" });
    expect(within(dialog).getByRole("link", { name: /Make a key/ })).toHaveAttribute("target", "_blank");
  });

  it("a model thinks and sees with a chosen model, and cannot take coding work", async () => {
    const user = start("connections/model");
    await user.click(await screen.findByRole("button", { name: /^OpenAI/ }));
    const dialog = await screen.findByRole("dialog", { name: "OpenAI" });
    expect(within(dialog).queryByRole("button", { name: /Code with it|coding work/ })).toBeNull();
    await within(dialog).findByRole("button", { name: "OpenAI model: gpt-4.1-mini" });
    await user.click(within(dialog).getByRole("button", { name: "See with it" }));
    await waitFor(async () => expect((await invoke("state")).roles.vision).toBe("openai:gpt-4.1-mini"));
  });

  it("an agent offers only the roles it can fill", async () => {
    const user = start("connections/agent");
    await user.click(await screen.findByRole("button", { name: /^Codex/ }));
    const dialog = await screen.findByRole("dialog", { name: "Codex" });
    expect(await within(dialog).findByRole("button", { name: "Think with it" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Give it coding work" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "See with it" })).toBeNull();
  });

  it("a Windows voice is picked by name", async () => {
    const user = start("connections/voice");
    await user.click(await screen.findByRole("button", { name: /^Windows voices/ }));
    const dialog = await screen.findByRole("dialog", { name: "Windows voices" });
    await user.click(await within(dialog).findByRole("button", { name: /Windows voices voice/ }));
    await user.click(await screen.findByRole("option", { name: "Microsoft Zira" }));
    await user.click(within(dialog).getByRole("button", { name: "Speak to me" }));
    await waitFor(async () => expect((await invoke("state")).roles.speak).toBe("windows-voices:Microsoft Zira"));
  });

  it("keeps a model's licence in its detail sheet, not its store row", async () => {
    const user = start("connections/model");
    await user.click(within(await screen.findByRole("radiogroup", { name: "Where it runs" })).getByRole("radio", { name: "On this PC" }));
    const open = await screen.findByRole("button", { name: "Gemma 4 E4B details" });
    expect(within(open.closest(".srow")!).queryByText("Apache 2.0")).toBeNull();
    await user.click(open);
    const dialog = await screen.findByRole("dialog", { name: "Gemma 4 E4B" });
    expect(within(dialog).getByText("Apache 2.0")).toBeInTheDocument();
  });

  it("optional settings that are not keys wait under More options; the access key stays in view", async () => {
    const user = start("connections/app");
    await user.click(await screen.findByRole("button", { name: /^GitHub/ }));
    const dialog = await screen.findByRole("dialog", { name: "GitHub" });
    const more = within(dialog).getByText("More options").closest("details")!;
    expect(more).not.toHaveAttribute("open");
    expect(more).toContainElement(within(dialog).getByLabelText(/Address/));
    expect(more).not.toContainElement(within(dialog).getByLabelText(/Access key/));
    await user.click(within(dialog).getByText("More options"));
    expect(more).toHaveAttribute("open");
  });

  it("a connected tool server can change its read-only tools and keeps the rest", async () => {
    const user = start("connections/app");
    await user.click(await screen.findByRole("button", { name: /^Custom MCP server/ }));
    const dialog = await screen.findByRole("dialog", { name: "Custom MCP server" });
    await user.type(within(dialog).getByLabelText(/Command or address/), "npx my-server");
    await user.type(within(dialog).getByLabelText(/Read-only tools/), "search");
    await user.click(within(dialog).getByRole("button", { name: "Connect" }));
    // Connected: the first form is gone, the read-only list is still there to change.
    await waitFor(() => expect(within(dialog).queryByLabelText(/Command or address/)).toBeNull());
    const ro = await within(dialog).findByLabelText(/Read-only tools/);
    expect(ro).toHaveValue("search");
    await user.clear(ro);
    await user.type(ro, "search, list");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(async () => expect(await invoke("fields", { id: "custom-mcp" })).toEqual({ server: "npx my-server", read_only: "search, list" }));
  });
});
