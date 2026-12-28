import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import * as api from "../shared/api";
import { Routines } from "./pages/Work";

const show = () =>
  render(
    <AppProvider>
      <Routines />
    </AppProvider>,
  );

// Job f26: Try it acts on nothing; a stopped run offers to go on from its step.
it("tries a routine and continues a stopped run from its step", async () => {
  const user = userEvent.setup();
  const calls = vi.spyOn(api, "invoke");
  show();
  expect(await screen.findByText(/Stopped at step 3: the window changed/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Try it: Tidy downloads" }));
  expect(calls).toHaveBeenCalledWith("try_routine", { name: "Tidy downloads" });
  expect(await screen.findByText(/Nothing was done/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Continue from step 3" }));
  expect(calls).toHaveBeenCalledWith("continue_routine", { name: "Tidy downloads" });
  expect(calls).not.toHaveBeenCalledWith("run_routine", expect.anything());
  calls.mockRestore();
});

// A5: after a restart only the person can say whether an unsure step worked, so they choose where to go on.
it("lets the person choose after a step that may already be done", async () => {
  const user = userEvent.setup();
  const real = api.invoke;
  const calls = vi.spyOn(api, "invoke").mockImplementation(((cmd: "routines", args: undefined) =>
    cmd === "routines" ? Promise.resolve([{ name: "Send report", steps: 4, stopped: { step: 3, why: "x", unsure: true } }]) : real(cmd, args)) as typeof api.invoke);
  show();
  expect(await screen.findByText(/Step 3 may already be done/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Go on after step 3" }));
  expect(calls).toHaveBeenCalledWith("continue_routine", { name: "Send report", from: 4 });
  await user.click(screen.getByRole("button", { name: "Continue from step 3" }));
  expect(calls).toHaveBeenCalledWith("continue_routine", { name: "Send report", from: 3 });
  calls.mockRestore();
});

// Job f26: open a routine, read its steps, rename a field, remove and reorder steps, make a value a field, save.
it("edits a routine: steps in plain words, fields renamed, steps removed and moved", async () => {
  const user = userEvent.setup();
  const calls = vi.spyOn(api, "invoke");
  show();
  await user.click(await screen.findByRole("button", { name: "Edit Tidy downloads" }));
  const sheet = await screen.findByRole("dialog");
  expect(within(sheet).getByText('Press "Sort by date"')).toBeInTheDocument();
  const name = within(sheet).getByRole("textbox", { name: "Name of field 1" });
  await user.clear(name);
  await user.type(name, "Where");
  expect(within(sheet).getByText('Write [Where] in "Search"')).toBeInTheDocument();
  await user.click(within(sheet).getByRole("switch", { name: "Ask for Where each time" }));
  await user.click(within(sheet).getByRole("button", { name: "Remove step 2" }));
  await user.click(within(sheet).getByRole("button", { name: "Move step 3 up" }));
  await user.click(within(sheet).getByRole("button", { name: "Save" }));
  await waitFor(() =>
    expect(calls).toHaveBeenCalledWith("routine_edit", {
      name: "Tidy downloads",
      order: [0, 3, 2],
      fields: [{ name: "Where", value: null }, { name: "Note", value: null }],
    }),
  );
  calls.mockRestore();
});
