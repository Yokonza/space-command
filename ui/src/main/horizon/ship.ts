// The character of the overlay in this window's own light: where the sun stands, and a tint of the sky round it.
import { REST, draw } from "../../overlay/character";
import { drawBody3d, SHAPE } from "../../overlay/body3d";
import { Director, type Mood } from "../../overlay/acting";

export type { Mood };
export interface Light { x: number; y: number; z: number; wrap: number; tint: string }

const scratch = document.createElement("canvas");

export class Ship {
  dir = new Director();
  constructor(mood: Mood = "idle") {
    this.dir.follow = true;
    this.dir.gaze = [0, 0];
    this.dir.set(mood);
    Object.assign(this.dir.rig.v, REST);
  }
  look(x: number, y: number) { this.dir.gaze = [Math.max(-1, Math.min(1, x)), Math.max(-1, Math.min(1, y))]; }

  /** Draws it centred at x, y (CSS pixels), `size` wide. */
  draw(ctx: CanvasRenderingContext2D, x: number, y: number, size: number, l: Light, dpr: number) {
    // small in a wide sky a worried brow is lost: here it slants more and the wings hang
    const v = this.dir.rig.v, low = Math.max(0, -v.slant), p = low ? { ...v, slant: v.slant - low, wing: v.wing - low * 0.55, gy: v.gy + low * 0.3 } : v, live = this.dir.live, sx = scratch.getContext("2d");
    if (!sx) return;
    const k = (size / 200) * p.scale, R = Math.ceil(size * 0.8), w = Math.ceil(R * 2 * dpr);
    if (scratch.width !== w) scratch.width = scratch.height = w;
    sx.setTransform(1, 0, 0, 1, 0, 0);
    sx.clearRect(0, 0, w, w);
    sx.setTransform(k * dpr, 0, 0, k * dpr, w / 2 + p.x * k * dpr, w / 2 + p.y * k * dpr);
    if (!drawBody3d(sx, p, live, 0, { ...SHAPE, lx: l.x, ly: l.y, lz: l.z, wrap: l.wrap })) return draw(ctx, p, live, x, y, size, { flat: true });
    sx.setTransform(1, 0, 0, 1, 0, 0);
    sx.globalCompositeOperation = "source-atop";
    sx.fillStyle = l.tint;
    sx.fillRect(0, 0, w, w);
    sx.globalCompositeOperation = "source-over";
    ctx.save();
    ctx.globalAlpha *= Math.max(0, Math.min(1, p.alpha));
    ctx.drawImage(scratch, x - R, y - R, R * 2, R * 2);
    ctx.restore();
  }
}
