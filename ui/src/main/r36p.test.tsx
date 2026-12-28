import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

const open = (hash: string) => {
  location.hash = hash;
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
};

describe("r36p", () => {
  it("Check this PC shows what --check finds, a problem with its one button", async () => {
    open("settings/about");
    fireEvent.click(await screen.findByRole("button", { name: "Check this PC" }));
    expect(await screen.findByText(/Hands, the part that acts: sees 9 windows/)).toBeInTheDocument();
    const row = screen.getByText(/AI: No AI is chosen yet/).parentElement!;
    expect(within(row).getByRole("button", { name: "Choose an AI" })).toBeInTheDocument();
  });

  it("a problem report says where its file is and that nothing was sent", async () => {
    open("settings/about");
    fireEvent.click(await screen.findByRole("button", { name: "Make a problem report" }));
    expect(await screen.findByText(/problem-report\.txt\. Nothing was sent\./)).toBeInTheDocument();
  });

  it("a language the hearing model does not know: one sentence, one button to get the right one", async () => {
    await invoke("set", { path: "voice.language", value: "bn" });
    await invoke("choose", { role: "hear", id: "moonshine-tiny-int8" });
    open("settings/voice");
    expect(await screen.findByText("Moonshine tiny INT8 does not hear Bangla.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Get the one that hears Bangla" })).toBeInTheDocument();
  });
});
