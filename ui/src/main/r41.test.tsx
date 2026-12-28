// r41: setup ends with an AI and a voice, and what a page offers has a use.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import { defaultModel } from "./pages/Connections";
import App from "./App";
import { toAI } from "./setup.helper";

const state = () => invoke("state");
const start = (hash = "") => {
  location.hash = hash;
  render(<AppProvider><App /></AppProvider>);
  return userEvent.setup();
};
const main = async () => within((await screen.findByRole("dialog", { name: "Set up Space Command" })).querySelector<HTMLElement>(".fr-foot")!);

describe("r41 first run", () => {
  beforeEach(async () => void (await invoke("set", { path: "first_run", value: true })));

  it("the big button of each step gets what the page recommends, and a line says what is on its way", async () => {
    const run = vi.spyOn(fake, "run");
    const got = () => run.mock.calls.filter(([cmd]) => cmd === "download").map(([, a]) => (a as { id: string }).id);
    const user = start();
    await toAI(user);
    await user.click(await (await main()).findByRole("button", { name: /^Download · / }));
    expect(await screen.findByRole("heading", { name: "Set up voice" })).toBeInTheDocument();
    await user.click(await (await main()).findByRole("button", { name: /^Download · / }));
    // The app gives each its empty role when it is there, also after setup (app/src/app/models.rs, `fill_role`).
    expect(got()).toEqual(["qwen3.5-2b", "parakeet-tdt-0.6b-v3-int8", "piper-kristin-medium"]);
    expect(await screen.findByRole("heading", { name: "Make it yours" })).toBeInTheDocument();
    expect(document.querySelector(".fr-coming")).toHaveTextContent(/^Downloading .*Parakeet.*Qwen 3\.5 2B · \d+%$/);
  });

  it("Skip downloads nothing", async () => {
    const run = vi.spyOn(fake, "run");
    run.mockClear();
    const user = start();
    await toAI(user);
    await user.click(await (await main()).findByRole("button", { name: "Skip" }));
    expect(run.mock.calls.some(([cmd]) => cmd === "download")).toBe(false);
  });
});

describe("r41 pages", () => {
  beforeEach(async () => void (await invoke("set", { path: "first_run", value: false })));

  it("Home says which AI is on its way", async () => {
    await invoke("choose", { role: "brain", id: null as never });
    await invoke("download", { id: "qwen3.5-4b" });
    start("home");
    expect(await screen.findByText(/^Downloading Qwen 3.5 4B/)).toBeInTheDocument();
    expect(screen.queryByText(/No AI chosen yet\. Simple/)).toBeNull();
    await invoke("cancel_download", { id: "qwen3.5-4b" });
  });

  it("asks when to ask only where it counts: Full access replaces that choice", async () => {
    await invoke("set", { path: "control.access", value: "full" });
    const user = start("settings/control");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("radiogroup", { name: "When to ask you" })).toBeNull();
    await user.click(await within(dialog).findByRole("radio", { name: /^Standard/ }));
    expect(await within(dialog).findByRole("radiogroup", { name: "When to ask you" })).toBeInTheDocument();
  });

  it("history can be off", async () => {
    const user = start("settings/general");
    for (const more of within(await screen.findByRole("dialog")).queryAllByRole("button", { name: "More", expanded: false })) await user.click(more);
    await user.click(await screen.findByRole("button", { name: /^Keep history for/ }));
    await user.click(await screen.findByRole("option", { name: "Off" }));
    await waitFor(async () => expect((await state()).settings.general.keep_history_days).toBe(0));
  });

  it("lists only connections that can be used, and their cards are named by their words", async () => {
    start("connections/app");
    expect(await screen.findByRole("button", { name: /^GitHub.+Reconnect|^GitHub.{9}/ })).toBeInTheDocument();
    expect(screen.queryByText("Not supported yet")).toBeNull();
  });

  it("the speed page shows a whole request's usual time, not the stages added up", async () => {
    const user = start("activity");
    await user.click(await screen.findByRole("radio", { name: "Speed" }));
    expect(await screen.findByText("2.40 s")).toBeInTheDocument();
  });

  it("preselects the newest model of the small family", () => {
    expect(defaultModel("anthropic", ["claude-opus-5-6", "claude-haiku-4-5", "claude-haiku-5-5", "claude-sonnet-5-6"])).toBe("claude-haiku-5-5");
    expect(defaultModel("gemini", ["gemini-3.1-flash-lite", "gemini-3.1-flash-tts", "gemini-2.5-flash", "gemini-3.1-flash"])).toBe("gemini-3.1-flash");
  });
});
