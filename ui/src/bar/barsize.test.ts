import { expect, it, vi } from "vitest";

const setSize = vi.hoisted(() => vi.fn());
vi.mock("../shared/api", async (real) => ({ ...(await real<object>()), inTauri: true }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ setSize, hide() {}, onFocusChanged: async () => () => {} }) }));

it("the window fits the bar also while the bar still grows in", async () => {
  document.body.innerHTML = `<div class="bar"><input id="q"/><div class="modes"><button data-v="ask"></button></div><button id="say"></button><button id="mic"></button><button id="send"></button><button id="stop" hidden></button><div class="queue"></div><ol class="steps"></ol><div class="note"></div><div class="answer"></div><div class="cards"></div></div>`;
  const card = document.querySelector<HTMLElement>(".bar")!;
  Object.defineProperty(card, "offsetHeight", { value: 54 });
  card.getBoundingClientRect = () => ({ height: 54 * 0.96 }) as DOMRect; // `bar-in` begins at this scale
  vi.stubGlobal("ResizeObserver", class { constructor(private seen: () => void) {} observe() { this.seen(); } unobserve() {} disconnect() {} });
  (await import("./bar")).mountBar();
  await vi.waitFor(() => expect(setSize).toHaveBeenCalled());
  expect(setSize.mock.calls[0][0].height).toBe(54 + 24);
});
