// The character's body in real 3D: one WebGL2 fragment shader ray-marches a signed distance field
// (dome melted into a saucer with two curling wings, inset visor, eyes on the visor, port, flame).
// It renders into one small shared canvas that draw() copies onto the 2D canvas, so callers are unchanged.
// Distance formulas (smooth min, ellipsoid, round cone) follow Inigo Quilez' published mathematics.
import type { Live, Pose } from "./character";

// Shape, camera and light numbers. Body units: 1 = 100 model units, y up, z toward the viewer.
// Found by scripts/iou.mjs (outline overlap and colour difference against art/logo-00..04).
export const SHAPE = {
  domeY: -0.072, domeR: 0.534, domeH: 0.7, domeZ: 0.617, // ellipsoid dome
  hubY: -0.07, hubR: 0.334, rimX: 0.903, rimY: -0.155, rimR: 0.109, ez: 2.776, // saucer: hub to round rim, z squeezed
  melt: 0.202, curl: 0.063, bellyY: -0.46, portR: 0.24, // dome-saucer blend, rest curl of the tips, flat bottom, port
  visY: -0.06, visW: 63, visT: 32, visB: 18, visD: 1.2, inset: 0.012, // visor decal (model units)
  el: -0.2, yawK: 0.599, pitchK: 0.45, // camera elevation (rad), turn and nod angles per pose unit
  lx: -0.84, ly: 0.94, lz: 0.45, wrap: 0.6, // key light from the upper left
  persp: 0.182, // 1 / camera distance (0 = no perspective)
  bankK: 0.285, // in flight the high wing curls up and the low one droops by this much
  stretchK: 0.5, // and the high wing reaches out by this much
  leanK: 0.135, // and the dome leans toward the low wing by this much
  domeL: 0.457, // lower half-height of the dome, so it melts into the saucer instead of hanging below
  zoom: 0.993, drop: 0.046, // body units per world unit and a shift down, so it sits where the 2D drawing did (200 wide)
};
type Shape = typeof SHAPE;

const VS = `#version 300 es
in vec2 a; out vec2 uv; void main(){ uv = a; gl_Position = vec4(a, 0., 1.); }`;

