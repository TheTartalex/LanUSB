// LanUSB: colori di stampa. Anteprima «su carta» dal profilo della stampante e
// controllo dei colori con uno scanner: foglio con 96 tasselli, lettura, voto,
// confronto con un campione. La correzione si cerca un foglio alla volta, finché
// il voto smette di salire; poi la applica il server (src/color_fix.rs).
'use strict';

// ---- carta: la tabella 17×17×17 del profilo (print-paper)
const PSIDE = 17;
/** Cambia i punti di un ImageData secondo la tabella: come usciranno su carta. */
function applyTable(im, t) {
  const p = im.data, n = PSIDE - 1, R = PSIDE * PSIDE * 3, G = PSIDE * 3;
  for (let i = 0; i < p.length; i += 4) {
    const r = p[i] / 255 * n, g = p[i + 1] / 255 * n, b = p[i + 2] / 255 * n, r0 = Math.min(n - 1, r | 0), g0 = Math.min(n - 1, g | 0), b0 = Math.min(n - 1, b | 0), fr = r - r0, fg = g - g0, fb = b - b0, at = r0 * R + g0 * G + b0 * 3;
    for (let k = 0; k < 3; k++) {
      const a = at + k, lo = (t[a] * (1 - fb) + t[a + 3] * fb) * (1 - fg) + (t[a + G] * (1 - fb) + t[a + G + 3] * fb) * fg, hi = (t[a + R] * (1 - fb) + t[a + R + 3] * fb) * (1 - fg) + (t[a + R + G] * (1 - fb) + t[a + R + G + 3] * fb) * fg;
      p[i + k] = lo * (1 - fr) + hi * fr + .5;
    }
  }
  return im;
}
/** Una correzione (tabella 17×17×17 in base64) su un canvas, a strisce. */
const lutOf = (t) => Uint8Array.from(atob(t), (c) => c.charCodeAt(0));
function applyFix(c, fix) {
  const g = c.getContext('2d'), t = lutOf(fix);
  for (let y = 0; y < c.height; y += 512) g.putImageData(applyTable(g.getImageData(0, y, c.width, Math.min(512, c.height - y)), t), 0, y);
}

/** Un TIFF con più pagine da stampare in un lavoro solo. `images`: canvas;
 * `pages`: quale immagine su ogni pagina (la stessa si scrive una volta). */
function tiffOf(images, pages, dpi) {
  const parts = [], head = new DataView(new ArrayBuffer(8)); head.setUint16(0, 0x4949); head.setUint16(2, 42, true); parts.push(head.buffer);
  let at = 8; const info = images.map((c) => {
    const w = c.width, h = c.height, src = c.getContext('2d').getImageData(0, 0, w, h).data, rgb = new Uint8Array(w * h * 3 + (w * h * 3) % 2);
    for (let i = 0, j = 0; i < src.length; i += 4) { rgb[j++] = src[i]; rgb[j++] = src[i + 1]; rgb[j++] = src[i + 2]; }
    parts.push(rgb); const o = { w, h, at, len: w * h * 3 }; at += rgb.length; return o;
  });
  const N = 13, size = 2 + N * 12 + 4 + 6 + 16; head.setUint32(4, at, true);
  pages.forEach((n, i) => {
    const m = info[n], d = new DataView(new ArrayBuffer(size)), more = at + 2 + N * 12 + 4; let p = 2; d.setUint16(0, N, true);
    const tag = (id, type, count, v) => { d.setUint16(p, id, true); d.setUint16(p + 2, type, true); d.setUint32(p + 4, count, true); if (type === 3 && count === 1) d.setUint16(p + 8, v, true); else d.setUint32(p + 8, v, true); p += 12; };
    tag(256, 4, 1, m.w); tag(257, 4, 1, m.h); tag(258, 3, 3, more); tag(259, 3, 1, 1); tag(262, 3, 1, 2); tag(273, 4, 1, m.at); tag(277, 3, 1, 3); tag(278, 4, 1, m.h); tag(279, 4, 1, m.len); tag(282, 5, 1, more + 6); tag(283, 5, 1, more + 14); tag(296, 3, 1, 2); tag(297, 3, 2, i | (pages.length << 16));
    d.setUint32(p, i + 1 < pages.length ? at + size : 0, true); p += 4;
    for (let k = 0; k < 3; k++) { d.setUint16(p, 8, true); p += 2; } for (let k = 0; k < 2; k++) { d.setUint32(p, Math.round(dpi * 100), true); d.setUint32(p + 4, 100, true); p += 8; }
    parts.push(d.buffer); at += size;
  });
  return new Blob(parts, { type: 'image/tiff' });
}

