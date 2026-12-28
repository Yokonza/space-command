import { afterEach, expect, it, vi } from "vitest";
import { fake, type MoreMarks } from "../shared/api";
import { mountScreen } from "./screen";

afterEach(() => (vi.useRealTimers(), vi.restoreAllMocks()));

const n = (...all: number[]) => all.map((i) => ({ n: i, area: [i, 0, 10, 10] }));

it("SC-19: another screen shows its own numbers and marks, also those from before it was there, and then goes", async () => {
  vi.useFakeTimers();
  const sent: unknown[] = [];
  const before: MoreMarks = { 1: { numbers: n(4, 5) }, 2: { numbers: n(9) } };
  const run = fake.run;
  vi.spyOn(fake, "run").mockImplementation(((cmd: string, args: never) => (cmd === "more_marks_now" ? Promise.resolve(before) : cmd === "marks_over" ? Promise.resolve(void sent.push(args)) : run.call(fake, cmd as "state", args))) as typeof fake.run);
  const root = document.createElement("div");
  const off = mountScreen(root, "1");
  const seen = () => [...root.querySelectorAll(".mark:not(.bye)")].map((e) => e.textContent);
  await vi.advanceTimersByTimeAsync(0);
  expect(seen()).toEqual(["4", "5"]);
  // A mark comes later: the numbers stay as they are.
  const four = root.querySelector(".mark:not(.bye)");
  fake.emit("more_marks", { 1: { ...before[1], marks: [{ kind: "box", area: [0, 0, 9, 9], text: "Save" }] } });
  expect(root.querySelector(".mark:not(.bye)")).toBe(four);
  expect(root.querySelector(".note-l:not(.bye)")!.textContent).toBe("Save");
  await vi.advanceTimersByTimeAsync(10_000);
  expect(sent).toEqual([]);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(seen()).toEqual([]);
  await vi.advanceTimersByTimeAsync(200); // the window closes once they have faded
  expect(sent).toEqual([{ screen: 1 }]);
  fake.emit("more_marks", { 1: { numbers: n(7) } });
  expect(seen()).toEqual(["7"]);
  fake.emit("more_marks", { 2: { numbers: n(7) } });
  expect(seen()).toEqual([]);
  off();
});