const FS = `#version 300 es
precision highp float;
in vec2 uv; out vec4 o;
uniform mat3 A; uniform vec3 B; // world (body units, y up) -> body space
uniform vec2 half_; uniform vec2 off; uniform float pix; uniform int steps;
uniform float S[40]; // shape numbers in SHAPE order
uniform vec2 wing, wlen; uniform float lean; // bend of the left and right wing tip (+ up), and their length
uniform float open_, round_, curve, slant, asym, eye, glow, flame, flick;
uniform vec2 gaze;
#define domeY S[0]
#define domeR S[1]
#define domeH S[2]
#define domeZ S[3]
#define hubY S[4]
#define hubR S[5]
#define rimX S[6]
#define rimY S[7]
#define rimR S[8]
#define ez S[9]
#define melt S[10]
#define curl S[11]
#define bellyY S[12]
#define portR S[13]
#define visY S[14]
#define visW S[15]
#define visT S[16]
#define visB S[17]
#define visD S[18]
#define inset S[19]
#define LIT normalize(vec3(S[23], S[24], S[25]))
#define WRAP S[26]
#define persp S[27]

float smin(float a, float b, float k){ float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
float smax(float a, float b, float k){ return -smin(-a, -b, k); }
float ellipsoid(vec3 p, vec3 r){ float k0 = length(p / r), k1 = length(p / (r * r)); return k0 * (k0 - 1.) / k1; }
float roundCone(vec2 p, vec2 a, vec2 b, float r1, float r2){
  vec2 ba = b - a; float l2 = dot(ba, ba), rr = r1 - r2, a2 = l2 - rr * rr, il2 = 1. / l2;
  vec2 pa = p - a; float y = dot(pa, ba), z = y - l2;
  vec2 xv = pa * l2 - ba * y; float x2 = dot(xv, xv), y2 = y * y * l2, z2 = z * z * l2;
  float k = sign(rr) * rr * rr * x2;
  if (sign(z) * a2 * z2 > k) return sqrt(x2 + z2) * il2 - r2;
  if (sign(y) * a2 * y2 < k) return sqrt(x2 + y2) * il2 - r1;
  return (sqrt(x2 * a2 * il2) + y * rr) * il2 - r1;
}
// visor decal: a cone projection from behind the dome, in model units (v down)
vec2 decal(vec3 p){ float s = (domeZ + visD) / (p.z + visD); return vec2(p.x, visY - p.y) * 100. * s; }
float visorD(vec2 q){ // lens: arched top, flatter bottom; < 0 inside, roughly model units
  float h = q.y < 0. ? visT : visB, n = q.y < 0. ? 2.3 : 3.2;
  return (pow(pow(abs(q.x) / visW, n) + pow(abs(q.y) / h, n), 1. / n) - 1.) * min(visW, h);
}
float dome, sauc; // last parts, for material
float map(vec3 p){
  dome = ellipsoid(p - vec3(lean * (p.y - hubY), domeY, 0), vec3(domeR, p.y > domeY ? domeH : S[31], domeZ));
  float sd = smoothstep(-.25, .25, p.x), side = mix(wing.x, wing.y, sd);
  float q = length(vec2(p.x / mix(wlen.x, wlen.y, sd), p.z * ez));
  float t = smoothstep(.35, rimX + rimR, q), tip = smoothstep(.62, rimX + rimR, q);
  vec2 pq = vec2(q - .04 * tip, p.y - (curl + side) * t * t * t - .08 * tip * tip); // tips curl up a little
  sauc = roundCone(pq, vec2(0, hubY), vec2(rimX, rimY), hubR, rimR) / ez + .022 * tip * tip; // and get slimmer at the end
  float d = smin(dome, sauc, melt);
  float r = max(length(vec2(p.x, p.z * 1.4)) - portR, 0.);
  d = smax(d, bellyY + .3 * r * r - p.y, .1); // underside tapers softly up from the opening
  d = smax(d, min(portR - length(p.xz), bellyY + .04 - p.y), .015); // opening, soft lip
  if (p.z > -.25) d += inset * smoothstep(1., -1., visorD(decal(p))); // visor sits a little in
  return d;
}
vec3 nrm(vec3 p){
  const vec2 k = vec2(1, -1); float h = .002;
  return normalize(k.xyy * map(p + k.xyy * h) + k.yyx * map(p + k.yyx * h) + k.yxy * map(p + k.yxy * h) + k.xxx * map(p + k.xxx * h));
}
float shadow(vec3 p, vec3 l){
  float r = 1., t = .02;
  for (int i = 0; i < 14; i++){ float h = map(p + l * t); r = min(r, 10. * h / t); t += clamp(h, .02, .12); if (r < .02 || t > 1.2) break; }
  return clamp(r, 0., 1.);
}
// one eye in decal space: returns (coverage, glow)
vec2 eyeAt(vec2 q, float s, float aa){
  float sizeA = 1. + .14 * asym * s, base = eye * sizeA;
  vec2 c = vec2(s * 18.6 + gaze.x * 7., -3. + gaze.y * 5. - 2.2 * asym * s);
  float rx = 9.3 * base, ry = 14. * base, r = (rx + ry) * .5;
  rx = mix(rx, r * 1.02, round_); ry = mix(ry, r * 1.02, round_);
  float op = clamp(open_, 0., 1.3);
  vec2 rr = vec2(rx * (op > 1. ? 1. + (op - 1.) * .5 : 1.), ry * max(op, 1.));
  vec2 d = q - c;
  float e = (length(d / rr) - 1.) * min(rr.x, rr.y);
  float lid = c.y - rr.y + (1. - min(op, 1.)) * ry * 1.85 - slant * s * .6 * d.x; // upper lid, slanted
  e = max(e, lid - q.y);
  if (op < 1.) e = max(e, q.y - (c.y + ry - (1. - op) * ry * .15));
  float cv = clamp(curve, 0., 1.);
  if (cv > .01){ vec2 cc = vec2(c.x, c.y + ry * mix(2.3, .78, cv)), cr = vec2(rx * mix(1., 1.12, cv), ry * mix(1., .92, cv));
    e = max(e, -(length((q - cc) / cr) - 1.) * min(cr.x, cr.y)); }
  float g = length(d / rr);
  float gl = .3 * glow * min(1., op + .2) * (1. - .75 * cv) * smoothstep(1.35, .7, g);
  return vec2(clamp(.5 - e / aa, 0., 1.), gl);
}
vec3 body(vec3 p, vec3 n, vec3 v){
  vec3 l = LIT;
  float dif = clamp((dot(n, l) + WRAP) / (1. + WRAP), 0., 1.);
  float sh = mix(.55, 1., shadow(p + n * .01, l));
  dif *= sh;
  vec3 c = mix(vec3(.5, .78, .7), vec3(.86, .99, .93), dif);
  c = mix(c, vec3(.56, .8, .72), .3 * smoothstep(.1, -.9, n.y)); // underside turns away
  float fr = pow(1. - max(dot(n, v), 0.), 3.5);
  c += vec3(.75, 1., .95) * fr * .35 * smoothstep(-.6, .2, n.y); // thin rim
  vec3 h = normalize(l + v);
  float dw = smoothstep(.06, -.06, dome - sauc); // dome only
  c += vec3(1) * pow(max(dot(n, h), 0.), 30.) * .55 * dw * sh;
  // thruster light on the underside
  float f = clamp(flame, 0., 1.4);
  vec3 fp = vec3(0, bellyY - .1, 0);
  c += vec3(1., .58, .32) * f * .7 * max(0., -n.y + .15) / (1. + 9. * dot(p - fp, p - fp));
  // opening: dark inside, lit by the flame
  float port = smoothstep(portR + .005, portR - .005, length(p.xz)) * step(p.y, bellyY + .045);
  c = mix(c, vec3(.16, .36, .33) + vec3(.3, 1., .9) * (.12 + .55 * f), port);
  return c;
}
vec3 visor(vec3 p, vec3 n, vec3 v, vec2 q, float aa){
  vec3 l = LIT, r = reflect(-v, n);
  vec3 c = vec3(.012, .013, .018) + vec3(.03, .035, .05) * smoothstep(-.2, 1., r.y); // black glass, faint sky
  c += vec3(1) * (pow(max(dot(r, l), 0.), 18.) * .45 + pow(max(dot(r, l), 0.), 120.) * .6); // one soft highlight
  c += vec3(.4, .5, .5) * pow(1. - max(dot(n, v), 0.), 4.) * .25;
  for (int i = 0; i < 2; i++){
    vec2 e = eyeAt(q, i == 0 ? -1. : 1., aa);
    vec3 ec = mix(vec3(.95, .81, .38), vec3(1., .97, .77), smoothstep(1., -.6, (q.y + 3.) / 14.));
    c += vec3(1., .92, .59) * e.y * (1. - e.x);
    c = mix(c, ec, e.x);
  }
  return c;
}
void main(){
  // camera on the z axis through the body centre; pixels map to the z = 0 plane like the 2D drawing
  float cd = 1. / max(persp, .02);
  vec3 ro = A * vec3(-off, cd) + B, rd = normalize(A * vec3(uv * half_, 0) + B - ro);
  float t = cd - 1.5, md = 1e9, mt = 0.;
  bool hit = false;
  for (int i = 0; i < 96; i++){
    if (i >= steps) break;
    float d = map(ro + rd * t);
    if (d < md * t / cd){ md = d * cd / t; mt = t; } // in pixels at the body's depth
    if (d < .0004){ hit = true; break; }
    t += d * .8;
    if (t > cd + 1.5) break;
  }
  vec4 col = vec4(0);
  float cov = hit ? 1. : clamp(1. - md / pix, 0., 1.);
  if (cov > 0.){
    if (!hit) t = mt;
    vec3 p = ro + rd * t, n = nrm(p), v = -rd;
    vec2 q = decal(p);
    float aa = pix * 100. / max(n.z * .5 + .5, .3);
    float vm = p.z > -.25 ? clamp(.5 - visorD(q) / aa, 0., 1.) : 0.;
    vec3 c = body(p, n, v);
    if (p.z > -.25) c *= mix(.72, 1., smoothstep(0., 5., visorD(q))); // soft shadow of the inset rim
    if (vm > 0.) c = mix(c, visor(p, n, v, q, aa), vm);
    col = vec4(c * cov, cov);
  }
  // flame: a soft volume along the body's down axis
  float f = clamp(flame, 0., 1.4);
  if (f > .01){
    float len = .32 * f * flick;
    vec3 a = vec3(0, bellyY, 0);
    // closest approach of the ray to the axis segment
    vec3 ax = vec3(0, -1, 0), w0 = ro - a;
    float b = dot(rd, ax), dd = dot(rd, w0), e = dot(ax, w0), den = 1. - b * b;
    float s = den > 1e-4 ? clamp((e - b * dd) / den, 0., len) : 0.;
    float tr = max(dot(a + ax * s - ro, rd), 0.);
    float r = length(ro + rd * tr - a - ax * s);
    float k = s / max(len, 1e-3), wid = .125 * min(1., f * 1.5) * (1. - k * k) + .01;
    float core = exp(-pow(r / (wid * .45), 2.)), soft = exp(-pow(r / wid, 2.)) * .9, halo = exp(-pow(r / (wid * 2.6), 2.)) * .3;
    float fa = clamp(core + soft + halo, 0., 1.) * smoothstep(0., .04, s) * (1. - smoothstep(.75, 1., k) * .8);
    if (hit && t < tr) fa *= .0;
    vec3 fc = mix(vec3(.2, .9, .8), vec3(.92, 1., .98), core) * fa;
    col = vec4(fc + col.rgb * (1. - fa), fa + col.a * (1. - fa));
  }
  o = col;
}`;