// ---- foglio dei colori
// 1200 × 1800 punti (10 × 15 a 300 dpi): quattro quadrati neri agli angoli, uno
// più piccolo accanto al primo per il verso, il numero del foglio in quattro
// quadratini (0 = senza correzione) e 8 × 12 tasselli.
const CHART = { w: 1200, h: 1800, a: [90, 90], b: [1110, 1710], mark: 60, dot: [190, 90], bits: [760, 820, 880, 940], x: 150, y: 190, cw: 112.5, ch: 118, cols: 8, rows: 12 };
const CHART_PATCHES = (() => {
  const l = []; const mix = (c, t) => c.map((v) => Math.round(255 + (v - 255) * t));
  for (let i = 0; i < 24; i++) l.push([1, 1, 1].map(() => Math.round(i * 255 / 23)));
  const pure = [[0, 255, 255], [255, 0, 255], [255, 255, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]];
  for (const c of pure) for (const t of [1, .8, .6, .4, .25, .12]) l.push(mix(c, t));
  for (const h of ['fbe3d3', 'f1c7a9', 'dba27c', 'b97a55', '8a5434', '4f2f1f', '7fa7d1', '4f7a3a', '2f6fb5', 'c8a04a', '8c3b3b', '6b6f3a']) l.push([0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)));
  for (const c of pure) for (const t of [.62, .34]) l.push(c.map((v) => Math.round(v * t)));
  for (const c of [[180, 140, 200], [140, 180, 200], [200, 180, 140], [150, 200, 160], [200, 140, 150], [150, 150, 200], [110, 80, 120], [80, 110, 120], [120, 110, 80], [80, 120, 90], [120, 80, 90], [85, 85, 120]]) l.push(c);
  return l;
})();
// Dove sta il tassello `i`: mescolati, così una striscia sporca non tocca tutti i grigi.
const chartCell = (i) => { const k = i * 37 % 96, c = k % CHART.cols, r = Math.floor(k / CHART.cols); return [CHART.x + (c + .5) * CHART.cw, CHART.y + (r + .5) * CHART.ch]; };
function chartCanvas(text = '', n = 0) {
  const C = CHART, c = canvasOf(C.w, C.h), g = c.getContext('2d'), sq = (x, y, s) => g.fillRect(x - s / 2, y - s / 2, s, s);
  g.fillStyle = '#fff'; g.fillRect(0, 0, C.w, C.h);
  CHART_PATCHES.forEach((v, i) => { const [x, y] = chartCell(i); g.fillStyle = `rgb(${v})`; g.fillRect(Math.round(x - C.cw / 2), Math.round(y - C.ch / 2), Math.ceil(C.cw), Math.ceil(C.ch)); });
  g.fillStyle = '#000'; for (const x of [C.a[0], C.b[0]]) for (const y of [C.a[1], C.b[1]]) sq(x, y, C.mark); sq(...C.dot, 30); C.bits.forEach((x, i) => { if (n >> i & 1) sq(x, C.dot[1], 26); });
  g.fillStyle = '#555'; g.textAlign = 'center'; g.textBaseline = 'middle'; g.font = '26px system-ui, sans-serif'; g.fillText(text, C.w / 2, 1680, 860); g.fillText('LanUSB', C.w / 2, 90);
  return c;
}
/** Quadrilatero → foglio: dai quattro angoli trova dove cade un punto. */
function chartMap(q) {
  const [[x0, y0], [x1, y1], [x2, y2], [x3, y3]] = q, dx1 = x1 - x2, dx2 = x3 - x2, sx = x0 - x1 + x2 - x3, dy1 = y1 - y2, dy2 = y3 - y2, sy = y0 - y1 + y2 - y3, den = dx1 * dy2 - dx2 * dy1, g = (sx * dy2 - dx2 * sy) / den, h = (dx1 * sy - sx * dy1) / den;
  const a = x1 - x0 + g * x1, b = x3 - x0 + h * x3, d = y1 - y0 + g * y1, e = y3 - y0 + h * y3, C = CHART;
  return ([px, py]) => { const u = (px - C.a[0]) / (C.b[0] - C.a[0]), v = (py - C.a[1]) / (C.b[1] - C.a[1]), w = g * u + h * v + 1; return [(a * u + b * v + x0) / w, (d * u + e * v + y0) / w]; };
}
/** Legge i tasselli da una scansione (ImageData). `null` se il foglio non si trova. */
function chartRead(im) {
  const { width: W, height: H, data: p } = im, f = Math.max(1, Math.max(W, H) / 900), w = Math.floor(W / f), h = Math.floor(H / f), dark = new Uint8Array(w * h);
  const lum = (x, y) => { const i = (Math.min(H - 1, y | 0) * W + Math.min(W - 1, x | 0)) * 4; return .3 * p[i] + .59 * p[i + 1] + .11 * p[i + 2]; };
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) dark[y * w + x] = lum((x + .5) * f, (y + .5) * f) < 95 ? 1 : 0;
  const marks = [], stack = [];
  for (let i = 0; i < dark.length; i++) {
    if (dark[i] !== 1) continue;
    let n = 0, x0 = w, x1 = 0, y0 = h, y1 = 0, sx = 0, sy = 0; stack.push(i); dark[i] = 2;
    while (stack.length) { const k = stack.pop(), x = k % w, y = (k - x) / w; n++; sx += x; sy += y; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; for (const q of [x > 0 ? k - 1 : -1, x < w - 1 ? k + 1 : -1, k - w, k + w]) if (q >= 0 && q < dark.length && dark[q] === 1) { dark[q] = 2; stack.push(q); } }
    const bw = x1 - x0 + 1, bh = y1 - y0 + 1; if (n < 30 || bw / bh > 1.5 || bh / bw > 1.5 || n < bw * bh * .55) continue;
    marks.push({ x: (sx / n + .5) * f, y: (sy / n + .5) * f, s: Math.sqrt(n) * f });
  }
  const C = CHART, across = C.b[0] - C.a[0], ratio0 = (C.b[1] - C.a[1]) / across, side = C.mark / across; let best = null;
  const near = (x, y, s, not) => marks.find((m) => !not.includes(m) && Math.hypot(m.x - x, m.y - y) < s && Math.abs(m.s / s - 1) < .35);
  for (const a of marks) for (const b of marks) {
    const dx = b.x - a.x, dy = b.y - a.y, d = Math.hypot(dx, dy); if (a === b || Math.abs(a.s / d / side - 1) > .3 || Math.abs(b.s / a.s - 1) > .3) continue;
    const c = near(b.x - dy * ratio0, b.y + dx * ratio0, a.s, [a, b]); if (!c) continue; const e = near(a.x - dy * ratio0, a.y + dx * ratio0, a.s, [a, b, c]); if (!e) continue;
    const at = chartMap([[a.x, a.y], [b.x, b.y], [c.x, c.y], [e.x, e.y]]), look = (q) => lum(...at(q)), turn = look(C.dot) + 60 < look([C.w - C.dot[0], C.h - C.dot[1]]);
    if (turn && (!best || d > best.d)) best = { d, at, q: [a, b, c, e] };
  }
  if (!best) return null;
  const pick = (cx, cy, rx, ry) => { const v = [[], [], []]; for (let j = -6; j <= 6; j++) for (let i = -6; i <= 6; i++) { const [x, y] = best.at([cx + i * rx / 6, cy + j * ry / 6]); if (x < 0 || y < 0 || x >= W || y >= H) return null; const k = ((y | 0) * W + (x | 0)) * 4; for (let c = 0; c < 3; c++) v[c].push(p[k + c]); } return v.map((l) => { l.sort((a, b) => a - b); const m = l.slice(l.length / 4 | 0, l.length * 3 / 4 | 0); return m.reduce((a, b) => a + b, 0) / m.length; }); };
  const white = pick(320, 90, 30, 25), out = CHART_PATCHES.map((_, i) => pick(...chartCell(i), C.cw * .28, C.ch * .28));
  const bits = C.bits.map((x) => pick(x, C.dot[1], 7, 7)); if (!white || !bits.every(Boolean) || !out.every(Boolean)) return null;
  // I centri dei quattro quadrati, al decimo di punto: da qui le misure.
  const fine = (m) => {
    const r = m.s * .9, l = []; for (let y = Math.max(0, Math.floor(m.y - r)); y <= Math.min(H - 1, m.y + r); y++) for (let x = Math.max(0, Math.floor(m.x - r)); x <= Math.min(W - 1, m.x + r); x++) l.push([x, y, lum(x, y)]);
    const v = l.map((t) => t[2]).sort((a, b) => a - b), lo = v[v.length * .1 | 0], hi = v[v.length * .85 | 0]; let n = 0, sx = 0, sy = 0;
    for (const [x, y, t] of l) { const k = Math.max(0, Math.min(1, (hi - t) / Math.max(1, hi - lo))); if (k > .15) { n += k; sx += k * x; sy += k * y; } }
    return n ? [sx / n, sy / n] : [m.x, m.y];
  };
  const [a, b, c, e] = best.q.map(fine), far = (p, q) => Math.hypot(p[0] - q[0], p[1] - q[1]), top = far(a, b), low = far(e, c), left = far(a, e), right = far(b, c), skew = Math.max(Math.abs(top / low - 1), Math.abs(left / right - 1), Math.abs(far(a, c) / far(b, e) - 1));
  // Che cosa vede lo scanner attorno al foglio: il coperchio, o il foglio che lo copre.
  const inv = (x, y) => { const ux = (b[0] - a[0]) / top, uy = (b[1] - a[1]) / top, dx = x - a[0], dy = y - a[1]; return [(dx * ux + dy * uy) / top, (dy * ux - dx * uy) / left]; };
  let all = 0, yellow = 0, darkBg = 0; for (let y = 8; y < H; y += Math.max(8, H / 60 | 0)) for (let x = 8; x < W; x += Math.max(8, W / 60 | 0)) { const [u, v] = inv(x, y); if (u > -.14 && u < 1.14 && v > -.1 && v < 1.1) continue; const k = (y * W + x) * 4, l = labOf([p[k], p[k + 1], p[k + 2]], white); all++; if (l[0] < 80) darkBg++; else if (l[2] > 4) yellow++; }
  return { white, px: out, n: bits.reduce((n, b, i) => n | (meanOf(b) < meanOf(white) * .55) << i, 0), wide: (top + low) / 2 / (C.b[0] - C.a[0]), tall: (left + right) / 2 / (C.b[1] - C.a[1]), skew, lid: all < 40 ? '' : yellow > all * .2 ? 'yellow' : darkBg > all * .4 ? 'dark' : '' };
}
/** Risoluzione scritta in un PNG o JPEG, in dpi (0 = non c'è). */
function dpiOf(u8) {
  const d = new DataView(u8.buffer, u8.byteOffset, u8.byteLength), t = (i, s) => [...s].every((c, k) => u8[i + k] === c.charCodeAt(0));
  if (u8.length > 40 && t(1, 'PNG')) { for (let i = 8; i + 17 < u8.length && !t(i + 4, 'IDAT'); i += d.getUint32(i) + 12) if (t(i + 4, 'pHYs')) return u8[i + 16] === 1 ? d.getUint32(i + 8) * .0254 : 0; return 0; }
  if (u8.length > 40 && u8[0] === 0xFF && u8[1] === 0xD8) for (let i = 2; i + 18 < u8.length && u8[i] === 0xFF && u8[i + 1] !== 0xDA; i += d.getUint16(i + 2) + 2) if (u8[i + 1] === 0xE0 && t(i + 4, 'JFIF')) return u8[i + 11] === 1 ? d.getUint16(i + 12) : u8[i + 11] === 2 ? d.getUint16(i + 12) * 2.54 : 0;
  return 0;
}
/** Misure del foglio letto. `dpi`: della scansione; `sheet`: com'è stato
 * stampato ({k: millimetri per punto, fix: [largo, alto]}). `x` e `y`: di quanto
 * la stampante ingrandisce i due lati (1 = giusto); `out`: quello che è uscito. */
