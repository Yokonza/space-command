import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import Scheduled, { type Sched } from "./Scheduled";

describe("Scheduled list (r25g)", () => {
  it("shows each item with its time and kind, cancels one, and refreshes when the app says so", async () => {
    let items: Sched[] = [
      { what: "run Morning setup", when: "every weekday at 9:00, next tomorrow", remind: false, repeats: true, next: 1 },
      { what: "call the shop", when: "today at 17:00", remind: true, repeats: false, next: 2 },
    ];
    let changed = () => {};
    const api = {
      list: vi.fn(async () => items),
      cancel: vi.fn(async (it: Sched) => void (items = items.filter((x) => x.next !== it.next))),
      on: (cb: () => void) => ((changed = cb), () => {}),
    };
    render(<Scheduled api={api} />);
    expect(await screen.findByText("run Morning setup")).toBeInTheDocument();
    expect(screen.getByText("Request, every weekday at 9:00, next tomorrow")).toBeInTheDocument();
    expect(screen.getByText("Reminder, today at 17:00")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cancel call the shop" }));
    expect(api.cancel).toHaveBeenCalledWith(expect.objectContaining({ what: "call the shop", next: 2 }));
    await waitFor(() => expect(screen.queryByText("call the shop")).toBeNull());
    items = [];
    changed();
    expect(await screen.findByText("Nothing is scheduled.")).toBeInTheDocument();
  });

  // A4: Work shows what waits, with its Cancel, and nothing at all when nothing does.
  it("shows in Work only while something waits", async () => {
    let items: Sched[] = [{ what: "unmute", when: "today at 14:10", remind: false, repeats: false, next: 3 }];
    let changed = () => {};
    const api = { list: async () => items, cancel: async () => void (items = []), on: (cb: () => void) => ((changed = cb), () => {}) };
    const { container } = render(<Scheduled brief api={api} />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancel unmute" }));
    changed();
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });
});
