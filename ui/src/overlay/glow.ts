// Control glow: soft smoke-like light drifting along the four screen edges, about 60 to 110 px deep
// and brightest at the very edge. Only a band along the border is drawn (a frame of 8 triangles),
// at half resolution, with a few value-noise lookups, so the fragment cost stays small. Nothing is drawn when off.
// Without a graphics card for it (Light mode, a driver that was reset), on battery or with less motion, `soft` stands in:
// a still light in CSS that fades in and out and costs no frames. So the aura always shows.

const VS = `attribute vec2 p;uniform vec2 res;varying vec2 px;void main(){px=p;gl_Position=vec4(p/res*2.0-1.0,0.0,1.0);gl_Position.y=-gl_Position.y;}`;
const FS = `precision highp float;varying vec2 px;uniform vec2 res;uniform float t,on,band,edge;uniform vec3 col;
// Whole numbers only, all exact: the usual fract(big product) rounds differently at the shared corner of two cells and drew
// a hard line through the smoke. 0 and 289 mean the same and give the same.
float r(float x){return mod((x*34.0+1.0)*x,289.0);}
float h(vec2 q){return abs(2.0*r(r(mod(q.x,289.0))+mod(q.y,289.0))/289.0-1.0);}
float n(vec2 q){vec2 i=floor(q),f=fract(q);f=f*f*f*(f*(f*6.0-15.0)+10.0);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
void main(){
  vec2 d2=min(px,res-px);float d=max(0.0,-9.0*log(exp(-d2.x/9.0)+exp(-d2.y/9.0))); // soft corners, no seam
  // slow, domain-warped noise: wide wisps of smoke drifting along the edges. Not from the origin: the hash is 0
  // there, which began every glow with a hole in the top left corner.
  vec2 q=px*0.011+vec2(t*0.11,-t*0.07)+31.0;
  vec2 w=vec2(n(q*1.6+vec2(0.0,t*0.06)),n(q*1.3+vec2(5.2,-t*0.05)));
  float s=0.7*n(q+0.9*w)+0.3*n(q*1.9-0.6*w+t*0.04);
  float th=band*(0.7+0.65*n(px*0.004+vec2(t*0.05,-t*0.03)+31.0));
  float e=exp(-d/th);
  float smoke=e*mix(0.42,1.0,smoothstep(0.1,0.85,s+0.3*e)); // thinner here and there, never a hole: the edge always shows
  float core=exp(-d/(band*0.22)); // brighter right at the edge
  float i=clamp(0.9*smoke+0.7*core,0.0,1.0)*on;
  i*=smoothstep(edge,edge*0.5,d);
  vec3 c=mix(col,vec3(1.0),0.35*core);
  gl_FragColor=vec4(c*i,i);
}`;

export class Glow {
  canvas = document.createElement("canvas");
  soft = document.createElement("div");
  calm = false; // use `soft` even where the smoke could be drawn
  private gl: WebGLRenderingContext | null;
  private prog: WebGLProgram | null = null;
  private buf: WebGLBuffer | null = null;
  private u: Record<string, WebGLUniformLocation | null> = {};
  private w = 0;
  private h = 0;
  on = 0; // current strength
  vel = 0;
  target = 0;
  color: [number, number, number] = [0.49, 0.45, 1];
  private t = 0;
  private edge = 60;
  readonly scale = 0.5; // render scale against CSS pixels

  constructor() {
    this.canvas.className = "glow";
    this.soft.className = "glow-soft";
    // Light mode has no graphics card: drawn by the processor the smoke would cost more than the work it stands for.
    this.gl = this.canvas.getContext("webgl", { premultipliedAlpha: true, alpha: true, antialias: false, powerPreference: "low-power", failIfMajorPerformanceCaveat: true });
    if (!this.gl) return;
    // A driver reset or a sleep takes the context: the smoke was then gone until the app started again.
    this.canvas.addEventListener("webglcontextlost", (e) => (e.preventDefault(), (this.prog = null), this.show(this.target)));
    this.canvas.addEventListener("webglcontextrestored", () => (this.build(), this.show(this.target)));
    this.build();
  }

