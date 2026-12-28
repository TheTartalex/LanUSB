// LanUSB: colori di stampa. Anteprima «su carta» dal profilo della stampante,
// controllo dei colori con uno scanner (foglio con 96 tasselli, lettura, voto,
// confronto con un campione) e correzione per stampante e carta.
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
/** Correzione: tre curve (24 punti ognuna) su un canvas, a strisce. */
function applyCurves(c, curves) {
  const g = c.getContext('2d'), t = curves.map((v) => Uint8ClampedArray.from({ length: 256 }, (_, i) => { const x = i / 255 * (v.length - 1), a = Math.min(v.length - 2, x | 0); return Math.round(v[a] + (v[a + 1] - v[a]) * (x - a)); }));
  for (let y = 0; y < c.height; y += 512) {
    const im = g.getImageData(0, y, c.width, Math.min(512, c.height - y)), p = im.data;
    for (let i = 0; i < p.length; i += 4) { p[i] = t[0][p[i]]; p[i + 1] = t[1][p[i + 1]]; p[i + 2] = t[2][p[i + 2]]; }
    g.putImageData(im, 0, y);
  }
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
// più piccolo accanto al primo per il verso, 8 × 12 tasselli.
const CHART = { w: 1200, h: 1800, a: [90, 90], b: [1110, 1710], mark: 60, dot: [190, 90], x: 150, y: 190, cw: 112.5, ch: 118, cols: 8, rows: 12 };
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
function chartCanvas(text = '') {
  const C = CHART, c = canvasOf(C.w, C.h), g = c.getContext('2d'), sq = (x, y, s) => g.fillRect(x - s / 2, y - s / 2, s, s);
  g.fillStyle = '#fff'; g.fillRect(0, 0, C.w, C.h);
  CHART_PATCHES.forEach((v, i) => { const [x, y] = chartCell(i); g.fillStyle = `rgb(${v})`; g.fillRect(Math.round(x - C.cw / 2), Math.round(y - C.ch / 2), Math.ceil(C.cw), Math.ceil(C.ch)); });
  g.fillStyle = '#000'; for (const x of [C.a[0], C.b[0]]) for (const y of [C.a[1], C.b[1]]) sq(x, y, C.mark); sq(...C.dot, 30);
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
    if (turn && (!best || d > best.d)) best = { d, at };
  }
  if (!best) return null;
  const pick = (cx, cy, rx, ry) => { const v = [[], [], []]; for (let j = -6; j <= 6; j++) for (let i = -6; i <= 6; i++) { const [x, y] = best.at([cx + i * rx / 6, cy + j * ry / 6]); if (x < 0 || y < 0 || x >= W || y >= H) return null; const k = ((y | 0) * W + (x | 0)) * 4; for (let c = 0; c < 3; c++) v[c].push(p[k + c]); } return v.map((l) => { l.sort((a, b) => a - b); const m = l.slice(l.length / 4 | 0, l.length * 3 / 4 | 0); return m.reduce((a, b) => a + b, 0) / m.length; }); };
  const white = pick(320, 90, 30, 25), out = CHART_PATCHES.map((_, i) => pick(...chartCell(i), C.cw * .28, C.ch * .28));
  return white && out.every(Boolean) ? { white, px: out } : null;
}

