import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import { defaults, fake, type AppState } from "../shared/api";
import { connectors } from "./catalog";
import Activity from "./pages/Activity";
import { missingNotes } from "./pages/Connections";
import { docsUrl } from "./pages/connections/OnThisPC";
import { AGENT_NOTE } from "./pages/connections/Services";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false })));
afterEach(() => vi.restoreAllMocks());

describe("r36b first-day review", () => {
  it("opens the guide, not a service address", () => {
    expect(docsUrl(connectors.find((c) => c.id === "ollama")!.docs)).toBe("https://ollama.com/download");
    expect(docsUrl(connectors.find((c) => c.id === "github")!.docs)).toBe("https://github.com/github/github-mcp-server");
  });

  it("uses no programmer words in connection fields or account notes", () => {
    const jargon = /localhost|\bport\b|\bterminal\b|\bJSON\b|\btoken\b|\bAPI\b/i;
    for (const c of connectors) for (const f of c.fields) expect(`${f.label}: ${f.help}`.replace(/https?:\S+/g, "")).not.toMatch(jargon);
    for (const note of Object.values(AGENT_NOTE)) expect(note).not.toMatch(jargon);
  });

  it("says a folder model without a vision role reads controls only", () => {
    const roles: AppState["roles"] = { brain: "this-pc:text-only", vision: null, hear: "deepgram", speak: null, code: null };
    const app = { roles, downloads: {}, settings: { ...defaults, voice: { ...defaults.voice, speak_replies: true } } };
    expect(missingNotes(app).join(" ")).toMatch(/cannot see pictures.*controls only/);
    expect(missingNotes({ ...app, roles: { ...roles, vision: "this-pc:text-only" } })).toEqual([]);
  });

  it("says only what went wrong when the numbers cannot be read", async () => {
    const real = fake.run.bind(fake);
    vi.spyOn(fake, "run").mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === "usage") throw new Error("The numbers could not be read.");
      return real(cmd, args);
    });
    render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
    await userEvent.setup().click(await screen.findByRole("radio", { name: "Cost" }));
    expect(await screen.findByText("The numbers could not be read.")).toBeInTheDocument();
    expect(screen.queryByText("Loading activity")).not.toBeInTheDocument();
  });

  it("shows activity while it loads and never claims zero seconds before a request", async () => {
    const real = fake.run.bind(fake);
    let finish!: (usage: unknown) => void;
    vi.spyOn(fake, "run").mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === "usage") return new Promise((resolve) => (finish = resolve));
      return real(cmd, args);
    });
    const user = userEvent.setup();
    render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
    await user.click(await screen.findByRole("radio", { name: "Speed" }));
    expect(await screen.findByText("Loading activity")).toBeInTheDocument();
    finish({ today_usd: 0, month_usd: 0, days: [], speed: [] });
    expect(await screen.findByText("No speed yet")).toBeInTheDocument();
    expect(screen.queryByText("0.00 s")).not.toBeInTheDocument();
  });

  it("r36g2: numbers that could not load are never said to be loading", async () => {
    const real = fake.run.bind(fake);
    vi.spyOn(fake, "run").mockImplementation(async (cmd: string, args: unknown) => {
      if (cmd === "usage") throw new Error("The history file could not be read.");
      return real(cmd, args);
    });
    const user = userEvent.setup();
    render(<AppProvider><Activity openSettings={() => {}} /></AppProvider>);
    await user.click(await screen.findByRole("radio", { name: "Cost" }));
    expect(await screen.findByText("Could not load the numbers")).toBeInTheDocument();
    expect(screen.queryByText("Loading activity")).not.toBeInTheDocument();
  });
});
