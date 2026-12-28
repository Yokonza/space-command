import { afterEach, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Select } from "./ui";

afterEach(() => {
  document.documentElement.style.zoom = "";
  vi.restoreAllMocks();
});

// The browser measures in screen pixels, but `position: fixed` counts in zoomed ones: at 125 % a list opened a quarter
// too far right and down, off the window.
it("a list opens at its button at every text size", async () => {
  document.documentElement.style.zoom = "1.25";
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(new DOMRect(500, 100, 200, 40));
  render(<Select label="Language" value="en" options={[{ value: "en", label: "English" }]} onChange={() => {}} />);
  await userEvent.click(screen.getByRole("button", { name: /Language/ }));
  const list = await screen.findByRole("listbox");
  expect([list.style.left, list.style.top, list.style.width]).toEqual(["400px", "118px", "200px"]);
});
