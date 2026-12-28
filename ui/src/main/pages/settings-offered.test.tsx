// FUNC-001, FUNC-002: every choice the Settings page offers, collected by using every control. The app's
// test `every_choice_the_settings_page_offers_is_accepted` (app/src/store.rs) checks each against the one table.
// After changing a control, run `UPDATE_OFFERED=1 npx vitest run settings-offered` and commit the JSON.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
// @ts-expect-error The browser tsconfig does not include Node types.
import { readFileSync, writeFileSync } from "node:fs";
import { beforeAll, expect, it, vi } from "vitest";
import { AppProvider } from "../../shared/store";
import { fake, invoke } from "../../shared/api";
import { setLang } from "../../lang";
import App from "../App";

const FILE = "src/main/pages/settings-offered.json";
const SECTIONS = ["general", "look", "character", "voice", "control", "privacy", "web", "limits"];

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

it("collects every value the Settings page can send", { timeout: 300_000 }, async () => {
  const sent = new Map<string, [string, unknown]>();
  const run = fake.run.bind(fake);
  vi.spyOn(fake, "run").mockImplementation((cmd, args) => {
    const a = args as { path?: string; value?: unknown };
    if (cmd === "set" && a.path !== "first_run") sent.set(JSON.stringify([a.path, a.value]), [a.path!, a.value]);
    return run(cmd, args);
  });
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  for (const section of SECTIONS) {
    act(() => {
      location.hash = `settings/${section}`;
    });
    const dialog = await screen.findByRole("dialog");
    // The body swaps after the old section fades, so wait for its own title.
    await waitFor(() => expect(dialog.querySelectorAll(".set-title")).toHaveLength(1));
    await waitFor(() => expect(dialog.querySelector(".set-title")?.textContent?.toLowerCase()).toContain(section));
    // Lists the page asks for (microphones, open apps) arrive first.
    await act(() => new Promise((r) => setTimeout(r, 300)));
    // r33v: what is folded under More is offered too: open it first.
    for (const more of within(dialog).queryAllByRole("button", { name: "More", expanded: false })) fireEvent.click(more);
    await act(() => new Promise((r) => setTimeout(r, 100)));
    // "When to ask you" shows only with Standard access (r41).
    if (section === "control") fireEvent.click(within(dialog).getByRole("radio", { name: /^Standard/ }));
    if (section === "control") await within(dialog).findByRole("radiogroup", { name: "When to ask you" });
    for (const radio of within(dialog).queryAllByRole("radio")) fireEvent.click(radio);
    // Full access asks with our own dialog first.
    const yes = await screen.findByRole("button", { name: "Turn on" }, { timeout: 300 }).catch(() => null);
    if (yes) {
      fireEvent.click(yes);
      await waitFor(() => expect(screen.queryByRole("button", { name: "Turn on" })).toBeNull());
    }
    // "Most steps per task" has its slider only with Standard access: Full has its own limits (A1).
    if (section === "control") {
      fireEvent.click(within(dialog).getByRole("radio", { name: /^Standard/ }));
      await within(dialog).findByRole("slider", { name: "Most steps per task" });
    }
    for (const sw of within(dialog).queryAllByRole("switch")) (fireEvent.click(sw), fireEvent.click(sw));
    for (const range of dialog.querySelectorAll<HTMLInputElement>("input[type=range]")) {
      fireEvent.change(range, { target: { value: range.min } });
      fireEvent.change(range, { target: { value: range.max } });
    }
    // "Add an open app" adds a name to Never touch, which is free text.
    for (const select of [...dialog.querySelectorAll<HTMLButtonElement>("button[aria-haspopup=listbox]")].filter((b) => !b.ariaLabel?.startsWith("Add an open app"))) {
      fireEvent.click(select);
      const n = screen.getAllByRole("option").length;
      for (let i = 0; i < n; i++) {
        if (i) fireEvent.click(select);
        fireEvent.click(screen.getAllByRole("option")[i]);
      }
    }
    await act(() => setLang("en")); // the language of the app was one of the choices; it is kept by the ui itself
  }
  const offered = [...sent.values()].sort((a, b) => JSON.stringify(a).localeCompare(JSON.stringify(b)));
  const env = (globalThis as unknown as { process: { env: Record<string, string | undefined> } }).process.env;
  if (env.UPDATE_OFFERED) writeFileSync(FILE, JSON.stringify(offered, null, 1) + "\n");
  expect(offered).toEqual(JSON.parse(readFileSync(FILE, "utf8")));
});
