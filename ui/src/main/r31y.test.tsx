import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

// r31y: Ollama and OpenAI both work; no brain is chosen yet.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({
      settings: {},
      first_run: false,
      connections: {
        ollama: { status: "ready", message: "Connection works" },
        openai: { status: "ready", message: "Connection works" },
      },
    }),
  );
});

import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import App from "./App";
import { downloads } from "./catalog";

const real = fake.run.bind(fake);
/** The fake app, with some commands answered by `over`. */
const answer = (over: Record<string, (a: unknown) => unknown>) =>
  vi
    .spyOn(fake, "run")
    .mockImplementation(async (cmd: string, args: unknown) =>
      cmd in over ? over[cmd](args) : real(cmd, args),
    );
const show = (hash: string) => {
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};
const onThisPC = async (user: ReturnType<typeof show>) =>
  user.click(await screen.findByRole("radio", { name: /On this PC/ }));

afterEach(() => vi.restoreAllMocks());

// First: the tests below choose a brain, and the fake keeps it.
describe("r31y: who chooses the brain", () => {
  it("a local connection is left to the app; a cloud one still picks its cheap model", async () => {
    const user = show("connections/model");
    await user.click(await screen.findByRole("button", { name: /^Ollama/ }));
    await within(await screen.findByRole("dialog")).findByRole("button", { name: /Ollama model/ });
    await new Promise((r) => setTimeout(r, 200));
    expect((await invoke("state")).roles.brain).toBeNull();
    await user.keyboard("{Escape}");
    await user.click(await screen.findByRole("button", { name: /^OpenAI/ }));
    await waitFor(async () =>
      expect((await invoke("state")).roles.brain).toBe("openai:gpt-4.1-mini"),
    );
  });
});

describe("r31y: what is already on this PC", () => {
  it("voice: a folder of the person's own models is looked through, and Use says what was brought in", async () => {
    const run = answer({
      pick_folder: () => "E:\\My voices",
      use_found: () => "Found Piper Lessac medium. It is ready.",
    });
    const user = show("connections/voice");
    await onThisPC(user);
    await user.click(await screen.findByRole("button", { name: "Choose a folder" }));
    expect(run).toHaveBeenCalledWith("scan_models", { folder: "E:\\My voices" });
    await user.click(await screen.findByRole("button", { name: "Use en_US-lessac-medium" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Found Piper Lessac medium. It is ready.");
    expect(screen.queryByText("Qwen3.5-4B-Q4_K_M")).toBeNull(); // brain models show under AI models
  });

  it("AI models: Add your own model finds a GGUF file, Use makes it the brain, and one that cannot act says why", async () => {
    answer({ pick_folder: () => "D:\\models" });
    const user = show("connections/model");
    await onThisPC(user);
    await user.click(await screen.findByRole("button", { name: "Choose a folder" }));
    expect(await screen.findByText(/sees pictures/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Use tinyllama-chat" })).toBeDisabled();
    expect(screen.getByText("It cannot use tools, so it cannot act for you. It can only chat. Choose another model.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Use Qwen3.5-4B-Q4_K_M" }));
    expect(await screen.findByRole("status")).toHaveTextContent("Qwen3.5-4B-Q4_K_M thinks for you now.");
    expect((await invoke("state")).roles.brain).toBe("this-pc:Qwen3.5-4B-Q4_K_M");
  });
});

describe("r32c: what the folder had is said with the page's names", () => {
  it("catalog ids in the app's sentence become the names the page shows", async () => {
    answer({
      pick_folder: () => "E:\\My voices",
      use_found: () => "Found moonshine-tiny-int8, piper-lessac-medium. They are ready to use.",
    });
    const user = show("connections/voice");
    await onThisPC(user);
    await user.click(await screen.findByRole("button", { name: "Choose a folder" }));
    await user.click(await screen.findByRole("button", { name: "Use en_US-lessac-medium" }));
    const piper = downloads.find((d) => d.id === "piper-lessac-medium")!.name;
    expect(await screen.findByRole("status")).toHaveTextContent(`Found Moonshine tiny INT8, ${piper}. They are ready to use.`);
  });
});
