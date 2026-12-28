import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: true })));

import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import { KeyRecorder } from "../shared/ui";
import App from "./App";
import { toAI } from "./setup.helper";

const settings = () => invoke("state").then((s) => s.settings);

describe("first run: Let me speak", () => {
  it("Off turns the talk key off and is remembered; On brings the default key back", async () => {
    const { unmount } = render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const user = userEvent.setup();
    await toAI(user);
    await user.click(await screen.findByRole("button", { name: /^(Continue$|Download · )/ }));
    const sw = await screen.findByRole("switch", { name: "Let me speak" });
    expect(sw).toHaveAttribute("aria-checked", "true");
    await invoke("set", { path: "voice.mode", value: "toggle" });
    await user.click(sw);
    await waitFor(async () => expect((await settings()).keys.talk).toBe(""));
    expect((await settings()).voice.mode).toBe("hold");
    expect(sw).toHaveAttribute("aria-checked", "false");
    await user.click(sw);
    await waitFor(async () => expect((await settings()).keys.talk).toBe("rightctrl"));
    expect(sw).toHaveAttribute("aria-checked", "true");
    unmount();
  });

  it("keeps the footer at the current step's content width", async () => {
    render(<AppProvider><App /></AppProvider>);
    const user = userEvent.setup();
    const footer = () => document.querySelector(".fr-foot")!;
    await toAI(user);
    expect(footer()).not.toHaveClass("narrow");
    await user.click(screen.getByRole("button", { name: /^(Continue$|Download · )/ }));
    expect(footer()).toHaveClass("narrow");
    await user.click(screen.getByRole("button", { name: /^(Continue$|Download · )/ }));
    expect(footer()).toHaveClass("narrow");
    for (let i = 0; i < 2; i++) await user.click(screen.getByRole("button", { name: "Back" }));
    expect(footer()).not.toHaveClass("narrow");
  });

  it("an empty talk key reads Off, and a new one can be set", async () => {
    const set = vi.fn();
    render(<KeyRecorder label="Talk shortcut" value="" onChange={set} />);
    const b = screen.getByRole("button", { name: "Talk shortcut: Off" });
    expect(b).toHaveTextContent("Off");
    const user = userEvent.setup();
    await user.click(b);
    await user.keyboard("{Control>}{Alt>}k{/Alt}{/Control}");
    expect(set).toHaveBeenCalledWith("ctrl+alt+k");
  });
});
