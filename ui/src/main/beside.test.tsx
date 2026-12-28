// A press on a place of the arc while a sheet is open: the sheet closes, and the person is where they pressed (seen on 28 December: Home).
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { invoke } from "../shared/api";
import { AppProvider } from "../shared/store";
import App from "./App";

afterEach(() => void delete (document as { elementsFromPoint?: unknown }).elementsFromPoint);

async function settings(under: string) {
  await invoke("set", { path: "first_run", value: false });
  location.hash = "#settings/general";
  render(<AppProvider><App /></AppProvider>);
  await screen.findByRole("dialog", { name: "Settings" });
  const scrim = document.querySelector(".scrim")!, el = document.querySelector(under)!;
  document.elementsFromPoint = () => [scrim, el, document.body]; // jsdom has no layout
  fireEvent.pointerDown(scrim);
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Settings" })).toBeNull());
}

it("History behind open Settings: one press closes Settings and opens History", async () => {
  await settings("#nav-activity .arc-b");
  expect(await screen.findByRole("main", { name: "History" })).toBeInTheDocument();
  expect(location.hash).toBe("#activity");
});

it("a press beside Settings on anything else only closes it", async () => {
  await settings(".tb-win button");
  expect(await screen.findByRole("main", { name: "Home" })).toBeInTheDocument();
});
