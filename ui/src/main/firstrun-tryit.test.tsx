// A9: setup starts with a real order and a real Undo, before any AI or download.
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import App from "./App";

const real = fake.run;
const answer = (over: Record<string, () => unknown>) => vi.spyOn(fake, "run").mockImplementation(((cmd: string, a: never) => (cmd in over ? Promise.resolve().then(over[cmd]) : real.call(fake, cmd as never, a))) as never);
const start = async () => {
  render(<AppProvider><App /></AppProvider>);
  await screen.findByRole("heading", { name: "Hello. Try it first." });
  await act(async () => {});
  return userEvent.setup();
};
const page = () => within(document.querySelector<HTMLElement>(".fr")!); // Home behind it shows answers too
beforeEach(async () => {
  vi.restoreAllMocks();
  await invoke("set", { path: "first_run", value: true });
});

it("does the order, shows the app's own answer, and Undo takes back exactly that", async () => {
  const user = await start();
  const undone = { what: "brought Calculator to the front", at: 7 };
  const run = answer({
    ask: () => (fake.emit("task", { id: "x1", title: "Open Calculator", status: "done", step: 1, steps: 1, detail: "Applied" }), fake.emit("reply", { id: "x1", text: "Calculator was open already. I brought it to the front.", done: true }), fake.emit("undo", undone)),
    undo_offered: () => (fake.emit("undo", null), fake.emit("reply", { id: "x2", text: "Done, it is back behind.", done: true })),
  });
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Do it" }));
  expect(run).toHaveBeenCalledWith("ask", { text: "Open Calculator" });
  expect(await page().findByText("Calculator was open already. I brought it to the front.")).toBeInTheDocument();
  await user.click(await screen.findByRole("button", { name: "Undo" })); // one: no second note over setup
  expect(run).toHaveBeenCalledWith("undo_offered", undone);
  expect(await page().findByText("Done, it is back behind.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

it("Notepad only where there is no Calculator, and a failure never blocks the next page", async () => {
  const run = answer({ first_order: () => "Open Notepad", ask: () => Promise.reject(new Error("Space Command cannot reach its hands.")) });
  const user = await start();
  await user.click(await screen.findByRole("button", { name: "Do it" }));
  expect(run).toHaveBeenCalledWith("ask", { text: "Open Notepad" });
  expect(await screen.findByText("Space Command cannot reach its hands.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: "Again" })).toBeEnabled());
  await user.click(screen.getByRole("button", { name: "Continue" }));
  expect(await screen.findByRole("heading", { name: "How much may it do?" })).toBeInTheDocument();
});

it("a download that failed behind the steps is said above the buttons, with Retry", async () => {
  const state = await invoke("state");
  state.downloads = { "qwen3.5-2b": { done: 3, total: 10, status: "failed" } };
  const run = answer({ state: () => state });
  const user = await start();
  expect(document.querySelector(".fr-coming")).toHaveTextContent("Download failed. Qwen 3.5 2B");
  await user.click(screen.getByRole("button", { name: "Retry" }));
  expect(run).toHaveBeenCalledWith("download", { id: "qwen3.5-2b" });
});