interface GL {
  gl: WebGL2RenderingContext;
  c: HTMLCanvasElement | OffscreenCanvas;
  u: Record<string, WebGLUniformLocation | null>;
  steps: number;
  tq: { ext: { TIME_ELAPSED_EXT: number; GPU_DISJOINT_EXT: number } | null; q: WebGLQuery | null; on: boolean; n: number; ms: number[] };
}
let G: GL | null | undefined;

function init(): GL | null {
  try {
    const c = typeof document !== "undefined" ? document.createElement("canvas") : new OffscreenCanvas(1, 1);
    const gl = c.getContext("webgl2", { premultipliedAlpha: true, antialias: false, alpha: true, preserveDrawingBuffer: false }) as WebGL2RenderingContext | null;
    if (!gl) return null;
    const sh = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
      return s;
    };
    const pr = gl.createProgram()!;
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, FS));
    gl.bindAttribLocation(pr, 0, "a");
    gl.linkProgram(pr);
    if (!gl.getProgramParameter(pr, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(pr) ?? "link");
    gl.useProgram(pr);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const u: GL["u"] = {};
    for (const n of ["A", "B", "half_", "off", "pix", "steps", "S", "wing", "wlen", "lean", "open_", "round_", "curve", "slant", "asym", "eye", "glow", "flame", "flick", "gaze"]) u[n] = gl.getUniformLocation(pr, n);
    // weak GPUs get fewer steps; the timer below adjusts further where it is available
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    const name = dbg ? String(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)) : "";
    const steps = /SwiftShader|llvmpipe|Basic Render|software/i.test(name) ? 40 : 72;
    return { gl, c, u, steps, tq: { ext: gl.getExtension("EXT_disjoint_timer_query_webgl2"), q: null, on: false, n: 0, ms: [] } };
  } catch (e) {
    console.warn("3D character unavailable, using 2D", e);
    return null;
  }
}

