import { render, screen } from "@testing-library/react";
import { beforeAll, describe, expect, it } from "vitest";
import { AppProvider } from "../shared/store";
import { invoke } from "../shared/api";
import App from "./App";

beforeAll(async () => {
  await invoke("set", { path: "first_run", value: false });
  await invoke("set", { path: "limits.daily_usd", value: 50 });
  await invoke("set", { path: "limits.task_usd", value: 8 });
});

describe("money limits above the sliders (review r26il #2c)", () => {
  it("shows a stored value higher than the usual range, so a drag never lowers it silently", async () => {
    location.hash = "settings/limits";
    render(
      <AppProvider>
        <App />
      </AppProvider>,
    );
    const daily = await screen.findByRole("slider", { name: "Daily limit" });
    expect(daily).toHaveValue("50");
    expect(Number(daily.getAttribute("max"))).toBeGreaterThanOrEqual(50);
    const task = screen.getByRole("slider", { name: "Limit for each task" });
    expect(task).toHaveValue("8");
  });
});
