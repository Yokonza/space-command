import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import Activity from "./pages/Activity";

// Review 6, #14: a request's receipt in Activity shows when it was heard, planned, acted and first spoken.
it("keeps a receipt's timing trace behind a closed toggle", async () => {
  const user = userEvent.setup();
  render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
  await screen.findAllByText(/\$0\./);
  await user.click(document.querySelector(".row-b") as HTMLElement);
  const toggle = await screen.findByText("Timing");
  const details = toggle.closest("details")!;
  expect(details).not.toHaveAttribute("open");
  await user.click(toggle);
  expect(details).toHaveAttribute("open");
  expect(within(details).getByLabelText("Timing").textContent).toMatch(/Heard 0.00 s · Planned 0.82 s · First step 0.90 s · Last step 3.80 s · First sound 4.10 s/);
});
