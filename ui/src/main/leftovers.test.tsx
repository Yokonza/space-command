import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { defaults, invoke, type AppState } from "../shared/api";
import { micStep } from "../shared/mic";
import { later } from "../shared/ui";
import App, { setupSteps, titleStatus } from "./App";
import { afterUse, screenOnly } from "./pages/Connections";
import { isLight, localBrain, VOICE, voicePicks } from "./pages/FirstRun";
import { connectors } from "./catalog";

const state = (over: Partial<AppState> = {}): AppState => ({
  version: "0", paused: false, hidden: false, controlling: false, first_run: false,
  roles: { brain: null, vision: null, hear: null, speak: null, code: null },
  connections: {}, downloads: {}, settings: JSON.parse(JSON.stringify(defaults)), ...over,
});

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

const start = async (hash: string) => {
  location.hash = hash;
  const user = userEvent.setup();
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  await screen.findByRole("navigation", { name: "Main" });
  return user;
};

describe("UI leftovers", () => {
  afterEach(() => vi.useRealTimers());

  it("mic follows the talk mode: hold talks while pressed, toggle flips on press", () => {
    expect(micStep("hold", "down", false)).toBe(true);
    expect(micStep("hold", "up", true)).toBe(false);
    expect(micStep("hold", "up", false)).toBeNull();
    expect(micStep("toggle", "down", false)).toBe(true);
    expect(micStep("toggle", "up", true)).toBeNull();
    expect(micStep("toggle", "down", true)).toBe(false);
    expect(micStep("hands_free", "down", true)).toBe(false);
  });

  it("chooses the downloaded voice pair only for empty roles", () => {
    const downloads = { "moonshine-base-v2": { done: 1, total: 1, status: "ready" as const }, "kokoro-multi-lang-v1_1": { done: 1, total: 1, status: "installing" as const } };
    expect(voicePicks(state({ downloads }))).toEqual([["hear", "moonshine-base-v2"]]);
    expect(voicePicks(state({ downloads, roles: { ...state().roles, hear: "other" } }))).toEqual([]);
  });

  it("every PC hears with Moonshine and speaks with Piper medium: Parakeet or Kokoro alone take the app over 1.1 GB", () => {
    expect([isLight("auto", 8192), isLight("auto", 32768), isLight("auto", 0), isLight("on", 32768), isLight("off", 4096)]).toEqual([true, false, false, true, false]);
    const ready = { done: 1, total: 1, status: "ready" as const };
    const downloads = { "parakeet-tdt-0.6b-v3-int8": ready, "moonshine-base-v2": ready, "kokoro-multi-lang-v1_1": ready, "piper-kristin-medium": ready };
    expect(voicePicks(state({ downloads }))).toEqual([["hear", "moonshine-base-v2"], ["speak", "piper-kristin-medium"]]);
    expect(VOICE).toEqual(["moonshine-base-v2", "piper-kristin-medium"]);
  });

  it("first run offers one Qwen 3.5 that Space Command runs itself, by the card's and the PC's memory", () => {
    // Without a graphics card the processor does the work: the smallest answers soonest.
    expect([4096, 8192, 16384, 0].map((r) => localBrain(r).id)).toEqual(["qwen3.5-2b", "qwen3.5-2b", "qwen3.5-2b", "qwen3.5-2b"]);
    expect(localBrain(16384, false, 4096).id).toBe("qwen3.5-4b");
    // our PC: Arc B580 12,288 MB + 32,415 MB RAM
    expect([3500, 8192, 12288].map((v) => localBrain(32415, false, v).id)).toEqual(["qwen3.5-4b", "qwen3.5-4b", "qwen3.5-4b"]);
    expect(localBrain(16384, true, 12288).id).toBe("qwen3.5-2b"); // light mode on: the smallest
    expect(localBrain(32415, false, 12288).files.length).toBe(2); // the model and its vision part, no Ollama
  });

  it("the top leads to the AI models when the chosen AI cannot answer, and is plain words when it can", async () => {
    const brain = (await invoke("state")).roles.brain, why = "Only this PC: choose a local AI";
    await invoke("choose", { role: "brain", id: "anthropic:claude-sonnet-5" });
    await invoke("set", { path: "privacy.device_only", value: true });
    const user = await start("home");
    await user.click(await screen.findByRole("button", { name: why }));
    expect(location.hash).toBe("#connections/model");
    await act(() => invoke("set", { path: "privacy.device_only", value: false }));
    await waitFor(() => expect(screen.queryByRole("button", { name: why })).toBeNull());
    expect(document.querySelector(".tb-idle")).toHaveTextContent("Ready");
    if (brain) await invoke("choose", { role: "brain", id: brain });
  });

  it("title bar says a cloud AI cannot answer with Only this PC on", () => {
    const cloud = connectors.find((c) => c.kind === "model" && !c.local)!.id;
    const s = state({ roles: { ...state().roles, brain: cloud } });
    expect(titleStatus(s)).toBe("Ready");
    s.settings.privacy.device_only = true;
    expect(titleStatus(s)).toBe("Only this PC: choose a local AI");
    expect(titleStatus({ ...s, roles: { ...s.roles, brain: "qwen-local" } })).toBe("Ready");
    const here = (status: "offline" | "ready") => titleStatus({ ...s, roles: { ...s.roles, brain: "this-pc:qwen3.5-2b" }, connections: { "this-pc": { status, message: "" } } });
    expect([here("offline"), here("ready")]).toEqual(["Your AI needs attention", "Ready"]);
    expect(titleStatus({ ...s, paused: true })).toBe("Paused");
    // It said "Ready" while a task sat waiting for a yes.
    expect(titleStatus(s, true)).toBe("Waiting for your answer");
    expect(titleStatus({ ...s, paused: true }, true)).toBe("Paused");
  });

  it("setup steps open the right tab, and a model connection does not tick Connect an app", () => {
    const model = connectors.find((c) => c.kind === "model" && c.fields.length)!.id;
    const steps = setupSteps(state({ connections: { [model]: { status: "ready", message: "" } } }));
    expect(steps.map((s) => s.tab)).toEqual(["model", "voice", "app"]);
    expect(steps[2].done).toBe(false);
    expect(screenOnly(connectors.find((c) => c.id === "obsidian")!)).toBe(true);
    expect(screenOnly(connectors.find((c) => c.id === "github")!)).toBe(false);
  });

  it("says a seeing model still needs a thinking AI", () => {
    expect(afterUse("vision", state().roles)).toMatch(/thinking AI is still needed/);
    expect(afterUse("vision", { ...state().roles, brain: "x" })).toBeNull();
    expect(afterUse("hear", state().roles)).toBeNull();
  });

  it("deletes only after the undo time, and never once undone", () => {
    vi.useFakeTimers();
    const a = vi.fn(), b = vi.fn();
    later(a);
    const undo = later(b);
    vi.advanceTimersByTime(5900);
    undo();
    vi.advanceTimersByTime(200);
    expect(a).toHaveBeenCalledOnce();
    expect(b).not.toHaveBeenCalled();
  });

  it("a failed first connect offers Try again, not Reconnect or Disconnect; screen apps work on screen", async () => {
    const user = await start("connections");
    await user.click(await screen.findByRole("button", { name: /^Obsidian/ }));
    expect(within(await screen.findByRole("dialog", { name: "Obsidian" })).getByText("Works on screen")).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /^GitHub/ }));
    const dialog = await screen.findByRole("dialog", { name: "GitHub" });
    await user.type(within(dialog).getByLabelText(/Access key/), "t");
    const field = within(dialog).getByLabelText(/Address/);
    await user.clear(field);
    await user.type(field, "bad");
    await user.click(within(dialog).getByRole("button", { name: "Connect" }));
    expect(await within(dialog).findByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Disconnect" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Remove" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Reconnect" })).toBeNull();
  });

  it("deep link opens Connections on the Voice tab; store search offers Show all", async () => {
    const user = await start("connections/voice");
    expect(await screen.findByRole("radio", { name: "Voice" })).toHaveAttribute("aria-checked", "true");
    await user.click(screen.getByRole("radio", { name: "On this PC" }));
    await user.type(screen.getByRole("searchbox"), "zzzz");
    await user.click(await screen.findByRole("button", { name: "Show all" }));
    expect(screen.getByRole("searchbox")).toHaveValue("");
  });

  it("Home while paused does not send", async () => {
    await invoke("pause", { on: true });
    const user = await start("home");
    await user.type(screen.getByRole("textbox", { name: "Ask Space Command" }), "hello{Enter}");
    expect(screen.getByRole("textbox", { name: "Ask Space Command" })).toHaveValue("hello");
    expect(screen.getByRole("button", { name: "Send (paused)" })).toBeDisabled();
    // Only a stop goes through: it takes back a shutdown that waits.
    await user.clear(screen.getByRole("textbox", { name: "Ask Space Command" }));
    await user.type(screen.getByRole("textbox", { name: "Ask Space Command" }), "stop");
    expect(screen.getByRole("button", { name: "Send" })).toBeEnabled();
    await user.type(screen.getByRole("textbox", { name: "Ask Space Command" }), "{Enter}");
    expect(screen.getByRole("textbox", { name: "Ask Space Command" })).toHaveValue("");
    await invoke("pause", { on: false });
  });
});
