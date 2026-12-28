import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => {
  localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: true }));
});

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

describe("first run review 17", () => {
  it("selects the downloaded thinking AI after leaving the download step", async () => {
    const user = await start();
    await user.click(await screen.findByRole("button", { name: "Download" }));
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByRole("heading", { name: "Set up voice" })).toBeInTheDocument();
    await waitFor(async () => expect((await invoke("state")).roles.brain).toBe("this-pc:qwen3.5-2b"), { timeout: 8000 });
  });

  it("clears the key and connect result when switching providers", async () => {
    const run = vi.spyOn(fake, "run");
    const user = await start();
    await user.click(await screen.findByRole("radio", { name: /Online, with a key/ }));
    await user.click(await screen.findByRole("button", { name: /^Provider/ }));
    await user.click(await screen.findByRole("option", { name: "OpenAI" }));
    await user.type(screen.getByLabelText("Key"), "old-secret");
    await user.click(screen.getByRole("button", { name: "Connect and test" }));
    expect(await screen.findByText("Connection works.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Provider/ }));
    await user.click(await screen.findByRole("option", { name: "Anthropic Claude" }));
    expect(screen.getByLabelText("Key")).toHaveValue("");
    expect(screen.queryByText("Connection works.")).not.toBeInTheDocument();

    await user.type(screen.getByLabelText("Key"), "new-secret");
    await user.click(screen.getByRole("button", { name: "Connect and test" }));
    expect(await screen.findByText("Connection works.")).toBeInTheDocument();
    expect(run).toHaveBeenCalledWith("connect", { id: "anthropic", fields: { api_key: "new-secret" } });
    expect(run).not.toHaveBeenCalledWith("connect", { id: "anthropic", fields: { api_key: "old-secret" } });
  });
});
