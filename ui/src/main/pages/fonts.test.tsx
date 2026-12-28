import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it, vi } from "vitest";
import { AppProvider } from "../../shared/store";
import { invoke } from "../../shared/api";
import App from "../App";

// jsdom has no FontFace or document.fonts; record what the page registers.
const added: string[] = [];
beforeAll(async () => {
  vi.stubGlobal(
    "FontFace",
    class {
      constructor(public family: string) {}
      load = () => Promise.resolve(this);
    },
  );
  Object.defineProperty(document, "fonts", { configurable: true, value: { add: (f: { family: string }) => added.push(f.family), ready: Promise.resolve() } });
  await invoke("set", { path: "first_run", value: false });
  await invoke("font_import", { name: "My Brand.ttf", data: [0, 1, 0, 0] });
});

it("the caption font list has every bundled font and saved fonts, and saved fonts get registered", async () => {
  location.hash = "settings/character";
  const user = userEvent.setup();
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  await waitFor(() => expect(added).toContain("My Brand"));
  await user.click(await screen.findByRole("button", { name: /^Caption font:/ }));
  const list = await screen.findByRole("listbox", { name: "Caption font" });
  // Saved fonts reach the list a moment after they are registered.
  await within(list).findByRole("option", { name: "My Brand" });
  const names = within(list).getAllByRole("option").map((o) => o.textContent);
  expect(names).toEqual(expect.arrayContaining(["Geist", "Instrument Serif", "Outfit", "My Brand"]));
});
