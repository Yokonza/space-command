import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import App from "./App";

// r35t point 5: a first-time walk with Hands not running. A list it cannot read said nothing (a blank page),
// a failed request lost what was typed, and a failed Save in Memory said nothing.
beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});
afterEach(() => vi.restoreAllMocks());

const failing = (...cmds: string[]) => {
  const real = fake.run.bind(fake);
  return vi.spyOn(fake, "run").mockImplementation(async (cmd, args) => {
    if (cmds.includes(cmd)) throw new Error("Hands is not running.");
    return real(cmd, args);
  });
};
const show = (hash: string) => {
  location.hash = hash;
  return render(<AppProvider><App /></AppProvider>);
};

it("a history it cannot read says so and can be tried again", async () => {
  const run = failing("history");
  show("activity");
  expect(await screen.findByText("Could not load history")).toBeInTheDocument();
  expect(screen.getByText("Hands is not running.")).toBeInTheDocument();
  run.mockRestore();
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText(/Rename the screenshots/)).toBeInTheDocument();
});

it("speed and cost say so when the numbers cannot be read", async () => {
  failing("usage");
  show("activity");
  await userEvent.click(await screen.findByRole("radio", { name: "Speed" }));
  expect(await screen.findByText("Could not load the numbers")).toBeInTheDocument();
});

it("a memory it cannot read says so", async () => {
  failing("memory_list");
  show("memory");
  expect(await screen.findByText("Could not load memory")).toBeInTheDocument();
});

it("routines it cannot read say so", async () => {
  failing("routines");
  show("work");
  await userEvent.click(await screen.findByRole("radio", { name: /Routines/ }));
  expect(await screen.findByText("Could not load routines")).toBeInTheDocument();
});

it("a failed Save in Memory says why and keeps the note", async () => {
  failing("memory_save");
  show("memory");
  const box = await screen.findByPlaceholderText(/For example/);
  await userEvent.type(box, "I like tea");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(await screen.findByText("Hands is not running.")).toBeInTheDocument();
  expect(box).toHaveValue("I like tea");
});

it("a request that fails to start keeps what was typed", async () => {
  failing("ask");
  show("home");
  const box = await screen.findByRole("textbox", { name: "Ask Space Command" });
  await userEvent.type(box, "Tidy my downloads{Enter}");
  expect(await screen.findByText("Hands is not running.")).toBeInTheDocument();
  expect(box).toHaveValue("Tidy my downloads");
});

// r36c point 1 and 3.
it("words too long for the AI come back into the box", async () => {
  localStorage.removeItem("sc.home.draft");
  show("home");
  const box = await screen.findByRole("textbox", { name: "Ask Space Command" });
  await waitFor(() => {
    act(() => fake.emit("keep_text", { text: "summarise this long text" }));
    expect(box).toHaveValue("summarise this long text");
  });
});

it("a state it cannot read says so and can be tried again", async () => {
  const run = failing("state");
  show("home");
  expect(await screen.findByText("Space Command could not load its settings.")).toBeInTheDocument();
  run.mockRestore();
  await userEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("textbox", { name: "Ask Space Command" })).toBeInTheDocument();
});

it("a failed Hide character says so", async () => {
  failing("hide_character");
  show("home");
  await userEvent.click(await screen.findByRole("button", { name: "More" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: /Hide character/ }));
  expect(await screen.findByText("Hands is not running.")).toBeInTheDocument();
});
