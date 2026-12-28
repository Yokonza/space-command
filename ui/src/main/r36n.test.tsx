import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => {
  localStorage.setItem("sc.fake.v1", JSON.stringify({ first_run: false }));
});

import { AppProvider } from "../shared/store";
import { fake } from "../shared/api";
import App from "./App";
import { version } from "../../package.json";
import cargo from "../../../Cargo.toml?raw";

describe("updates by themselves (r36n)", () => {
  it("has the version of Cargo.toml", () => {
    expect(cargo).toContain(`\nversion = "${version}"`);
  });

  it("has a working switch, shows what is new and says plainly why Update now must wait", async () => {
    const run = fake.run.bind(fake);
    vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => {
      if (cmd === "update_ready") return { version: "9.0.0", notes: ["Faster replies.", "Fewer clicks."] };
      if (cmd === "update_now") throw new Error("Something is running now. The update waits until it ends.");
      return run(cmd, args);
    });
    location.hash = "settings/general";
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const u = userEvent.setup();
    const sw = await screen.findByRole("switch", { name: "Look for updates" });
    expect(sw).toHaveAttribute("aria-checked", "true");
    await u.click(sw);
    expect(sw).toHaveAttribute("aria-checked", "false");
    expect(await screen.findByText("Version 9.0.0 is ready")).toBeInTheDocument();
    expect(screen.getByText("Faster replies.")).toBeInTheDocument();
    await u.click(screen.getByRole("button", { name: "Update now" }));
    expect(await screen.findByText("Something is running now. The update waits until it ends.")).toBeInTheDocument();
  });

  it("a build that cannot look for updates says so instead of a switch that does nothing (r39b)", async () => {
    vi.restoreAllMocks();
    const run = fake.run.bind(fake);
    vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => (cmd === "update_ready" ? { off: "Updates start when Space Command is published." } : run(cmd, args)) as never);
    location.hash = "settings/general";
    cleanup();
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    expect(await screen.findByText("Updates start when Space Command is published.")).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "Look for updates" })).toBeNull();
  });
});
