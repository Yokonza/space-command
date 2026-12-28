// The pointer of our own: it glides to where the work happens, with a water ripple at each click, a caret with a
// shimmer while typing and a sign for scrolling. Only a picture: the person's mouse stays where it is, and no part of
// this takes a click.
import { div } from "./marks";

export type HandKind = "clicking" | "typing" | "scrolling" | "opening" | "waiting";

const RIPPLE_MS = 900;

export class Hand {
  el = div(
    "hand",
    `<svg class="hand-a" viewBox="0 0 28 30" aria-hidden="true"><path d="M4 3.2 L23.4 13.4 Q25 14.4 23.2 15.1 L15.2 17.6 L11.4 25.2 Q10.4 26.9 9.8 25 L2.6 4.5 Q2.2 2.4 4 3.2Z"/></svg>` +
      `<span class="hand-t"><i></i><i></i><i></i></span><span class="hand-s"><i></i></span><span class="hand-l"></span>`,
  );
  calm = false; // reduced motion: it stands at its place at once
  /** A ripple begins: the click is seen now. */
  onRipple = () => {};
  at: [number, number] | null = null; // where it goes or stands
  private ran = 0;
  private p = [0, 0];
  private v = [0, 0];
  private click: { at: [number, number]; by: number } | null = null; // its ripple waits until the pointer is there

  /** Goes to `at`. Coming into sight it starts at `from`. */
  go(at: [number, number], kind: HandKind, click: boolean, from: [number, number], now: number) {
    const jump = !this.at || Math.hypot(at[0] - this.at[0], at[1] - this.at[1]) > 40;
    if (this.click && jump) this.ripple(this.click.at); // a quicker click came: the last one still shows, at its own place
    if (this.click && !click && !jump) this.click = null; // the same act, now known to be no click
    if (!this.el.classList.contains("on")) {
      if (!this.at || jump) [this.p, this.v] = [[...(this.at ?? from)], [0, 0]];
      this.el.classList.add("on");
    }
    this.at = at;
    if (this.calm) [this.p, this.v] = [[...at], [0, 0]];
    this.place();
    if (click) this.click = { at, by: now + 450 };
    this.kind(kind);
  }

  kind(k: HandKind) {
    this.el.dataset.kind = k;
  }

  label(text: string) {
    this.el.querySelector(".hand-l")!.textContent = text;
  }

  hide() {
    this.el.classList.remove("on");
  }

  // The caret's letters and the wheel run on.
  private get works() {
    return !this.calm && this.el.classList.contains("on") && ["typing", "scrolling"].includes(this.el.dataset.kind!);
  }

  get moving() {
    return this.works || this.gliding;
  }

  private get gliding() {
    return !!this.click || (!!this.at && Math.hypot(this.at[0] - this.p[0], this.at[1] - this.p[1], this.v[0] / 20, this.v[1] / 20) > 0.3);
  }

  step(dt: number, now: number) {
    if (this.works && now - this.ran > 30) this.el.style.setProperty("--t", ((this.ran = now) / 1000).toFixed(3)); // 30 a second, as the smoke
    if (!this.at || !this.gliding) return;
    dt = Math.min(dt, 1 / 20);
    const w = 15, n = Math.ceil(dt * 240), h = dt / n; // critically damped: quick off, a soft landing, never past it
    for (let i = 0; i < n; i++)
      for (const k of [0, 1]) {
        this.v[k] += (-w * w * (this.p[k] - this.at[k]) - 2 * w * this.v[k]) * h;
        this.p[k] += this.v[k] * h;
      }
    if (!this.click && !this.gliding) [this.p, this.v] = [[...this.at], [0, 0]];
    this.place();
    if (this.click && (Math.hypot(this.at[0] - this.p[0], this.at[1] - this.p[1]) < 8 || now > this.click.by)) {
      this.ripple(this.click.at);
      this.click = null;
    }
  }

  private place() {
    const lean = Math.max(-14, Math.min(14, this.v[0] * 0.008)); // into the way it goes
    this.el.style.transform = `translate(${this.p[0].toFixed(1)}px, ${this.p[1].toFixed(1)}px)`;
    this.el.style.setProperty("--lean", `${lean.toFixed(1)}deg`);
  }

  private ripple([x, y]: [number, number]) {
    const r = div("ripple", "<i></i><i></i><i></i>");
    r.style.transform = `translate(${x}px, ${y}px)`;
    this.el.before(r);
    setTimeout(() => r.remove(), RIPPLE_MS + 100);
    this.el.classList.remove("press");
    void this.el.offsetWidth; // a second click presses again
    this.el.classList.add("press");
    this.onRipple();
  }
}
