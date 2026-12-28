import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false })));

import { AppProvider } from "../shared/store";
import { fake, type FoundAI, type SetupEnd } from "../shared/api";
import App from "./App";

const real = fake.run.bind(fake);
const LLAMA: FoundAI = { id: "llama-cpp", name: "llama.cpp", kind: "local", installed: true, state: "stopped", models: [{ id: "llama-cpp:a", name: "a" }, { id: "llama-cpp:b", name: "b" }], model: null };
const start = (hash: string, found: () => unknown = () => [], setup?: (a: { model?: string }) => Promise<SetupEnd>) => {
  const run = vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => (cmd === "ai_found" ? found() : cmd === "ai_setup" && setup ? setup(args as { model?: string }) : real(cmd, args)));
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return { run, user: userEvent.setup() };
};
afterEach(() => vi.restoreAllMocks());

describe("setup of an AI on this PC", () => {
  it("shows the steps as they come, keeps the model chosen, and a failure says why with one button", async () => {
    let end!: (r: SetupEnd) => void;
    const { run, user } = start("connections/model", () => [LLAMA], () => new Promise((r) => (end = r)));
    const row = await within(await screen.findByRole("region", { name: "Found on this PC" })).findByRole("group", { name: "llama.cpp" });
    expect(within(row).getByText("Installed")).toBeInTheDocument();
    await user.click(within(row).getByRole("button", { name: "llama.cpp model: Best for this PC" }));
    await user.click(await screen.findByRole("option", { name: "b" }));
    await user.click(within(row).getByRole("button", { name: "Set up: llama.cpp" }));
    expect(run).toHaveBeenCalledWith("ai_setup", { id: "llama-cpp", role: "brain", model: "llama-cpp:b" });
    fake.emit("ai-setup", { id: "ollama", step: "find", say: "Found Ollama." }); // another one's
    fake.emit("ai-setup", { id: "llama-cpp", step: "start", say: "Starting llama.cpp." });
    fake.emit("ai-setup", { id: "llama-cpp", step: "start", say: "Still starting." });
    expect(await within(row).findByText("Still starting.")).toBeInTheDocument();
    expect(within(row).getAllByRole("listitem")).toHaveLength(1);
    end({ ok: false, state: "stopped", say: "Setup could not be completed. That model file is not there any more.", can: "" });
    const no = await within(row).findByRole("alert");
    expect(no).toHaveTextContent(/^Setup could not be completedThat model file is not there any more\. Choose another model\.Try again$/);
    expect(within(row).getAllByRole("button").map((b) => b.textContent)).toEqual(["b", "Try again"]);
    await user.click(within(no).getByRole("button"));
    expect(run).toHaveBeenLastCalledWith("ai_setup", { id: "llama-cpp", role: "brain", model: "llama-cpp:b" });
  });

  const CODEX: FoundAI = { ...LLAMA, id: "codex", name: "Codex", kind: "account", state: "ready", models: [] };
  const OLLAMA: FoundAI = { ...LLAMA, id: "ollama", name: "Ollama", models: [] };
  const no = (can: string): SetupEnd => ({ ok: false, state: "stopped", say: "Setup could not be completed. No.", can });
  /** Sets `f` up, which fails with `can`; the one button that is offered. */
  const failing = async (f: FoundAI, can: string) => {
    const { run, user } = start("connections/model", () => [f], async () => no(can));
    await user.click(await screen.findByRole("button", { name: `Set up: ${f.name}` }));
    return { run, user, button: within(await screen.findByRole("alert")).getByRole("button") };
  };
  const setups = (run: { mock: { calls: unknown[][] } }) => run.mock.calls.filter(([c]) => c === "ai_setup");

  it("no model listed: the app picks one, and after a sign-in the same button goes on", async () => {
    const { run, user, button } = await failing(CODEX, "sign_in");
    expect(setups(run)).toEqual([["ai_setup", { id: "codex", role: "brain" }]]);
    expect(button).toHaveTextContent("Try again");
    await user.click(button);
    expect(setups(run)).toHaveLength(2);
  });

  it("a local AI not chosen yet starts with the model that fits best, not with the first one", async () => {
    const { run } = await failing(LLAMA, "");
    expect(setups(run)).toEqual([["ai_setup", { id: "llama-cpp", role: "brain" }]]);
  });

  it("the maker's page is one button", async () => {
    const { run, user, button } = await failing(OLLAMA, "open:https://ollama.com/download");
    expect(button).toHaveTextContent("Get Ollama");
    await user.click(button);
    expect(run).toHaveBeenCalledWith("open_docs", { url: "https://ollama.com/download" });
  });

  it("a missing model is one download, and the setup goes on when it is there", async () => {
    const { run, user, button } = await failing(OLLAMA, "download:ollama-qwen3.5-4b");
    expect(button).toHaveTextContent("Download");
    await user.click(button);
    expect(run).toHaveBeenCalledWith("download", { id: "ollama-qwen3.5-4b" });
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(/^Downloading /)); // no longer a failure
    await waitFor(() => expect(setups(run)).toHaveLength(2), { timeout: 9000 });
  }, 12000);

  it("a second setup ends the first, which then shows no failure", async () => {
    const ends: ((r: SetupEnd) => void)[] = [];
    const { user } = start("connections/model", () => [LLAMA, OLLAMA], () => new Promise((r) => ends.push(r)));
    await user.click(await screen.findByRole("button", { name: "Set up: llama.cpp" }));
    await user.click(screen.getByRole("button", { name: "Set up: Ollama" }));
    ends[0](no(""));
    await waitFor(() => expect(screen.getByRole("button", { name: "Set up: llama.cpp" })).toBeEnabled());
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("a model file run by Space Command itself reads as Running", async () => {
    start("connections/model", () => [{ ...LLAMA, state: "running", model: "file:C:\\m\\a.gguf", models: [{ id: "file:C:\\m\\a.gguf", name: "a" }] }]);
    await real("choose", { role: "brain", id: "this-pc:a" });
    const row = await screen.findByRole("group", { name: "llama.cpp" });
    expect(await within(row).findByText("Running")).toBeInTheDocument();
    expect(within(row).queryByRole("button")).toBeNull();
  });

  it("the look at this PC failed: says so and looks again", async () => {
    let bad = true;
    const { user } = start("connections/model", () => { if (bad) throw new Error("no"); return [LLAMA]; });
    const sec = await screen.findByRole("region", { name: "Found on this PC" });
    await within(sec).findByText("Could not look for AIs on this PC.");
    bad = false;
    await user.click(within(sec).getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("group", { name: "llama.cpp" })).toBeInTheDocument();
  });

  it("its sheet sets it up too, and the drawing follows: testing, then not connected", async () => {
    let end!: (r: SetupEnd) => void;
    const { user } = start("connections/model", () => [LLAMA], () => new Promise((r) => (end = r)));
    await screen.findByRole("group", { name: "llama.cpp" });
    await user.click(screen.getByRole("button", { name: /^llama\.cpp Use an AI|^llama\.cppUse an AI/ }));
    const dialog = await screen.findByRole("dialog", { name: "llama.cpp" }), way = () => dialog.querySelector(".join")!.getAttribute("data-state");
    expect(way()).toBe("rest");
    expect(within(dialog).queryByRole("button", { name: "Connect" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Set up: llama.cpp" }));
    expect(way()).toBe("busy");
    end({ ok: false, state: "stopped", say: "No.", can: "" });
    await waitFor(() => expect(way()).toBe("bad"));
  });
});

describe("the way Home", () => {
  const at = (name: string) => screen.findByRole("main", { name });
  it("every page but Home has a cross that leads there, and so does Escape when nothing is open", async () => {
    const { user } = start("memory");
    await at("Memory");
    await user.click(screen.getByRole("button", { name: "Close, back to Home" }));
    await at("Home");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Close, back to Home" })).toBeNull());
    await user.click(screen.getByRole("button", { name: "Work" }));
    await at("Work");
    await user.keyboard("{Escape}");
    await at("Home");
  });

  it("Escape first closes what is open: a menu, a search, a sheet; only then the page", async () => {
    const { user } = start("connections/app");
    await user.click(await screen.findByRole("button", { name: /^Show:/ }));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    await at("Connections");
    await user.type(screen.getByRole("searchbox"), "git");
    await user.keyboard("{Escape}");
    await at("Connections");
    await user.click(screen.getByRole("button", { name: /^GitHub/ }));
    await screen.findByRole("dialog");
    (document.activeElement as HTMLElement).blur(); // the focused button was replaced: the sheet hears the key on the document
    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await at("Connections");
    fireEvent.keyDown(document.body, { key: "Escape" });
    await at("Home");
  });

  it("closing the settings leads Home from any page", async () => {
    const { user } = start("memory");
    await at("Memory");
    await user.click(screen.getByRole("button", { name: "Settings" }));
    await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Close" }));
    await at("Home");
  });
});
