import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { fake, type Routine, type RowsLook } from "../shared/api";
import { AppProvider } from "../shared/store";
import App from "./App";
import { fileText } from "./pages/Work";

// A8: a routine for each row of a table. The app's own part (nothing runs twice) is proved in app/src/app/rows.rs.
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

const real = fake.run;
/** The page with these routines; `answers` in place of the sample's. */
function open(list: Routine[], answers: Record<string, (a: never) => unknown> = {}) {
  const run = vi.spyOn(fake, "run").mockImplementation(((cmd: string, args: never) => (cmd === "routines" ? Promise.resolve(list) : cmd in answers ? Promise.resolve().then(() => answers[cmd](args)) : real.call(fake, cmd as "routines", args))) as typeof fake.run);
  location.hash = "work/rows";
  render(<AppProvider><App /></AppProvider>);
  return (cmd: string) => run.mock.calls.filter((c) => (c[0] as string) === cmd).map((c) => c[1]);
}
const look = (more: Partial<RowsLook>): RowsLook => ({ text: "T", head: true, columns: [{ name: "City", sample: "Dhaka" }, { name: "Say", sample: "Hello" }], fields: ["City", "Note"], map: [0, null], rows: 3, done: 0, last: null, presses: [], ...more });
const form: Routine = { name: "Form", steps: 2, asks: true };

it("said without matching columns: the sheet opens, and Start waits until each field has its column", async () => {
  const user = userEvent.setup();
  const sent = open([form], { rows_asked: () => "Form", rows_look: ({ map }: { map?: number[] }) => look({ map: map ?? [0, null], done: 1 }), rows_start: () => {} });
  const sheet = await screen.findByRole("dialog", { name: "Form for each row" });
  const start = within(sheet).getByRole("button", { name: "Start" });
  expect(start).toBeDisabled();
  expect(sheet).toHaveTextContent("BoxColumnCityFirst row: Dhaka");
  await user.click(within(sheet).getByRole("button", { name: /Column for Note/ }));
  await user.click(await screen.findByRole("option", { name: /Say/ }));
  expect(sent("rows_look").at(-1)).toEqual({ name: "Form", text: "T", head: true, map: [0, 1] });
  await waitFor(() => expect(start).toBeEnabled());
  expect(sheet).toHaveTextContent("3 rows · 1 was done before and is left out");
  await user.click(within(sheet).getByRole("switch", { name: "Do those again too" }));
  expect(sent("rows_start")).toEqual([]);
  await user.click(start);
  expect(sent("rows_start")).toEqual([{ name: "Form", text: "T", head: true, map: [0, 1], again: true }]);
});

it("shows what every row presses, and all rows done before are one question with one button", async () => {
  const user = userEvent.setup();
  const sent = open([form], { rows_look: () => look({ map: [0, 1], done: 3, last: "2026-12-12T12:00:00Z", presses: ["Send", "ctrl+enter"] }), rows_start: () => {} });
  await user.click(await screen.findByRole("button", { name: "For each row: Form" }));
  const sheet = await screen.findByRole("dialog", { name: "Form for each row" });
  expect(sheet).toHaveTextContent("Pressed in every row: Send, ctrl+enter");
  expect(sheet).toHaveTextContent(/All 3 rows were done on .*12.*\. Do them again\?/);
  expect(within(sheet).queryByRole("switch", { name: "Do those again too" })).toBeNull();
  await user.click(within(sheet).getByRole("button", { name: "Do them again" }));
  expect(sent("rows_start")).toMatchObject([{ again: true }]);
});

it("no table copied: it says so, and a .csv is taken instead", async () => {
  const user = userEvent.setup();
  const sent = open([form], {
    rows_look: ({ text }: { text?: string }) => {
      if (!text) throw new Error("There is no table. Copy its rows first, with the row of names.");
      return look({ text, map: [0, 1] });
    },
  });
  await user.click(await screen.findByRole("button", { name: "For each row: Form" }));
  const sheet = await screen.findByRole("dialog", { name: "Form for each row" });
  expect(sheet).toHaveTextContent("There is no table.");
  expect(within(sheet).getByRole("button", { name: "Start" })).toBeDisabled();
  await user.upload(within(sheet).getByLabelText("Choose a .csv file", { selector: "input" }), new File(["City,Say"], "a.csv"));
  await waitFor(() => expect(within(sheet).getByRole("button", { name: "Start" })).toBeEnabled());
  expect(sent("rows_look").at(-1)).toEqual({ name: "Form", text: "City,Say" });
});

it("a row that may be done waits for the person: no plain Run and no new table beside it", async () => {
  const user = userEvent.setup();
  const sent = open([{ ...form, rows: { left: 2, unsure: 5 } }, { name: "Other", steps: 1, asks: true, rows: { left: 4, unsure: null, bad: 7 } }], { row_choose: () => {}, rows_go_on: () => {}, rows_end: () => {}, row_leave: () => {} });
  expect(await screen.findByText(/Row 5 may already be done/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "For each row: Form" })).toBeNull();
  expect(screen.getAllByRole("button", { name: "Run" })).toHaveLength(1);
  await user.click(screen.getByRole("button", { name: "Row 5 is done" }));
  await user.click(screen.getByRole("button", { name: "Do row 5 again" }));
  expect(sent("row_choose")).toEqual([{ name: "Form", done: true }, { name: "Form", done: false }]);
  expect(screen.getByText(/4 rows are left/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Do the rows left" }));
  expect(sent("rows_go_on")).toEqual([{ name: "Other" }]);
  expect(screen.getByText(/Stopped before row 7\./)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Leave row 7 out" }));
  expect(sent("row_leave")).toEqual([{ name: "Other" }]);
  await user.click((await screen.findAllByRole("button", { name: "End this list" }))[0]);
  expect(sent("rows_end")).toEqual([{ name: "Form" }]);
  act(() => fake.emit("rows", null));
  await waitFor(() => expect(sent("rows_asked").length).toBeGreaterThan(1));
});

it("reads a .csv in the letters Excel wrote it in", async () => {
  const bytes = (...b: number[]) => fileText(new Blob([new Uint8Array(b)]));
  expect(await bytes(0x4d, 0xc3, 0xbc)).toBe("Mü");
  expect(await bytes(0x4d, 0xfc)).toBe("Mü");
  expect(await bytes(0xff, 0xfe, 0x4d, 0, 0xfc, 0)).toContain("Mü");
});
