// Captions under the character. The panel is always centred under it. Words never move inside
// the text block; as a line grows the whole block eases left by half the growth on a calm,
// critically damped spring, so it widens evenly to both sides. Only the last word may change.
import { invoke, type Events, type Settings } from "../shared/api";
import { capital } from "../shared/capital";
import { nearestWeight } from "../shared/fonts";
import { localize, onLang, said, t } from "../lang";

type O = Settings["overlay"];

/** Letters that stand alone (Latin, Greek, Cyrillic, punctuation) come one by one; Bangla or Arabic ones join, so a word stays whole. */
const ALONE = /^[\u0000-\u024f\u0370-\u052f\u1e00-\u206f]*$/;
export const letters = (word: string) => (ALONE.test(word) ? word.split("") : [word]);

/** One next step after a failure (app/src/app/repair.rs): "again" asks again, "rows_again" does a finished table once more, else a page of the main window.
 *  `undo`: takes back what an order just did instead. */
export type Next = { line: string; button: string; action: string; undo?: Events["undo"] };

// Text colour: Light and Dark are fixed (white on a Glass or Dark background, as before). Auto picks
// dark text when what sits behind the words is bright: the desktop (luminance 0..1), or the desktop
// seen through the background, whose tint lets part of it show (Glass about half, Dark almost none).
// How bright the words' surround is: the desktop, seen through the caption background if any. Backgrounds blend in
// sRGB, so the mix is done there: glass is 46% rgba(20, 34, 62) plus about 6% white sheen, dark 82% rgba(8, 16, 34)
// (overlay.css). Checked in the built app over testwin backdrops (app/captions.mjs): within 0.01 of the measured light.
const toV = (l: number) => (l <= 0.0031308 ? 12.92 * l : 1.055 * l ** (1 / 2.4) - 0.055);
const toL = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const behindOf = (l: number, bg: O["background"]) => {
  if (bg === "none") return l;
  const m = bg === "glass" ? 0.54 * toV(l) + 0.054 : 0.18 * toV(l) + 0.049;
  return toL(bg === "glass" ? m + 0.06 * (1 - m) : m);
};
const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

export const inkFor = (color: O["color"], luminance: number | null, bg: O["background"] = "none"): "dark" | "light" => {
  if (color !== "auto") return bg === "none" ? color : "light";
  if (luminance === null) return "light";
  const behind = behindOf(luminance, bg);
  // White and the dark ink (#14161d, luminance 0.008) read equally well at luminance 0.197: below it white is
  // the clearer, above it dark. (At 0.5, light-grey desktops got white words at 1.9:1 to 4.2:1.)
  return behind > 0.197 ? "dark" : "light";
};

/** Auto colour over a busy desktop (a photo, a window edge): when the chosen ink is below 5:1 against any sampled
 *  point, a soft panel goes behind the words, for this reply only. 5, not 4.5: letters' soft edges measured up to
 *  0.25 below the estimate in the app, and the aim is 4.5 for the letters themselves. */
export const busyFor = (color: O["color"], samples: number[] | null, bg: O["background"] = "none"): boolean => {
  if (color !== "auto" || bg === "dark" || !samples?.length) return false;
  const ink = inkFor(color, samples.reduce((a, b) => a + b, 0) / samples.length, bg) === "dark" ? 0.0081 : 1;
  return samples.some((l) => contrast(ink, behindOf(l, bg)) < 5);
};

export const readingMs = (words: number) => Math.max(3000, Math.min(1500 + 350 * words, 10000));

export class Captions {
  el = document.createElement("div");
  private bg = document.createElement("div");
  private clip = document.createElement("div");
  private text = document.createElement("div");
  private sr = document.createElement("div");
  tools = document.createElement("div");
  private note = document.createElement("span");
  // The next step after a failure: its line and one button, inside `tools` so it is clickable through the overlay.
  private fix = document.createElement("span");
  private fixLine = document.createElement("span");
  private fixBtn = document.createElement("button");
  private nextStep: Next | null = null;
  pinned = false;
  private id = "";
  private words: HTMLSpanElement[] = [];
  private shown = "";
  private hideTimer = 0;
  private nextAt = 0;
  private right = 0;
  private x = 0; // block offset from the centre, springing toward -width / 2
  private vx = 0;
  private tx = 0;
  private raf = 0;
  private last = 0;
  private fresh = true;
  private measured = 0;
  private lh = 0;
  private rows = 0; // lines that show
  private maxW = 680;
  private metric = "";
  private luminance: number | null = null;
  private samples: number[] | null = null;
  private at = [0, 0];
  o!: O;
  reduced = false;
  onEmpty: () => void = () => {};

