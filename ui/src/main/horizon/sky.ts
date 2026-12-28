// The sky: a sea of clouds under a day, a dusk or a night. One WebGL2 pass, drawn a little smaller than the window.
// Changing the theme is not a switch but a time-lapse: every colour and the sun travel to their new place.
const VS = `#version 300 es
in vec2 a; out vec2 uv; void main(){ uv = a; gl_Position = vec4(a, 0., 1.); }`;
const FS = `#version 300 es
precision highp float; precision highp sampler3D;
in vec2 uv; out vec4 o;
uniform vec2 res; uniform sampler3D N, W;
uniform float t, travel, level, fov, pitch, yaw, high, stars, aurora, disc, glowK, open_, line_, streak;
uniform vec3 sun, zen, mid, low, sunC, lit, shade, aurC;
uniform vec2 ship; uniform float wash, coarse;

float n3(vec3 p){ vec3 i = floor(p), f = fract(p); f = f*f*(3.-2.*f); return textureLod(N, (i+f+.5)/32., 0.).r; }
float h2(vec2 p){ vec3 q = fract(vec3(p.xyx)*.1031); q += dot(q, q.yzx+33.33); return fract((q.x+q.y)*q.z); }

// cloud density at p: tall heaps and long valleys, never flat fog
float map(vec3 p, float fine){
  float bend = p.y + .0011*dot(p.xz, p.xz);                    // the world is round
  vec3 q = p; q.z += travel; q.x += t*.035;
  float big = n3(q*vec3(.13,.0,.13)+7.);                       // where it heaps up
  float mid_ = n3(q*vec3(.42,.12,.42)+2.);
  vec2 w = textureLod(W, q*vec3(.105,.12,.105), 0.).rg;        // round heaps
  float top = 1.75*(big-.5) + .62*(mid_-.5) + .95*(w.r-.52) + .34*(w.g-.5);
  if (fine > 0.){
    vec2 v = textureLod(W, q*vec3(.33,.36,.33)+vec3(0.,t*.004,0.), 0.).rg;
    top += fine*(.20*(v.r-.5) + .11*(v.g-.5));
    top += fine*fine*.075*(n3(q*8.7-vec3(0.,t*.16,0.))-.5);
  }
  vec2 d = p.xz - ship; float r = length(d);
  top += level*.30*sin(r*5.2 - t*8.5)*exp(-r*.42);             // your voice, as rings in the clouds
  top -= wash*.42*exp(-r*r*.9);                                // the ship's own wind
  return (top - bend)*2.6;                                      // below 0: how far above the clouds
}
vec3 grad(float y){ float h = max(y+.052, 0.); vec3 c = mix(low, mid, 1.-exp(-h*7.)); return mix(c, zen, 1.-exp(-h*2.2)); }
vec3 haze(vec3 rd){                                             // the air far away: no sun disc in it
  float side = pow(max(dot(normalize(vec3(rd.x,0,rd.z)), normalize(vec3(sun.x,0,sun.z))), 0.), 6.);
  return grad(-.03) + sunC*glowK*.30*side;
}
vec3 sky(vec3 rd){
  float s = max(dot(rd, sun), 0.); vec3 c = grad(rd.y);
  float side = pow(max(dot(normalize(vec3(rd.x,0,rd.z)), normalize(vec3(sun.x,0,sun.z))), 0.), 6.);
  c += sunC*glowK*(.16*pow(s,8.) + .26*pow(s,60.) + .5*pow(s,700.) + .30*side*exp(-max(rd.y+.052,0.)*11.));
  return mix(c, vec3(1.,.985,.94), disc*smoothstep(.99935,.99955,s));
}
float starField(vec3 rd, float sc, float cut){
  vec2 g = vec2(atan(rd.x, rd.z), asin(rd.y))*sc; vec2 id = floor(g), f = fract(g)-.5;
  float h = h2(id+sc); if (h < cut) return 0.;
  vec2 of = vec2(h2(id+3.7), h2(id+9.1))-.5; float d = length(f-of*.7);
  float tw = .72+.28*sin(t*(1.+3.*h2(id+1.))+h*60.);
  return smoothstep(.075,.0,d)*tw*(h-cut)/(1.-cut);
}
vec3 curtains(vec3 rd){
  if (rd.y < .02) return vec3(0);
  float x = rd.x/(.35+rd.y*.6)*1.7, a = 0.; vec3 c = vec3(0);
  for (int i = 0; i < 3; i++){
    float k = float(i), w = n3(vec3(x*.9+k*4.3+t*.035, t*.05+k, 2.5));
    float y0 = .10+.10*k+.20*(w-.5) - .05*sin(x*1.4+k*2.+t*.07);
    float d = rd.y - y0, ray = .45+.9*pow(n3(vec3(x*9.+k*7., t*.22, k)),1.7);
    float v = smoothstep(0.,.035,d)*exp(-d*(5.6-level*1.1))*ray*(.45+.2*level);
    c += mix(aurC, aurC.zxy*.7+.1, smoothstep(.02,.30,d))*v*(1.-.22*k);
  }
  return c*smoothstep(.02,.09,rd.y);
}
void main(){
  vec2 p = uv*vec2(res.x/res.y, 1.);
  float cp = cos(pitch), sp = sin(pitch);
  vec3 rd = normalize(vec3(p.x*fov, p.y*fov, 1.)); rd = vec3(rd.x, rd.y*cp+rd.z*sp, -rd.y*sp+rd.z*cp);
  float cy = cos(yaw), sy = sin(yaw); rd = vec3(rd.x*cy+rd.z*sy, rd.y, -rd.x*sy+rd.z*cy);
  vec3 ro = vec3(0., high, 0.), base = sky(rd), col = base;
  if (stars > .01 && rd.y > 0.){
    float s = starField(rd, 62., .80) + .75*starField(rd, 118., .76) + .5*starField(rd, 210., .72);
    if (streak > .01) for (int i=1;i<9;i++){ float a = float(i)*.012*streak; vec3 q = vec3(rd.x*cos(a)-rd.y*sin(a), rd.x*sin(a)+rd.y*cos(a), rd.z); s += .5*starField(q, 62., .80)*streak; }
    col += vec3(.9,.95,1.)*s*stars*smoothstep(.0,.22,rd.y);
  }
  if (aurora > .01) col += curtains(rd)*aurora;
  if (rd.y < .02){
    float a = 0.; vec3 acc = vec3(0), air = haze(rd);
    float dn = max(-rd.y, .0), t0 = max((high-1.55)/max(dn+.012,.012), .25), t1 = min((high+2.4)/max(dn,.004), 82.);
    float j = fract(52.9829189*fract(dot(gl_FragCoord.xy, vec2(.06711056,.00583715)))), T = t0, s = max(dot(rd, sun), 0.);
    for (int i = 0; i < 96; i++){
      float st = max(.05, .026*T)*coarse; vec3 q = ro + rd*(T + st*j);
      if (T > t1 || a > .985) break;
      if (q.y + .0011*dot(q.xz,q.xz) < 1.75){
        float raw = map(q, smoothstep(30., 5., T)), den = clamp(raw, 0., 1.);
        if (raw < 0.) st = max(st*.35, min(-raw*.24, st*1.6));                  // a careful step close to the surface
        else {
          float near = clamp(map(q + sun*.22, .6), 0., 1.), wide = clamp(map(q + sun*.75, 0.), 0., 1.);
          float dif = clamp(1. - .55*near - .62*wide, 0., 1.);
          float up = clamp(.42+.42*(q.y+.0011*dot(q.xz,q.xz)), 0., 1.);
          vec3 c = mix(shade, lit, clamp(.20*up + .98*dif, 0., 1.));
          c += sunC*glowK*pow(s, 6.)*(1.-den)*.55;                         // light through the thin edges
          c = mix(c, air, 1.-exp(-.00135*T*T));
          float al = clamp(den*st*7.5, 0., 1.);
          acc += c*al*(1.-a); a += al*(1.-a);
        }
      }
      T += st;
    }
    a = min(a/.985, 1.);
    vec3 back = mix(col, air, smoothstep(-.02,-.06,rd.y));
    col = mix(back, acc/max(a,.001), a);
  }
  // first light: a line runs along the horizon, then the light spreads from it
  if (open_ < .999){
    float d = abs(rd.y + .05), edge = open_*open_*1.7, seen = smoothstep(edge*1.5+.03, edge*.5, d)*smoothstep(0., .1, open_);
    float line = exp(-d*mix(330., 18., smoothstep(0., .4, open_))), run = smoothstep(line_*1.35, line_*1.35-.35, abs(p.x)*.56);
    vec3 dawn = col/max(1., max(col.r, max(col.g, col.b)))*low/max(low.r, max(low.g, low.b)); // keeps the sun warm while it is still dim
    col = mix(vec3(.004,.005,.012), mix(dawn, min(col, 1.), seen), seen) + (low*.75+sunC*.6)*line*run*(1.-smoothstep(.25, .95, open_));
  }
  col += (h2(gl_FragCoord.xy+fract(t*7.))-.5)/160.;
  o = vec4(col, 1.);
}`;

