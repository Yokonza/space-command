import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

// r36l: OpenAI's live voice has a key that works.
vi.hoisted(() => {
  localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false, connections: { "openai-live": { status: "ready", message: "" } } }));
});

import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

const start = (hash: string) => {
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};

describe("r36l live voice", () => {
  it("is chosen in Connections, says it is new, and can be turned off again", async () => {
    const user = start("connections/voice");
    await user.click(await screen.findByRole("button", { name: /^Live voice: OpenAI/ }));
    const dialog = await screen.findByRole("dialog", { name: "Live voice: OpenAI" });
    expect(within(dialog).getByText(/New, not yet tried with a real account\./)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Use for live voice" }));
    await waitFor(async () => expect((await invoke("state")).settings.voice.live).toBe("openai-live"));
    await user.click(await within(dialog).findByRole("button", { name: "Used for live voice" }));
    await waitFor(async () => expect((await invoke("state")).settings.voice.live).toBe(""));
    expect(within(dialog).queryByRole("button", { name: /Live voice: Gemini/ })).toBeNull();
  });

  it("shows in Voice settings, off by default, with the same honest note", async () => {
    start("settings/voice");
    expect(await screen.findByRole("button", { name: "Live voice: Off" })).toBeInTheDocument();
    expect(screen.getByText(/Off: the voice on this PC hears and speaks.*New, not yet tried with a real account\./)).toBeInTheDocument();
  });

  it("is named in What can I say?, with the honest note", async () => {
    const { SaySheet: Say } = await import("./Say");
    render(<Say open onClose={() => {}} onTry={() => {}} />);
    expect(await screen.findByText(/Live voice: talk with OpenAI or Gemini.*New, not yet tried with a real account\./)).toBeInTheDocument();
  });
});