  constructor() {
    this.el.className = "cap";
    this.bg.className = "cap-bg";
    this.clip.className = "cap-clip";
    this.text.className = "cap-text";
    this.text.dir = "auto"; // an answer may be in Arabic whatever the language of the app is
    this.sr.className = "sr";
    this.sr.setAttribute("aria-live", "polite");
    this.clip.append(this.text);
    this.tools.className = "cap-tools";
    this.tools.innerHTML = TOOLS;
    onLang(localize(this.tools));
    this.note.className = "cap-note";
    this.note.setAttribute("role", "status");
    this.tools.append(this.note);
    this.fix.className = "cap-fix";
    this.fix.append(this.fixLine, this.fixBtn);
    this.tools.append(this.fix);
    this.fixBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      const n = this.nextStep;
      if (!n) return;
      const done = n.undo ? invoke("undo_offered", n.undo) : n.action === "rows_again" ? invoke("rows_again") : n.action === "again" ? invoke("ask", { text: "try again" }) : invoke("open_main", { page: n.action });
      this.next(null);
      done.catch((x) => this.say(x instanceof Error ? x.message : String(x)));
    });
    this.el.append(this.bg, this.clip, this.tools, this.sr);
  }

  // The words on screen now, for copy and replay.
  get current() {
    return this.shown;
  }

  pin(on: boolean) {
    this.pinned = on;
    this.el.classList.toggle("pinned", on);
    const b = this.tools.querySelector<HTMLElement>('[data-a="pin"]')!;
    b.setAttribute("aria-pressed", String(on));
    b.setAttribute("aria-label", on ? t("Unpin") : t("Pin, keep it on screen"));
    if (on) clearTimeout(this.hideTimer);
    else if (this.id) this.hideTimer = window.setTimeout(() => this.fadeOut(240), 2500);
  }

  // Short feedback under the caption, such as "Copied".
  say(text: string) {
    this.note.textContent = said(text);
    clearTimeout(this.noteTimer);
    this.noteTimer = window.setTimeout(() => (this.note.textContent = ""), 2400);
  }
  private noteTimer = 0;

  // Replay needs a voice; without one the button is hidden.
  canReplay(on: boolean) {
    this.tools.querySelector<HTMLElement>('[data-a="replay"]')!.hidden = !on;
  }

  get active() {
    return this.id !== "";
  }

  // Where the caption hangs: centre x, top y, and the widest it may be.
  place(cx: number, top: number, areaW: number) {
    this.maxW = Math.min(680, areaW * 0.72);
    this.text.style.maxWidth = `${this.maxW}px`;
    this.at = [cx, top];
    this.el.style.left = `${cx}px`;
    this.el.style.top = `${top}px`;
  }

  // The most the caption can cover, in overlay CSS pixels: [x, y, w, h].
  area(): [number, number, number, number] {
    return [this.at[0] - this.maxW / 2, this.at[1], this.maxW, this.o.lines * this.o.text_size * 1.35];
  }

  /** Changes when the words lie over another part of the screen: they moved, or got a line more. */
  get spot() {
    return `${this.area().map(Math.round)}|${this.rows}`;
  }

  // How bright the desktop is behind the caption at each sampled point, 0..1, or null when unknown.
  backdrop(samples: number[] | null) {
    this.samples = samples;
    this.luminance = samples?.length ? samples.reduce((a, b) => a + b, 0) / samples.length : null;
    if (this.o) this.ink(this.o);
  }

  private ink(o: O) {
    this.el.dataset.ink = inkFor(o.color, this.luminance, o.background);
    if (busyFor(o.color, this.samples, o.background)) this.el.dataset.busy = "";
    else delete this.el.dataset.busy;
  }

  style(o: O) {
    this.o = o;
    const d = this.el.dataset;
    d.bg = o.background;
    this.ink(o);
    d.anim = this.reduced ? "fade" : o.animation;
    this.el.style.setProperty("--cap-size", `${o.text_size}px`);
    this.el.style.setProperty("--cap-weight", String(nearestWeight(o.font, o.weight)));
    this.el.style.setProperty("--cap-font", `"${o.font}", "Geist", "Segoe UI Variable Text", system-ui, sans-serif`);
    this.el.style.setProperty("--cap-lines", String(o.lines));
    // font, size or weight changed under a reply on screen: measure the lines again
    const metric = `${o.font}|${o.text_size}|${o.weight}`;
    if (metric !== this.metric) {
      this.metric = metric;
      this.lh = this.measured = this.right = 0;
      if (this.words.length) this.fit();
      // Loaded before the first reply needs it: measured in a stand-in font, the first panel cut its words off.
      document.fonts?.load?.(`${nearestWeight(o.font, o.weight)} ${o.text_size}px "${o.font}"`).then(() => this.refit(), () => {});
    }
  }

  /** A font arrived after the lines were measured: measure them again. */
  refit() {
    if (this.words.length) ((this.lh = this.measured = this.right = 0), this.fit());
  }

  reply(id: string, text: string, done: boolean) {
    if (!this.o?.replies) return;
    if (id !== this.id) this.reset(id);
    this.update(text, done);
  }

  /** r36p: says `text` to a screen reader through the same polite line as replies (marks, numbers, the pill). */
  announce(text: string) {
    if (text) this.sr.textContent = text;
  }

  /** Shows (or clears, with null) the next step under this reply. Call it after `reply`. */
  next(n: Next | null | undefined) {
    this.nextStep = n && this.o?.replies && this.id ? n : null;
    this.fix.style.display = this.nextStep ? "inline-flex" : "none";
    this.tools.style.opacity = this.nextStep ? "1" : "";
    if (!n || !this.nextStep) return;
    this.fixLine.textContent = said(this.nextStep.line);
    this.fixBtn.textContent = said(this.nextStep.button);
    if (n.undo) this.fixBtn.insertAdjacentHTML("afterbegin", UNDO);
    this.sr.textContent = `${this.shown} ${said(this.nextStep.line)}`;
    // Time to read the line and reach the button.
    clearTimeout(this.hideTimer);
    if (!this.pinned) this.hideTimer = window.setTimeout(() => this.fadeOut(240), n.undo ? 10000 : 15000);
  }

  /** Undo for what the order just did. The next step after a failure stays: it matters more. */
  offer(u: Events["undo"]) {
    if (this.nextStep && !this.nextStep.undo) return;
    this.next(u && { line: capital(u.what), button: "Undo", action: "undo", undo: u });
  }

  /** A new task began: the words of the one before leave. */
  begin(id: string) {
    if (id !== this.id && !this.pinned) this.fadeOut(240);
  }

  stop() {
    this.pin(false);
    this.fadeOut(0);
  }

  private reset(id: string) {
    clearTimeout(this.hideTimer);
    this.hideTimer = 0;
    this.fresh = true;
    this.id = id;
    this.next(null);
    this.words = [];
    this.shown = "";
    this.right = this.measured = this.lh = 0;
    this.text.textContent = "";
    this.text.style.transform = "";
    this.el.classList.remove("out");
    this.el.classList.add("in");
    this.bg.style.width = this.bg.style.height = "0px";
  }

  private zoom() {
    return parseFloat(getComputedStyle(document.documentElement).zoom || "1") || 1;
  }

  private update(text: string, done: boolean) {
    const parts = text.split(/\s+/).filter(Boolean);
    const now = performance.now();
    const anim = this.el.dataset.anim;
    // The text may get shorter ("Stopped." after half an answer): the words past its end go.
    while (this.words.length > parts.length) {
      const w = this.words.pop()!;
      w.nextSibling?.remove();
      w.remove();
      this.measured = this.right = 0;
    }
    const typed = anim === "type" || anim === "soft"; // letter by letter
    let fresh = 0;
    for (let i = 0; i < parts.length; i++) {
      const w = this.words[i];
      if (w) {
        if (w.dataset.t !== parts[i]) {
          // Mostly the last word growing; but "Thinking" gives way to the answer, and an end may differ from what streamed.
          if (!parts[i].startsWith(w.dataset.t!)) this.measured = this.right = 0;
          w.dataset.t = parts[i];
          if (typed) this.typeInto(w, parts[i], 0);
          else w.firstChild!.textContent = parts[i];
        }
        continue;
      }
      const s = document.createElement("span");
      s.className = "w";
      s.dataset.t = parts[i];
      const delay = anim === "none" || this.reduced ? 0 : Math.max(0, Math.min(this.nextAt - now, 450));
      this.nextAt = Math.max(now, this.nextAt) + (typed ? parts[i].length * 26 + 30 : 52 + (fresh++ % 3) * 6);
      if (typed) this.typeInto(s, parts[i], delay);
      else {
        s.append(parts[i]);
        s.style.animationDelay = `${delay}ms`;
      }
      this.text.append(s, " ");
      this.words.push(s);
    }
    this.shown = parts.join(" ");
    this.fit();
    if (done) {
      this.sr.textContent = this.shown;
      clearTimeout(this.hideTimer);
      if (!this.pinned) this.hideTimer = window.setTimeout(() => this.fadeOut(240), readingMs(parts.length) + Math.max(0, this.nextAt - now));
    }
  }

  private typeInto(s: HTMLSpanElement, word: string, delay: number) {
    const parts = letters(word); // joined letters: the word comes whole
    // The letters it already has stay; from the first that differs, the new word is typed.
    let have = 0;
    while (have < s.childNodes.length && s.childNodes[have].textContent === parts[have]) have++;
    while (s.childNodes.length > have) s.lastChild!.remove();
    for (let i = have; i < parts.length; i++) {
      const c = document.createElement("span");
      c.className = "c";
      c.textContent = parts[i];
      c.style.animationDelay = `${delay + (i - have) * 26}ms`;
      s.append(c);
    }
  }

  // The panel follows the text block; when there are more lines than allowed, older lines slide up.
  private fit() {
    const z = this.zoom();
    const r = this.text.getBoundingClientRect();
    const lh = (this.lh ||= parseFloat(getComputedStyle(this.text).lineHeight) || 33);
    const lines = Math.max(1, Math.round(r.height / z / lh));
    const keep = (this.rows = Math.min(lines, this.o.lines));
    const shift = (lines - keep) * lh;
    this.text.style.transform = shift ? `translateY(${-shift}px)` : "";
    this.clip.style.height = `${keep * lh}px`;
    this.clip.classList.toggle("more", shift > 0);
    // widest line: words never move inside the block, so each is measured once
    for (; this.measured < this.words.length; this.measured++) this.right = Math.max(this.right, this.words[this.measured].getBoundingClientRect().right - r.left);
    const last = this.words[this.words.length - 1];
    if (last) this.right = Math.max(this.right, last.getBoundingClientRect().right - r.left);
    const width = Math.ceil(this.right / z);
    this.bg.style.height = `${keep * lh}px`;
    this.tools.style.top = `${keep * lh + 11}px`;
    this.tx = -width / 2;
    if (this.fresh || this.reduced) {
      // first words of a reply (or reduced motion): start centred, no travel
      this.fresh = false;
      this.x = this.tx;
      this.vx = 0;
      this.move();
    } else if (!this.raf) {
      this.last = performance.now();
      this.raf = requestAnimationFrame(this.spring);
    }
  }

  // the block sits at x; the panel always spans -x..x, so it stays centred while it grows
  private move() {
    this.el.style.transform = `translateX(${this.x.toFixed(2)}px)`;
    this.bg.style.width = `${(-2 * this.x).toFixed(2)}px`;
    this.tools.style.width = this.bg.style.width;
  }

  // Calm horizontal spring (critically damped: no overshoot, no jitter).
  private spring = (now: number) => {
    const dt = Math.min(0.05, Math.max(0, now - this.last) / 1000);
    this.last = now;
    this.raf = 0;
    const w = 11;
    this.vx += (-w * w * (this.x - this.tx) - 2 * w * this.vx) * dt;
    this.x += this.vx * dt;
    if (Math.abs(this.x - this.tx) < 0.2 && Math.abs(this.vx) < 2) (this.x = this.tx), (this.vx = 0);
    this.move();
    if (this.x !== this.tx) this.raf = requestAnimationFrame(this.spring);
  };

  private fadeOut(ms: number) {
    clearTimeout(this.hideTimer);
    if (!this.id) return;
    this.el.style.setProperty("--out-ms", `${ms}ms`);
    this.el.classList.remove("in");
    this.el.classList.add("out");
    const id = this.id;
    this.hideTimer = window.setTimeout(() => {
      if (this.id !== id) return;
      this.id = "";
      this.next(null);
      this.words = [];
      this.text.textContent = "";
      this.el.classList.remove("out");
      this.onEmpty();
    }, ms + 420);
  }
}