function chartSize(read, dpi, sheet) {
  if (!read.wide || read.skew > .012) return null;
  const f = sheet ? sheet.fix || [1, 1] : [1, 1], ratio = read.tall / read.wide; if (!sheet || !dpi) return { stretch: ratio, x: 0, y: 0 };
  const out = [read.wide, read.tall].map((v) => v * 25.4 / dpi / sheet.k);
  return { stretch: ratio, out, x: out[0] / f[0], y: out[1] / f[1], want: [CHART.w, CHART.h].map((v) => v * sheet.k) };
}
const sizeKey = (w, h) => `${Math.round(Math.min(w, h))}x${Math.round(Math.max(w, h))}`;
/** Quanto allargare il disegno [largo, alto] su un foglio di `w`×`h` mm perché
 * esca giusto. Le misure precise (`exact`) si riportano a quelle vere; una foto a
 * tutta pagina resta senza bordi: si toglie solo lo stiramento. */
function sizeFix(w, h, paper, exact) {
  const m = paper && paper.sizes && paper.sizes[sizeKey(w, h)]; if (!m || !m.on || !(m.x > .9 && m.x < 1.12 && m.y > .9 && m.y < 1.12)) return [1, 1];
  const k = exact ? 1 : Math.max(m.x, m.y), f = [k / m.x, k / m.y]; return w <= h ? f : [f[1], f[0]];
}
/** Che cosa dire delle misure. */
function sizeWords(z) {
  const out = [], pc = (v) => num(Math.abs(v - 1) * 100, 1), st = z.stretch; if (z.x) {
    const [a, b] = z.out, cm2 = `${num(a * 10, 1)} × ${num(b * 10, 1)}`;
    if (Math.max(Math.abs(a - 1), Math.abs(b - 1)) > .1) return [['warn', L('Le misure non tornano: il foglio è stato stampato su un altro formato, o il driver lo adatta alla pagina.', 'The sizes do not match: the sheet was printed on another size, or the driver fits it to the page.')]];
    out.push([Math.max(Math.abs(a - 1), Math.abs(b - 1)) < .007 ? 'ok' : 'warn', L(`Un quadrato di 10 × 10 mm esce ${cm2} mm.`, `A 10 × 10 mm square comes out ${cm2} mm.`)]);
    const g = (a + b) / 2; if (Math.abs(g - 1) >= .007) out.push(['warn', g > 1 ? L(`Tutto esce più grande (+${pc(g)}%): succede con la stampa senza bordi.`, `Everything comes out larger (+${pc(g)}%): it happens with borderless printing.`) : L(`Tutto esce più piccolo (−${pc(g)}%).`, `Everything comes out smaller (−${pc(g)}%).`)]);
  }
  if (Math.abs(st - 1) < .005) out.push(['ok', L('L’immagine non è stirata.', 'The image is not stretched.')]);
  else out.push(['warn', st > 1 ? L(`L’immagine è stirata in altezza (+${pc(st)}%).`, `The image is stretched vertically (+${pc(st)}%).`) : L(`L’immagine è stirata in larghezza (+${pc(1 / st)}%).`, `The image is stretched horizontally (+${pc(1 / st)}%).`)]);
  return out;
}