type V3 = [number, number, number];
interface Look { sun: V3; zen: V3; mid: V3; low: V3; sunC: V3; lit: V3; shade: V3; aurC: V3; stars: number; aurora: number; disc: number; glowK: number }
const hex = (h: string): V3 => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255) as V3;
export const LOOKS: Record<"light" | "purple" | "dark", Look> = {
  light: { sun: [-0.86, 0.2, 0.3], zen: hex("#4f97e6"), mid: hex("#94c4f3"), low: hex("#e9f4fd"), sunC: hex("#fff0d2"), lit: hex("#ffffff"), shade: hex("#7ea6d8"), aurC: hex("#a8f0dc"), stars: 0, aurora: 0, disc: 0, glowK: 0.35 },
  purple: { sun: [0.3, 0.035, 0.95], zen: hex("#2a1a5e"), mid: hex("#8a4a9c"), low: hex("#ffab7a"), sunC: hex("#ffb070"), lit: hex("#ffb9a0"), shade: hex("#4a2c78"), aurC: hex("#c9a6ff"), stars: 0.35, aurora: 0, disc: 1, glowK: 1 },
  dark: { sun: [-0.86, 0.17, 0.42], zen: hex("#050915"), mid: hex("#0c1730"), low: hex("#24415f"), sunC: hex("#9fc4ff"), lit: hex("#5674a8"), shade: hex("#081022"), aurC: hex("#5fe6b8"), stars: 1, aurora: 0.55, disc: 0, glowK: 0.22 },
};
const KEYS = Object.keys(LOOKS.light) as (keyof Look)[];
const flat = (l: Look) => KEYS.flatMap((k) => l[k] as number | number[]);

