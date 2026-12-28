// Outline overlap of the owner's art and the live drawing for the five views.
// Each art body is cut out of its purple square; the live one is drawn on a clear canvas,
// scaled to the same area and moved to the same centre. Writes shots/overlay/iou.png.
// Usage: node scripts/iou.mjs [base-url] [profile]  (profile prints the art outline in model units)
// POSES='{"00":{"tilt":-0.2}}' tries a pose; POSES='{"fit":{"view":"00","iters":300,"keys":[["tilt",0.5]]}}' fits one.
// SHAPE='{"domeR":0.6}' tries 3D shape numbers; fit keys "S.name" search them (view "all" = mean of all five).
// Also reports the mean colour difference (0-255 per channel) inside both outlines.
import { chromium } from "playwright-core";
import { existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const base = process.argv[2] ?? "http://localhost:4317/";
const out = new URL("../shots/overlay/", import.meta.url).pathname.replace(/^\/(\w:)/, "$1");
mkdirSync(out, { recursive: true });
const pw = join(process.env.LOCALAPPDATA, "ms-playwright");
const exe = ["chromium-1255/chrome-win64/chrome.exe", "chromium_headless_shell-1255/chrome-headless-shell-win64/chrome-headless-shell.exe"].map((p) => join(pw, p)).find(existsSync);
const browser = await chromium.launch({ executablePath: exe });
const page = await browser.newPage({ viewport: { width: 1300, height: 900 } });
page.on("pageerror", (e) => console.log("pageerror", e.message));
page.on("console", (m) => m.text().startsWith("{") && console.log(m.text()));
await page.goto(base + "character-lab.html");
await page.waitForTimeout(1500);
await page.waitForFunction(() => window.__char);

const res = await page.evaluate(async ([profile, extra, shape]) => {
  const { draw, REST, still, VIEWS, SHAPE } = window.__char;
  for (const v of VIEWS) Object.assign(v.pose, extra[v.n] ?? {}); // try poses: POSES='{"00":{"tilt":-0.4}}'
  Object.assign(SHAPE, shape);
  const N = 400; // working grid
  const load = (u) => new Promise((r) => { const i = new Image(); i.onload = () => r(i); i.src = u; });
  const grid = () => { const c = new OffscreenCanvas(N, N); return [c, c.getContext("2d", { willReadFrequently: true })]; };

  // art: body = not purple/blue; keep the biggest piece and fill its holes (visor, eyes)
  function artMask(img) {
    const [, x] = grid();
    x.drawImage(img, 0, 0, N, N);
    const d = x.getImageData(0, 0, N, N).data, m = new Uint8Array(N * N);
    for (let i = 0; i < N * N; i++) {
      const [r, g, b, a] = [d[i * 4], d[i * 4 + 1], d[i * 4 + 2], d[i * 4 + 3]];
      m[i] = a > 128 && !(b > 90 && b > g * 1.3 && b > r * 1.1) ? 1 : 0; // not purple or blue
    }
    return fill(biggest(m));
  }
  function flood(m, seeds, val) {
    const lab = new Int32Array(N * N).fill(-1), st = [...seeds];
    for (const s of st) lab[s] = 0;
    while (st.length) {
      const i = st.pop(), x = i % N, y = (i / N) | 0;
      for (const j of [x > 0 ? i - 1 : -1, x < N - 1 ? i + 1 : -1, y > 0 ? i - N : -1, y < N - 1 ? i + N : -1])
        if (j >= 0 && lab[j] < 0 && m[j] === val) { lab[j] = 0; st.push(j); }
    }
    return lab;
  }
  function biggest(m) {
    const seen = new Uint8Array(N * N); let best = null, bn = 0;
    for (let i = 0; i < N * N; i++) if (m[i] && !seen[i]) {
      const lab = flood(m, [i], 1); let n = 0; const pix = [];
      for (let j = 0; j < N * N; j++) if (lab[j] === 0) { seen[j] = 1; n++; pix.push(j); }
      if (n > bn) { bn = n; best = pix; }
    }
    const o = new Uint8Array(N * N); for (const j of best) o[j] = 1; return o;
  }
  function fill(m) {
    const seeds = []; for (let i = 0; i < N; i++) seeds.push(i, N * (N - 1) + i, i * N, i * N + N - 1);
    const lab = flood(m, seeds.filter((s) => !m[s]), 0), o = new Uint8Array(N * N);
    for (let i = 0; i < N * N; i++) o[i] = lab[i] === 0 ? 0 : 1; return o;
  }
  const stats = (m) => { let n = 0, sx = 0, sy = 0; for (let i = 0; i < N * N; i++) if (m[i]) { n++; sx += i % N; sy += (i / N) | 0; } return { n, cx: sx / n, cy: sy / n }; };
  let liveRGBA;
  function liveMask(pose, width, dx, dy) {
    const [, x] = grid();
    draw(x, { ...REST, ...pose, bars: 0 }, still, N / 2 + dx, N / 2 + dy, width);
    const d = (liveRGBA = x.getImageData(0, 0, N, N).data), m = new Uint8Array(N * N);
    for (let i = 0; i < N * N; i++) m[i] = d[i * 4 + 3] > 140 ? 1 : 0;
    return m;
  }
  const artRGB = {};
  async function artOf(v) {
    if (!artRGB[v.n]) {
      const img = await load(v.url), [, x] = grid();
      x.drawImage(img, 0, 0, N, N);
      artRGB[v.n] = { a: artMask(img), rgb: x.getImageData(0, 0, N, N).data };
      artRGB[v.n].s = stats(artRGB[v.n].a);
    }
    return artRGB[v.n];
  }
  // place the live body at the art's area and centre; outline overlap and colour difference
  function score(v, art) {
    const a = art.a, sa = art.s;
    let w = 200, m = liveMask(v.pose, w, 0, 0), sl = stats(m);
    w *= Math.sqrt(sa.n / sl.n); m = liveMask(v.pose, w, 0, 0); sl = stats(m);
    m = liveMask(v.pose, w, sa.cx - sl.cx, sa.cy - sl.cy);
    let and = 0, or = 0, dc = 0;
    for (let i = 0; i < N * N; i++) {
      and += a[i] & m[i]; or += a[i] | m[i];
      if (a[i] & m[i]) for (let c = 0; c < 3; c++) dc += Math.abs(art.rgb[i * 4 + c] - liveRGBA[i * 4 + c]);
    }
    return { iou: and / or, dc: dc / (3 * and), m, w, sl };
  }

  // optional fit: coordinate descent, then joint random steps, on pose keys of one view
  if (extra.fit) {
    const vs = VIEWS.filter((x) => extra.fit.view === "all" || x.n === extra.fit.view), v = vs[0];
    for (const x of vs) await artOf(x);
    const wc = extra.fit.colour ?? 0; // weight of the colour difference (per 100 levels) against IoU
    const iou = () => vs.reduce((t, x) => { const r = score(x, artRGB[x.n]); return t + r.iou - wc * r.dc / 100; }, 0) / vs.length;
    const get = (k) => (k.startsWith("S.") ? SHAPE[k.slice(2)] : v.pose[k] ?? REST[k]);
    const set = (k, x) => (k.startsWith("S.") ? (SHAPE[k.slice(2)] = x) : (v.pose[k] = x));
    let best = iou();
    for (const step of [0.2, 0.1, 0.05, 0.02]) for (let pass = 0; pass < 3; pass++) for (const [k, sc] of extra.fit.keys) {
      for (const dir of [1, -1]) {
        const old = get(k); set(k, old + dir * step * sc); const s = iou();
        if (s > best) { best = s; } else set(k, old);
      }
    }
    for (let it = 0; it < (extra.fit.iters ?? 0); it++) { // then joint random steps
      const olds = extra.fit.keys.map(([k]) => get(k));
      extra.fit.keys.forEach(([k, sc], i) => set(k, olds[i] + (Math.random() * 2 - 1) * 0.06 * sc));
      const s = iou();
      if (s > best) best = s; else extra.fit.keys.forEach(([k], i) => set(k, olds[i]));
    }
    console.log(JSON.stringify({ best, pose: v.pose, shape: Object.fromEntries(extra.fit.keys.filter(([k]) => k.startsWith("S.")).map(([k]) => [k.slice(2), +get(k).toFixed(4)])) }));
  }
  const rows = [], sheet = new OffscreenCanvas(N * VIEWS.length, N * 2), sx = sheet.getContext("2d");
  for (const [vi, v] of VIEWS.entries()) {
    const art = await artOf(v), a = art.a, sa = art.s;
    const { iou, dc, m, w, sl } = score(v, art);
    const row = { view: v.n, iou: +iou.toFixed(3), colour: +dc.toFixed(1) };
    // second row: the live body on the art's own picture, same size and place
    const lv = new OffscreenCanvas(N, N), lx = lv.getContext("2d");
    lx.putImageData(new ImageData(new Uint8ClampedArray(liveRGBA), N, N), 0, 0);
    sx.drawImage(await createImageBitmap(new ImageData(new Uint8ClampedArray(art.rgb), N, N)), vi * N, N, N / 2, N / 2);
    sx.fillStyle = "#3418b0"; sx.fillRect(vi * N + N / 2, N, N / 2, N);
    sx.drawImage(lv, N / 4, N / 4, N / 2, N / 2, vi * N + N / 2, N, N / 2, N / 2); // live, cropped to match
    sx.drawImage(await createImageBitmap(new ImageData(new Uint8ClampedArray(art.rgb), N, N)), N / 4, N / 4, N / 2, N / 2, vi * N, N * 1.5, N / 2, N / 2);
    sx.fillRect(vi * N + N / 2, N * 1.5, N / 2, N / 2);
    sx.drawImage(lv, N / 4, N / 4, N / 2, N / 2, vi * N + N / 2, N * 1.5, N / 2, N / 2);
    if (profile) {
      // art outline in model units (body 200 wide at this scale, centred on the live centre)
      const k = 200 / w, ox = sa.cx, oy = N / 2 + (sa.cy - sl.cy); const col = [];
      for (let ux = -110; ux <= 110; ux += 5) {
        const px = Math.round(ox + ux / k); let t = -1, b = -1;
        for (let y = 0; y < N; y++) if (a[y * N + px]) { if (t < 0) t = y; b = y; }
        if (t >= 0) col.push(`${ux}:${Math.round((t - oy) * k)}/${Math.round((b - oy) * k)}`);
      }
      row.art = col.join(" ");
    }
    rows.push(row);
    const id = sx.createImageData(N, N);
    for (let i = 0; i < N * N; i++) {
      const A = a[i], L = m[i];
      id.data.set(A && L ? [200, 200, 205, 255] : A ? [230, 60, 60, 255] : L ? [40, 120, 230, 255] : [255, 255, 255, 255], i * 4);
    }
    sx.putImageData(id, vi * N, 0);
    sx.fillStyle = "#000"; sx.font = "16px sans-serif"; sx.fillText(`art ${v.n}  IoU ${row.iou}  colour ${row.colour}`, vi * N + 10, 22);
  }
  const blob = await sheet.convertToBlob();
  const buf = new Uint8Array(await blob.arrayBuffer());
  return { rows, png: Array.from(buf) };
}, [process.argv[3] === "profile", JSON.parse(process.env.POSES ?? "{}"), JSON.parse(process.env.SHAPE ?? "{}")]);

const { writeFileSync } = await import("node:fs");
writeFileSync(join(out, "iou.png"), Buffer.from(res.png));
for (const r of res.rows) console.log(r.view, "IoU", r.iou, "colour", r.colour, r.art ?? "");
await browser.close();
