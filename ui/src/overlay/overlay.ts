// The desktop overlay: character, voice lines, captions, control glow, a pointer of our own, a line round the window it
// works in, number labels, marks that explain, guide steps, menu.
// One requestAnimationFrame loop drives everything and stops when nothing moves.
import { inTauri, invoke, listen, registerFonts, savedFonts, type AppState, type Events, type Settings } from "../shared/api";
import { apart, draw, type Pose } from "./character";
import { Director, MOODS, WORK, type Mood } from "./acting";
import { Captions } from "./captions";
import { Glow } from "./glow";
import { Hand, type HandKind } from "./hand";
import { placeLabels } from "./labels";
import { asRect, bounds, div, mountMarks, sizeOf, type Rect } from "./marks";
import { onLang, replied, said, t } from "../lang";
import "./overlay.css";

declare module "../shared/api" {
  interface Events {
    /** What it does right now; `at` in CSS pixels. "none": the task is over. */
    activity: { kind: "thinking" | "typing" | "clicking" | "scrolling" | "reading" | "searching" | "opening" | "waiting" | "none"; at?: [number, number] | null };
    /** The person's mouse, in the overlay's CSS pixels. */
    pointer: [number, number];
  }
}

// Work on the PC itself: the aura shows from the first of these until the task ends.
const HANDS = new Set<string>(["typing", "clicking", "scrolling", "opening"]);
const BUSY = new Set<string>([...WORK, "acting", "thinking", "searching"]);

export interface Stats {
  intervals: number[];
  work: number[];
}

export interface OverlayOpts {
  // Turns an area from the app (screen pixels) into CSS pixels inside the root.
  toLocal?: (r: Rect) => Rect;
  hot?: (r: Rect | null) => void;
}

const screenToLocal = (r: Rect): Rect => {
  const d = devicePixelRatio || 1;
  return [r[0] / d - window.screenX, r[1] / d - window.screenY, r[2] / d, r[3] / d];
};