// ---- conti: sRGB → Lab, con il bianco della carta come bianco
const linOf = (v) => { v /= 255; return v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; };
const encOf = (v) => 255 * (v <= .0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - .055);
function labOf(c, white = [255, 255, 255]) {
  const [r, g, b] = c.map((v, i) => linOf(v) / Math.max(.05, linOf(white[i]))), F = (t) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
  const x = F(.4360747 * r / .96422 + .3850649 * g / .96422 + .1430804 * b / .96422), y = F(.2225045 * r + .7168786 * g + .0606169 * b), z = F(.0139322 * r / .82521 + .0971045 * g / .82521 + .7141733 * b / .82521);
  return [116 * y - 16, 500 * (x - y), 200 * (y - z)];
}
/** Lab → sRGB, dentro i limiti dello schermo. */
function rgbOf([L, a, b]) {
  const y = (L + 16) / 116, f = (t) => (t ** 3 > 216 / 24389 ? t ** 3 : (116 * t - 16) * 27 / 24389), X = f(y + a / 500) * .96422, Y = f(y), Z = f(y - b / 200) * .82521;
  return [3.1338561 * X - 1.6168667 * Y - .4906146 * Z, -.9787684 * X + 1.9161415 * Y + .033454 * Z, .0719453 * X - .2289914 * Y + 1.4052427 * Z].map((v) => encOf(Math.max(0, Math.min(1, v))));
}
const dE = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const meanOf = (l) => l.reduce((a, b) => a + b, 0) / Math.max(1, l.length);
const GRAYS = 24;
/** Atteso: quello che dice il profilo; se no il colore chiesto con il nero di questa carta. */
const chartWant = (black, table) => CHART_PATCHES.map((c) => { if (table) return labOf(applyTable({ data: Float64Array.of(...c, 255) }, table).data.slice(0, 3)); const v = labOf(c); return [black + v[0] * (100 - black) / 100, v[1], v[2]]; });
/** Voto di un foglio letto. `ref`: un'altra lettura da imitare; `table`: il profilo della carta. */
function chartRate(read, { ref = null, table = null } = {}) {
  const lab = read.px.map((c) => labOf(c, read.white)), out = { black: lab[0][0], ref: !!ref };
  // Grigi: dominante nei toni medi, scuri e chiari.
  const cast = (from, to) => [1, 2].map((k) => meanOf(lab.slice(from, to).map((v) => v[k])));
  out.cast = cast(6, 19); out.castDark = cast(1, 7); out.castLight = cast(18, 23);
  const L0 = lab.slice(0, GRAYS).map((v) => v[0]); out.flat = 0; for (let i = 1; i < GRAYS; i++) if (L0[i] - L0[i - 1] < .8) out.flat++;
  if (ref) {
    const r = ref.px.map((c) => labOf(c, ref.white)), d = lab.map((v, i) => dE(v, r[i])); out.diff = meanOf(d); out.worst = [...d].sort((a, b) => b - a).slice(0, 5).reduce((a, b) => a + b, 0) / 5;
    out.score = Math.round(Math.max(0, Math.min(100, 104 - out.diff * 7)));
    return out;
  }
  const want = chartWant(out.black, table);
  // Lo scanner ha la sua curva di luce: si toglie quella, retta, e si guarda il resto.
  const wl = want.slice(0, GRAYS).map((v) => v[0]), mw = meanOf(wl), ml = meanOf(L0), k = wl.reduce((a, v, i) => a + (v - mw) * (L0[i] - ml), 0) / Math.max(1, L0.reduce((a, v) => a + (v - ml) ** 2, 0));
  const d = lab.map((v, i) => dE([mw + (v[0] - ml) * k, v[1], v[2]], want[i])); out.diff = meanOf(d.slice(GRAYS));
  out.score = Math.round(Math.max(0, Math.min(100, 100 - Math.max(0, Math.hypot(...out.cast) - 1) * 4 - Math.max(0, out.diff - 7) * 2.2 - out.flat * 4 - Math.max(0, out.black - 22) * 1.2)));
  return out;
}
/** La correzione che avvicina questa stampante al campione `ref` o, senza, ai
 * colori attesi. `base`: la correzione con cui è stampato il foglio letto, da
 * affinare. Torna la tabella in base64. */
function chartFix(read, { ref = null, table = null, base = null } = {}) {
  let have = read.px.map((c) => labOf(c, read.white)); const want = ref ? ref.px.map((c) => labOf(c, ref.white)) : chartWant(have[0][0], table);
  if (!ref) {
    // Quanto è chiaro ogni grigio dipende anche dallo scanner: senza un campione
    // la luce si prende per buona e si correggono solo dominanti e colori.
    const from = [], to = want.slice(0, GRAYS).map((v) => v[0]); have.slice(0, GRAYS).forEach((v, i) => from.push(i ? Math.max(v[0], from[i - 1] + .01) : v[0]));
    const tone = (L) => { let k = 1; while (k < GRAYS - 1 && from[k] < L) k++; return Math.max(0, Math.min(100, to[k - 1] + (to[k] - to[k - 1]) * (L - from[k - 1]) / (from[k] - from[k - 1]))); };
    have = have.map((v) => [tone(v[0]), v[1], v[2]]);
  }
  // Senza campione si resta prudenti: sotto qualche livello può essere lo scanner.
  const dead = ref ? 1 : 4, power = (ref ? 1.2 : table ? 1.3 : .8) * (base ? .8 : 1), top = 60;
  const err = want.map((w, i) => { const x = rgbOf(w), y = rgbOf(have[i]), d = x.map((v, k) => v - y[k]), n = Math.hypot(...d), f = n > dead ? (1 - dead / n) * power : 0; return d.map((v) => Math.max(-top, Math.min(top, v * f))); });
  // Prima i grigi, canale per canale; poi quello che resta sui colori, sfumato fra i tasselli.
  const gray = [0, 1, 2].map((k) => { const g = err.slice(0, GRAYS).map((v) => v[k]); g[0] = g[GRAYS - 1] = 0; return g.map((v, i) => (i === 0 || i === GRAYS - 1 ? 0 : (g[i - 1] + 2 * v + g[i + 1]) / 4)); });
  const onGray = (k, v) => { const x = v / 255 * (GRAYS - 1), a = Math.min(GRAYS - 2, x | 0); return gray[k][a] + (gray[k][a + 1] - gray[k][a]) * (x - a); };
  const rest = CHART_PATCHES.map((c, i) => (i < GRAYS ? [0, 0, 0] : c.map((v, k) => err[i][k] - onGray(k, v))));
  const old = base && lutOf(base), start = (c) => (old ? applyTable({ data: Float64Array.of(...c, 255) }, old).data.slice(0, 3) : c), out = new Uint8Array(PSIDE ** 3 * 3); let at = 0;
  for (let r = 0; r < PSIDE; r++) for (let g = 0; g < PSIDE; g++) for (let b = 0; b < PSIDE; b++) {
    const c = [r, g, b].map((v) => v * 255 / (PSIDE - 1)), sum = [0, 0, 0]; let all = .05;
    CHART_PATCHES.forEach((q, i) => { const w = Math.exp(-((q[0] - c[0]) ** 2 + (q[1] - c[1]) ** 2 + (q[2] - c[2]) ** 2) / 2450); all += w; for (let k = 0; k < 3; k++) sum[k] += w * rest[i][k]; });
    // Il bianco resta carta, il nero resta nero; nelle ombre profonde si va piano.
    const end = c.every((v) => v === c[0]) && (r === 0 || r === PSIDE - 1), s = start(c), low = Math.min(1, Math.max(...c) / 96); for (let k = 0; k < 3; k++) out[at++] = end ? c[k] : Math.max(0, Math.min(255, Math.round(s[k] + onGray(k, c[k]) + sum[k] / all * low)));
  }
  let t = ''; for (let i = 0; i < out.length; i += 4096) t += String.fromCharCode(...out.subarray(i, i + 4096)); return btoa(t);
}
const FIX_MAX = 8, FIX_CHECK = 15;
/** Dopo aver letto il foglio `now`: è il migliore finora, e vale la pena un altro? */
function fixStep(tries, now) {
  const best = tries.reduce((a, b) => (a && (a.score > b.score || (a.score === b.score && a.diff <= b.diff)) ? a : b), null);
  const up = now.score - best.score, closer = best.diff - now.diff, better = up > 0 || (up === 0 && closer > 0);
  return { better, more: better && now.score < 98 && (up >= 2 || closer >= .5) && tries.length < FIX_MAX };
}
const hueName = ([a, b]) => { const h = (Math.atan2(b, a) * 180 / Math.PI + 360) % 360; return [[25, L('rosso', 'red')], [65, L('arancione', 'orange')], [115, L('giallo', 'yellow')], [200, L('verde', 'green')], [245, L('ciano', 'cyan')], [300, L('blu', 'blue')], [345, L('magenta', 'magenta')], [361, L('rosso', 'red')]].find(([m]) => h < m)[1]; };
/** Che cosa dire: [tipo, frase]. */
function chartWords(r, ribbon = false) {
  const out = [], c = Math.hypot(...r.cast), say = (k, t) => out.push([k, t]);
  if (r.ref) {
    if (r.diff < 2) say('ok', L('Uguale al campione: a occhio non si distinguono.', 'Same as the reference: the eye cannot tell them apart.'));
    else if (r.diff < 4) say('ok', L('Molto vicina al campione: la differenza si vede solo affiancandole.', 'Very close to the reference: the difference only shows side by side.'));
    else if (r.diff < 8) say('warn', L('Diversa dal campione: la differenza si vede.', 'Different from the reference: the difference shows.'));
    else say('bad', L('Molto diversa dal campione.', 'Very different from the reference.'));
  }
  if (c > 3) say(c > 6 ? 'bad' : 'warn', L(`I grigi tirano verso il ${hueName(r.cast)}.`, `Greys lean towards ${hueName(r.cast)}.`)); else say('ok', L('I grigi sono neutri.', 'Greys are neutral.'));
  const dc = Math.hypot(...r.castDark); if (dc > 5 && dc > c + 2) say('warn', L(`Le ombre tirano verso il ${hueName(r.castDark)}.`, `Shadows lean towards ${hueName(r.castDark)}.`));
  if (r.black > 26) say('warn', L('Il nero è poco profondo.', 'Black is not very deep.'));
  if (r.flat > 1) say('warn', L('Alcuni grigi vicini non si distinguono: nelle ombre o nelle luci si perde dettaglio.', 'Some neighbouring greys look the same: detail is lost in shadows or highlights.'));
  if (!r.ref && r.diff > 14) say('warn', ribbon ? L('I colori sono lontani da quelli attesi: controlla nel driver finitura e profilo colore, poi correggi da qui.', 'Colours are far from the expected ones: check the finish and colour profile in the driver, then correct from here.') : L('I colori sono lontani da quelli attesi: controlla ugelli, testina e tipo di carta scelto.', 'Colours are far from the expected ones: check nozzles, head and the chosen paper type.'));
  return out;
}

