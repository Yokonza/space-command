import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
  // A profile from before r33d: Standard (new people start with Full, see firstrun-r33d.test.tsx).
  await invoke("set", { path: "control.access", value: "standard" });
});

describe("Access setting", () => {
  it("from Standard, saves Full only after confirmation", async () => {
    location.hash = "settings/control";
    const user = userEvent.setup();
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );

    const group = await screen.findByRole("radiogroup", { name: "Access" });
    expect(within(group).getByRole("radio", { name: /Standard/ })).toHaveAttribute("aria-checked", "true");
    expect(within(group).getByText("Opens, reads, clicks and types at once, in the window you name or the one it opens.")).toBeInTheDocument();
    expect(within(group).getByText("Asks before it sends, deletes or pays without you naming it, and when anything is unclear.")).toBeInTheDocument();
    expect(within(group).getByText("Does what you ask at once, in any window or part of the screen, even a Buy or Delete you name.")).toBeInTheDocument();
    expect(within(group).getByText("Asks only before a command it wrote itself, or a payment you did not clearly name.")).toBeInTheDocument();

    // Our own dialog, not the browser's confirm box.
    await user.click(within(group).getByRole("radio", { name: /Full access/ }));
    const question = await screen.findByRole("dialog", { name: "Turn on Full access?" });
    expect(question).toHaveTextContent(/did not clearly name\. Stop always works, and your blocked apps stay blocked\./);
    await user.click(within(question).getByRole("button", { name: "Not now" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Turn on Full access?" })).toBeNull());
    expect((await invoke("state")).settings.control.access).toBe("standard");

    await user.click(within(group).getByRole("radio", { name: /Full access/ }));
    await user.click(within(await screen.findByRole("dialog", { name: "Turn on Full access?" })).getByRole("button", { name: "Turn on" }));
    await waitFor(async () => expect((await invoke("state")).settings.control.access).toBe("full"));

    await user.click(within(group).getByRole("radio", { name: /Standard/ }));
    await waitFor(async () => expect((await invoke("state")).settings.control.access).toBe("standard"));
    // It fades out for 0.16 s after the answer; the focus is back on the choice before that.
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Turn on Full access?" })).toBeNull());
  });
});
