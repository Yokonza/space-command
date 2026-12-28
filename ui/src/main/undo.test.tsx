// Undo for ten seconds after an order, and "Delete my history".
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { Captions } from "../overlay/captions";
import { fake, invoke } from "../shared/api";
import { AppProvider } from "../shared/store";
import App from "./App";

const start = async (hash: string) => {
  location.hash = hash;
  render(<AppProvider><App /></AppProvider>);
  await screen.findByRole("main");
  await act(async () => {}); // the listeners are in place
};
const sent = (run: { mock: { calls: unknown[][] } }, cmd: string) => run.mock.calls.filter(([c]) => c === cmd).map(([, a]) => a);

beforeEach(async () => void (await invoke("set", { path: "first_run", value: false })));

it("the note names what was done, a newer one takes its place, and it goes after ten seconds", async () => {
  await start("home");
  const run = vi.spyOn(fake, "run");
  act(() => fake.emit("undo", { what: "opened Calculator", at: 5 }));
  expect(screen.getByText("Opened Calculator")).toBeInTheDocument();
  act(() => fake.emit("undo", { what: "muted the sound", at: 11 }));
  await waitFor(() => expect(screen.getAllByRole("button", { name: "Undo" })).toHaveLength(1));
  await userEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(sent(run, "undo_offered")).toEqual([{ what: "muted the sound", at: 11 }]);
  await waitFor(() => expect(screen.queryByRole("button", { name: "Undo" })).toBeNull());

  const timer = vi.spyOn(globalThis, "setTimeout");
  act(() => fake.emit("undo", { what: "opened Notepad", at: 20 }));
  expect(screen.getByText("Opened Notepad")).toBeInTheDocument();
  const end = timer.mock.calls.find(([, ms]) => ms === 10_000)![0] as () => void;
  timer.mockRestore();
  act(() => end());
  await waitFor(() => expect(screen.queryByText("Opened Notepad")).toBeNull());
});

it("under the character: the same Undo, but never in place of the way out of a failure", async () => {
  const run = vi.spyOn(fake, "run");
  const c = new Captions();
  document.body.append(c.el);
  c.style((await invoke("state")).settings.overlay);
  const button = () => c.el.querySelector<HTMLButtonElement>(".cap-fix button")!;
  const line = () => (c.el.querySelector<HTMLElement>(".cap-fix")!.style.display === "none" ? "" : c.el.querySelector(".cap-fix span")!.textContent);
  c.reply("a", "Opened Calculator.", true);
  c.offer({ what: "opened Calculator", at: 5 });
  expect(line()).toBe("Opened Calculator");
  button().click();
  expect(sent(run, "undo_offered").at(-1)).toEqual({ what: "opened Calculator", at: 5 });
  expect(line()).toBe("");
  c.reply("b", "That did not work.", true);
  c.next({ line: "The AI on this PC is not running. Start it, then ask again.", button: "Start the model", action: "connections" });
  c.offer({ what: "opened Calculator", at: 5 });
  c.offer(null);
  expect(line()).toMatch(/^The AI on this PC/);
  c.el.remove();
});

it("deletes the history only after a question that says what goes and what stays", async () => {
  const user = userEvent.setup();
  await start("activity");
  expect(await screen.findByText("Rename the screenshots on the desktop by date")).toBeInTheDocument();
  act(() => (location.hash = "settings/general", dispatchEvent(new HashChangeEvent("hashchange"))));
  const settings = within(await screen.findByRole("dialog", { name: /^Settings/ }));
  await user.click(await settings.findByRole("button", { name: /^More/ }));
  const run = vi.spyOn(fake, "run");
  await user.click(await settings.findByRole("button", { name: "Delete" }));
  const question = await screen.findByRole("dialog", { name: "Delete your history?" });
  expect(question).toHaveTextContent(/What you spent, your routines and your memory stay.*rows done of a table that is not finished stay noted/);
  await user.click(within(question).getByRole("button", { name: "Not now" }));
  expect(sent(run, "forget_history")).toEqual([]);
  await user.click(await settings.findByRole("button", { name: "Delete" }));
  await user.click(within(await screen.findByRole("dialog", { name: "Delete your history?" })).getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(sent(run, "forget_history")).toHaveLength(1));
  act(() => (location.hash = "activity", dispatchEvent(new HashChangeEvent("hashchange"))));
  expect(await screen.findByText("No history yet")).toBeInTheDocument();
});
