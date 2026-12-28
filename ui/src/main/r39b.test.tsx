import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { earFor } from "./pages/settings/ear";

// The last try to get the hearing model for Bangla failed.
const ID = vi.hoisted(() => {
  const id = "whisper-large-v3-turbo-q5_0";
  localStorage.setItem(
    "sc.fake.v1",
    JSON.stringify({ settings: {}, first_run: false, downloads: { [id]: { done: 0, total: 0, status: "failed", message: "The disk is full." } } }),
  );
  return id;
});

import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

it("a hearing model that failed to download says why, and the next try is used by itself (r39b)", async () => {
  expect(earFor("bn")?.id).toBe(ID);
  await invoke("set", { path: "voice.language", value: "bn" });
  await invoke("choose", { role: "hear", id: "moonshine-tiny-int8" });
  location.hash = "settings/voice";
  render(
    <AppProvider>
      <App />
    </AppProvider>,
  );
  expect(await screen.findByText(/The disk is full/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Get the one that hears Bangla" }));
  await waitFor(() => expect(screen.queryByText(/does not hear Bangla/)).toBeNull(), { timeout: 15000 });
});
