// Fur renderer shared by the README visuals. Plain canvas 2D, no dependencies.

const FUR = [[255, 150, 205], [255, 92, 180], [214, 74, 226], [140, 62, 245], [96, 44, 214]]; // pink to violet

// Deterministic randomness so every render is identical.
let seed = 7;
const rnd = () => { seed = (seed + 0x6D2B79F5) | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed);
  t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296; };
const hash = (x, y) => { let h = Math.imul(x, 374761393) + Math.imul(y, 668265263); h = Math.imul(h ^ h >>> 13, 1274126177); return ((h ^ h >>> 16) >>> 0) / 4294967296; };
const noise = (x, y) => { const i = Math.floor(x), j = Math.floor(y), f = x - i, g = y - j, u = f * f * (3 - 2 * f), v = g * g * (3 - 2 * g);
  return (hash(i, j) * (1 - u) + hash(i + 1, j) * u) * (1 - v) + (hash(i, j + 1) * (1 - u) + hash(i + 1, j + 1) * u) * v; };
const mix = (a, b, t) => a + (b - a) * t, clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const ramp = (stops, t) => { t = clamp(t) * (stops.length - 1); const i = Math.min(stops.length - 2, Math.floor(t)), f = t - i;
  return stops[i].map((c, k) => mix(c, stops[i + 1][k], f)); };

function edt(inside, w, h) { // Euclidean distance to the letter edge, for every inside pixel
  const INF = 1e12, f = new Float64Array(w * h), n = Math.max(w, h);
  for (let i = 0; i < f.length; i++) f[i] = inside[i] ? INF : 0;
  const d = new Float64Array(n), v = new Int32Array(n), z = new Float64Array(n + 1), s = new Float64Array(n);
  const pass = (start, step, len) => {
    for (let q = 0; q < len; q++) s[q] = f[start + q * step];
    let k = 0; v[0] = 0; z[0] = -INF; z[1] = INF;
    for (let q = 1; q < len; q++) { let x;
      do { const p = v[k]; x = (s[q] + q * q - s[p] - p * p) / (2 * q - 2 * p); } while (x <= z[k] && --k > -1);
      v[++k] = q; z[k] = x; z[k + 1] = INF; }
    k = 0; for (let q = 0; q < len; q++) { while (z[k + 1] < q) k++; const p = v[k]; d[q] = (q - p) ** 2 + s[p]; }
    for (let q = 0; q < len; q++) f[start + q * step] = d[q];
  };
  for (let x = 0; x < w; x++) pass(x, w, h);
  for (let y = 0; y < h; y++) pass(y * w, 1, w);
  return f.map(Math.sqrt);
}

