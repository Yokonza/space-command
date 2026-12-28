import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

// First run, and the last try to get the local brain for this PC failed: the disk was full.
vi.hoisted(() => {
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({
      settings: {},
      first_run: true,
      downloads: { "qwen3.5-2b": { done: 0, total: 0, status: "failed", message: "The disk is full." } },
    }),
  );
});

import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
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
const roles = () => invoke("state").then((s) => s.roles);

describe("first run: choose how it thinks", () => {
  it("on this computer: after a failed download, Retry, progress, Ready, and Qwen 3.5 2B thinks, run by Space Command", async () => {
    const user = await start();
    expect(await screen.findByRole("radio", { name: /On this PC/ })).toHaveAttribute("aria-checked", "true");
    expect(await screen.findByText("Qwen 3.5 2B")).toBeInTheDocument();
    expect(screen.getByText(/Download failed: The disk is full/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("progressbar", { name: "Downloading Qwen 3.5 2B" })).toBeInTheDocument();
    expect(await screen.findByText("Ready to use", {}, { timeout: 8000 })).toBeInTheDocument();
    expect((await roles()).brain).toBe("this-pc:qwen3.5-2b");
  });

  it("connect a provider: connects, then the brain is a model of it", async () => {
    const user = await start();
    await user.click(await screen.findByRole("radio", { name: /Online, with a key/ }));
    await user.click(await screen.findByRole("button", { name: /^Provider/ }));
    await user.click(await screen.findByRole("option", { name: "OpenAI" }));
    await user.type(screen.getByLabelText("Key"), "sk-test");
    await user.click(screen.getByRole("button", { name: "Connect and test" }));
    const pick = await screen.findByRole("button", { name: "OpenAI model: gpt-4.1-mini" });
    await user.click(pick);
    await user.click(await screen.findByRole("option", { name: "gpt-4.1" }));
    await user.click(within(screen.getByRole("group", { name: "OpenAI" })).getByRole("button", { name: "Think with it" }));
    await waitFor(async () => expect((await roles()).brain).toBe("openai:gpt-4.1"));
  });
});
