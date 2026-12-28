import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { AppProvider } from "../shared/store";
import * as api from "../shared/api";
import { ShowOnce } from "./pages/Work";

describe("Show me once (idea 8)", () => {
  it("records, shows the steps, names the field, keeps no text unless asked, and saves", async () => {
    const user = userEvent.setup();
    const calls = vi.spyOn(api, "invoke");
    const saved = vi.fn();
    render(
      <AppProvider>
        <ShowOnce onSaved={saved} />
      </AppProvider>,
    );
    await user.click(await screen.findByRole("button", { name: "Show me once" }));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));
    expect(await screen.findByText("Press Save note")).toBeInTheDocument();
    expect(screen.getByText(/passwords are never recorded/)).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: 'Keep "Meeting at 4" in the routine' })).not.toBeChecked();
    const field = screen.getByRole("textbox", { name: 'Name for "Meeting at 4"' });
    await user.clear(field);
    await user.type(field, "Note");
    await user.type(screen.getByRole("textbox", { name: "Routine name" }), "Save my note");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(saved).toHaveBeenCalled());
    expect(calls).toHaveBeenCalledWith("save_recording", { name: "Save my note", fields: ["Note"], keep: [false] });
  });

  // Review 8b: a recording goes through the same save as a task: a name in use is asked about, then replaced.
  it("asks before a recording replaces a routine", async () => {
    const user = userEvent.setup();
    const calls = vi.spyOn(api, "invoke");
    render(
      <AppProvider>
        <ShowOnce onSaved={() => {}} />
      </AppProvider>,
    );
    await user.click(await screen.findByRole("button", { name: "Show me once" }));
    await user.click(await screen.findByRole("button", { name: "Stop recording" }));
    await user.type(await screen.findByRole("textbox", { name: "Routine name" }), "Morning brief");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await user.click(await screen.findByRole("button", { name: "Replace it" }));
    await waitFor(() => expect(calls).toHaveBeenCalledWith("save_recording", { name: "Morning brief", fields: ["Text 1"], keep: [false], replace: true }));
  });

  // Review 9, rank 1: leaving the page ends the recording, and coming back asks Hands first, so the page never
  // shows "not recording" while it still records. A5: what was shown waits for the page, until Save or Discard.
  it("ends the recording when the page goes away, and has what was shown when it comes back", async () => {
    const user = userEvent.setup();
    const calls = vi.spyOn(api, "invoke");
    const page = render(
      <AppProvider>
        <ShowOnce onSaved={() => {}} />
      </AppProvider>,
    );
    await user.click(await screen.findByRole("button", { name: "Show me once" }));
    await screen.findByRole("button", { name: "Stop recording" });
    calls.mockClear();
    page.unmount();
    expect(calls).toHaveBeenCalledWith("record_end", {});
    calls.mockClear();
    render(
      <AppProvider>
        <ShowOnce onSaved={() => {}} />
      </AppProvider>,
    );
    await waitFor(() => expect(calls).toHaveBeenCalledWith("record_state", {}));
    expect(calls).not.toHaveBeenCalledWith("record_end", {});
    expect(await screen.findByText("Press Save note")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Discard" }));
    expect(calls).toHaveBeenCalledWith("record_drop", {});
    expect(await screen.findByRole("button", { name: "Show me once" })).toBeEnabled();
  });

  // r10a2: a recording still on when the page comes back is shown with its Stop, not ended unseen.
  it("shows Stop when Hands is still recording", async () => {
    await api.invoke("record", { on: true });
    render(
      <AppProvider>
        <ShowOnce onSaved={() => {}} />
      </AppProvider>,
    );
    expect(await screen.findByRole("button", { name: "Stop recording" })).toBeInTheDocument();
  });
});
