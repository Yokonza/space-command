import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: true, connections: { "claude-code": { status: "installed", message: "" } } })));

import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import App from "./App";
import { toAI } from "./setup.helper";

const start = async () => {
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  const user = userEvent.setup();
  await toAI(user);
  return user;
};

describe("r33d first run", () => {
  it("what is on this PC comes first: Claude is set up with one press, Codex is installed after a yes and then set up", async () => {
    const run = vi.spyOn(fake, "run");
    const user = await start();
    const cards = await screen.findByRole("region", { name: "Found on this PC" });
    expect(cards.compareDocumentPosition(screen.getByRole("radiogroup", { name: "Where the AI runs" })) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    await user.click(await within(cards).findByRole("button", { name: "Set up: Claude Code" }));
    await waitFor(async () => expect((await invoke("state")).roles.brain).toBe("claude-code:haiku"));
    await user.click(await within(cards).findByRole("button", { name: "Install: Codex" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Codex?" });
    expect(within(dialog).getByText(/From OpenAI, the official way/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(run).toHaveBeenCalledWith("install_agent", { id: "codex" });
    await waitFor(() => expect(run).toHaveBeenCalledWith("ai_setup", { id: "codex", role: "brain" }));
    await waitFor(async () => expect((await invoke("state")).roles.brain).toBe("codex"));
  });

  it("a new person starts in Act with Full access, and both kinds say what they do and when they ask", async () => {
    const user = await start();
    await user.click(await screen.findByRole("button", { name: "Back" }));
    const access = await screen.findByRole("radiogroup", { name: "Access" });
    expect(within(access).getByRole("radio", { name: /^Full access/ })).toHaveAttribute("aria-checked", "true");
    expect(within(access).getAllByText(/^Asks /)).toHaveLength(2);
    expect(within(access).getByText(/^Does what you ask at once/)).toBeInTheDocument();
    expect(screen.queryByText("When should it ask you?")).toBeNull();
    await user.click(within(access).getByRole("radio", { name: /^Standard/ }));
    expect(await screen.findByText("When should it ask you?")).toBeInTheDocument();
    expect((await invoke("state")).settings.control).toMatchObject({ mode: "act", access: "standard" });
  });
});
