// The numbers and the marks that explain, on the overlay's screen and on each other screen they are on (main.ts).
import { t } from "../lang";
import { placeLabels } from "./labels";

export type Rect = [number, number, number, number];
export const asRect = (a: unknown): Rect | null => (Array.isArray(a) && a.length === 4 && a.every((n) => typeof n === "number") ? (a as Rect) : null);
export const bounds = (root: HTMLElement): [number, number] => [root.clientWidth || innerWidth, root.clientHeight || innerHeight];
// jsdom and hidden windows measure 0: estimate from the text instead
export const sizeOf = (l: HTMLElement): [number, number] => [l.offsetWidth || l.textContent!.length * 7 + 20, l.offsetHeight || 24];

const OUT_MS = 200;

export interface MarksOpts {
  toLocal: (r: Rect) => Rect;
  announce: (text: string) => void;
  /** Their time is over and none is left. */
  gone?: () => void;
}

/** `root` gets both layers, the numbers over the marks. */
export function mountMarks(root: HTMLElement, opts: MarksOpts) {
  const { toLocal, announce } = opts;
  const marks = div("marks");
  const notes = div("notes");
  root.append(notes, marks);
  const over = () => !marks.childElementCount && !notes.childElementCount && opts.gone?.();

  // They fade as softly as they came; `bye` marks one that is on its way out.
  const leave = (els: Iterable<Element>, then?: () => void) => {
    const all = [...els].filter((e) => !e.classList.contains("bye"));
    for (const e of all) {
      e.classList.add("bye");
      e.animate?.([{ opacity: 0 }], { duration: OUT_MS, easing: "ease-in", fill: "forwards" });
    }
    setTimeout(() => (all.forEach((e) => e.remove()), then?.()), OUT_MS);
  };

  // Number labels: gone after 20 s, at the next order, or with new ones.
  let numbersTimer = 0;
  function numbers(list: { n: number; area: unknown }[] | null) {
    clearTimeout(numbersTimer);
    leave(marks.children);
    if (!list) return;
    numbersTimer = window.setTimeout(() => leave(marks.children, over), 20000);
    if (list.length) announce(`Numbers ${list[0].n} to ${list[list.length - 1].n} are on screen. Say one to pick it.`);
    list.forEach((m, i) => {
      const a = asRect(m.area);
      if (!a) return;
      const [x, y] = toLocal(a);
      const e = div("mark", String(m.n));
      e.style.transform = `translate(${x}px, ${y}px)`;
      e.style.animationDelay = `${Math.min(i * 18, 300)}ms`;
      marks.append(e);
    });
  }

  // Marks that explain (box, circle, underline, arrow, note), each with its own place and a short label. They never
  // take a click and leave after 10 s, at the next order, or with "clear the marks".
  let notesTimer = 0;
  let shown = new Map<string, HTMLElement[]>();
  function explain(list: { kind: string; area: unknown; text?: string }[] | null) {
    const key = (m: { kind: string; area: unknown; text?: string }) => JSON.stringify([m.kind, m.area, m.text ?? ""]);
    // The app resends the list without a mark that moved or closed: drop only those, keep the rest as they are.
    // The same list again was asked for again: it shows anew, with its full time.
    if (list && list.length < shown.size && list.every((m) => shown.has(key(m)))) {
      const keep = new Set(list.map(key));
      for (const [k, els] of shown) if (!keep.has(k)) (leave(els), shown.delete(k));
      return;
    }
    clearTimeout(notesTimer);
    leave(notes.children);
    shown = new Map();
    if (!list) return;
    notesTimer = window.setTimeout(() => ((shown = new Map()), leave(notes.children, over)), 10000);
    const names = list.map((m) => m.text?.trim()).filter(Boolean);
    if (list.length) announce(names.length ? t("Marked: {names}.", { names: names.join(", ") }) : t("{n} mark on screen.|{n} marks on screen.", { n: list.length }));
    const targets: Rect[] = [], others: Rect[] = [], labels: HTMLElement[] = [];
    list.forEach((m, i) => {
      const a = asRect(m.area);
      if (!a) return;
      const [x, y, w, h] = toLocal(a);
      const kind = ["box", "circle", "underline", "arrow", "note"].includes(m.kind) ? m.kind : "box";
      const pad = kind === "circle" ? 10 : kind === "box" ? 5 : 0;
      const e = div(`note-m note-${kind}`);
      e.style.transform = `translate(${x - pad}px, ${y - pad}px)`;
      e.style.width = `${w + pad * 2}px`;
      e.style.height = `${h + pad * 2}px`;
      e.style.animationDelay = `${i * 80}ms`;
      if (kind === "arrow") e.innerHTML = `<svg class="note-arrow" viewBox="0 0 40 40" aria-hidden="true"><path d="M4 4 L33 33"/><polygon points="40,40 26,36 36,26"/></svg>`;
      notes.append(e);
      const els = [e];
      // the arrow's tail is part of what a label must not cover
      const t: Rect = kind === "arrow" ? [x - 40, y - 40, w + 40, h + 40] : [x - pad, y - pad, w + pad * 2, h + pad * 2];
      if (m.text) {
        const l = div("note-l");
        l.textContent = m.text.slice(0, 40);
        l.style.animationDelay = e.style.animationDelay;
        notes.append(l);
        els.push(l);
        targets.push(t);
        labels.push(l);
      } else others.push(t);
      shown.set(key(m), els);
    });
    placeLabels(targets, labels.map(sizeOf), bounds(root), others).forEach(([lx, ly], i) => (labels[i].style.transform = `translate(${lx}px, ${ly}px)`));
  }

  return { numbers, explain, stop: () => [numbersTimer, notesTimer].forEach((x) => clearTimeout(x)) };
}

export function div(cls: string, html = "") {
  const d = document.createElement("div");
  d.className = cls;
  d.innerHTML = html;
  return d;
}