// ---- finestra
/** Una scansione del vetro intero, senza domande. `say(testo, da 0 a 100)`.
 * I driver non dicono a che punto sono: si va a tempo con l'ultima di questo scanner. */
async function scanGlass(d, say) {
  const times = jsonOf('lanusb-scan-ms', {}), guess = times[d.key] || 25000; say(L('Avvio lo scanner…', 'Starting the scanner…'), 2);
  const v = await srv(`/devices/${enc(d.key)}/scan`, { method: 'POST', json: { client: S.me.name, settings: { source: 'flatbed', dpi: 150, color: 'color', bit_depth: 8, format: 'png', split: false } } }); let moved = false, t0 = 0;
  for (;;) {
    const j = await srv(`/jobs/${v.id}`, { fresh: true });
    if (j.state === 'done') break;
    if (j.state === 'failed' || j.state === 'cancelled') throw new Error(j.error || L('scansione annullata', 'scan cancelled'));
    if (j.needs_confirm && !moved) { moved = true; await srv(`/jobs/${v.id}/confirm`, { method: 'POST' }).catch(() => {}); }
    if (j.state === 'queued') say(L('Lo scanner è occupato: in coda…', 'The scanner is busy: queued…'), 2);
    else if (j.state === 'running') {
      t0 = t0 || Date.now(); const ms = Date.now() - t0, k = ms / guess, left = Math.ceil((guess - ms) / 1000), sec = Math.round(ms / 1000);
      say(k < 1 && times[d.key] ? L(`Partita: lo scanner sta leggendo da ${sec} s, ne mancano circa ${left}.`, `Started: the scanner has been reading for ${sec} s, about ${left} to go.`) : k < 1 ? L(`Partita: lo scanner sta leggendo da ${sec} s.`, `Started: the scanner has been reading for ${sec} s.`) : L(`Quasi finito: lo scanner sta leggendo da ${sec} s.`, `Almost done: the scanner has been reading for ${sec} s.`), 5 + (k < .9 ? k * 80 : 72 + 13 * (1 - Math.exp(-(k - .9) * 3))));
    }
    await new Promise((r) => setTimeout(r, 400));
  }
  if (t0) localStorage.setItem('lanusb-scan-ms', JSON.stringify({ ...times, [d.key]: Date.now() - t0 }));
  say(L('Scansione finita: arriva il file…', 'Scan finished: receiving the file…'), 88);
  const r = await fetch(`/api/p/s/jobs/${enc(v.id)}/result/1?client=${enc(S.me.name)}`); if (!r.ok) throw new Error(L('scansione non arrivata', 'the scan did not arrive'));
  return r.blob();
}
const paperInfo = async (d, want = '') => { const r = await srv(`/devices/${enc(d.key)}/print-paper?client=${enc(S.me.name)}${want ? `&finish=${want}` : ''}`, { fresh: true }).catch(() => null) || {}; return { finish: r.finish || '', black: r.black == null ? null : r.black, name: r.paper || '', profile: r.profile || '', fix: !!r.fix, auto_fix: !!r.auto_fix, sizes: r.sizes || {}, table: r.table ? Uint8Array.from(atob(r.table), (c) => c.charCodeAt(0)) : null }; };
/** Campione e correzione salvati per questa stampante e questa carta. */
const colorsOf = (all, key, finish) => ((all || {})[key] || {})[finish || 'any'] || null;

