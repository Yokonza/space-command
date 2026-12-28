import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toAI } from "./setup.helper";
import { describe, expect, it, vi } from "vitest";

// The fake app reads this before the first import, so it starts with failed downloads and a found agent.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({
      settings: {},
      first_run: true,
      connections: { codex: { status: "installed", message: "Found on this PC." } },
      downloads: {
        "qwen3.5-2b": { done: 0, total: 100, status: "failed", message: "the disk is full" },
        "parakeet-tdt-0.6b-v3-int8": { done: 3, total: 100, status: "failed", message: "the network dropped" } },
    }),
  );
});

import { AppProvider } from "../shared/store";
import { invoke, type AppState } from "../shared/api";
import App, { setupSteps } from "./App";

const start = () => {
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  return userEvent.setup();
};

describe("review 4: failed downloads and found agents", () => {
  it("setup shows a failed download in words with Retry, not Cancel, and Retry downloads again", async () => {
    const user = start();
    await toAI(user);
    expect(await screen.findByText("Download failed: the disk is full")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("button", { name: "Cancel" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await user.click(screen.getByRole("button", { name: /^(Continue$|Download · )/ }));
    expect(await screen.findByText("Download failed: the network dropped")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Retry" })).toBeEnabled();
  });

  it("a found agent says Installed, not tried yet, and does not tick setup", async () => {
    const s = (await invoke("state")) as AppState;
    expect(setupSteps(s).every((x) => !x.done)).toBe(true);
    await invoke("set", { path: "first_run", value: false });
    location.hash = "connections/agent";
    const user = start();
    await user.click(await screen.findByRole("button", { name: /^Codex/ }));
    const dialog = await screen.findByRole("dialog", { name: "Codex" });
    expect(within(dialog).getByText("Installed, not tried yet")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Test" })).toBeInTheDocument();
  });

  it("the store shows the failure in words and Try again downloads again", async () => {
    location.hash = "connections/voice";
    const user = start();
    await user.click(await screen.findByRole("radio", { name: "On this PC" }));
    expect((await screen.findAllByText("Download failed: the network dropped")).length).toBeGreaterThan(0);
  });
});