// GPU time per frame, sampled every 20th frame; lowers (or restores) the march steps to stay near 1 ms.
function timer(g: GL, begin: boolean) {
  const { gl, tq } = g;
  if (!tq.ext) return;
  if (begin) {
    if (tq.q) {
      if (gl.getQueryParameter(tq.q, gl.QUERY_RESULT_AVAILABLE)) {
        if (!gl.getParameter(tq.ext.GPU_DISJOINT_EXT)) {
          const ms = gl.getQueryParameter(tq.q, gl.QUERY_RESULT) / 1e6;
          tq.ms.push(ms);
          if (tq.ms.length > 200) tq.ms.shift();
          if (ms > 1.0) g.steps = Math.max(24, Math.round(g.steps * 0.8));
          else if (ms < 0.4 && g.steps < 72) g.steps = Math.min(72, g.steps + 4);
        }
        gl.deleteQuery(tq.q);
        tq.q = null;
      }
      return;
    }
    if (++tq.n % 20) return;
    tq.q = gl.createQuery();
    gl.beginQuery(tq.ext.TIME_ELAPSED_EXT, tq.q!);
    tq.on = true;
  } else if (tq.on) {
    gl.endQuery(tq.ext.TIME_ELAPSED_EXT);
    tq.on = false;
  }
}

export const gpu = () => (G ? { steps: G.steps, ms: G.tq.ms } : null);

// 3x3 helpers, column-major for uniformMatrix3fv
type M = number[];
const mul = (a: M, b: M): M => {
  const r = new Array(9).fill(0);
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) for (let k = 0; k < 3; k++) r[j * 3 + i] += a[k * 3 + i] * b[j * 3 + k];
  return r;
};
const ap = (m: M, v: number[]) => [0, 1, 2].map((i) => m[i] * v[0] + m[3 + i] * v[1] + m[6 + i] * v[2]);
const rx = (a: number): M => [1, 0, 0, 0, Math.cos(a), Math.sin(a), 0, -Math.sin(a), Math.cos(a)];
const ry = (a: number): M => [Math.cos(a), 0, -Math.sin(a), 0, 1, 0, Math.sin(a), 0, Math.cos(a)];
const rz = (a: number): M => [Math.cos(a), Math.sin(a), 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 1];
const clamp = (x: number, a = 0, b = 1) => Math.min(b, Math.max(a, x));

