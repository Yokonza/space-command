// @ts-expect-error The browser tsconfig does not include Node types.
import { readFileSync } from "node:fs";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { checkLine, doneLine } from "../shared/steps";
import type { Check } from "../shared/api";
import Activity from "./pages/Activity";

// Codex 10/10, #1: the receipt lists each effect asked for, what was seen and whether it was checked.
it("the receipt sheet lists each effect with what was seen", async () => {
  const user = userEvent.setup();
  render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
  await screen.findAllByText(/\$0\./);
  await user.click(document.querySelector(".row-b") as HTMLElement);
  const list = await screen.findByLabelText("What was asked");
  const rows = within(list).getAllByRole("listitem");
  expect(rows[0].textContent).toMatch(/Write "Design links" in Today · the result was seen\s*checked/);
  expect(rows).toHaveLength(2);
});

it("a finished receipt keeps step times without repeating each outcome", async () => {
  const user = userEvent.setup();
  render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
  await screen.findAllByText(/\$0\./);
  await user.click(document.querySelector(".row-b") as HTMLElement);
  const row = (await screen.findByText("Read the request")).closest("li")!;
  expect(within(row).getByText("0.12 s")).toBeVisible();
  expect(readFileSync("src/main/pages/pages.css", "utf8")).toMatch(/\.steps li > \.step-n ~ \.pill\s*\{\s*display: none;/);
});

it("the bar's last line names the first thing not checked", () => {
  const c = (status: Check["status"], effect = "Press Bold"): Check => ({ effect, seen: "the result was seen", status });
  expect(checkLine([c("checked"), c("checked")], "Done. ")).toBe("Done. 2 of 2 checked.");
  const mixed = [c("checked"), { effect: "Save it", seen: "no step did this", status: "not_done" as const }, c("failed")];
  expect(checkLine(mixed)).toBe("Save it - not done: no step did this (1 more)");
  expect(doneLine({ id: "1", title: "", status: "done", step: 1, steps: 1, detail: "", outcome: "Verified", checks: [c("checked")] }, [])).toBe("Done. 1 of 1 checked.");
});