const ico = (d: string) => `<svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
const UNDO = ico('<path d="M3 8a5 5 0 1 0 1.5-3.6M3 3v2.5h2.5"/>'); // as `undo` in shared/icons.tsx
const TOOLS = [
  `<button data-a="pin" aria-pressed="false" aria-label="Pin, keep it on screen" title="Pin, keep it on screen">${ico('<path d="M6 2.5h4M7 2.5v4L4.5 9h7L9 6.5v-4M8 9v4.5"/>')}</button>`,
  `<button data-a="copy" aria-label="Copy the reply" title="Copy the reply">${ico('<rect x="5.5" y="5.5" width="8" height="8" rx="2"/><path d="M10.5 3.5a1.5 1.5 0 0 0-1.5-1H4A1.5 1.5 0 0 0 2.5 4v5A1.5 1.5 0 0 0 4 10.5"/>')}</button>`,
  `<button data-a="replay" aria-label="Say it again" title="Say it again">${ico('<path d="M3 6.5h5.5a3.5 3.5 0 0 1 0 7H6"/><path d="M5.5 4 3 6.5 5.5 9"/>')}</button>`,
  `<button data-a="close" aria-label="Close the reply" title="Close the reply">${ico('<path d="m4.5 4.5 7 7M11.5 4.5l-7 7"/>')}</button>`,
].join("");
