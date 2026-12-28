import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import * as api from "../shared/api";
import { invoke, type Routine } from "../shared/api";
import { ReceiptSheet } from "./pages/Work";

// Kimi review 8, #8: saving under a name in use asks first; only Replace swaps the old routine for the new one.
it("saving a routine under an existing name asks before replacing it", async () => {
  const user = userEvent.setup();
  render(<AppProvider><ReceiptSheet task="t3" onClose={() => {}} /></AppProvider>);
  await user.type(await screen.findByLabelText("Save as routine"), "morning brief");
  await user.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText(/already a routine called morning brief/)).toBeInTheDocument();
  const before = (await invoke("routines")) as Routine[];
  expect(before.find((r) => r.name === "Morning brief")?.steps).toBe(6);
  await user.click(screen.getByRole("button", { name: "Replace it" }));
  const after = (await invoke("routines")) as Routine[];
  expect(after.filter((r) => r.name.toLowerCase() === "morning brief").map((r) => r.steps)).toEqual([3]);
});

// Review 8b: Replace writes the new routine first; if that fails, the old one is still there.
it("a failed replace keeps the old routine", async () => {
  const user = userEvent.setup();
  const old = ((await invoke("routines")) as Routine[]).find((r) => r.name === "Morning brief");
  const real = api.invoke;
  const spy = vi.spyOn(api, "invoke").mockImplementation(((cmd: string, args?: unknown) =>
    cmd === "save_routine" && (args as { replace?: boolean }).replace
      ? Promise.reject(new Error("there is no task with this id, or it ended too long ago"))
      : real(cmd as never, args as never)) as typeof api.invoke);
  render(<AppProvider><ReceiptSheet task="t3" onClose={() => {}} /></AppProvider>);
  await user.type(await screen.findByLabelText("Save as routine"), "Morning brief");
  await user.click(screen.getByRole("button", { name: "Save" }));
  await user.click(await screen.findByRole("button", { name: "Replace it" }));
  await waitFor(() => expect(spy).toHaveBeenCalledWith("save_routine", { task: "t3", name: "Morning brief", replace: true }));
  expect(spy).not.toHaveBeenCalledWith("delete_routine", expect.anything());
  spy.mockRestore();
  const after = (await invoke("routines")) as Routine[];
  expect(after.find((r) => r.name === "Morning brief")).toEqual(old);
});
