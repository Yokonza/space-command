import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import Activity from "./pages/Activity";

it("each day of the cost chart can be read with the keyboard, and the highest fills the height", async () => {
  const user = userEvent.setup();
  render(
    <AppProvider>
      <Activity openSettings={() => {}} />
    </AppProvider>,
  );
  await user.click(await screen.findByRole("radio", { name: "Cost" }));
  const days = await screen.findAllByRole("listitem");
  expect(days).toHaveLength(14);
  expect(days.filter((d) => d.tabIndex === 0)).toEqual([days[13]]); // one stop for Tab, on today
  days[13].focus();
  await user.keyboard("{ArrowLeft}");
  expect(days[12]).toHaveFocus();
  expect(days[12]).toHaveAccessibleName(/\$0\.\d+, \d+ tasks/);
  await user.keyboard("{Home}{ArrowLeft}");
  expect(days[0]).toHaveFocus();
  expect(document.querySelectorAll(".top-day")).toHaveLength(1);
});