  private build() {
    const gl = this.gl!;
    this.w = this.h = 0;
    const sh = (type: number, src: string) => {
      const s = gl.createShader(type)!;
      gl.shaderSource(s, src);
      gl.compileShader(s);
      return s;
    };
    const p = gl.createProgram()!;
    gl.attachShader(p, sh(gl.VERTEX_SHADER, VS));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, FS));
    gl.bindAttribLocation(p, 0, "p");
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
      console.warn("glow shader:", gl.getProgramInfoLog(p));
      return;
    }
    this.prog = p;
    this.buf = gl.createBuffer();
    for (const k of ["res", "t", "on", "band", "edge", "col"]) this.u[k] = gl.getUniformLocation(p, k);
  }

  setColor(hex: string) {
    const m = /^#?([0-9a-f]{6})$/i.exec(hex);
    if (!m) return;
    const v = parseInt(m[1], 16);
    this.color = [((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255];
  }

  /** No graphics card draws for this page. */
  get weak() {
    return !this.gl;
  }

  show(target: number) {
    this.target = target;
    const lite = this.calm || !this.prog;
    this.soft.classList.toggle("on", lite && target > 0);
  }

  // Frames are needed: the smoke shows, or still fades.
  get active() {
    return !!this.prog && ((!this.calm && this.target > 0) || this.on > 0.003);
  }

  /** Fully there: it only drifts. */
  get stands() {
    return !this.calm && this.target > 0 && Math.abs(this.target - this.on) < 0.01;
  }

  // Quick spring in, slow fade out.
  step(dt: number) {
    dt = Math.min(dt, 1 / 20); // the first frame after a rest or a hidden window: a long step threw the spring far past 1
    this.t += dt;
    const target = this.calm ? 0 : this.target;
    if (target > this.on) {
      const w = 7, z = 1;
      this.vel += (-w * w * (this.on - target) - 2 * z * w * this.vel) * dt;
      this.on += this.vel * dt;
    } else {
      this.vel = 0;
      this.on += (target - this.on) * (1 - Math.exp(-dt / 0.3));
    }
    if (!this.active) this.on = 0;
  }

  render(cssW: number, cssH: number) {
    const gl = this.gl;
    if (!gl || !this.prog) return;
    const W = Math.max(1, Math.round(cssW * this.scale)), H = Math.max(1, Math.round(cssH * this.scale));
    if (W !== this.w || H !== this.h) {
      this.w = this.canvas.width = W;
      this.h = this.canvas.height = H;
      const b = (this.edge = Math.min(64, Math.min(W, H) * 0.2)); // band in render pixels
      const o = [0, 0, W, 0, W, H, 0, H], i = [b, b, W - b, b, W - b, H - b, b, H - b];
      const v: number[] = [];
      for (let k = 0; k < 4; k++) {
        const a = k * 2, c = ((k + 1) % 4) * 2;
        v.push(o[a], o[a + 1], o[c], o[c + 1], i[a], i[a + 1], i[a], i[a + 1], o[c], o[c + 1], i[c], i[c + 1]);
      }
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buf);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.STATIC_DRAW);
      gl.viewport(0, 0, W, H);
    }
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    if (this.on <= 0.003) return;
    gl.useProgram(this.prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buf);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.uniform2f(this.u.res, W, H);
    gl.uniform1f(this.u.t, this.t);
    gl.uniform1f(this.u.on, Math.min(1, this.on));
    gl.uniform1f(this.u.band, 21 * (0.85 + 0.15 * this.on));
    gl.uniform1f(this.u.edge, this.edge);
    gl.uniform3f(this.u.col, ...this.color);
    gl.drawArrays(gl.TRIANGLES, 0, 24);
  }
}