async function colorDialog(first = null) {
  const [devs, feats, all0] = await Promise.all([srv('/devices').then((r) => r.devices || r), features(), srv('/colors', { fresh: true }).catch(() => ({}))]); S.devices = devs; let all = all0 || {};
  if (!feats.includes('print-paper')) return toast(L('Il server va aggiornato alla 0.4.21', 'The server needs version 0.4.21'), true);
  const usable = devs.filter((d) => d.online && d.mode !== 'disabled'), prn = usable.filter((d) => servicesOf(d).includes('print')), scn = usable.filter((d) => servicesOf(d).includes('scan'));
  if (!prn.length) return toast(L('Serve una stampante in AutoShare', 'Needs an AutoShare printer'), true);
  const mem = jsonOf('lanusb-colors', {}), pickP = first && prn.some((d) => d.key === first.key) ? first.key : mem.printer, opt = (l, on) => l.map((d) => `<option value="${esc(d.key)}" ${d.key === on ? 'selected' : ''}>${esc(d.name)}</option>`).join('');
  dialog(`<h3>${L('Controllo dei colori', 'Colour check')}</h3>
    <p class="meta">${L('LanUSB stampa un foglio di colori, lo legge con lo scanner e dice come sta la stampante. Tenendo un foglio come campione si vede se cambia nel tempo e si possono avvicinare due stampanti fra loro.', 'LanUSB prints a sheet of colours, reads it with the scanner and tells how the printer is doing. Keeping one sheet as the reference shows drift over time and lets you bring two printers closer to each other.')}</p>
    <div class="fields cc-pick"><label class="field">${L('Stampante', 'Printer')} <select id="cc-p">${opt(prn, pickP)}</select></label><label class="field">${L('Scanner', 'Scanner')} <select id="cc-s">${opt(scn, mem.scanner)}<option value="">${L('Ho già la scansione in un file', 'I already have the scan in a file')}</option></select></label></div>
    <p class="meta" id="cc-paper"></p>
    <ol class="cc-steps"><li><b>${L('Stampa il foglio', 'Print the sheet')}</b><span class="meta">${L('Su carta 10 × 15 o più grande, senza ritagliarlo. Lascialo asciugare un paio di minuti se è a inchiostro.', 'On 10 × 15 paper or larger, without trimming it. If it is inkjet let it dry for a couple of minutes.')}</span><button class="btn" type="button" id="cc-print"></button></li>
    <li><b>${L('Leggilo', 'Read it')}</b><span class="meta">${L('A faccia in giù sul vetro, in qualsiasi verso. Sopra mettici un foglio A4 bianco nuovo che copra tutto il vetro: il fondo del coperchio ingiallisce e falsa la lettura. Spegni le correzioni automatiche dello scanner.', 'Face down on the glass, any way round. Cover it with a fresh white A4 sheet over the whole glass: the inside of the lid yellows and spoils the reading. Turn off the scanner’s automatic corrections.')}</span><button class="btn p" type="button" id="cc-read">${L('Leggi il foglio', 'Read the sheet')}</button><input type="file" id="cc-file" accept="image/*" hidden></li></ol>
    <div class="cc-go" id="cc-go" hidden><progress id="cc-bar" max="100" value="0"></progress><b id="cc-pct"></b></div><p class="meta" id="cc-msg" role="status"></p><div id="cc-loop"></div><div id="cc-out"></div>
    <div class="dlg-actions"><span class="grow"></span><button class="btn" value="">${L('Chiudi', 'Close')}</button></div>`, { wide: true });
  const $p = $('#cc-p'), $s = $('#cc-s'), say = (t, at = null) => { if (!$('#cc-msg')) return; $('#cc-msg').textContent = t; $('#cc-go').hidden = at === null; if (at !== null) { $('#cc-bar').value = at; $('#cc-pct').textContent = `${Math.round(at)}%`; } }, alive = () => document.contains($p), dev = () => prn.find((d) => d.key === $p.value), scan = () => $s.value || 'file';
  let paper = { finish: '' }, read = null, checked = false, dpi = 0;
  const fin = () => paper.finish || 'any', entry = () => colorsOf(all, $p.value, fin()) || {};
  const save = async (change) => { const e = { ...entry(), ...change }; await srv(`/devices/${enc($p.value)}/colors?paper=${enc(fin())}`, { method: 'PUT', json: e }); (all[$p.value] = all[$p.value] || {})[fin()] = e; };
  async function look() {
    const d = dev(), p = await paperInfo(d); if (!alive() || d !== dev()) return; paper = p; const e = entry();
    $('#cc-paper').textContent = capital([paper.finish ? L(`Carta ${finishText(paper.finish).toLowerCase()}`, `${finishText(paper.finish)} paper`) : '', paper.profile ? L(`profilo ${paper.profile}`, `profile ${paper.profile}`) : L('nessun profilo colore trovato: si giudica senza', 'no colour profile found: judged without one'), e.ref ? L(`campione del ${new Date(e.ref.at).toLocaleDateString(LOC)}`, `reference of ${new Date(e.ref.at).toLocaleDateString(LOC)}`) : ''].filter(Boolean).join(' · '));
    loop();
  }
  // Prima di leggere o stampare serve sapere che carta c'è.
  let ready = look(); $p.onchange = () => { read = null; checked = false; paper = { finish: '' }; $('#cc-out').innerHTML = $('#cc-loop').innerHTML = ''; ready = look(); };
  // ---- la ricerca: un foglio alla volta
  /** Che foglio serve adesso: 0 = senza correzione. */
  const next = () => (entry().trial ? entry().trial.n : 0);
  const printSheet = async (n = next()) => {
    await ready; const d = dev(), e = entry(), lut = n === FIX_CHECK ? e.lut : n ? e.trial.lut : null; localStorage.setItem('lanusb-colors', JSON.stringify({ printer: d.key, scanner: $s.value }));
    const c = chartCanvas(`${d.name} · ${new Date().toLocaleDateString(LOC)}${n === FIX_CHECK ? L(' · verifica', ' · check') : n ? L(` · foglio ${n}`, ` · sheet ${n}`) : ''}`, n); if (lut) applyFix(c, lut);
    closeDialog(); await printStudio(d, [new File([await blobOf(c, 'image/png')], L('Foglio dei colori.png', 'Colour sheet.png'), { type: 'image/png' })], { chart: true }).then((r) => (r && r.k ? save({ sheet: { ...r, n } }) : null)); return colorDialog(d);
  };
  const setAuto = async (on) => { const u = `/devices/${enc($p.value)}/settings`, st = await srv(u, { fresh: true }); st.color_fix = on; await srv(u, { method: 'PUT', json: st }); paper.auto_fix = on; };
  /** Primo foglio letto: si calcola la prima correzione e si stampa subito. */
  async function begin(aim, from) {
    const r = chartRate(read, { ref: aim, table: paper.table });
    await save({ aim: aim ? { white: aim.white, px: aim.px } : null, from, tries: [{ n: 0, score: r.score, diff: r.diff }], trial: { n: 1, lut: chartFix(read, { ref: aim, table: paper.table }) }, lut: null, done: false, at: Date.now() });
    await printSheet(1);
  }
  /** Letto il foglio in prova: è meglio? Se sale ancora se ne prepara un altro. */
  async function step() {
    const e = entry(), r = chartRate(read, { ref: e.aim, table: paper.table }), now = { n: read.n, score: r.score, diff: r.diff }, { better, more } = fixStep(e.tries, now), tries = [...e.tries, now];
    await save({ tries, ...(better ? { lut: e.trial.lut } : {}), trial: more ? { n: read.n + 1, lut: chartFix(read, { ref: e.aim, table: paper.table, base: e.trial.lut }) } : null, done: !more && (better || !!e.lut), at: Date.now() });
  }
  function loop() {
    const box = $('#cc-loop'), e = entry(), t = e.tries || [], n = next(); if (!box) return;
    $('#cc-print').textContent = n ? L(`Stampa il foglio corretto n. ${n}`, `Print corrected sheet no. ${n}`) : L('Stampa il foglio dei colori', 'Print the colour sheet'); $('#cc-print').classList.toggle('p', !!n && !(read && read.n === n));
    if (!t.length) { box.innerHTML = ''; return; }
    const first = t[0].score, best = Math.max(...t.map((x) => x.score)), on = paper.auto_fix, last = t[t.length - 1];
    const chips = t.map((x) => `<span class="cc-try ${x.score === best ? 'best' : ''}"><b>${x.score}</b><small>${x.n ? L(`foglio ${x.n}`, `sheet ${x.n}`) : L('all’inizio', 'at first')}</small></span>`).join('<i aria-hidden="true">→</i>');
    const text = n ? (t.length > 1 ? L(`Adesso ${last.score}, prima ${t[t.length - 2].score}. Si può ancora migliorare: stampa il foglio corretto n. ${n} e rileggilo.`, `Now ${last.score}, ${t[t.length - 2].score} before. It can still get better: print corrected sheet no. ${n} and read it.`) : L('Correzione pronta: stampa il foglio corretto n. 1 e rileggilo. Si va avanti finché il voto smette di salire.', 'Correction ready: print corrected sheet no. 1 and read it. It goes on until the score stops rising.'))
      : e.done ? (best >= 98 ? L(`Valore finale raggiunto: da ${first} a ${best}.`, `Final value reached: from ${first} to ${best}.`) : L(`Valore finale raggiunto: da ${first} a ${best}. Altri fogli non lo migliorano.`, `Final value reached: from ${first} to ${best}. More sheets do not improve it.`)) : L('La correzione non migliora questa stampante: si stampa senza.', 'The correction does not improve this printer: it prints without one.');
    box.innerHTML = `<div class="cc-loop ${e.done ? 'done' : ''}"><div class="cc-tries">${chips}</div><p>${text}${e.done && on ? ` <b>${L('Applicata a tutte le stampe di LanUSB su questa carta.', 'Applied to all LanUSB prints on this paper.')}</b>` : ''}</p><div class="cc-act">
      ${e.done && !on ? `<button class="btn p" type="button" id="cc-on">${L('Applica a tutte le stampe', 'Apply to all prints')}</button>` : ''}${n && t.length > 1 && e.lut ? `<button class="btn" type="button" id="cc-stop">${L(`Mi basta così: tieni ${best}`, `Good enough: keep ${best}`)}</button>` : ''}${e.done ? `<button class="btn" type="button" id="cc-check">${L('Stampa un foglio di verifica', 'Print a check sheet')}</button>` : ''}${e.done && on ? `<button class="btn" type="button" id="cc-noauto">${L('Non applicarla più', 'Stop applying it')}</button>` : ''}<button class="btn x" type="button" id="cc-off">${L('Ricomincia da capo', 'Start over')}</button></div></div>`;
    const act = (id, f) => { const b = $(id); if (b) b.onclick = async () => { b.disabled = true; try { await f(); if (alive()) loop(); } catch (x) { say(x.message); b.disabled = false; } }; };
    act('#cc-on', async () => { await setAuto(true); toast(L('Da adesso ogni stampa di LanUSB su questa carta esce corretta.', 'From now on every LanUSB print on this paper comes out corrected.')); });
    act('#cc-noauto', () => setAuto(false));
    act('#cc-stop', () => save({ trial: null, done: true })); act('#cc-check', () => printSheet(FIX_CHECK));
    act('#cc-off', async () => { if (!(await sure(L('Ricominciare da capo? La correzione trovata per questa carta si cancella.', 'Start over? The correction found for this paper is deleted.')))) return; await save({ aim: null, tries: [], trial: null, lut: null, done: false }); if (read && !read.n && alive()) show(); });
  }
  $('#cc-print').onclick = () => printSheet().catch((x) => say(x.message));
  async function readBlob(b, scanned = false) {
    say(L('Leggo i colori e le misure…', 'Reading colours and sizes…'), 93); await new Promise((r) => setTimeout(r, 30));
    const own = dpiOf(new Uint8Array(await b.slice(0, 1 << 16).arrayBuffer())), im = await createImageBitmap(b).catch(() => { throw new Error(L('Immagine non leggibile: usa un file JPEG o PNG.', 'Image not readable: use a JPEG or PNG file.')); }), k = Math.min(1, 3400 / Math.max(im.width, im.height)), c = canvasOf(Math.round(im.width * k), Math.round(im.height * k)), g = c.getContext('2d', { willReadFrequently: true }), side = Math.min(im.width, im.height); g.drawImage(im, 0, 0, c.width, c.height); im.close();
    // La risoluzione scritta nel file, se è credibile (i 72 e 96 dpi li scrive chi non la sa).
    const real = own >= 100 && (!scanned || (side / own * 25.4 > 200 && side / own * 25.4 < 320)) ? own : scanned ? 150 : 0;
    const got = chartRead(g.getImageData(0, 0, c.width, c.height)); if (!got) throw new Error(L('Non trovo il foglio: controlla che si vedano tutti e quattro i quadrati neri agli angoli.', 'I cannot find the sheet: check that all four black squares in the corners are visible.'));
    read = got; dpi = real * k; read.shrink = k; await ready; checked = false; say(''); const t = entry().trial; if (t && read.n === t.n) await step(); loop(); show();
  }
  const guard = async (f) => { const b = $('#cc-read'); b.disabled = true; try { await f(); } catch (e) { say(e.message); } if (alive()) { b.disabled = false; $('#cc-go').hidden = true; } };
  $('#cc-read').onclick = () => { if (!$s.value) return $('#cc-file').click(); localStorage.setItem('lanusb-colors', JSON.stringify({ printer: $p.value, scanner: $s.value })); return guard(async () => { const b = await scanGlass(scn.find((d) => d.key === $s.value), say); if (alive()) await readBlob(b, true); }); };
  $('#cc-file').onchange = (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) guard(() => readBlob(f)); };
  // Campioni: di questa stampante e delle altre, letti con lo stesso scanner.
  const refs = () => Object.entries(all).flatMap(([key, m]) => Object.entries(m).filter(([, e]) => e.ref && e.ref.scanner === scan()).map(([f, e]) => ({ key, f, ref: e.ref, name: (devs.find((d) => d.key === key) || {}).name || key })));
  function sizeHtml(z, sheet, saved) {
    const box = (t) => `<div class="cc-size"><b>${L('Misure', 'Sizes')}</b>${t}</div>`;
    if (!z) return read.wide ? box(`<p class="meta">${L('Il foglio è storto o fotografato: per le misure serve una scansione.', 'The sheet is distorted or photographed: sizes need a scan.')}</p>`) : '';
    const words = `<ul class="cc-words">${sizeWords(z).map(([k, t]) => `<li class="${k}">${esc(t)}</li>`).join('')}</ul>`;
    if (!z.x) return box(words + (sheet ? `<label class="field">${L('A quanti dpi è la scansione?', 'What dpi is the scan?')} <input type="number" id="cc-dpi" min="50" max="4800" step="1"></label>` : `<p class="meta">${L('Per sapere anche se esce più grande o più piccola stampa un foglio nuovo da qui.', 'To know whether it comes out larger or smaller too, print a new sheet from here.')}</p>`));
    const row = (t, i) => `<tr><th>${t}</th><td>${num(z.want[i], 1)} mm</td><td>${num(z.want[i] * z.out[i], 1)} mm</td><td>${Math.abs(z.out[i] - 1) < .0005 ? '' : z.out[i] > 1 ? '+' : '−'}${num(Math.abs(z.out[i] - 1) * 100, 1)}%</td></tr>`, off = Math.max(Math.abs(z.x - 1), Math.abs(z.y - 1)), can = off <= .1, on = saved && saved.on, now = Math.max(Math.abs(z.out[0] - 1), Math.abs(z.out[1] - 1));
    return box(`<table><thead><tr><th></th><th>${L('Prevista', 'Expected')}</th><th>${L('Misurata', 'Measured')}</th><th>${L('Differenza', 'Difference')}</th></tr></thead><tbody>${row(L('Larghezza', 'Width'), 0)}${row(L('Altezza', 'Height'), 1)}</tbody></table>${words}
      ${on ? `<p class="meta">${L('Su questo formato le misure si correggono già in «Stampa foto», anche su questo foglio.', 'On this format sizes are already corrected in “Print photos”, on this sheet too.')}</p>` : ''}
      <div class="cc-act">${can && now >= .005 ? `<button class="btn" type="button" id="cc-size">${on ? L('Aggiorna la correzione delle misure', 'Update the size correction') : L('Correggi le misure', 'Correct the sizes')}</button>` : ''}${on ? `<button class="btn" type="button" id="cc-nosize">${L('Non correggere le misure', 'Do not correct sizes')}</button>` : ''}</div>
      <p class="meta">${L('Lo scanner stesso sbaglia di qualche millesimo: sotto lo 0,5% la misura è giusta.', 'The scanner itself is a few thousandths off: below 0.5% the size is right.')}</p>`);
  }
  function show(against = null) {
    // Il foglio di una prova si giudica con la stessa misura degli altri.
    const e = entry(), tried = read.n > 0, list = refs(), mine = list.find((x) => x.key === $p.value && x.f === fin()), use = tried ? null : against === null ? mine : list[against], aim = tried ? e.aim || null : use ? use.ref : null, r = chartRate(read, { ref: aim, table: paper.table }), words = chartWords(r, !!ribbonOf(SUPPLIES[$p.value] && SUPPLIES[$p.value].data)), plain = chartRate(read, { table: paper.table }).score;
    const like = aim && !tried && r.diff >= 2 ? aim : null, seen = (e.tries || []).some((x) => x.n === read.n), best = Math.max(0, ...(e.tries || []).map((x) => x.score));
    if (read.n === FIX_CHECK && e.done) words.unshift(r.score >= best - 4 ? ['ok', L(`La correzione tiene: era ${best}, adesso ${r.score}.`, `The correction holds: it was ${best}, now ${r.score}.`)] : ['warn', L(`Da quando è stata trovata la stampante è cambiata: era ${best}, adesso ${r.score}. Conviene ricominciare da capo.`, `The printer has changed since it was found: it was ${best}, now ${r.score}. Better start over.`)]);
    else if (e.trial && read.n !== e.trial.n && !(seen && read.n === e.trial.n - 1)) words.unshift(['warn', read.n ? L(`Questo è il foglio n. ${read.n}: adesso serve il n. ${e.trial.n}.`, `This is sheet no. ${read.n}: no. ${e.trial.n} is needed now.`) : L(`Questo è il foglio senza correzione: adesso serve il n. ${e.trial.n}.`, `This is the sheet without correction: no. ${e.trial.n} is needed now.`)]);
    else if (tried && !seen) words.unshift(['warn', L('Questo foglio è di una prova già chiusa: per cercare una nuova correzione stampane uno senza.', 'This sheet belongs to a finished search: to look for a new correction, print a sheet without correction.')]);
    if (read.lid) words.push(['warn', read.lid === 'yellow' ? L('Attorno al foglio lo scanner vede giallino: coprilo con un foglio A4 bianco che arrivi ai bordi del vetro e rileggilo.', 'The scanner sees a yellowish area around the sheet: cover it with a white A4 sheet that reaches the edges of the glass and read it again.') : L('Attorno al foglio lo scanner vede scuro: coprilo con un foglio A4 bianco che arrivi ai bordi del vetro e rileggilo.', 'The scanner sees a dark area around the sheet: cover it with a white A4 sheet that reaches the edges of the glass and read it again.')]);
    const sheet = e.sheet && e.sheet.n === read.n ? e.sheet : null, z = chartSize(read, dpi, sheet), saved = sheet && (e.sizes || {})[sheet.key];
    if (!checked) { checked = true; const log = [...(e.log || []), { at: Date.now(), score: plain, diff: Math.round(r.diff * 10) / 10 }].slice(-30); save({ log }).catch(() => {}); }
    const cls = r.score >= 85 ? 'ok' : r.score >= 65 ? 'warn' : 'bad', want = aim;
    $('#cc-out').innerHTML = `<div class="cc-res"><div class="cc-score ${cls}"><b>${r.score}</b><span>${L('su 100', 'out of 100')}</span></div><div><ul class="cc-words">${words.map(([k, t]) => `<li class="${k}">${esc(t)}</li>`).join('')}</ul></div>
        <canvas id="cc-map" width="352" height="264" aria-label="${L('Colori letti dal foglio', 'Colours read from the sheet')}"></canvas></div>
      ${sizeHtml(z, sheet, saved)}
      ${list.length && !tried ? `<label class="field">${L('Confronta con', 'Compare with')} <select id="cc-ref"><option value="-1">${L('Nessun campione', 'No reference')}</option>${list.map((x, i) => `<option value="${i}" ${x === use ? 'selected' : ''}>${esc(x.name)} · ${x.f === 'any' ? L('carta', 'paper') : esc(finishText(x.f).toLowerCase())} · ${new Date(x.ref.at).toLocaleDateString(LOC)}</option>`).join('')}</select></label>` : ''}
      <div class="cc-act">${!tried && !e.trial && !e.done && (like || plain < 98) ? `<button class="btn p" type="button" id="cc-fix">${like ? L('Correggi come il campione', 'Correct to match the reference') : L('Correggi in automatico', 'Correct automatically')}</button>` : ''}${tried ? '' : `<button class="btn" type="button" id="cc-keep">${mine ? L('Sostituisci il campione', 'Replace the reference') : L('Tieni come campione', 'Keep as the reference')}</button>`}</div>
      <p class="meta">${L('Uno scanner non è uno strumento di misura: il voto è indicativo, il confronto fra fogli letti con lo stesso scanner è affidabile. La correzione vale per questa stampante e questa carta, solo per le stampe che passano da LanUSB. Senza un campione sistema dominanti e colori, non la luminosità.', 'A scanner is not a measuring instrument: the score is indicative, comparing sheets read with the same scanner is reliable. The correction applies to this printer and this paper, only for prints that go through LanUSB. Without a reference it fixes casts and colours, not brightness.')}</p>`;
    // Metà sopra quello chiesto (o il campione), metà sotto quello letto.
    const g = $('#cc-map').getContext('2d'), norm = (q, c) => c.map((v, i) => Math.min(255, encOf(Math.min(1, linOf(v) / linOf(q.white[i])))));
    CHART_PATCHES.forEach((v, i) => { const x = i % 12 * 29 + 2, y = Math.floor(i / 12) * 32 + 4; g.fillStyle = `rgb(${want ? norm(want, want.px[i]) : v})`; g.fillRect(x, y, 27, 14); g.fillStyle = `rgb(${norm(read, read.px[i])})`; g.fillRect(x, y + 14, 27, 14); });
    if ($('#cc-ref')) $('#cc-ref').onchange = (x) => show(+x.target.value);
    const act = (id, f) => { const b = $(id); if (b) b.onclick = async () => { try { await f(); if (!alive()) return; await look(); show(against); } catch (x) { say(x.message); } }; };
    act('#cc-keep', async () => { await save({ ref: { at: Date.now(), scanner: scan(), white: read.white.map(Math.round), px: read.px.map((c) => c.map((v) => Math.round(v * 10) / 10)) } }); toast(L('Campione salvato', 'Reference saved')); });
    act('#cc-fix', () => begin(like, like ? use.name : ''));
    if ($('#cc-dpi')) $('#cc-dpi').onchange = (x) => { const v = +x.target.value; if (v >= 50 && v <= 4800) { dpi = v * read.shrink; show(against); } };
    act('#cc-size', async () => { await save({ sizes: { ...e.sizes, [sheet.key]: { x: z.x, y: z.y, on: true, at: Date.now() } } }); toast(L('Misure corrette da adesso in «Stampa foto» su questo formato.', 'From now on sizes are corrected in “Print photos” on this format.')); });
    act('#cc-nosize', async () => { await save({ sizes: { ...e.sizes, [sheet.key]: { ...saved, on: false } } }); });
  }
}