/** The first light of each theme: setup starts here and ends in the full sky. */
export const FIRST: Record<keyof typeof LOOKS, Look> = {
  light: { ...LOOKS.light, zen: hex("#86a9dc"), mid: hex("#c3cbe6"), low: hex("#ffe3c9"), sunC: hex("#ffd9a8"), lit: hex("#fff3e6"), shade: hex("#a5aed2"), glowK: 0.8 },
  purple: { ...LOOKS.purple, zen: hex("#170f3c"), mid: hex("#4b2a74"), low: hex("#b8607c"), lit: hex("#b97c96"), shade: hex("#2c1b56"), disc: 0, stars: 0.8, glowK: 0.7 },
  dark: { ...LOOKS.dark, zen: hex("#02040c"), mid: hex("#070d20"), low: hex("#14243c"), lit: hex("#33476f"), aurora: 0.1 },
};
/** The random values of the sky, always the same ones: `d` smooth noise, `w8` round heaps in two sizes (how near the
 *  nearest of the 27 points around is). Along a row only x changes, so the rest is worked out once for the row. */
export function noise() {
  const S = 32, d = new Uint8Array(S ** 3), C = 48, w8 = new Uint8Array(C ** 3 * 2);
  let r = 1234567;
  for (let i = 0; i < d.length; i++) (r = (r * 1103515245 + 12345) >>> 0), (d[i] = (r >>> 16) & 255);
  const rnd = () => ((r = (r * 1103515245 + 12345) >>> 0), ((r >>> 8) & 0xffff) / 65536), px = new Float64Array(27), off = new Float64Array(27);
  [5, 11].forEach((n, ch) => {
    const pts = Float32Array.from({ length: n ** 3 * 3 }, rnd);
    for (let z = 0, o = ch; z < C; z++) for (let y = 0; y < C; y++) for (let x = 0, cell = -1; x < C; x++, o += 2) {
      const X = (x / C) * n, Y = (y / C) * n, Z = (z / C) * n, ix = X | 0, iy = Y | 0, iz = Z | 0;
      if (ix !== cell) {
        cell = ix;
        for (let k = -1, m = 0; k < 2; k++) for (let j = -1; j < 2; j++) for (let i = -1; i < 2; i++, m++) {
          const a = (((iz + k + n) % n) * n + ((iy + j + n) % n)) * n + ((ix + i + n) % n), dy = iy + j + pts[a * 3 + 1] - Y, dz = iz + k + pts[a * 3 + 2] - Z;
          px[m] = ix + i + pts[a * 3];
          off[m] = dy * dy + dz * dz;
        }
      }
      let best = 9;
      for (let m = 0; m < 27; m++) {
        const dx = px[m] - X, q = dx * dx + off[m];
        if (q < best) best = q;
      }
      w8[o] = 255 * Math.max(0, 1 - best * 0.95);
    }
  });
  return { S, d, C, w8 };
}

