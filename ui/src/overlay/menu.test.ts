import { expect, it, vi } from "vitest";

it("the character's menu works with the keyboard, and takes it only while it is open", async () => {
  const { fake } = await import("../shared/api"), { mountOverlay } = await import("./overlay");
  vi.stubGlobal("requestAnimationFrame", () => 0); // jsdom has no 2D canvas for the character
  const run = vi.spyOn(fake, "run"), had = () => run.mock.calls.filter(([c]) => (c as string) === "overlay_menu").map(([, a]) => (a as unknown as { on: boolean }).on);
  const root = document.createElement("div");
  document.body.append(root);
  const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
  const menu = root.querySelector<HTMLElement>(".menu")!, open = () => menu.classList.contains("open"), at = () => (document.activeElement as HTMLElement).textContent!.trim();
  const press = (key: string) => (document.activeElement as HTMLElement).dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  const show = () => root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 0, clientY: 45 }));
  try {
    await vi.waitFor(() => (show(), expect(menu.querySelector("button")).not.toBeNull()));
    await vi.waitFor(() => (show(), expect(open()).toBe(true)));
    expect(had().at(-1)).toBe(true);
    expect(at()).toBe("Hide");
    press("ArrowDown");
    expect(at()).toBe("Pause");
    press("ArrowUp");
    press("ArrowUp"); // round to the other end
    expect(at()).toBe("Quit");
    (document.activeElement as HTMLElement).blur();
    menu.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true })); // nothing chosen yet
    expect(at()).toBe("Quit");
    const glass = () => menu.querySelector<HTMLElement>('[data-v="glass"]')!, before = glass();
    before.focus();
    before.click(); // the menu is drawn anew after a choice
    await vi.waitFor(() => expect(glass()).not.toBe(before));
    expect(document.activeElement).toBe(glass());
    press("Escape");
    expect([open(), had().at(-1)]).toEqual([false, false]);
    const n = had().length;
    press("Escape"); // closed: nothing to give back
    expect(had()).toHaveLength(n);
    show();
    window.dispatchEvent(new Event("blur")); // the person went to another program
    expect([open(), had().at(-1)]).toEqual([false, false]);
  } finally {
    ov.destroy();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  }
});
