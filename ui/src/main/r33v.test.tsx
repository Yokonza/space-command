// r33v: seen by someone new. Names never as ids, one next step without an AI, "What can I say?" from Home and #say.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import { nameOf } from "./pages/Home";
import App from "./App";
import { toAI } from "./setup.helper";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

const start = async (hash = "") => {
  location.hash = hash;
  const user = userEvent.setup();
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  await screen.findByRole("navigation", { name: "Main" });
  return user;
};

describe("r33v", () => {
  it("names a model run here or by Ollama by its name, never by its id", () => {
    expect(nameOf("this-pc:qwen3.5-4b")).toBe("Qwen 3.5 4B");
    expect(nameOf("ollama:qwen3.5:4b")).toBe("Qwen 3.5 4B");
    expect(nameOf("this-pc:my-own_model.gguf")).toBe("My own model");
    expect(nameOf("whisper-tiny-x")).toBe("Whisper tiny x");
  });

  it("without an AI, Home says simple orders work and has one button to choose one", async () => {
    const user = await start("home");
    const note = (await screen.findByText(/No AI chosen yet/)).parentElement!;
    await user.click(within(note).getByRole("button", { name: "Choose an AI" }));
    expect(await screen.findByRole("main", { name: "Connections" })).toBeInTheDocument();
    expect(location.hash).toBe("#connections/model");
  });

  it("a request that failed for want of an AI offers to choose one once, not twice", async () => {
    await start("home");
    await screen.findByText(/No AI chosen yet/);
    act(() => (fake.emit("task", { id: "n1", title: "Do my taxes", status: "failed", step: 1, steps: 1, detail: "No AI is chosen yet." }), fake.emit("reply", { id: "n1", text: "I can't think yet: no AI is chosen.", done: true, next: { line: "No AI is chosen yet.", button: "Choose an AI", action: "connections/model" } })));
    const card = (await screen.findByText(/can't think yet/)).closest("section")!;
    expect(within(card).getByRole("button", { name: "Choose an AI" })).toBeInTheDocument();
    expect(screen.queryByText(/No AI chosen yet/)).toBeNull();
    fireEvent.click(within(card).getByRole("button", { name: "Close" }));
    expect(await screen.findByText(/No AI chosen yet/)).toBeInTheDocument(); // the card is gone: the line is back
  });

  it("What can I say? runs an order in one tap, and puts one that closes something in the box", async () => {
    const run = vi.spyOn(fake, "run");
    const user = await start("home");
    await user.click(await screen.findByRole("button", { name: "What can I say?" }));
    const sheet = await screen.findByRole("dialog", { name: "What can I say?" });
    for (const kind of ["Open and close", "Tabs and sites", "Windows", "Sound and light", "Files", "Ask"]) expect(within(sheet).getByRole("region", { name: kind })).toBeInTheDocument();
    // The box first: a running task takes the "What can I say?" button away, and a busy PC lost that race (r39a).
    await user.click(within(sheet).getByRole("button", { name: "Write: Close Notepad" }));
    expect(screen.getByLabelText("Ask Space Command")).toHaveValue("Close Notepad");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "What can I say?" })).toBeNull());
    await user.click(screen.getByRole("button", { name: "What can I say?" }));
    const again = await screen.findByRole("dialog", { name: "What can I say?" }); // inside it: a search by role over the whole page is slow on a busy PC
    await user.click(within(again).getByRole("button", { name: "Try: Volume down" }));
    expect(run).toHaveBeenCalledWith("ask", { text: "Volume down" });
    expect(run).not.toHaveBeenCalledWith("ask", { text: "Close Notepad" });
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "What can I say?" })).toBeNull());
    run.mockRestore();
  });

  it("#say opens the list straight away (the bar and the tray use it)", async () => {
    await start("say");
    expect(await screen.findByRole("dialog", { name: "What can I say?" })).toBeInTheDocument();
  });

  it("first run names the real talk key, and uses one word, this PC", async () => {
    await invoke("set", { path: "first_run", value: true });
    location.hash = "home";
    const user = userEvent.setup();
    render(<AppProvider><App /></AppProvider>);
    await toAI(user);
    expect(await screen.findByRole("radio", { name: /On this PC/ })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Skip" }));
    expect(await screen.findByText(/after you press your talk key, Right Ctrl/)).toBeInTheDocument();
    await invoke("set", { path: "first_run", value: false });
  });

  it("Settings: day one first; the rest under More, still all there", async () => {
    const user = await start("settings/general");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("switch", { name: "Start with Windows" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: /^Keep history for/ })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "More" }));
    expect(within(dialog).getByRole("button", { name: "More" })).toHaveAttribute("aria-expanded", "true");
    expect(within(dialog).getByRole("button", { name: /^Keep history for/ })).toBeInTheDocument();
    const nav = within(dialog).getByRole("navigation", { name: "Settings sections" });
    const order = [...nav.children].map((e) => e.getAttribute("aria-label") ?? e.textContent);
    expect(order.indexOf("More")).toBe(order.indexOf("Character and captions") - 1);
    expect(order.indexOf("More")).toBeGreaterThan(order.indexOf("Control and safety"));
  });

  it("Connections: a card says On this PC only for something found here", async () => {
    await start("connections/agent");
    const card = await screen.findByRole("button", { name: /^Codex/ });
    expect(within(card).queryByText("On this PC")).toBeNull();
  });
});