// Covers a shape in fur. `shape` draws the solid silhouette in CSS pixels; `hit` is where a needle enters.
// Returns the silhouette's bounds in CSS pixels.
function growFur(cv, { light, shape, strands: N, hit: TIP = null, reach: spread = 0 }) {
  const W = cv.width, H = cv.height, S = 2, c = cv.getContext("2d");
  const m = new OffscreenCanvas(W, H), mc = m.getContext("2d", { willReadFrequently: true });
  mc.scale(S, S); mc.fillStyle = "#000"; shape(mc); mc.setTransform(1, 0, 0, 1, 0, 0);
  const px = mc.getImageData(0, 0, W, H).data, inside = new Uint8Array(W * H);
  let x0 = W, x1 = 0, y0 = H, y1 = 0;
  for (let i = 0; i < inside.length; i++) if (px[i * 4 + 3] > 127) { inside[i] = 1; const x = i % W, y = (i / W) | 0;
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); }
  const dist = edt(inside, W, H); let R = 0; for (const v of dist) if (v > R) R = v;
  const D = (x, y) => dist[clamp(y | 0, 0, H - 1) * W + clamp(x | 0, 0, W - 1)];

  const cyan = [[210, 255, 255], [92, 236, 255], [44, 168, 255]];
  const strands = [], reach = spread * S;
  for (let k = 0; k < N; k++) {
    const x = mix(x0, x1, rnd()), y = mix(y0, y1, rnd()), d = D(x, y); if (d < 1.5) continue;
    const e = 5, gx = D(x + e, y) - D(x - e, y), gy = D(x, y + e) - D(x, y - e), gl = Math.hypot(gx, gy) || 1;
    const round = clamp(d / (R * .92)), z = Math.sqrt(1 - (1 - round) ** 2), tilt = Math.sqrt(1 - z * z);
    let nx = -gx / gl * tilt, ny = -gy / gl * tilt; // surface normal of an inflated letter
    const a = noise(x / 38, y / 38) * 9.4 + noise(x / 15 + 90, y / 15) * 3; // tufts
    let dx = nx * 1.15 + Math.cos(a) * .42 + .06, dy = ny * 1.15 + Math.sin(a) * .42 + .16;
    const tx = TIP ? x - TIP.x * S : 0, ty = TIP ? y - TIP.y * S : 0, td = Math.hypot(tx, ty), hit = TIP ? clamp(1 - td / reach) ** 1.25 : 0;
    dx += tx / (td + 1) * hit * 1.2; dy += ty / (td + 1) * hit * 1.2; // the needle parts the fur
    const len = (9 + 10.5 * rnd() ** .8) * S * (.62 + .5 * noise(x / 30 + 7, y / 30));
    const lit = clamp(.5 + (-nx * .42 - ny * .72) * .62 + (z - .5) * .34);
    strands.push({ x, y, dx, dy, len, lit, hit, z, key: z + rnd() * .34, j: rnd(), w: (1.15 + rnd() * 1.35) * S });
  }
  // An undercoat closes the gaps between strands at the parting line.
  const coat = c.createLinearGradient(x0, y0, x1, y1);
  coat.addColorStop(0, "#ee6fb4"); coat.addColorStop(.5, "#c04fc8"); coat.addColorStop(1, "#6a39cc");
  mc.globalCompositeOperation = "source-in"; mc.fillStyle = coat; mc.fillRect(0, 0, W, H); c.drawImage(m, 0, 0);
  strands.sort((p, q) => p.key - q.key);
  for (const s of strands) {
    const across = (s.x - x0) / (x1 - x0), down = (s.y - y0) / (y1 - y0);
    let col = ramp(FUR, across * .52 + down * .44 + (s.j - .5) * .16);
    if (s.hit > .02) { const q = ramp(cyan, 1 - s.hit); const t = clamp(s.hit * 1.9 + (s.j - .5) * .5); col = col.map((v, i) => mix(v, q[i], t)); }
    const depth = clamp((s.key - .1) / 1.1), shade = mix(light ? .4 : .24, light ? 1.12 : 1.08, depth * .52 + s.lit * .48) + (s.j - .5) * .16;
    const tip = clamp((shade - .74) * 1.5) * .55;
    const [r, g, b] = col.map(v => clamp(mix(v * shade, 255, tip), 0, 255) | 0);
    const L = Math.hypot(s.dx, s.dy) || 1, ex = s.x + s.dx * s.len, ey = s.y + s.dy * s.len + s.len * .10;
    const px_ = -s.dy / L * s.w, py_ = s.dx / L * s.w, bend = (s.j - .5) * s.len * .5;
    const cx = (s.x + ex) / 2 - s.dy / L * bend, cy = (s.y + ey) / 2 + s.dx / L * bend;
    c.fillStyle = `rgb(${r} ${g} ${b})`; c.beginPath(); c.moveTo(s.x + px_, s.y + py_);
    c.quadraticCurveTo(cx + px_ * .7, cy + py_ * .7, ex, ey); c.quadraticCurveTo(cx - px_ * .7, cy - py_ * .7, s.x - px_, s.y - py_); c.fill();
  }
  // Light from the payload, confined to where it enters.
  if (TIP) {
    const g = c.createRadialGradient(TIP.x * S, TIP.y * S, 0, TIP.x * S, TIP.y * S, 74 * S);
    g.addColorStop(0, "rgba(230,255,255,.95)"); g.addColorStop(.14, "rgba(150,246,255,.6)"); g.addColorStop(.5, "rgba(70,205,255,.18)"); g.addColorStop(1, "rgba(60,180,255,0)");
    c.globalCompositeOperation = "source-atop"; c.fillStyle = g; c.fillRect(0, 0, W, H);
  }
  // Contact shadow, so the word has weight on the ground.
  c.globalCompositeOperation = "destination-over"; c.filter = "blur(30px)"; c.globalAlpha = light ? .32 : .8;
  mc.fillStyle = light ? "#b0508f" : "#000"; mc.fillRect(0, 0, W, H); c.drawImage(m, 0, 34);
  Object.assign(cv, { furLeft: x0 / S, furTop: y0 / S, furWidth: (x1 - x0) / S, furHeight: (y1 - y0) / S });
  return { left: x0 / S, right: x1 / S, top: y0 / S, bottom: y1 / S };
}

