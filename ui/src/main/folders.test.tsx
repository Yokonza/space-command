import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

describe("folder access (idea 5)", () => {
  it("sets Always, Ask or Never per folder in Settings, Privacy, and adds a folder", async () => {
    location.hash = "settings/privacy";
    const user = userEvent.setup();
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "More" })); // r33v: folded away on day one
    const docs = await within(dialog).findByRole("radiogroup", { name: "Access to Documents" });
    expect(within(docs).getByRole("radio", { name: "Ask" })).toHaveAttribute("aria-checked", "true");
    await user.click(within(docs).getByRole("radio", { name: "Never" }));
    await waitFor(async () => expect((await invoke("state")).settings.privacy.never).toEqual(["Documents"]));
    await user.type(within(dialog).getByRole("textbox", { name: "Add a folder" }), "D:\\Work\\{Enter}");
    await waitFor(async () => expect((await invoke("state")).settings.privacy.folders).toEqual(["D:\\Work"]));
    const work = await within(dialog).findByRole("radiogroup", { name: "Access to D:\\Work" });
    await user.click(within(work).getByRole("radio", { name: "Always" }));
    await waitFor(async () => expect((await invoke("state")).settings.privacy.always).toEqual(["D:\\Work"]));
  });

  it("lists who got what: the seeing AI's pictures apart from the brain's calls, with their size (r33w)", async () => {
    location.hash = "settings/privacy";
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const list = await screen.findByRole("list", { name: "Who gets what" });
    await within(list).findByText("Sent to the seeing AI (gpt-4o): text and a picture, 84 KB");
    expect(within(list).getByText("Sent to Claude: text only, 3 KB")).toBeInTheDocument();
  });
});