// ---- conti: sRGB → Lab, con il bianco della carta come bianco
const linOf = (v) => { v /= 255; return v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4; };
const encOf = (v) => 255 * (v <= .0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - .055);
function labOf(c, white = [255, 255, 255]) {
  const [r, g, b] = c.map((v, i) => linOf(v) / Math.max(.05, linOf(white[i]))), F = (t) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
  const x = F(.4360747 * r / .96422 + .3850649 * g / .96422 + .1430804 * b / .96422), y = F(.2225045 * r + .7168786 * g + .0606169 * b), z = F(.0139322 * r / .82521 + .0971045 * g / .82521 + .7141733 * b / .82521);
  return [116 * y - 16, 500 * (x - y), 200 * (y - z)];
}
const dE = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
const meanOf = (l) => l.reduce((a, b) => a + b, 0) / Math.max(1, l.length);
const GRAYS = 24;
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
  // Atteso: quello che dice il profilo; se no il colore chiesto con il nero di questa carta.
  const want = CHART_PATCHES.map((c) => { if (table) return labOf(applyTable({ data: Float64Array.of(...c, 255) }, table).data.slice(0, 3)); const v = labOf(c); return [out.black + v[0] * (100 - out.black) / 100, v[1], v[2]]; });
  // Lo scanner ha la sua curva di luce: si toglie quella, retta, e si guarda il resto.
  const wl = want.slice(0, GRAYS).map((v) => v[0]), mw = meanOf(wl), ml = meanOf(L0), k = wl.reduce((a, v, i) => a + (v - mw) * (L0[i] - ml), 0) / Math.max(1, L0.reduce((a, v) => a + (v - ml) ** 2, 0));
  const d = lab.map((v, i) => dE([mw + (v[0] - ml) * k, v[1], v[2]], want[i])); out.diff = meanOf(d.slice(GRAYS));
  out.score = Math.round(Math.max(0, Math.min(100, 100 - Math.max(0, Math.hypot(...out.cast) - 1) * 4 - Math.max(0, out.diff - 7) * 2.2 - out.flat * 4 - Math.max(0, out.black - 22) * 1.2)));
  return out;
}
/** Curve che portano questa stampante a stampare i grigi come il campione. */
function chartFix(read, ref) {
  const one = (r, c) => r.px.slice(0, GRAYS).map((v) => encOf(Math.min(1, linOf(v[c]) / linOf(r.white[c]))));
  return [0, 1, 2].map((c) => {
    const have = one(read, c), want = one(ref, c); for (let i = 1; i < GRAYS; i++) have[i] = Math.max(have[i], have[i - 1] + .01);
    const step = 255 / (GRAYS - 1); let g = want.map((t, i) => {
      if (i === 0 || i === GRAYS - 1) return i * step;
      let k = 1; while (k < GRAYS - 1 && have[k] < t) k++;
      const v = (k - 1 + Math.max(0, Math.min(1, (t - have[k - 1]) / (have[k] - have[k - 1])))) * step; return i * step + Math.max(-30, Math.min(30, v - i * step));
    });
    g = g.map((v, i) => (i === 0 || i === GRAYS - 1 ? v : (g[i - 1] + 2 * v + g[i + 1]) / 4)); for (let i = 1; i < GRAYS; i++) g[i] = Math.max(g[i], g[i - 1]);
    return g.map((v) => Math.round(v * 10) / 10);
  });
}
const hueName = ([a, b]) => { const h = (Math.atan2(b, a) * 180 / Math.PI + 360) % 360; return [[25, L('rosso', 'red')], [65, L('arancione', 'orange')], [115, L('giallo', 'yellow')], [200, L('verde', 'green')], [245, L('ciano', 'cyan')], [300, L('blu', 'blue')], [345, L('magenta', 'magenta')], [361, L('rosso', 'red')]].find(([m]) => h < m)[1]; };
/** Che cosa dire: [tipo, frase]. */
function chartWords(r) {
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
  if (!r.ref && r.diff > 14) say('warn', L('I colori sono lontani da quelli attesi: controlla ugelli, testina e tipo di carta scelto.', 'Colours are far from the expected ones: check nozzles, head and the chosen paper type.'));
  return out;
}

// ---- finestra
/** Una scansione del vetro intero, senza domande. */
async function scanGlass(d, say) {
  const v = await srv(`/devices/${enc(d.key)}/scan`, { method: 'POST', json: { client: S.me.name, settings: { source: 'flatbed', dpi: 150, color: 'color', bit_depth: 8, format: 'png', split: false } } }), t0 = Date.now(); let moved = false;
  for (;;) {
    const j = await srv(`/jobs/${v.id}`, { fresh: true });
    if (j.state === 'done') break;
    if (j.state === 'failed' || j.state === 'cancelled') throw new Error(j.error || L('scansione annullata', 'scan cancelled'));
    if (j.needs_confirm && !moved) { moved = true; await srv(`/jobs/${v.id}/confirm`, { method: 'POST' }).catch(() => {}); }
    say(j.state === 'queued' ? L('Lo scanner è occupato: in coda…', 'The scanner is busy: queued…') : L(`Scansione in corso… ${Math.round((Date.now() - t0) / 1000)} s`, `Scanning… ${Math.round((Date.now() - t0) / 1000)} s`));
    await new Promise((r) => setTimeout(r, 500));
  }
  const r = await fetch(`/api/p/s/jobs/${enc(v.id)}/result/1?client=${enc(S.me.name)}`); if (!r.ok) throw new Error(L('scansione non arrivata', 'the scan did not arrive'));
  return r.blob();
}
const paperInfo = async (d) => { const r = await srv(`/devices/${enc(d.key)}/print-paper?client=${enc(S.me.name)}`, { fresh: true }).catch(() => null) || {}; return { finish: r.finish || '', black: r.black == null ? null : r.black, name: r.paper || '', profile: r.profile || '', table: r.table ? Uint8Array.from(atob(r.table), (c) => c.charCodeAt(0)) : null }; };
/** Correzione salvata per questa stampante e questa carta. */
const colorsOf = (all, key, finish) => ((all || {})[key] || {})[finish || 'any'] || null;

