import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { fake, invoke, type Check, type HistoryItem, type Task } from "../shared/api";
import App from "./App";

// One end, one word: Home, Recent, History and the receipt say the same of the same request.
const c = (...all: Check["status"][]): Check[] => all.map((status, i) => ({ effect: `Part ${i + 1}`, seen: "seen", status }));
const ENDS: [string, Task["status"], HistoryItem["outcome"], Check[]][] = [
  ["Done", "done", "Verified", []],
  ["Done", "done", "Verified", c("checked", "checked")],
  ["Done, not all checked", "done", "Verified", c("checked", "not_checked")],
  ["Check it", "done", "Verified", c("checked", "failed")],
  ["Done", "done", "Applied", []],
  ["Done, not all checked", "done", "Applied", c("not_checked")],
  ["Answered", "done", "Explained", []],
  ["Partly done", "failed", "Partial", c("checked", "not_done")],
  ["Failed", "failed", "Partial", c("not_done")],
  ["Failed", "failed", "Partial", []], // a table that stopped at row 2
  ["Stopped", "stopped", "Canceled", c("checked", "not_done")],
  ["Check it", "failed", "Unknown", c("checked", "not_checked")],
  ["Asked you", "asked", "Asked", []],
];
beforeEach(() => invoke("set", { path: "first_run", value: false }));
afterEach(() => (cleanup(), vi.restoreAllMocks(), void (location.hash = "")));

it.each(ENDS)("%s: %s, %s", async (word, status, outcome, checks) => {
  const run = fake.run.bind(fake), id = "e1", text = "Move my photos";
  vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => {
    if (cmd === "history") return [{ id, text, when: new Date().toISOString(), outcome, ms: 900, usd: 0, checks }];
    if (cmd === "receipt") return { task: id, title: text, outcome, steps: [], usd: 0, ms: 900, checks };
    return run(cmd, args);
  });
  const user = userEvent.setup();
  render(<AppProvider><App /></AppProvider>);
  await screen.findByLabelText("Ask Space Command");
  act(() => fake.emit("task", { id, title: text, status, step: 1, steps: 2, detail: "It is over.", outcome, checks }));
  const said = (sel: string) => document.querySelector(`${sel} .pill`)?.textContent;
  await waitFor(() => expect(said(".answer-e")).toBe(word));
  await waitFor(() => expect(said(".recent-i")).toBe(word));
  await user.click(screen.getByRole("button", { name: "Receipt" }));
  await waitFor(() => expect(said(".rc-meta")).toBe(word));
  await user.keyboard("{Escape}");
  await user.click(within(document.querySelector("nav.side") as HTMLElement).getByRole("button", { name: "History" }));
  await waitFor(() => expect(said(".day .row")).toBe(word));
});
