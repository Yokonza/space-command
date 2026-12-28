// The setup page against answers recorded from the app's own ai_found and ai_setup (its stand-in programs), played 20
// times as fast; VITE_SPEED=1 plays them at their own times. `quick` was added by hand, as the app gives it. To record again: SC_RECORD=<folder> and the ignored test app::aisetup::tests::record_setup_answers.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false })));

import { AppProvider } from "../shared/store";
import { fake, type FoundAI, type SetupEnd, type SetupStep } from "../shared/api";
import App from "./App";

interface Record { found: FoundAI[]; setup: { id: string }; events: { ms: number; event: SetupStep }[]; ms: number; answer: SetupEnd }
const files = import.meta.glob<Record>("./setup-answers/*.json", { eager: true, import: "default" });
const real = fake.run.bind(fake);
const SPEED = Number(import.meta.env.VITE_SPEED ?? 20);

afterEach(() => vi.restoreAllMocks());

/** The page with what was found; a click on Set up plays the recorded steps and gives the recorded end. */
async function page(name: string) {
  const r = files[`./setup-answers/${name}.json`];
  let done = false;
  const run = vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => {
    if (cmd === "ai_found") return r.found.map((f) => (f.id === r.setup.id && done ? { ...f, installed: true, state: "running" } : f));
    if (cmd !== "ai_setup") return real(cmd, args);
    // One after the other, each drawn before the next: on a busy PC timers of their own came together and drew only the last.
    let at = 0;
    const until = (ms: number) => new Promise((go) => setTimeout(go, (ms - at) / SPEED)).then(() => (at = ms));
    for (const e of r.events) await until(e.ms), await act(async () => fake.emit("ai-setup", e.event));
    await until(r.ms);
    if (r.answer.ok) (done = true), await real("choose", { role: "brain", id: r.setup.id === "llama-cpp" ? "this-pc:small" : r.setup.id });
    return r.answer;
  });
  await real("choose", { role: "brain", id: null as never });
  location.hash = "connections/model";
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  const region = await screen.findByRole("region", { name: "Found on this PC" });
  await within(region).findAllByRole("group");
  const rows = () => within(region).getAllByRole("group").map((g) => g.getAttribute("aria-label"));
  const row = within(region).getByRole("group", { name: r.found.find((f) => f.id === r.setup.id)!.name });
  const seen: string[] = []; // every step the row showed, in order
  const look = new MutationObserver(() => within(row).queryAllByRole("listitem").forEach((l) => seen.includes(l.textContent!) || seen.push(l.textContent!)));
  look.observe(row, { childList: true, subtree: true, characterData: true });
  const setUp = () => fireEvent.click(within(row).getByRole("button", { name: /^Set up/ }));
  const sent = () => run.mock.calls.filter(([c]) => c === "ai_setup").map(([, a]) => a);
  return { r, rows, row, setUp, seen, sent, soon: { timeout: r.ms / SPEED + 4000 } };
}

it("nothing installed: the two best known are offered with Install, and llama.cpp without a model is no AI yet", async () => {
  const { rows, row } = await page("nothing-installed");
  expect(screen.queryByText("Found on this PC")).toBeNull(); // nothing was
  expect(screen.getByRole("heading", { name: "Choose an AI" })).toBeInTheDocument();
  expect(rows()).toEqual(["Claude Code", "Codex"]);
  expect(within(row).getByText("Not on this PC")).toBeInTheDocument();
  expect(within(row).getAllByRole("button").map((b) => b.textContent)).toEqual(["Install"]);
});

it.each(["one-account", "not-signed-in", "three-local-models", "forty-seconds"])("%s: every step shows, no failure of the page's own, then it is Running", async (name) => {
  const { r, row, setUp, seen, sent, soon } = await page(name);
  expect(screen.getByRole("heading", { name: "Found on this PC" })).toBeInTheDocument();
  expect(within(row).getByText("Installed")).toBeInTheDocument();
  setUp();
  const before = r.found.find((f) => f.id === r.setup.id)!.model; // chosen in an earlier setup: that one stays
  expect(sent()).toEqual([{ id: r.setup.id, role: "brain", ...(before ? { model: before } : {}) }]);
  await waitFor(() => (expect(within(row).queryByRole("alert")).toBeNull(), expect(within(row).getByText("Running")).toBeInTheDocument()), soon);
  expect(seen.filter((s) => s !== "Starting")).toEqual(expect.arrayContaining(r.events.slice(0, -1).map((e) => e.event.say)));
}, 60000);

it("three local models: all are in the list, after the one that fits this PC", async () => {
  const { row } = await page("three-local-models");
  fireEvent.click(within(row).getByRole("button", { name: /llama\.cpp model/ }));
  expect((await screen.findAllByRole("option")).map((o) => o.textContent)).toEqual(["Best for this PC", "large", "middle", "small"]);
});

it.each([
  ["not-signed-in-gemini", "Gemini CLI needs you to sign in. Do that in the window that opened, then set it up again."],
  ["fails-half-way", "The service has trouble right now. Try again in a few minutes."],
])("%s: one kind reason and one button", async (name, why) => {
  const { row, setUp, soon } = await page(name);
  setUp();
  expect(await within(row).findByRole("alert", undefined, soon)).toHaveTextContent(`Setup could not be completed${why}Try again`);
  expect(within(row).getByText("Installed")).toBeInTheDocument();
}, 60000);

it("Claude Code: the quick model comes first, by name; no model is sent before the person picks one", async () => {
  const { row, setUp, sent } = await page("one-account");
  fireEvent.click(within(row).getByRole("button", { name: "Claude Code model: Quick (Haiku)" }));
  const options = await screen.findAllByRole("option");
  expect(options.map((o) => o.textContent)).toEqual(["Quick (Haiku)", "Its own default", "haiku", "sonnet", "opus"]);
  fireEvent.click(options[1]);
  setUp();
  expect(sent()).toEqual([{ id: "claude-code", role: "brain", model: "claude-code" }]);
});