async function colorDialog(first = null) {
  const [devs, feats, all0] = await Promise.all([srv('/devices').then((r) => r.devices || r), features(), srv('/colors', { fresh: true }).catch(() => ({}))]); S.devices = devs; let all = all0 || {};
  if (!feats.includes('print-paper')) return toast(L('Il server va aggiornato alla 0.4.21', 'The server needs version 0.4.21'), true);
  const usable = devs.filter((d) => d.online && d.mode !== 'disabled'), prn = usable.filter((d) => servicesOf(d).includes('print')), scn = usable.filter((d) => servicesOf(d).includes('scan'));
  if (!prn.length) return toast(L('Serve una stampante in AutoShare', 'Needs an AutoShare printer'), true);
  const mem = jsonOf('lanusb-colors', {}), pickP = first && prn.includes(first) ? first.key : mem.printer, opt = (l, on) => l.map((d) => `<option value="${esc(d.key)}" ${d.key === on ? 'selected' : ''}>${esc(d.name)}</option>`).join('');
  dialog(`<h3>${L('Controllo dei colori', 'Colour check')}</h3>
    <p class="meta">${L('LanUSB stampa un foglio di colori, lo legge con lo scanner e dice come sta la stampante. Tenendo un foglio come campione si vede se cambia nel tempo e si possono avvicinare due stampanti fra loro.', 'LanUSB prints a sheet of colours, reads it with the scanner and tells how the printer is doing. Keeping one sheet as the reference shows drift over time and lets you bring two printers closer to each other.')}</p>
    <div class="fields cc-pick"><label class="field">${L('Stampante', 'Printer')} <select id="cc-p">${opt(prn, pickP)}</select></label><label class="field">${L('Scanner', 'Scanner')} <select id="cc-s">${opt(scn, mem.scanner)}<option value="">${L('Ho già la scansione in un file', 'I already have the scan in a file')}</option></select></label></div>
    <p class="meta" id="cc-paper"></p>
    <ol class="cc-steps"><li><b>${L('Stampa il foglio', 'Print the sheet')}</b><span class="meta">${L('Su carta 10 × 15 o più grande, senza ritagliarlo. Lascialo asciugare un paio di minuti se è a inchiostro.', 'On 10 × 15 paper or larger, without trimming it. If it is inkjet let it dry for a couple of minutes.')}</span><button class="btn" type="button" id="cc-print">${L('Stampa il foglio dei colori', 'Print the colour sheet')}</button></li>
    <li><b>${L('Leggilo', 'Read it')}</b><span class="meta">${L('Mettilo sul vetro a faccia in giù, in qualsiasi verso. Spegni le correzioni automatiche dello scanner, se ne ha.', 'Place it face down on the glass, any way round. Turn off the scanner’s automatic corrections, if it has any.')}</span><button class="btn p" type="button" id="cc-read">${L('Leggi il foglio', 'Read the sheet')}</button><input type="file" id="cc-file" accept="image/*" hidden></li></ol>
    <p class="meta" id="cc-msg" role="status"></p><div id="cc-out"></div>
    <div class="dlg-actions"><span class="grow"></span><button class="btn" value="">${L('Chiudi', 'Close')}</button></div>`, { wide: true });
  const $p = $('#cc-p'), $s = $('#cc-s'), say = (t) => { if ($('#cc-msg')) $('#cc-msg').textContent = t; }, alive = () => document.contains($p), dev = () => prn.find((d) => d.key === $p.value), scan = () => $s.value || 'file';
  let paper = { finish: '' }, read = null, checked = false;
  const fin = () => paper.finish || 'any', entry = () => colorsOf(all, $p.value, fin()) || {};
  const save = async (change) => { const e = { ...entry(), ...change }; await srv(`/devices/${enc($p.value)}/colors?paper=${enc(fin())}`, { method: 'PUT', json: e }); (all[$p.value] = all[$p.value] || {})[fin()] = e; };
  async function look() {
    const d = dev(), p = await paperInfo(d); if (!alive() || d !== dev()) return; paper = p; const e = entry();
    $('#cc-paper').textContent = [paper.finish ? L(`Carta ${finishText(paper.finish).toLowerCase()}`, `${finishText(paper.finish)} paper`) : '', paper.profile ? L(`profilo ${paper.profile}`, `profile ${paper.profile}`) : L('nessun profilo colore trovato: si giudica senza', 'no colour profile found: judged without one'), e.ref ? L(`campione del ${new Date(e.ref.at).toLocaleDateString(LOC)}`, `reference of ${new Date(e.ref.at).toLocaleDateString(LOC)}`) : '', e.curves ? L('correzione attiva', 'correction on') : ''].filter(Boolean).join(' · ');
  }
  // Prima di leggere o stampare serve sapere che carta c'è.
  let ready = look(); $p.onchange = () => { read = null; checked = false; paper = { finish: '' }; $('#cc-out').innerHTML = ''; ready = look(); };
  $('#cc-print').onclick = async () => {
    await ready; const d = dev(), s = $s.value; localStorage.setItem('lanusb-colors', JSON.stringify({ printer: d.key, scanner: s })); const curves = entry().curves && await sure(L('Stampare il foglio con la correzione attiva? Serve a vedere se funziona. Se annulli esce senza correzione.', 'Print the sheet with the correction on? It shows whether it works. If you cancel it is printed without.'));
    const c = chartCanvas(`${d.name} · ${new Date().toLocaleDateString(LOC)}${curves ? L(' · con correzione', ' · with correction') : ''}`); if (curves) applyCurves(c, entry().curves);
    closeDialog(); await printStudio(d, [new File([await blobOf(c, 'image/png')], L('Foglio dei colori.png', 'Colour sheet.png'), { type: 'image/png' })], { chart: true }); return colorDialog(d);
  };
  async function readBlob(b) {
    const im = await createImageBitmap(b).catch(() => { throw new Error(L('Immagine non leggibile: usa un file JPEG o PNG.', 'Image not readable: use a JPEG or PNG file.')); }), k = Math.min(1, 3400 / Math.max(im.width, im.height)), c = canvasOf(Math.round(im.width * k), Math.round(im.height * k)), g = c.getContext('2d', { willReadFrequently: true }); g.drawImage(im, 0, 0, c.width, c.height); im.close();
    read = chartRead(g.getImageData(0, 0, c.width, c.height)); if (!read) throw new Error(L('Non trovo il foglio: controlla che si vedano tutti e quattro i quadrati neri agli angoli.', 'I cannot find the sheet: check that all four black squares in the corners are visible.'));
    await ready; checked = false; say(''); show();
  }
  const guard = async (f) => { const b = $('#cc-read'); b.disabled = true; try { await f(); } catch (e) { say(e.message); } if (alive()) b.disabled = false; };
  $('#cc-read').onclick = () => { if (!$s.value) return $('#cc-file').click(); localStorage.setItem('lanusb-colors', JSON.stringify({ printer: $p.value, scanner: $s.value })); return guard(async () => { const b = await scanGlass(scn.find((d) => d.key === $s.value), say); if (alive()) await readBlob(b); }); };
  $('#cc-file').onchange = (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) guard(() => readBlob(f)); };
  // Campioni: di questa stampante e delle altre, letti con lo stesso scanner.
  const refs = () => Object.entries(all).flatMap(([key, m]) => Object.entries(m).filter(([, e]) => e.ref && e.ref.scanner === scan()).map(([f, e]) => ({ key, f, ref: e.ref, name: (devs.find((d) => d.key === key) || {}).name || key })));
  function show(against = null) {
    const list = refs(), mine = list.find((x) => x.key === $p.value && x.f === fin()), use = against === null ? mine : list[against], r = chartRate(read, { ref: use && use.ref, table: paper.table }), words = chartWords(r), e = entry();
    if (!checked) { checked = true; const log = [...(e.log || []), { at: Date.now(), score: chartRate(read, { table: paper.table }).score, diff: Math.round(r.diff * 10) / 10 }].slice(-30); save({ log }).catch(() => {}); }
    const cls = r.score >= 85 ? 'ok' : r.score >= 65 ? 'warn' : 'bad', want = use ? use.ref : null;
    $('#cc-out').innerHTML = `<div class="cc-res"><div class="cc-score ${cls}"><b>${r.score}</b><span>${L('su 100', 'out of 100')}</span></div><div><ul class="cc-words">${words.map(([k, t]) => `<li class="${k}">${esc(t)}</li>`).join('')}</ul></div>
        <canvas id="cc-map" width="352" height="264" aria-label="${L('Colori letti dal foglio', 'Colours read from the sheet')}"></canvas></div>
      ${list.length ? `<label class="field">${L('Confronta con', 'Compare with')} <select id="cc-ref"><option value="-1">${L('Nessun campione', 'No reference')}</option>${list.map((x, i) => `<option value="${i}" ${x === use ? 'selected' : ''}>${esc(x.name)} · ${x.f === 'any' ? L('carta', 'paper') : esc(finishText(x.f).toLowerCase())} · ${new Date(x.ref.at).toLocaleDateString(LOC)}</option>`).join('')}</select></label>` : ''}
      <div class="cc-act"><button class="btn" type="button" id="cc-keep">${mine ? L('Sostituisci il campione', 'Replace the reference') : L('Tieni come campione', 'Keep as the reference')}</button>${want && r.diff >= 2 && !e.curves ? `<button class="btn p" type="button" id="cc-fix">${L('Correggi questa stampante', 'Correct this printer')}</button>` : ''}${e.curves ? `<button class="btn x" type="button" id="cc-off">${L('Togli la correzione', 'Remove the correction')}</button>` : ''}</div>
      <p class="meta">${L('Uno scanner non è uno strumento di misura: il voto è indicativo, il confronto fra fogli letti con lo stesso scanner è affidabile. La correzione è leggera, vale per questa stampante e questa carta e si applica in «Stampa foto».', 'A scanner is not a measuring instrument: the score is indicative, comparing sheets read with the same scanner is reliable. The correction is gentle, applies to this printer and this paper and is used by “Print photos”.')}</p>`;
    // Metà sopra quello chiesto (o il campione), metà sotto quello letto.
    const g = $('#cc-map').getContext('2d'), norm = (q, c) => c.map((v, i) => Math.min(255, encOf(Math.min(1, linOf(v) / linOf(q.white[i])))));
    CHART_PATCHES.forEach((v, i) => { const x = i % 12 * 29 + 2, y = Math.floor(i / 12) * 32 + 4; g.fillStyle = `rgb(${want ? norm(want, want.px[i]) : v})`; g.fillRect(x, y, 27, 14); g.fillStyle = `rgb(${norm(read, read.px[i])})`; g.fillRect(x, y + 14, 27, 14); });
    if ($('#cc-ref')) $('#cc-ref').onchange = (x) => show(+x.target.value);
    const act = (id, f) => { const b = $(id); if (b) b.onclick = async () => { try { await f(); await look(); show(against); } catch (x) { say(x.message); } }; };
    act('#cc-keep', async () => { await save({ ref: { at: Date.now(), scanner: scan(), white: read.white.map(Math.round), px: read.px.map((c) => c.map((v) => Math.round(v * 10) / 10)) } }); toast(L('Campione salvato', 'Reference saved')); });
    act('#cc-fix', async () => { await save({ curves: chartFix(read, want), from: use.name, fixed: Date.now() }); toast(L('Correzione salvata: «Stampa foto» la usa da adesso. Ristampa il foglio per vedere la differenza.', 'Correction saved: “Print photos” uses it from now on. Print the sheet again to see the difference.')); });
    act('#cc-off', async () => { await save({ curves: null }); toast(L('Correzione tolta', 'Correction removed')); });
  }
}