// Draws the body centred on ctx's origin, whose transform maps model units (scale only, no rotation).
// k = CSS pixels per model unit, for the shadow. Returns false when WebGL2 is missing (caller draws 2D).
export function drawBody3d(ctx: CanvasRenderingContext2D, p: Pose, live: Live, k: number, sh: Shape = SHAPE): boolean {
  if (G === undefined || G?.gl.isContextLost()) G = init(); // lost with a driver reset: made again
  if (!G) return false;
  const { gl, c, u } = G;
  const m = ctx.getTransform(), kd = Math.hypot(m.a, m.b); // device pixels per model unit
  const R = 135; // model units around the centre that the canvas covers
  const dx = m.e, dy = m.f; // centre in device pixels
  const size = Math.min(2048, Math.ceil(2 * R * kd) + 2);
  if (c.width !== size) (c.width = size), (c.height = size);
  const left = Math.round(dx - size / 2), top = Math.round(dy - size / 2);
  gl.viewport(0, 0, size, size);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);
  timer(G, true);
  // world (body units, y up, origin at the body centre) -> body space; squash and tilt pivot near the belly
  const half = size / 2 / kd / 100, off = [(left + size / 2 - dx) / kd / 100, -(top + size / 2 - dy) / kd / 100 + sh.drop];
  gl.uniform2f(u.off, off[0], off[1]);
  const piv = -0.4;
  const S = [1 / p.sx, 0, 0, 0, 1 / p.sy, 0, 0, 0, 1 / p.sx];
  const rot = mul(ry(-sh.yawK * p.yaw), rx(-(sh.el + sh.pitchK * p.pitch)));
  const Z = [sh.zoom, 0, 0, 0, sh.zoom, 0, 0, 0, sh.zoom];
  const A = mul(rot, mul(S, mul(rz(p.tilt), Z)));
  // body = rot * (S * Rz * (w - piv) + piv)
  const b0 = ap(mul(S, rz(p.tilt)), [off[0] * sh.zoom, off[1] * sh.zoom - piv, 0]);
  const B = ap(rot, [b0[0], b0[1] + piv, b0[2]]);
  gl.uniformMatrix3fv(u.A, false, A);
  gl.uniform3fv(u.B, B);
  gl.uniform2f(u.half_, half, half);
  gl.uniform1f(u.pix, (1.2 * sh.zoom) / kd / 100);
  gl.uniform1i(u.steps, G.steps);
  const vals = Object.values(sh);
  gl.uniform1fv(u.S, [...vals, ...new Array(40 - vals.length).fill(0)]);
  // each wing bends on its own: flex, plus in flight the high wing curls and the low one droops
  const bank = p.flame * clamp(-3 * p.tilt, -1, 1);
  const wl = 0.09 * p.wing * (1 - 0.15 * Math.sin(p.tilt)) - sh.bankK * bank, wr = 0.09 * p.wing * (1 + 0.15 * Math.sin(p.tilt)) + sh.bankK * bank;
  gl.uniform2f(u.wing, wl, wr);
  gl.uniform1f(u.lean, -sh.leanK * bank);
  gl.uniform2f(u.wlen, 1 - 0.3 * sh.stretchK * bank, 1 + sh.stretchK * bank);
  gl.uniform1f(u.open_, p.open * (1 - live.blink));
  gl.uniform1f(u.round_, clamp(p.round));
  gl.uniform1f(u.curve, p.curve);
  gl.uniform1f(u.slant, p.slant);
  gl.uniform1f(u.asym, p.asym);
  gl.uniform1f(u.eye, p.eye);
  gl.uniform1f(u.glow, clamp(p.glow, 0, 2));
  gl.uniform1f(u.flame, p.flame);
  gl.uniform1f(u.flick, 1 + 0.07 * Math.sin(live.t * 31) + 0.04 * Math.sin(live.t * 47 + 1));
  gl.uniform2f(u.gaze, p.gx, p.gy);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  timer(G, false);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.shadowColor = "rgba(10,20,40,0.28)"; // soft contact shadow so it reads on white
  ctx.shadowBlur = 10 * k;
  ctx.shadowOffsetY = 3 * k;
  ctx.drawImage(c, left, top);
  ctx.restore();
  return true;
}
