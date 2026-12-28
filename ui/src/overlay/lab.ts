// Character lab: every mood as a button, loudness and size, light/dark/photo backgrounds,
// the original art beside the live drawing, and icon rendering for export (?icon=SIZE).
import { fake, invoke } from "../shared/api";
import { REST, draw, type Pose } from "./character";
import { SHAPE, gpu } from "./body3d";
import { MOODS, WORK } from "./acting";
import { mountOverlay } from "./overlay";

const q = new URLSearchParams(location.search);
const art = import.meta.glob("../../../art/logo-0[0-4].png", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
const artUrl = (n: string) => Object.entries(art).find(([k]) => k.endsWith(`logo-${n}.png`))?.[1] ?? "";
const still = { blink: 0, bars: [0, 0, 0, 0, 0, 0], t: 0 };

// The same views as the art: front, turned right, turned left, tilted, flying with thruster.
const VIEWS: [string, string, Partial<Pose>][] = [
  ["01", "Front", {}],
  ["02", "Turned right", { yaw: 1, tilt: -0.09, pitch: -0.01 }],
  ["03", "Turned left", { yaw: -0.76, tilt: 0.03, pitch: 0.07 }],
  ["04", "Tilted", { tilt: 0.17, yaw: -0.1, pitch: -0.01 }],
  ["00", "Thruster", { tilt: -0.18, flame: 1, wing: 0.39, pitch: -0.2, yaw: 0.41, sx: 1, sy: 1.02, gx: 0.4, gy: -0.4 }],
];

function canvasOf(css: number, h = css) {
  const c = document.createElement("canvas");
  const d = devicePixelRatio || 1;
  c.width = Math.round(css * d);
  c.height = Math.round(h * d);
  c.style.width = `${css}px`;
  c.style.height = `${h}px`;
  const ctx = c.getContext("2d")!;
  ctx.scale(d, d);
  return { c, ctx };
}

// App icon: the character on the purple rounded square of the chosen logo.
export function appIcon(px: number, mono?: "light" | "dark") {
  const { c, ctx } = canvasOf(px);
  if (mono) {
    draw(ctx, REST, still, px / 2, px * 0.5, px * 0.98, { mono });
    return c;
  }
  const r = px * 0.225, m = px * 0.06;
  const g = ctx.createLinearGradient(0, 0, px, px);
  g.addColorStop(0, "#2a0f8f");
  g.addColorStop(1, "#4b1fd6");
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.roundRect(m, m, px - 2 * m, px - 2 * m, r);
  ctx.fill();
  draw(ctx, REST, still, px / 2, px * 0.52, px * (px <= 32 ? 0.84 : 0.66));
  return c;
}

const icon = q.get("icon");
if (icon) {
  document.body.className = "icon";
  document.body.append(appIcon(Number(icon), (q.get("mono") as "light" | "dark") || undefined));
} else lab();

function lab() {
  const stage = document.getElementById("stage")!;
  const ov = mountOverlay(stage, { toLocal: (r) => r, hot: () => {} });
  (window as unknown as { __ov: typeof ov }).__ov = ov;
  // for scripts/iou.mjs: draw any view and get the art beside it
  Object.assign(window, { __char: { draw, REST, still, SHAPE, gpu, VIEWS: VIEWS.map(([n, , pose]) => ({ n, url: artUrl(n), pose })) } });
  const el = (id: string) => document.getElementById(id)!;

  // moods
  const moods = el("moods");
  for (const m of MOODS) {
    const b = document.createElement("button");
    b.textContent = m;
    b.onclick = () => {
      fake.emit("mood", { mood: m });
      moods.querySelectorAll("button").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
    };
    moods.append(b);
  }

  // what it does right now: each press acts at another place, "none" ends the task
  const doing = document.createElement("div");
  doing.className = "row";
  for (const kind of [...WORK, "none"] as const) {
    const b = document.createElement("button");
    b.textContent = `does: ${kind}`;
    b.onclick = () => fake.emit("activity", { kind, at: kind === "none" ? undefined : [80 + Math.random() * (stage.clientWidth - 160), 160 + Math.random() * (stage.clientHeight - 220)] });
    doing.append(b);
  }
  moods.after(doing);
  stage.addEventListener("pointermove", (e) => {
    const r = stage.getBoundingClientRect();
    fake.emit("pointer", [e.clientX - r.left, e.clientY - r.top]);
  });

  // loudness: a speech-like envelope at 30 per second, scaled by the slider
  const loud = el("loud") as HTMLInputElement;
  let tt = 0;
  setInterval(() => {
    tt += 1 / 30;
    const v = Number(loud.value);
    if (!v) return fake.emit("level", 0);
    const syl = Math.max(0, Math.sin(tt * 9.5) * 0.6 + Math.sin(tt * 3.1 + 1) * 0.5);
    fake.emit("level", Math.min(1, v * (0.35 + 0.65 * syl)));
  }, 1000 / 30);

  const size = el("size") as HTMLInputElement;
  size.oninput = () => invoke("set", { path: "overlay.character_size", value: Number(size.value) });

  const pick = (id: string, fn: (v: string) => void) => {
    el(id).addEventListener("click", (e) => {
      const b = (e.target as HTMLElement).closest("button");
      if (!b) return;
      el(id).querySelectorAll("button").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
      fn(b.dataset.v!);
    });
  };
  pick("bgs", (v) => (stage.dataset.bg = v));
  pick("expr", (v) => invoke("set", { path: "overlay.expressive", value: v }));
  pick("motion", (v) => invoke("set", { path: "motion", value: v }));
  pick("capbg", (v) => invoke("set", { path: "overlay.background", value: v }));
  pick("anim", (v) => invoke("set", { path: "overlay.animation", value: v }));

  let n = 0;
  el("say").onclick = async () => {
    const id = `lab${++n}`;
    const text = ["Your design notes are in the Projects folder. I put the three newest links into today's brief.", "Done. The screenshots are renamed by date.", "I found two large video files in Downloads. Want me to move them to the archive drive?"][n % 3];
    fake.emit("mood", { mood: "speaking" });
    let out = "";
    for (const w of text.split(" ")) {
      out += (out ? " " : "") + w;
      fake.emit("reply", { id, text: out, done: false });
      await new Promise((r) => setTimeout(r, 70 + Math.random() * 60));
    }
    fake.emit("reply", { id, text: out, done: true });
    fake.emit("mood", { mood: "happy", until_ms: 1400 });
  };
  let ctl = false;
  el("ctl").onclick = () => {
    ctl = !ctl;
    const r = stage.getBoundingClientRect();
    fake.emit("control", { on: ctl, label: ctl ? "Export button" : "", area: [r.width * 0.68, r.height * 0.62, 90, 32] });
    if (!ctl) fake.emit("mood", { mood: "idle" });
  };
  let nums = false;
  el("nums").onclick = () => {
    nums = !nums;
    const r = stage.getBoundingClientRect();
    fake.emit("numbers", nums ? Array.from({ length: 9 }, (_, i) => ({ n: i + 1, area: [40 + (i % 3) * (r.width / 3.4), r.height * 0.42 + Math.floor(i / 3) * 52, 60, 24] })) : null);
  };

  // side by side with the art
  const cmp = el("compare");
  for (const [n, label, pose] of VIEWS) {
    const fig = document.createElement("figure");
    const img = new Image();
    img.src = artUrl(n);
    img.alt = `Original art ${n}`;
    const tile = (flat: boolean) => {
      const { c, ctx } = canvasOf(190);
      const g = ctx.createLinearGradient(0, 0, 190, 190);
      g.addColorStop(0, "#2a0f8f");
      g.addColorStop(1, "#4b1fd6");
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.roundRect(8, 8, 174, 174, 40);
      ctx.fill();
      draw(ctx, { ...REST, ...pose }, still, 95, 98, 156, { flat });
      return c;
    };
    fig.append(img, tile(false), tile(true), Object.assign(document.createElement("figcaption"), { textContent: `${label} · art ${n}, live 3D, old 2D` }));
    cmp.append(fig);
  }

  // photo background: a busy, bright synthetic photo to test caption contrast
  const ph = document.createElement("canvas");
  ph.width = 900;
  ph.height = 560;
  const p = ph.getContext("2d")!;
  let g = p.createLinearGradient(0, 0, 0, 560);
  g.addColorStop(0, "#9fc8f2");
  g.addColorStop(0.5, "#fbe7c8");
  g.addColorStop(1, "#4b6a3a");
  p.fillStyle = g;
  p.fillRect(0, 0, 900, 560);
  g = p.createRadialGradient(560, 120, 0, 560, 120, 260);
  g.addColorStop(0, "rgba(255,255,240,1)");
  g.addColorStop(1, "rgba(255,255,240,0)");
  p.fillStyle = g;
  p.fillRect(0, 0, 900, 560);
  for (let i = 0; i < 2600; i++) {
    p.fillStyle = `hsla(${90 + Math.random() * 60},40%,${20 + Math.random() * 60}%,0.5)`;
    p.fillRect(Math.random() * 900, 300 + Math.random() * 260, 2 + Math.random() * 6, 2 + Math.random() * 10);
  }
  for (let i = 0; i < 40; i++) {
    p.fillStyle = `rgba(255,255,255,${0.3 + Math.random() * 0.5})`;
    p.fillRect(Math.random() * 900, 60 + Math.random() * 200, 30 + Math.random() * 140, 3);
  }
  stage.style.setProperty("--photo", `url(${ph.toDataURL("image/jpeg", 0.85)})`);
  invoke("set", { path: "overlay.hide_when_idle", value: false }).then(() => fake.emit("mood", { mood: "idle" }));
}
