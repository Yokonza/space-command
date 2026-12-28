import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeAll, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
});

// Review 6, #11: the main window is closed after a minute hidden; a half-typed request survives that.
it("a half-typed request on Home survives the window being closed and made again", async () => {
  location.hash = "home";
  const user = userEvent.setup();
  const one = render(<AppProvider><App /></AppProvider>);
  await user.type(await screen.findByRole("textbox", { name: /ask/i }), "rename the report");
  one.unmount();
  render(<AppProvider><App /></AppProvider>);
  expect(await screen.findByRole("textbox", { name: /ask/i })).toHaveValue("rename the report");
});