export class Sky {
  gl: WebGL2RenderingContext;
  private u: Record<string, WebGLUniformLocation | null> = {};
  private now: number[] = [];
  private goal: number[] = [];
  private from: number[] = [];
  private mix = 1; private secs = 1.8;
  t = 40; travel = 0; speed = 0.12; speedGoal = 0.12; level = 0; open = 1; line = 1; rise = 1; streak = 0;
  pitch = -0.02; pitchGoal = -0.02; yaw = 0; yawGoal = 0; high = 1.9; highGoal = 1.9; fov = 0.62; wash = 0.6; ship: [number, number] = [0, 5];
  scale = 0.7;
  /** Length of a step through the clouds: 1 is the best picture, 2 costs about half. */
  coarse = 1;
  /** Throws where there is no graphics card to draw with. */
  constructor(public canvas: HTMLCanvasElement, theme: keyof typeof LOOKS) {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, powerPreference: "low-power", failIfMajorPerformanceCaveat: true });
    if (!gl) throw new Error("no WebGL2");
    this.gl = gl;
    this.now = flat(LOOKS[theme]);
    this.from = [...this.now];
    this.goal = [...this.now];
  }
  /** Program and textures, about 0.1 s of work: call it before the first `frame`, and again after a lost context. */
  build() {
    const { gl } = this;
    const sh = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
      return s;
    };
    const pr = gl.createProgram()!;
    gl.attachShader(pr, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(pr, sh(gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(pr);
    gl.useProgram(pr);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const a = gl.getAttribLocation(pr, "a");
    gl.enableVertexAttribArray(a);
    gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
    for (let i = 0; i < gl.getProgramParameter(pr, gl.ACTIVE_UNIFORMS); i++) {
      const n = gl.getActiveUniform(pr, i)!.name;
      this.u[n] = gl.getUniformLocation(pr, n);
    }
    // 32 x 32 x 32 random values: one texture read gives smooth noise
    const { S, d, C, w8 } = noise();
    gl.activeTexture(gl.TEXTURE0);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.bindTexture(gl.TEXTURE_3D, gl.createTexture());
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.R8, S, S, S, 0, gl.RED, gl.UNSIGNED_BYTE, d);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.REPEAT], [gl.TEXTURE_WRAP_T, gl.REPEAT], [gl.TEXTURE_WRAP_R, gl.REPEAT]]) gl.texParameteri(gl.TEXTURE_3D, k, v);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_3D, gl.createTexture());
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RG8, C, C, C, 0, gl.RG, gl.UNSIGNED_BYTE, w8);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.REPEAT], [gl.TEXTURE_WRAP_T, gl.REPEAT], [gl.TEXTURE_WRAP_R, gl.REPEAT]]) gl.texParameteri(gl.TEXTURE_3D, k, v);
    gl.uniform1i(this.u.N, 0);
    gl.uniform1i(this.u.W, 1);
  }
  set(theme: keyof typeof LOOKS) { this.now = flat(LOOKS[theme]); this.mix = 1; }
  get turning() { return this.mix < 1; }
  /** Time runs forward to the new light; `day` 0 is its first light, 1 all of it. */
  to(theme: keyof typeof LOOKS, secs = 1.8, day = 1) {
    this.from = [...this.now];
    const a = flat(FIRST[theme]), b = flat(LOOKS[theme]);
    this.goal = b.map((v, i) => a[i] + (v - a[i]) * day);
    this.mix = 0;
    this.secs = secs;
  }
  /** All journeys at their end, for one still picture. */
  land() {
    this.now = [...this.goal];
    this.mix = 1;
    this.pitch = this.pitchGoal;
    this.yaw = this.yawGoal;
    this.high = this.highGoal;
    this.open = this.line = this.rise = 1;
    this.streak = 0;
  }
  /** `drift`: how much of this time the clouds move; the camera always takes all of it. */
  frame(dt: number, drift = dt) {
    const { gl, u } = this, ease = 1 - Math.exp(-dt * 2.6);
    this.t += drift;
    this.speed += (this.speedGoal - this.speed) * ease;
    this.travel += this.speed * drift;
    this.pitch += (this.pitchGoal - this.pitch) * (1 - Math.exp(-dt * 4.2));
    this.yaw += (this.yawGoal - this.yaw) * (1 - Math.exp(-dt * 3.6));
    this.high += (this.highGoal - this.high) * (1 - Math.exp(-dt * 3.4));
    if (this.mix < 1) {
      this.mix = Math.min(1, this.mix + dt / this.secs);
      const e = this.mix * this.mix * (3 - 2 * this.mix);
      this.now = this.from.map((v, i) => v + (this.goal[i] - v) * e);
    }
    const W = Math.round(this.canvas.clientWidth * this.scale * Math.min(1.5, devicePixelRatio)), H = Math.round(this.canvas.clientHeight * this.scale * Math.min(1.5, devicePixelRatio));
    if (this.canvas.width !== W || this.canvas.height !== H) (this.canvas.width = W), (this.canvas.height = H);
    gl.viewport(0, 0, W, H);
    gl.uniform2f(u.res, W, H);
    for (const [k, v] of Object.entries({ t: this.t, travel: this.travel, level: this.level, fov: this.fov, pitch: this.pitch, yaw: this.yaw, high: this.high, open_: this.open, line_: this.line, streak: this.streak, wash: this.wash, coarse: this.coarse })) gl.uniform1f(u[k], v);
    gl.uniform2f(u.ship, ...this.ship);
    let i = 0;
    for (const k of KEYS) {
      if (Array.isArray(LOOKS.light[k])) {
        let v = this.now.slice(i, i + 3);
        if (k === "sun") { v[1] = -0.075 + (v[1] + 0.075) * this.rise; const l = Math.hypot(...v); v = v.map((x) => x / l); }
        gl.uniform3f(u[k], v[0], v[1], v[2]);
        i += 3;
      } else gl.uniform1f(u[k], this.now[i++]);
    }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
}