// Strands that fold over the edge of something resting in the fur, so it looks held.
function gripEdge(cv, { x, y, w, h, light }) {
  const c = cv.getContext("2d"), S = 2, R = 10, band = 24, strands = [];
  for (let k = 0; k < 26000; k++) {
    const px = x - band + rnd() * (w + 2 * band), py = y - band + rnd() * (h + 2 * band);
    // Distance outside the rounded card, and the direction back towards it.
    const qx = Math.abs(px - x - w / 2) - w / 2 + R, qy = Math.abs(py - y - h / 2) - h / 2 + R;
    if (qx < 0 && qy < 0) continue;
    const ox = Math.max(qx, 0), oy = Math.max(qy, 0), ol = Math.hypot(ox, oy), out = ol - R;
    if (out < 0 || out > band) continue;
    strands.push({ px, py, out, nx: -Math.sign(px - x - w / 2) * ox / ol, ny: -Math.sign(py - y - h / 2) * oy / ol });
  }
  strands.sort((p, q) => p.out - q.out);
  for (const s of strands) {
    // Close to the card strands lean over it; further out they turn back into the surrounding coat.
    const far = s.out / band, a = noise(s.px / 13, s.py / 13) * 9.4, j = rnd();
    let dx = mix(s.nx * 1.2, -s.nx * .7, far) + Math.cos(a) * .55, dy = mix(s.ny * 1.2, -s.ny * .7, far) + Math.sin(a) * .55;
    const l = Math.hypot(dx, dy) || 1, len = 11 + rnd() * 9; dx /= l; dy /= l;
    const down = (s.py - cv.furTop) / cv.furHeight, across = (s.px - cv.furLeft) / cv.furWidth;
    const shade = (light ? .92 : .84) - (down - .5) * .5 + (j - .5) * .24, tip = clamp((shade - .8) * 1.2) * .5;
    const [r, g, b] = ramp(FUR, across * .52 + down * .44 + (j - .5) * .16).map(v => clamp(mix(v * shade, 255, tip), 0, 255) | 0);
    const ex = s.px + dx * len, ey = s.py + dy * len, mx = s.px + dx * len * .35, my = s.py + dy * len * .35, wd = 1.1 + rnd() * .9;
    c.fillStyle = `rgb(${r} ${g} ${b})`; c.beginPath(); c.moveTo(s.px * S, s.py * S);
    c.quadraticCurveTo((mx - dy * wd) * S, (my + dx * wd) * S, ex * S, ey * S);
    c.quadraticCurveTo((mx + dy * wd) * S, (my - dx * wd) * S, s.px * S, s.py * S); c.fill();
  }
}
