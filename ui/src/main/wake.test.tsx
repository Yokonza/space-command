import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

vi.hoisted(() => localStorage.setItem("sc.fake.v1", JSON.stringify({ settings: {}, first_run: false })));

import { AppProvider } from "../shared/store";
import { fake, invoke } from "../shared/api";
import { WAKE_WORD } from "../catalog/downloads";
import App from "./App";

it.runIf(!WAKE_WORD)("no wake word in Settings while it is not in this version", async () => {
  location.hash = "settings/voice";
  render(<AppProvider><App /></AppProvider>);
  expect(await screen.findByRole("switch", { name: "Keep every word" })).toBeInTheDocument();
  expect(screen.queryByText(/wake|hey space/i)).toBeNull();
});

it.runIf(WAKE_WORD)("wake word saves its switch and phrases, and downloads the missing model", async () => {
  location.hash = "settings/voice";
  const run = vi.spyOn(fake, "run");
  render(<AppProvider><App /></AppProvider>);
  const user = userEvent.setup();
  const wake = await screen.findByRole("switch", { name: "Wake word" });
  expect(wake).toHaveAttribute("aria-checked", "false");
  expect(screen.getByText("Say “Hey Space Command”, then your request. Listening for the phrase stays on this PC.")).toBeInTheDocument();
  const phrases = screen.getByRole("textbox", { name: "Wake phrases" });
  expect(phrases).toHaveValue("Hey Space Command, Hey Space");

  await user.click(wake);
  await waitFor(async () => expect((await invoke("state")).settings.voice.wake_word).toBe(true));
  expect(run).toHaveBeenCalledWith("download", { id: "kws-gigaspeech-3.3m" });
  expect(await screen.findByRole("progressbar", { name: "Downloading Wake word (KWS zipformer 3.3M)" })).toBeInTheDocument();

  await user.clear(phrases);
  await user.type(phrases, "Hey Space Command, Hey Computer");
  const row = phrases.closest(".setting")!;
  await user.click(within(row as HTMLElement).getByRole("button", { name: "Save" }));
  await waitFor(async () => expect((await invoke("state")).settings.voice.wake_phrases).toEqual(["Hey Space Command", "Hey Computer"]));
});
