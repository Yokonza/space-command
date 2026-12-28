import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

const start = async (hash = "") => {
  location.hash = hash;
  const user = userEvent.setup();
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  await screen.findByRole("navigation", { name: "Main" });
  return user;
};

describe("Space Command main window", () => {
  it("says plainly when no AI is chosen, and shows a notice while paused", async () => {
    const brain = (await invoke("state")).roles.brain;
    const user = await start("home");
    expect(await screen.findByText(brain ? "Ready" : "No AI chosen")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Pause" }));
    const note = await screen.findByText(/Paused. It will not act/);
    await user.click(within(note.parentElement!).getByRole("button", { name: "Resume" }));
    await waitFor(() => expect(screen.queryByText(/Paused. It will not act/)).toBeNull());
  });

  it("changes a setting and applies it", async () => {
    const user = await start("settings/look");
    const dialog = await screen.findByRole("dialog");
    const glass = within(dialog).getByRole("switch", { name: "Glass" });
    expect(glass).toHaveAttribute("aria-checked", "true");
    await user.click(glass);
    await waitFor(() => expect(document.documentElement.dataset.glass).toBe("off"));
    expect((await invoke("state")).settings.look.glass).toBe(false);
    await user.click(within(dialog).getByRole("radio", { name: "Dusk" }));
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("purple"));
  });

  it("sets when to ask from the Control page", async () => {
    const user = await start("settings/control");
    await user.click(await screen.findByRole("radio", { name: /^Standard/ })); // Full access replaces the choice (r41)
    const group = await screen.findByRole("radiogroup", { name: "When to ask you" });
    expect(within(group).getByRole("radio", { name: /Ask before serious things/ })).toHaveAttribute("aria-checked", "true");
    await user.click(within(group).getByRole("radio", { name: /Ask every time/ }));
    await waitFor(async () => expect((await invoke("state")).settings.control.trust).toBe("always"));
  });

  it("keeps what it did in one place, History, with no dead-end Receipts tab in Work", async () => {
    const user = await start("work");
    expect(screen.queryByRole("radio", { name: "Receipts" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "History" }));
    expect(await screen.findByRole("main", { name: "History" })).toBeInTheDocument();
    expect(await screen.findByText("Put the links to my design notes into today's brief")).toBeInTheDocument();
  });

  it("searches connections", async () => {
    const user = await start("connections");
    expect(await screen.findByRole("button", { name: /^Obsidian/ })).toBeInTheDocument();
    await user.type(screen.getByRole("searchbox", { name: "Search apps" }), "pull request");
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Obsidian/ })).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: /^GitHub/ })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("button", { name: /^Obsidian/ })).toBeInTheDocument();
  });

  it("opens and closes a sheet by keyboard and returns focus", async () => {
    const user = await start("connections");
    const card = await screen.findByRole("button", { name: /^GitHub/ });
    card.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "GitHub" });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(document.activeElement).toBe(card);
  });

  it("walks every settings section without breaking", async () => {
    const user = await start("settings/general");
    const dialog = await screen.findByRole("dialog");
    for (const name of ["Look", "Character and captions", "Voice", "Shortcuts", "Control and safety", "Privacy", "Limits", "About"]) {
      await user.click(within(dialog).getByRole("button", { name }));
      expect(await within(dialog).findByRole("heading", { name, level: 3 })).toBeInTheDocument();
    }
  });

  it("says when another app holds a shortcut and offers a free one", async () => {
    const user = await start("settings/shortcuts");
    const dialog = await screen.findByRole("dialog");
    await invoke("set", { path: "keys.talk", value: "ctrl+alt+space" }); // the app reports it taken on this PC
    expect(await within(dialog).findByText(/Another app on this PC already uses Ctrl\+Alt\+Space/)).toBeInTheDocument();
    await user.click(within(dialog).getAllByRole("button", { name: /^Use / })[0]);
    expect((await invoke("state")).settings.keys.talk).toBe("ctrl+shift+space");
  });
});
