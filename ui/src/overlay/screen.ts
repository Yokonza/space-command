// Another screen's numbers and marks (SC-19): a window of its own there, which the app closes when none is left.
import { invoke, listen, type MoreMarks } from "../shared/api";
import { div, mountMarks } from "./marks";
import "./overlay.css";

export function mountScreen(root: HTMLElement, screen: string) {
  root.classList.add("ov");
  const said = div("sr");
  said.setAttribute("aria-live", "polite");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  invoke("state").then(({ settings: { overlay: o, motion } }) => {
    root.toggleAttribute("data-still", still || motion === "off");
    root.style.setProperty("--acc", o.glow_color);
  }, () => {});
  // The areas are already in this window's CSS pixels.
  const marks = mountMarks(root, { toLocal: (r) => r, announce: (text) => (said.textContent = text), gone: () => void invoke("marks_over", { screen: Number(screen) }).catch(() => {}) });
  root.append(said);
  let had = { numbers: "null", marks: "null" };
  const show = (all: MoreMarks) => {
    const mine = { numbers: all[screen]?.numbers ?? null, marks: all[screen]?.marks ?? null };
    const now = { numbers: JSON.stringify(mine.numbers), marks: JSON.stringify(mine.marks) };
    if (now.numbers !== had.numbers) marks.numbers(mine.numbers);
    if (now.marks !== had.marks) marks.explain(mine.marks);
    had = now;
  };
  const off = listen("more_marks", show);
  // What came before this page listened.
  invoke("more_marks_now").then(show, () => {});
  return () => (off(), marks.stop());
}