export function mountOverlay(root: HTMLElement, opts: OverlayOpts = {}) {
  const toLocal = opts.toLocal ?? screenToLocal;
  const hot = opts.hot ?? ((rect) => void invoke("overlay_hot", { rect }).catch(() => {}));
  root.classList.add("ov");

  const dir = new Director();
  const caps = new Captions();
  const glow = new Glow();
  const cv = document.createElement("canvas");
  cv.className = "char";
  cv.setAttribute("role", "img");
  cv.setAttribute("aria-label", "Space Command");
  const pill = div("ctl-pill");
  const hand = new Hand();
  hand.onRipple = () => dir.tap();
  const winLine = div("win-line");
  // Guide mode that teaches: a highlight round the control, an arrow from the pointer, a short label.
  const teach = div("teach");
  const arrow = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  arrow.classList.add("teach-arrow");
  arrow.innerHTML = `<path class="under"/><path/><polygon/>`;
  const teachL = div("teach-l");
  teachL.setAttribute("role", "status");
  const menu = div("menu");
  menu.setAttribute("role", "menu");
  root.append(glow.canvas, glow.soft, winLine);
  const marks = mountMarks(root, { toLocal, announce: (text) => caps.announce(text) });
  root.append(arrow, teach, teachL, hand.el, pill, cv, caps.el, menu);

  let app: AppState | null = null;
  let o: Settings["overlay"] | null = null;
  let size = 64;
  let pos = { x: 0.5, y: 0.04 };
  let cssW = 0, cssH = 0, dpr = 0;
  let mood: Mood = "hidden";
  let dragging: { dx: number; dy: number; moved: boolean } | null = null;
  let saving = 0;
  let capFont = "";
  let holdTimer = 0, holding = false;
  const stats: Stats = { intervals: [], work: [] };
  const osReduced = matchMedia("(prefers-reduced-motion: reduce)");
  let onBattery = false; // on battery the character rests sooner, and what moves is drawn half as often

  // ---- layout ----
  // The window may cover the whole screen, so the aura reaches its edges; the pill and the ship stay off the taskbar.
  // shortcut: a taskbar at the bottom only; one on another side needs that side's inset here too.
  let under = 0;
  const measure = () => {
    const { availTop = NaN, availHeight } = screen as Screen & { availTop?: number };
    under = clamp(window.screenY + innerHeight - availTop - availHeight || 0, 0, innerHeight * 0.2);
    pill.style.marginBottom = `${under}px`;
  };
  measure();
  const box = () => {
    const w = size * 1.7, h = size * 1.4;
    const cx = pos.x * root.clientWidth, top = pos.y * (root.clientHeight - under);
    return { w, h, cx, cy: top + h * 0.56, left: cx - w / 2, top };
  };
  function layout() {
    const b = box();
    const d = devicePixelRatio || 1;
    if (b.w !== cssW || b.h !== cssH || d !== dpr) {
      cssW = b.w;
      cssH = b.h;
      dpr = d;
      cv.width = Math.round(b.w * d);
      cv.height = Math.round(b.h * d);
      cv.style.width = `${b.w}px`;
      cv.style.height = `${b.h}px`;
      drawn = null; // a new size empties it
    }
    cv.style.transform = `translate(${b.left}px, ${b.top}px)`;
    caps.place(b.cx, b.cy + size * 0.36 + 14, root.clientWidth);
    if (o && spot !== (spot = caps.spot)) behindChanged();
    sendHot();
  }
  let lastHot = "";
  function sendHot() {
    const b = box();
    let r: Rect | null = dir.visible && !app?.hidden ? [b.cx - size * 0.56, b.cy - size * 0.36, size * 1.12, size * 0.72] : null;
    if (r && menu.classList.contains("open")) {
      const m = menu.getBoundingClientRect(), rr = root.getBoundingClientRect();
      const x0 = Math.min(r[0], m.left - rr.left), y0 = Math.min(r[1], m.top - rr.top);
      const x1 = Math.max(r[0] + r[2], m.right - rr.left), y1 = Math.max(r[1] + r[3], m.bottom - rr.top);
      r = [x0, y0, x1 - x0, y1 - y0];
    }
    if (r && caps.active) {
      // the caption buttons must receive the mouse too
      const t = caps.tools.getBoundingClientRect(), rr = root.getBoundingClientRect();
      if (t.width) {
        const x0 = Math.min(r[0], t.left - rr.left), y0 = Math.min(r[1], t.top - rr.top);
        const x1 = Math.max(r[0] + r[2], t.right - rr.left), y1 = Math.max(r[1] + r[3], t.bottom - rr.top);
        r = [x0, y0, x1 - x0, y1 - y0];
      }
    }
    const key = JSON.stringify(r?.map(Math.round) ?? null);
    if (key === lastHot) return;
    lastHot = key;
    hot(r && (r.map(Math.round) as Rect));
  }

  // ---- the loop ----
  let raf = 0, last = 0, idleTimer = 0, smokeAt = 0, litAt = 0;
  // A new page draws the aura first: building the ship held its first picture back for half a second on a cold start.
  let shipFrom = performance.now() + 150, shipDrawn = false;
  const lite = () => onBattery || glow.weak;
  let drawn: (Pose & { blink: number }) | null = null; // the ship as it was drawn last
  /** Something about the ship is to be seen that its last picture does not show: a tenth of a pixel, or what runs by itself. */
  const changed = () => {
    const { v } = dir.rig, { signs, blink } = dir.live;
    return !drawn || blink !== drawn.blink || v.flame > 0.01 || v.bars > 0.01 || Object.keys(signs!).length > 0 || apart(v, drawn) * (size / 200) * dpr > (dir.busy ? 0.1 : 0.01); // where it comes to rest it is exact
  };
  const ctx = cv.getContext("2d")!;
  function frame(now: number) {
    raf = 0;
    // A 144 Hz screen needs no 144 drawings: 60 a second, and 30 in Light mode, on battery and where only the smoke moves.
    // The smoke drifts slowly: 30 a second while it comes and goes, and 20 once it stands, where almost nothing in it moves
    // by one of the 255 steps of a colour from one picture to the next.
    const drift = glow.stands ? 45 : 30;
    if (last && now - last < (glow.active && !(dir.busy || hand.moving) ? drift : lite() || !(dir.busy || hand.moving) ? 25 : 12)) return wake();
    const dt = last ? (now - last) / 1000 : 1 / 60;
    if (last && dt < 0.5) stats.intervals.push(now - last);
    last = now;
    const t0 = performance.now();
    if (ctlOn) litAt ||= now;
    hand.step(dt, now);
    if (shipDrawn || now >= shipFrom) {
      shipDrawn ||= dir.visible;
      dir.update(dt);
      if (dir.mood !== mood) setMood(dir.mood); // it went on by itself: a reaction is over, it has left
      if (changed()) {
        drawn = { ...dir.rig.v, blink: dir.live.blink };
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        ctx.clearRect(0, 0, cssW, cssH);
        draw(ctx, dir.rig.v, dir.live, cssW / 2, cssH * 0.56, size, { bars: o?.voice_lines === false ? undefined : "#a8f0dc", flat: glow.weak });
      }
    }
    if (glow.active) {
      glow.step(dt);
      if (now - smokeAt >= drift) {
        smokeAt = now;
        glow.render(root.clientWidth, root.clientHeight);
      }
      glow.canvas.style.display = "";
    } else if (glow.canvas.style.display !== "none") {
      glow.render(root.clientWidth, root.clientHeight);
      glow.canvas.style.display = "none";
    }
    stats.work.push(performance.now() - t0);
    if (stats.intervals.length > 4000) (stats.intervals.splice(0, 2000), stats.work.splice(0, 2000));
    if (now < shipFrom || dir.busy || glow.active || hand.moving) wake();
    else {
      sendHot();
      // still or reduced: sleep until the next blink
      if (dir.visible && dir.nextEvent < Infinity) idleTimer = window.setTimeout(wake, dir.nextEvent * 1000);
    }
  }
  function wake() {
    clearTimeout(idleTimer);
    if (!raf) raf = requestAnimationFrame(frame);
  }

  // ---- mood ----
  let hideTimer = 0;
  // A step can take 20 ms: its motion stays at least this long before a calmer one follows.
  const DWELL_MS = 700;
  let poseAt = 0, poseLater = 0, reactsUntil = 0;
  function show(m: Mood) {
    const wait = DWELL_MS - (performance.now() - poseAt);
    clearTimeout(poseLater);
    if (wait > 0 && HANDS.has(mood) && m !== mood) return void (poseLater = window.setTimeout(() => show(m), wait));
    poseAt = performance.now();
    setMood(m);
  }
  function setMood(m: Mood, until?: number) {
    clearTimeout(hideTimer);
    clearTimeout(poseLater);
    reactsUntil = until ? performance.now() + until : 0;
    if (app?.hidden) m = "hidden";
    else if (app?.paused && m !== "hidden") m = "paused";
    if (m === "idle" && o?.hide_when_idle && dir.mood !== "hidden") {
      // rest briefly, then leave once nothing is on screen
      hideTimer = window.setTimeout(() => !caps.active && !ctlOn && setMood("leaving"), 1600);
    }
    if (m === "idle" && dir.mood === "hidden" && !o?.hide_when_idle) m = "arriving";
    if (m !== "hidden" && m !== "leaving" && dir.mood === "hidden" && m !== "arriving") {
      dir.set("arriving");
    }
    mood = m;
    dir.set(m, until);
    aim();
    layout();
    wake();
  }
  caps.tools.addEventListener("click", async (e) => {
    const b = (e.target as HTMLElement).closest("button");
    if (!b) return;
    const text = caps.current;
    try {
      switch (b.dataset.a) {
        case "pin": caps.pin(!caps.pinned); break;
        case "close": caps.stop(); break;
        case "copy":
          await invoke("copy", { text });
          caps.say(t("Copied"));
          break;
        case "replay": await invoke("say", { text }); break;
      }
    } catch (x) {
      caps.say(b.dataset.a === "copy" ? t("Could not copy.") : x instanceof Error ? x.message : String(x));
    }
  });
  caps.onEmpty = () => {
    sendHot();
    if (mood === "idle" && o?.hide_when_idle) setMood("leaving");
  };

  function applyState(s: AppState) {
    const prevHidden = app?.hidden, prevPaused = app?.paused, first = !app;
    app = s;
    o = s.settings.overlay;
    drawn = null; // a setting may change how it looks, and a hidden one comes back
    size = o.character_size;
    if (!dragging && !saving) pos = { x: o.x, y: o.y }; // a drag in flight wins over the older saved place
    dir.expressive = o.expressive;
    dir.reduced = s.settings.motion === "off" || osReduced.matches;
    dir.restAfter = lite() ? 1.5 : 6;
    caps.reduced = hand.calm = dir.reduced;
    glow.calm = dir.reduced || onBattery;
    glow.show(ctlOn && o.glow !== false ? 1 : 0);
    root.toggleAttribute("data-still", dir.reduced);
    caps.style(o);
    // a font added in Settings after this window started: register it, then measure again
    if (o.font !== capFont) {
      const font = (capFont = o.font);
      void savedFonts().then((have) => {
        if (!have.includes(font)) return registerFonts().then(() => caps.refit());
      });
    }
    caps.canReplay(!!s.roles.speak);
    stopKey = s.settings.keys.stop && s.settings.keys.stop.split("+").map((k) => k[0].toUpperCase() + k.slice(1)).join("+");
    if (ctlOn) renderPill();
    if (!o.replies) caps.stop(); // "stay as only a logo" clears a reply already on screen
    glow.setColor(o.glow_color);
    if (/^#[0-9a-f]{6}$/i.test(o.glow_color)) root.style.setProperty("--acc", o.glow_color);
    // Made in the middle of a task (the character was hidden): the step that began it was sent before this page listened.
    if (first && s.controlling) use();
    if (prevHidden && !s.hidden) {
      dir.rig.v.alpha = 0; // a hidden window draws nothing, so it still stood there and did not come in
      if (!s.paused) return void (setMood("arriving"), renderMenu(), wake()); // also with "hide when idle": it was asked for
    }
    if (s.hidden !== prevHidden || s.paused !== prevPaused) setMood(s.hidden ? "hidden" : s.paused ? "paused" : prevPaused ? "idle" : mood === "hidden" && !o.hide_when_idle ? "arriving" : mood); // on start it arrives unless it hides when idle
    else if (dir.mood === "hidden" && !o.hide_when_idle && !s.hidden) setMood("arriving");
    renderMenu();
    layout();
    wake();
  }

  // ---- control: glow, pill, our own pointer ----
  // A step can take 20 ms; the glow and the line stay at least this long so the person sees them.
  const SEEN_MS = 600;
  let onAt = 0;
  let offLater: number | undefined, lineLater: number | undefined, handLater: number | undefined;
  let running = ""; // the task that runs: between two of its steps nothing goes out
  let told = false; // the app sent an `activity`: it says what is done more exactly than `mood`
  let toldAt = 0;
  // The pill says who is in control, or, while an AI is asked, what goes where ("Window to Claude").
  let stopKey = "";
  let ctlOn = false, sending = "", dictating = "";
  function renderPill() {
    const was = pill.textContent;
    const say = ctlOn ? (stopKey ? t("Space Command is in control · Esc or {keys} to stop", { keys: stopKey }) : t("Space Command is in control · Esc to stop")) : dictating || said(sending);
    // With "Step back when I move" off, one Esc stops nothing: it takes two (app/src/app.rs, `EscTwice`).
    pill.textContent = ctlOn && app && !app.settings.control.takeover ? say.replace("Esc", "Esc Esc") : say;
    if (pill.textContent !== was) caps.announce(pill.textContent.replace(" · ", ". "));
    pill.classList.toggle("on", ctlOn || !!(dictating || sending));
  }
  /** It works on the PC now. */
  function use() {
    clearTimeout(offLater);
    onAt = performance.now();
    if (!ctlOn) litAt = 0;
    if (!shipDrawn) shipFrom = onAt + 450; // once the aura stands
    ctlOn = true;
    glow.show(o?.glow !== false ? 1 : 0);
    renderPill();
    wake();
  }
  /** A step ended. The aura and the pill go with the task, not with each step. */
  function stepOver(stopped = false) {
    clearTimeout(offLater);
    if (!ctlOn || running) return;
    // From its first picture on: a page just made, or still hidden, draws later than it is told. At most 1.5 s later.
    const wait = SEEN_MS - (performance.now() - (litAt ? Math.max(onAt, litAt) : onAt + 1500));
    if (wait > 0 && !stopped) return void (offLater = window.setTimeout(stepOver, Math.min(wait, 100)));
    ctlOn = false;
    glow.show(0);
    renderPill();
    if (HANDS.has(mood) || mood === "acting") show("idle");
    else if (mood === "idle") setMood("idle"); // "hide when idle" waited for this
    wake();
  }
  /** Nothing goes on any more: the task ended, or was stopped. */
  function over(stopped = false) {
    running = "";
    stepOver(stopped);
    if (!stopped) return;
    clearTimeout(handLater);
    clearTimeout(lineLater);
    hand.hide();
    winLine.classList.remove("on");
  }
  function goTo(at: [number, number], kind: HandKind, click: boolean) {
    const b = box();
    hand.go(at, kind, click, dir.visible ? [b.cx, b.cy] : [at[0] - 70, at[1] + 50], performance.now());
    clearTimeout(handLater);
    const leave = () => {
      if (ctlOn && HANDS.has(mood)) return void (handLater = window.setTimeout(leave, 600)); // a long text is still typed
      hand.hide();
      aim();
      wake();
    };
    handLater = window.setTimeout(leave, 1800);
    aim();
    wake();
  }
  // The eyes: on the work while it works, on the person's mouse while it rests.
  let mouse: [number, number] | null = null;
  function aim() {
    const at = hand.el.classList.contains("on") ? hand.at : mood === "idle" && !dir.reduced ? mouse : null;
    const b = box();
    dir.gaze = at && [clamp((at[0] - b.cx) / 400, -1, 1), clamp((at[1] - b.cy) / 300, -1, 1)];
  }
  /** Its motion for `kind`, also while the microphone stays open (hands-free listens for hours). */
  function act(kind: Mood) {
    if (mood !== "paused") show(kind);
  }
  function activity(a: Events["activity"]) {
    told = true;
    toldAt = performance.now();
    if (a.kind === "none") {
      over();
      if (BUSY.has(mood)) show("idle");
      return;
    }
    const hands = HANDS.has(a.kind);
    if (hands) use();
    const at: [number, number] | null = Array.isArray(a.at) ? (toLocal([a.at[0], a.at[1], 0, 0]).slice(0, 2) as [number, number]) : hands && a.kind !== "opening" ? hand.at : null; // opening an app happens at no place
    if (at && hands) goTo(at, a.kind as HandKind, a.kind === "clicking");
    else if (a.kind === "waiting") hand.kind("waiting");
    act(a.kind);
  }
  function control(c: { on: boolean; label: string; area: unknown; window?: unknown }) {
    if (!c.on) {
      lineLater = window.setTimeout(() => winLine.classList.remove("on"), Math.max(0, SEEN_MS - (performance.now() - onAt)));
      return stepOver();
    }
    clearTimeout(lineLater);
    use();
    // A task in one window gets a line round that window too.
    const win = asRect(c.window);
    if (winAt !== (winAt = String(win))) behindChanged(); // a step in another window
    if (win) {
      const [x, y, w, h] = toLocal(win);
      winLine.style.transform = `translate(${x}px, ${y}px)`;
      winLine.style.width = `${w}px`;
      winLine.style.height = `${h}px`;
    }
    winLine.classList.toggle("on", !!win);
    const a = asRect(c.area);
    // A step without an `activity` (a window brought forward) is no click; one that has it says so right behind this.
    const works = () => HANDS.has(mood) || act("acting");
    if (!a) return void works();
    const [x, y, w, h] = toLocal(a);
    const waits = String(a) === String(win); // the whole window: it is waited for, nothing is pressed
    hand.label(c.label === "here" ? "" : c.label);
    goTo([x + w / 2, y + h / 2], waits ? "waiting" : ((hand.el.dataset.kind as HandKind) ?? "clicking"), false);
    if (waits) act("waiting");
    else works();
  }

  function guide(g: { area: unknown; pointer: unknown; label: string; i: number; of: number } | null) {
    const a = g && asRect(g.area);
    teach.classList.toggle("on", !!a);
    teachL.classList.toggle("on", !!g);
    arrow.classList.remove("on");
    void arrow.getBoundingClientRect(); // a new step's arrow flows again
    if (!g) return;
    teachL.textContent = t("Step {step} of {steps}: {name}", { step: g.i, steps: g.of, name: g.label });
    if (!a) {
      // Nothing to point at (keys, open an app): the label sits under the character.
      const b = box();
      teachL.style.transform = `translate(${b.cx}px, ${b.top + b.h + 8}px) translateX(-50%)`;
      return;
    }
    const [x, y, w, h] = toLocal(a);
    const pad = 10; // the same ring as a circle mark
    teach.style.transform = `translate(${x - pad}px, ${y - pad}px)`;
    teach.style.width = `${w + pad * 2}px`;
    teach.style.height = `${h + pad * 2}px`;
    const ring: Rect = [x - pad, y - pad, w + pad * 2, h + pad * 2];
    const near: Rect[] = []; // where the arrow meets the ring: the label keeps off it
    const p = asRect(g.pointer);
    if (p) {
      const [px, py] = toLocal(p);
      // From the pointer to the edge of the ring, aimed at its middle, with a slight bend.
      const rx = w / 2 + pad, ry = h / 2 + pad, mx = x + w / 2, my = y + h / 2;
      const d = Math.hypot(px - mx, py - my), ux = (px - mx) / (d || 1), uy = (py - my) / (d || 1);
      const edge = 1 / Math.hypot(ux / rx, uy / ry);
      const ex = mx + ux * edge, ey = my + uy * edge;
      const dx = ex - px, dy = ey - py, len = d - edge;
      if (len >= 40) {
        const sx = px + (dx / len) * 14, sy = py + (dy / len) * 14;
        const tx = ex - (dx / len) * 4, ty = ey - (dy / len) * 4;
        const cx = (sx + tx) / 2 - dy * 0.12, cy = (sy + ty) / 2 + dx * 0.12;
        arrow.querySelectorAll("path").forEach((e) => e.setAttribute("d", `M${sx} ${sy} Q${cx} ${cy} ${tx} ${ty}`));
        const ang = Math.atan2(ty - cy, tx - cx), k = 9;
        const pt = (t: number) => `${tx - k * Math.cos(ang + t)},${ty - k * Math.sin(ang + t)}`;
        arrow.querySelector("polygon")!.setAttribute("points", `${tx},${ty} ${pt(0.45)} ${pt(-0.45)}`);
        arrow.classList.add("on");
        near.push([ex + ux * 24 - 16, ey + uy * 24 - 16, 32, 32]);
      }
    }
    const [[lx, ly]] = placeLabels([ring], [sizeOf(teachL)], bounds(root), near);
    teachL.style.transform = `translate(${lx}px, ${ly}px)`;
  }

  // ---- right-click menu and drag ----
  function renderMenu() {
    if (!o || !app) return;
    const bg = o.background;
    const sz = o.character_size;
    const { a, v } = menu.contains(document.activeElement) ? (document.activeElement as HTMLElement).dataset : ({} as DOMStringMap);
    menu.innerHTML = `
      <button role="menuitem" data-a="hide">${t("Hide")}</button>
      <button role="menuitem" data-a="pause">${app.paused ? t("Resume") : t("Pause")}</button>
      <button role="menuitemcheckbox" aria-checked="${!o.replies}" data-a="logo">${t("Only the logo")}${!o.replies ? ' <span class="tick">✓</span>' : ""}</button>
      <div class="m-sep"></div>
      <div class="m-h">${t("Text background")}</div>
      <div class="m-seg" role="group" aria-label="${t("Text background")}">${(["none", "glass", "dark"] as const).map((v) => `<button data-a="bg" data-v="${v}" aria-pressed="${bg === v}">${v === "none" ? t("None") : v === "glass" ? t("Glass") : t("Dark")}</button>`).join("")}</div>
      <div class="m-h">${t("Size")}</div>
      <div class="m-seg" role="group" aria-label="${t("Size")}">${[["S", 52], ["M", 64], ["L", 80]].map(([l, v]) => `<button data-a="size" data-v="${v}" aria-pressed="${sz === v}">${l}</button>`).join("")}</div>
      <div class="m-sep"></div>
      <button role="menuitem" data-a="settings">${t("Settings")}</button>
      <button role="menuitem" data-a="quit">${t("Quit")}</button>
      <div class="m-err" aria-live="polite"></div>`;
    if (a) menu.querySelector<HTMLElement>(`[data-a="${a}"]${v ? `[data-v="${v}"]` : ""}`)?.focus(); // drawn anew after a choice: the keyboard stays where it was
  }
  const err = (e: unknown) => {
    const m = menu.querySelector<HTMLElement>(".m-err");
    if (m) m.textContent = said(e instanceof Error ? e.message : String(e));
  };
  menu.addEventListener("click", async (e) => {
    const b = (e.target as HTMLElement).closest("button");
    if (!b || !o || !app) return;
    const v = b.dataset.v;
    try {
      switch (b.dataset.a) {
        case "hide": await invoke("hide_character", { on: true }); closeMenu(); break;
        case "pause": await invoke("pause", { on: !app.paused }); closeMenu(); break;
        case "logo": await invoke("set", { path: "overlay.replies", value: !o.replies }); break;
        case "bg": await invoke("set", { path: "overlay.background", value: v }); break;
        case "size": await invoke("set", { path: "overlay.character_size", value: Number(v) }); break;
        case "settings": await invoke("open_main", { page: "settings/character" }); closeMenu(); break;
        case "quit":
          await invoke("quit");
          break;
      }
    } catch (x) {
      err(x);
    }
  });
  onLang(() => (renderMenu(), renderPill()));
  function openMenu(x: number, y: number) {
    renderMenu();
    menu.classList.remove("closing");
    menu.classList.add("open");
    const rr = root.getBoundingClientRect();
    const mw = menu.offsetWidth, mh = menu.offsetHeight;
    menu.style.transform = `translate(${Math.min(x - rr.left, rr.width - mw - 8)}px, ${Math.min(y - rr.top, rr.height - mh - 8)}px)`;
    menu.querySelector("button")?.focus();
    sendHot();
    void invoke("overlay_menu", { on: true }).catch(() => {}); // the overlay never takes the keyboard by itself
  }
  function closeMenu() {
    if (!menu.classList.replace("open", "closing")) return;
    // By the clock: a window hidden meanwhile ends no animation, and the menu was still there when it came back.
    setTimeout(() => menu.classList.remove("closing"), 140);
    sendHot();
    void invoke("overlay_menu", { on: false }).catch(() => {});
  }
  const onChar = (e: MouseEvent) => {
    const b = box();
    return Math.abs(e.clientX - root.getBoundingClientRect().left - b.cx) < size * 0.56 && Math.abs(e.clientY - root.getBoundingClientRect().top - b.cy) < size * 0.36;
  };
  root.addEventListener("contextmenu", (e) => {
    if (!onChar(e)) return;
    e.preventDefault();
    openMenu(e.clientX, e.clientY);
  });
  root.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    if (menu.classList.contains("open") && !menu.contains(e.target as Node)) closeMenu();
    if (!onChar(e)) return;
    const rr = root.getBoundingClientRect(), b = box();
    dragging = { dx: e.clientX - rr.left - b.cx, dy: e.clientY - rr.top - b.top, moved: false };
    root.setPointerCapture(e.pointerId);
    // press and hold without moving: listen until let go
    holdTimer = window.setTimeout(() => {
      if (!dragging || dragging.moved) return;
      holding = true;
      invoke("talk", { down: true }).catch(() => {});
    }, 350);
  });
  root.addEventListener("pointermove", (e) => {
    if (!dragging) return;
    const rr = root.getBoundingClientRect();
    const x = (e.clientX - rr.left - dragging.dx) / rr.width, y = (e.clientY - rr.top - dragging.dy) / (rr.height - under);
    if (!dragging.moved && Math.hypot(e.movementX, e.movementY) < 1 && !holding) return; // a still hand is not a drag
    if (holding) return; // holding to speak: the character stays put
    pos = { x: clamp(x, 0.03, 0.97), y: clamp(y, 0, 0.92) };
    dragging.moved = true;
    dir.rig.vel.tilt += e.movementX * 0.006; // swings a little behind the pointer
    layout();
    wake();
  });
  const release = () => {
    clearTimeout(holdTimer);
    if (holding) invoke("talk", { down: false }).catch(() => {});
    else if (dragging && !dragging.moved) invoke("open_bar").catch(() => {}); // a click opens the typing bar; paused, the app says so
    holding = false;
    if (dragging?.moved) {
      saving = 2;
      const done = () => void saving--;
      invoke("set", { path: "overlay.x", value: Math.round(pos.x * 1000) / 1000 }).catch(() => {}).finally(done);
      invoke("set", { path: "overlay.y", value: Math.round(pos.y * 1000) / 1000 }).catch(() => {}).finally(done);
    }
    dragging = null;
  };
  root.addEventListener("pointerup", release);
  root.addEventListener("pointercancel", release);
  root.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeMenu();
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!step || !menu.classList.contains("open")) return;
    e.preventDefault();
    const all = [...menu.querySelectorAll("button")], i = all.indexOf(document.activeElement as HTMLButtonElement);
    all.at(i < 0 ? step < 0 ? -1 : 0 : (i + step) % all.length)?.focus();
  });
  addEventListener("blur", closeMenu); // the person went to another program

  // Auto caption colour: the overlay WebView cannot read the desktop, so the app samples the real
  // pixels behind the caption (our windows are excluded from capture, so it sees what is behind them),
  // for each reply, and again when something else is behind it. Glass lets the desktop show through, so it counts too;
  // Dark hides it, so no sample.
  let replyId = "", taskId = "", spot = "", winAt = "", asks = 0, soon = 0;
  function sampleBackdrop(again = false) {
    clearTimeout(soon);
    if (!o?.replies || o.color !== "auto" || o.background === "dark") return;
    const n = ++asks; // only the newest answer counts
    invoke("backdrop", { rect: caps.area().map(Math.round) as Rect })
      .then((l) => n === asks && (l || !again) && caps.backdrop(l)) // not readable this time: what was known stays
      .catch(() => {});
  }
  /** What is behind the caption changed. A drag or a window that opens says so many times: measured once, when it stands. */
  function behindChanged() {
    clearTimeout(soon);
    if (caps.active) soon = window.setTimeout(() => sampleBackdrop(true), 150);
  }

  // ---- events ----
  const offs = [
    listen("state", applyState),
    listen("mood", (e) => {
      const m = (MOODS as readonly string[]).includes(e.mood) ? (e.mood as Mood) : "idle", now = performance.now();
      if (m === "idle" || m === "paused") over(!!running); // its task still runs: the person stopped it, so nothing lingers
      // The app says "idle" right behind the reaction that ends a task: nobody ever saw it happy.
      if (m === "idle" && now < reactsUntil) return;
      if (m === "acting") use(); // finding the window and the control takes a while: a quick order was over before its aura came
      // `activity` says the same more exactly.
      if (told && (m === "acting" || ((m === "thinking" || m === "searching") && now - toldAt < 300))) return;
      if (e.until_ms) setMood(m, e.until_ms);
      else if (BUSY.has(m) || m === "idle") show(m);
      else setMood(m);
    }),
    listen("activity", activity),
    listen("pointer", (p) => {
      mouse = toLocal([p[0], p[1], 0, 0]).slice(0, 2) as [number, number];
      if (mood !== "idle" || dir.reduced || app?.hidden || hand.el.classList.contains("on")) return;
      aim();
      wake();
    }),
    listen("level", (l) => {
      if (dir.setLevel(l)) wake();
    }),
    listen("speak_level", (l) => {
      if (mood === "hidden" || mood === "idle" || mood === "leaving") setMood("speaking");
      dir.setLevel(l);
      wake();
    }),
    listen("reply", (r) => {
      if (app?.hidden) return; // the aura may show without the character; words may not
      if (mood === "hidden" || mood === "leaving") setMood("speaking");
      caps.reply(r.id, replied(r), r.done);
      caps.next(r.next);
      if (r.done && sending) {
        sending = "";
        renderPill();
      }
      layout();
      if (r.id !== replyId) {
        replyId = r.id;
        sampleBackdrop();
      }
    }),
    listen("task", (k) => {
      if (k.status === "running") running = k.id;
      else if (k.status !== "waiting" && k.id === running) over();
      if (k.status !== "running" || k.id === taskId) return; // only its beginning: an answer beside a running task stays
      caps.begin((taskId = k.id));
    }),
    // `ours`: it is our main window, which has its own Stop, Undo and words, and the place we point at lies behind it.
    listen("front", (ours: unknown) => {
      root.toggleAttribute("data-ours", ours === true);
      sendHot();
      behindChanged();
    }),
    listen("undo", (u) => (caps.offer(u), layout())),
    listen("control", control),
    listen("numbers", marks.numbers),
    listen("marks", marks.explain),
    listen("sending", (v: { text: string } | null) => {
      sending = v?.text ?? "";
      renderPill();
    }),
    listen("dictation", (d) => {
      dictating = d.text ? said(d.text) : d.on ? t('Dictating · say "stop dictation" to end') : "";
      renderPill();
    }),
    listen("guide", guide),
  ];
  const onResize = () => {
    measure();
    layout();
    wake();
  };
  addEventListener("resize", onResize);
  // The graphics driver may take the picture away, with or without a word: once more, also when nothing moved.
  const anew = () => ((drawn = null), wake());
  cv.addEventListener("contextrestored", anew);
  document.addEventListener("visibilitychange", anew);
  osReduced.addEventListener("change", () => app && applyState(app));
  type Battery = EventTarget & { charging: boolean };
  void (navigator as Navigator & { getBattery?: () => Promise<Battery> }).getBattery?.().then((bat) => {
    const check = () => ((onBattery = !bat.charging), app && applyState(app));
    bat.addEventListener("chargingchange", check);
    check();
  });
  // The app keeps what happens while this page is made (it rests when nothing shows) and sends it once every listener
  // above is there: this one is asked for last, so it is ready last.
  const listens = inTauri ? import("@tauri-apps/api/event").then((e) => e.listen("overlay_page", () => {})) : null;
  void Promise.allSettled([invoke("state").then(applyState), listens]).then(() => invoke("overlay_ready" as never).catch(() => {}));

  return {
    dir,
    caps,
    glow,
    hand,
    stats,
    setMood,
    destroy() {
      offs.forEach((f) => f());
      marks.stop();
      removeEventListener("resize", onResize);
      document.removeEventListener("visibilitychange", anew);
      removeEventListener("blur", closeMenu);
      cancelAnimationFrame(raf);
      [idleTimer, hideTimer, poseLater, offLater, lineLater, handLater, soon].forEach((t) => clearTimeout(t));
      root.textContent = "";
    },
  };
}

const clamp = (x: number, a: number, b: number) => Math.min(b, Math.max(a, x));
