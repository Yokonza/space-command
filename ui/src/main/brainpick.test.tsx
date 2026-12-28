import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toAI } from "./setup.helper";
import { describe, expect, it, vi } from "vitest";

// Claude Code and Gemini CLI were found on this PC; nothing is chosen yet.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({
      settings: {},
      first_run: true,
      connections: { "claude-code": { status: "installed", message: "Found on this PC." }, "gemini-cli": { status: "installed", message: "Found on this PC." } },
    }),
  );
});

import { AppProvider } from "../shared/store";
import { invoke, type Status } from "../shared/api";
import App, { titleStatus } from "./App";
import { nameOf } from "./pages/Home";

const start = () => {
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};

const pick = async (user: ReturnType<typeof userEvent.setup>, where: HTMLElement, select: RegExp, option: string) => {
  await user.click(within(where).getByRole("button", { name: select }));
  await user.click(await screen.findByRole("option", { name: option }));
};

describe("a coding agent as the thinking AI", () => {
  it("names a model choice in plain words", () => {
    expect(nameOf("claude-code:haiku")).toBe("Claude Code (haiku)");
    expect(nameOf("claude-code")).toBe("Claude Code");
  });

  it("first run offers the agents found on this PC, with honest notes, and uses the model picked", async () => {
    const user = start();
    await toAI(user);
    // Claude Code stands at the top with what is on this PC; the others keep their own card.
    const top = await screen.findByRole("region", { name: "Found on this PC" });
    const claude = await within(top).findByRole("group", { name: "Claude Code" });
    expect(within(claude).getByText("Installed")).toBeInTheDocument();
    await user.click(await screen.findByRole("radio", { name: /Coding agent on this PC/ }));
    const panel = await screen.findByRole("group", { name: "Coding agents on this PC" });
    expect(within(panel).queryByText("Claude Code")).toBeNull();
    expect(within(panel).getByText(/A key works better/)).toBeInTheDocument();
    expect(within(panel).queryByText("Codex")).toBeNull();
    await pick(user, claude, /Claude Code model/, "haiku");
    await user.click(within(claude).getByRole("button", { name: "Set up: Claude Code" }));
    await waitFor(async () => expect((await invoke("state")).roles.brain).toBe("claude-code:haiku"));
    expect(await within(claude).findByText("Running")).toBeInTheDocument();
    expect(within(claude).queryByRole("button", { name: /^Set up/ })).toBeNull();
  });

  it("Connections > Agents: Think with it, with a model picker, shown in use; Home shows its status", async () => {
    await invoke("set", { path: "first_run", value: false });
    location.hash = "connections/agent";
    const user = start();
    await user.click(await screen.findByRole("button", { name: /^Claude Code/ }));
    const dialog = await screen.findByRole("dialog", { name: "Claude Code" });
    await waitFor(() => within(dialog).getByRole("button", { name: /Claude Code model/ }));
    await user.click(within(dialog).getByRole("button", { name: /Claude Code model/ }));
    for (const m of ["Its own default", "haiku", "sonnet", "opus"]) expect(screen.getByRole("option", { name: m })).toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: "sonnet" }));
    await user.click(within(dialog).getByRole("button", { name: "Think with it" }));
    await waitFor(async () => expect((await invoke("state")).roles.brain).toBe("claude-code:sonnet"));
    expect(await within(dialog).findByText("In use: Claude Code (sonnet)")).toBeInTheDocument();

    const s = await invoke("state"), as = (status: Status) => titleStatus({ ...s, connections: { ...s.connections, "claude-code": { status, message: "" } } });
    expect(titleStatus(s)).toBe("Ready");
    expect(as("installed")).toBe("Installed, not tried yet");
    expect(as("offline")).toBe("Your AI needs attention"); // it said Ready
  });
});
