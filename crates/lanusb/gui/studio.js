// LanUSB: «Stampa foto…» con impaginazione. Fototessere, più foto per foglio,
// provini, strisce, tessere e poster: i fogli si compongono su questo PC a
// 300 dpi e al server arrivano già pronti da stampare.
'use strict';

// Se il driver non dice i suoi formati (o il server è più vecchio).
const PAPERS_STD = () => [['', L('Quella impostata sulla stampante (10 × 15)', 'The one set on the printer (10 × 15)'), 101.6, 152.4], ['', L('Quella impostata sulla stampante (13 × 18)', 'The one set on the printer (13 × 18)'), 127, 177.8], ['', L('Quella impostata sulla stampante (15 × 20)', 'The one set on the printer (15 × 20)'), 152.4, 203.2], ['', L('Quella impostata sulla stampante (20 × 30)', 'The one set on the printer (20 × 30)'), 203.2, 304.8], ['', L('Quella impostata sulla stampante (A4)', 'The one set on the printer (A4)'), 210, 297]];
// Misure fisse in mm. `head`: altezza del viso chiesta (guida a video).
const ID_SIZES = [
  ['eu', () => L('Passaporto e carta d’identità 35 × 45', 'Passport and ID card 35 × 45'), 35, 45, [32, 36]],
  ['us', () => L('Visto USA 51 × 51 (2 × 2 pollici)', 'US passport and visa 51 × 51 (2 × 2 in)'), 50.8, 50.8, [25, 35]],
  ['ca', () => L('Canada 50 × 70', 'Canada 50 × 70'), 50, 70, [31, 36]],
  ['cn', () => L('Cina 33 × 48', 'China 33 × 48'), 33, 48, [28, 33]],
  ['small', () => L('Formato piccolo 25 × 35', 'Small size 25 × 35'), 25, 35, [20, 25]],
];
const LAYOUTS = () => [
  ['one', L('Una per foglio', 'One per sheet')], ['2', L('2 per foglio', '2 per sheet')], ['4', L('4 per foglio', '4 per sheet')], ['6', L('6 per foglio', '6 per sheet')], ['9', L('9 per foglio', '9 per sheet')],
  ['id', L('Fototessere', 'ID photos')], ['card', L('Tessere 85,6 × 54 mm', 'Cards 85.6 × 54 mm')], ['strip', L('Strisce 5 × 15 (cabina foto)', '2 × 6 in strips (photo booth)')], ['proof', L('Provini con i nomi dei file', 'Contact sheet with file names')], ['free', L('Misura a scelta (mm)', 'Custom size (mm)')], ['poster', L('Poster su più fogli', 'Poster over several sheets')],
  ['cal', L('Calendario, una foto al mese', 'Calendar, one photo a month')], ['collage', L('Collage di tutte le foto', 'Collage of all the photos')], ['pola', L('Istantanee con il bordo bianco', 'Instant photos with a white frame')],
];
// Istantanee (mm): cartoncino, foto, margine in alto.
const POLA = { big: [88, 107, 79, 79, 5], mini: [54, 86, 46, 62, 7] };
// Feste italiane: quelle fisse, Pasqua e lunedì dell'Angelo.
function holidays(y) {
  const a = y % 19, b = Math.floor(y / 100), c = y % 100, d = Math.floor(b / 4), e = b % 4, f = Math.floor((b + 8) / 25), g = Math.floor((b - f + 1) / 3), h = (19 * a + b - d - g + 15) % 30, i = Math.floor(c / 4), k = c % 4, l = (32 + 2 * e + 2 * i - h - k) % 7, m = Math.floor((a + 11 * h + 22 * l) / 451), n = h + l - 7 * m + 114;
  const easter = new Date(y, Math.floor(n / 31) - 1, (n % 31) + 1), monday = new Date(y, easter.getMonth(), easter.getDate() + 1), id = (x) => `${x.getMonth() + 1}-${x.getDate()}`;
  return new Set(['1-1', '1-6', '4-25', '5-1', '6-2', '8-15', '11-1', '12-8', '12-25', '12-26', ...(y >= 2026 ? ['10-4'] : []), id(easter), id(monday)]);
}
/** Righe di un collage: ognuna alta quanto serve per stare in larghezza, poi tutte strette o allungate un poco per riempire il foglio. */
function collageRows(list, W, H, g) {
  let best = null; const rs = list.map(ratio), sum = rs.reduce((a, b) => a + b, 0);
  for (let n = 1; n <= list.length; n++) {
    const rows = Array.from({ length: n }, () => []); let at = 0;
    rs.forEach((v, i) => { rows[Math.min(n - 1, Math.floor((at + v / 2) / (sum / n)))].push(i); at += v; });
    if (rows.some((x) => !x.length)) continue;
    const hs = rows.map((x) => (W - g * (x.length - 1)) / x.reduce((a, i) => a + rs[i], 0)), f = (H - g * (n - 1)) / hs.reduce((a, b) => a + b, 0), bad = Math.abs(Math.log(f));
    if (!best || bad < best.bad) best = { bad, rows, hs: hs.map((h) => h * f) };
  }
  return best;
}

// Righe e colonne per `n` riquadri con le proporzioni più vicine a 3:2.
function gridFor(n, W, H) {
  let best = [1, n, 0];
  for (let c = 1; c <= n; c++) {
    if (n % c) continue;
    const w = W / c, h = H / (n / c), r = Math.max(w, h) / Math.min(w, h);
    const score = 1 / (1 + Math.abs(r - 1.5));
    if (score > best[2]) best = [c, n / c, score];
  }
  return best;
}

// Riquadri di un foglio (mm). `o`: layout, paper {w,h}, gap, border, id, free…
// Restituisce { w, h, slots, marks, poster }.
function layoutSheet(o) {
  let { w: W, h: H } = o.paper;
  const fixed = (w, h, gap) => {
    // Il verso del foglio (o del riquadro) che ne fa stare di più.
    const count = (PW, PH) => [Math.floor((PW - 4 + gap) / (w + gap)), Math.floor((PH - 4 + gap) / (h + gap))];
    let [c, r] = count(W, H); const [c2, r2] = count(H, W);
    if (c2 * r2 > c * r) { [W, H] = [H, W]; [c, r] = [c2, r2]; }
    if (c < 1 || r < 1) return { w: W, h: H, slots: [], marks: true, small: true };
    const x0 = (W - c * w - (c - 1) * gap) / 2, y0 = (H - r * h - (r - 1) * gap) / 2; const slots = [];
    for (let j = 0; j < r; j++) for (let i = 0; i < c; i++) slots.push({ x: x0 + i * (w + gap), y: y0 + j * (h + gap), w, h });
    return { w: W, h: H, slots, marks: true };
  };
  const b = o.border || 0;
  switch (o.layout) {
    case 'one': {
      // Istantanea: bordo bianco e spazio sotto per la scritta.
      if (o.paper.pola) return { w: W, h: H, slots: [{ x: 5, y: 5, w: W - 10, h: H - 27 }] };
      // Formato più stretto del rotolo: la foto sta in mezzo, ai lati si rifila.
      const t = o.paper.trim, x = t && !o.paper.side ? (W - t) / 2 : 0, y = t && o.paper.side ? (H - t) / 2 : 0;
      return { w: W, h: H, slots: [{ x: x + b, y: y + b, w: W - 2 * (x + b), h: H - 2 * (y + b) - (under(o) ? Math.max(0, o.capSize * 2.2 - b) : 0) }], turnPage: true, marks: !!t };
    }
    case 'id': return fixed(o.id[2], o.id[3], Math.max(2, o.gap));
    case 'card': return fixed(85.6, 53.98, Math.max(2, o.gap));
    case 'free': return fixed(Math.max(10, o.fw), Math.max(10, o.fh), o.gap);
    case 'strip': {
      if (W > H) [W, H] = [H, W];
      const n = Math.max(1, Math.floor(W / 50 + 0.05)), w = W / n, m = 3, cap = 14, k = o.frames || 3; const h = (H - cap - m * (k + 1)) / k; const slots = [];
      for (let i = 0; i < n; i++) for (let j = 0; j < k; j++) slots.push({ x: i * w + m, y: m + j * (h + m), w: w - 2 * m, h, strip: i, frame: j });
      return { w: W, h: H, slots, strips: n, sw: w, cap };
    }
    case 'proof': {
      const c = W > H ? 5 : 4, m = 6, cap = 5; const w = (W - m * (c + 1)) / c, h = w * 0.75 + cap; const r = Math.max(1, Math.floor((H - m) / (h + m))); const slots = [];
      for (let j = 0; j < r; j++) for (let i = 0; i < c; i++) slots.push({ x: m + i * (w + m), y: m + j * (h + m), w, h: h - cap, cap, fit: true });
      return { w: W, h: H, slots };
    }
    case 'pola': {
      const [cw, ch, pw, ph, m] = POLA[o.pola] || POLA.big, S = fixed(cw, ch, 3);
      return { ...S, slots: S.slots.map((s) => ({ x: s.x + (cw - pw) / 2, y: s.y + m, w: pw, h: ph, card: s })) };
    }
    case 'cal': {
      // In piedi il mese sta sotto la foto, di traverso di fianco.
      const m = Math.max(b, 6), tall = H >= W, k = 0.56, pic = tall ? { x: b, y: b, w: W - 2 * b, h: H * k - b } : { x: b, y: b, w: W * k - b, h: H - 2 * b };
      return { w: W, h: H, slots: [pic], month: tall ? { x: m, y: H * k + 3, w: W - 2 * m, h: H * (1 - k) - m - 3 } : { x: W * k + 5, y: m, w: W * (1 - k) - m - 5, h: H - 2 * m } };
    }
    case 'poster': return { w: W, h: H, slots: [{ x: 0, y: 0, w: W, h: H }], poster: o.tiles || 2, turnPage: true };
    default: {
      const n = Number(o.layout); const [c, r] = gridFor(n, W, H); const g = o.gap; const w = (W - 2 * b - (c - 1) * g) / c, f = o.footer || 0, h = (H - 2 * b - f - (r - 1) * g) / r; const slots = [];
      for (let j = 0; j < r; j++) for (let i = 0; i < c; i++) slots.push({ x: b + i * (w + g), y: b + j * (h + g), w, h });
      return { w: W, h: H, slots, footer: f };
    }
  }
}

const under = (o) => o.layout === 'one' && o.caption && o.capAt === 'under';
/** Carta a lunghezza libera: lunga quanto serve alla foto intera. */
const freeLength = (p, r) => Math.round(Math.max(p.min || 89, Math.min(p.max || 1000, p.w * Math.max(r, 1 / r))));

// Foto → fogli: ogni foglio è { w, h, items: [{ slot, photo, part }] }.
function paginate(o, photos) {
  const sheets = [];
  const list = photos.flatMap((p) => Array(Math.max(0, p.count)).fill(p));
  if (!list.length) return sheets;
  if (o.layout === 'strip') {
    const L0 = layoutSheet(o); const k = o.frames || 3;
    for (let i = 0; i < list.length; i += k) {
      const g = list.slice(i, i + k);
      sheets.push({ ...L0, items: L0.slots.filter((s) => g[s.frame % g.length]).map((s) => ({ slot: s, photo: g[s.frame % g.length] })) });
    }
    return sheets;
  }
  if (o.layout === 'poster' || o.layout === 'one') {
    for (const p of list) {
      const r = ratio(p), land = o.orient ? o.orient === 'h' : r > 1, base = o.paper.free && !o.len ? { ...o.paper, h: freeLength(o.paper, r) } : o.paper;
      const paper = base.pola || (base.w > base.h) === land || !o.orient && Math.abs(r - 1) < 0.01 ? base : { ...base, w: base.h, h: base.w, side: !base.side };
      const Lx = layoutSheet({ ...o, paper }); const n = Lx.poster || 1;
      for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) sheets.push({ ...Lx, media: base.free ? `mm:${base.w}x${base.h}` : null, items: [{ slot: Lx.slots[0], photo: p, part: n > 1 ? [i, j, n] : null }] });
    }
    return sheets;
  }
  if (o.layout === 'cal') {
    const S1 = layoutSheet(o), [y, m] = (/^\d{4}-\d{2}$/.test(o.calFrom) ? o.calFrom : nextMonth()).split('-').map(Number);
    for (let i = 0; i < Math.max(1, Math.min(24, o.months || 12)); i++) sheets.push({ ...S1, at: new Date(y, m - 1 + i, 1), items: [{ slot: S1.slots[0], photo: list[i % list.length] }] });
    return sheets;
  }
  if (o.layout === 'collage') {
    const { w: W, h: H } = o.paper, b = o.border || 0, per = Math.max(2, o.per || 9);
    for (let i = 0; i < list.length; i += per) {
      const part = list.slice(i, i + per); let rest = null;
      // Il verso del foglio che ritaglia di meno.
      for (const [pw, ph] of [[W, H], [H, W]]) { const x = collageRows(part, pw - 2 * b, ph - 2 * b, o.gap); if (!rest || x.bad < rest.bad - 0.02) rest = { ...x, pw, ph }; }
      const items = []; let y = b;
      rest.rows.forEach((row, j) => {
        const h = rest.hs[j], all = rest.pw - 2 * b - o.gap * (row.length - 1), sum = row.reduce((a, q) => a + ratio(part[q]), 0); let x = b;
        for (const q of row) { const w = all * ratio(part[q]) / sum; items.push({ slot: { x, y, w, h }, photo: part[q] }); x += w + o.gap; }
        y += h + o.gap;
      });
      sheets.push({ w: rest.pw, h: rest.ph, slots: items.map((t) => t.slot), items });
    }
    return sheets;
  }
  const S0 = layoutSheet(o); const n = S0.slots.length;
  if (!n) return [{ ...S0, items: [] }];
  // Fototessere, tessere e misura fissa: una foto sola riempie il foglio.
  const full = ['id', 'card', 'free'].includes(o.layout) && o.repeat;
  const src = full ? photos.flatMap((p) => Array(Math.max(0, p.count) * n).fill(p)) : list;
  for (let i = 0; i < src.length; i += n) sheets.push({ ...S0, items: src.slice(i, i + n).map((photo, k) => ({ slot: S0.slots[k], photo })) });
  return sheets;
}

const nextMonth = () => { const t = new Date(); return new Date(t.getFullYear(), t.getMonth() + 1, 15).toISOString().slice(0, 7); };
/** La griglia di un mese nel riquadro `a` (mm). */
function drawMonth(g, a, at, k, ink = '#222') {
  const y = at.getFullYear(), m = at.getMonth(), loc = LOC, days = new Date(y, m + 1, 0).getDate(), first = (at.getDay() + 6) % 7, rows = Math.ceil((first + days) / 7), red = '#c62828', fest = IT ? holidays(y) : new Set();
  const title = Math.min(a.h * 0.17, a.w * 0.105), cw = a.w / 7, top = a.y + title * 1.45, head = Math.min(a.h * 0.08, cw * 0.42), rh = (a.y + a.h - top - head) / rows, fs = Math.min(rh * 0.62, cw * 0.5), name = at.toLocaleDateString(loc, { month: 'long' });
  const put = (t, x, yy, px, col, w = 500, al = 'center') => { g.fillStyle = col; g.textAlign = al; g.textBaseline = 'middle'; g.font = `${w} ${px * k}px "Segoe UI", system-ui, sans-serif`; g.fillText(t, x * k, yy * k); };
  put(name[0].toUpperCase() + name.slice(1), a.x, a.y + title * 0.6, title, ink, 700, 'left'); put(String(y), a.x + a.w, a.y + title * 0.66, title * 0.7, ink, 400, 'right');
  for (let i = 0; i < 7; i++) put(new Date(2024, 0, 1 + i).toLocaleDateString(loc, { weekday: 'short' }).slice(0, 3), a.x + (i + 0.5) * cw, top + head / 2, Math.min(head * 0.62, cw * 0.3), i === 6 ? red : '#777', 600);
  for (let d = 1; d <= days; d++) { const c = (first + d - 1) % 7, r = Math.floor((first + d - 1) / 7); put(String(d), a.x + (c + 0.5) * cw, top + head + (r + 0.5) * rh, fs, c === 6 || fest.has(`${m + 1}-${d}`) ? red : ink, c === 6 || fest.has(`${m + 1}-${d}`) ? 700 : 500); }
}

const lightOf = (c) => { const v = parseInt((c || '#ffffff').slice(1), 16); return (v >> 16) * .3 + (v >> 8 & 255) * .59 + (v & 255) * .11 > 140; };
const ratio = (p) => (p.rot % 180 ? p.h / p.w : p.w / p.h);

// Disegna un foglio: `k` pixel per mm; `img(p)` dà l'immagine da usare.
function drawSheet(g, sheet, o, k, img, { guides = false, sel = null } = {}) {
  g.save(); g.fillStyle = o.bg || '#fff'; g.fillRect(0, 0, sheet.w * k, sheet.h * k);
  g.imageSmoothingQuality = 'high';
  for (const { slot: s, photo: p, part } of sheet.items) {
    const im = img(p); if (!im) continue;
    if (s.card) { const c = s.card; g.fillStyle = '#fff'; g.fillRect(c.x * k, c.y * k, c.w * k, c.h * k); if (o.cut) { g.strokeStyle = '#c4c4c4'; g.lineWidth = Math.max(1, .15 * k); g.strokeRect(c.x * k, c.y * k, c.w * k, c.h * k); } }
    // Nei riquadri piccoli la foto si gira da sola per riempire meglio.
    const turn = o.turn && !['one', 'id', 'poster', 'strip', 'proof', 'cal', 'collage', 'pola'].includes(o.layout) && (ratio(p) > 1) !== (s.w > s.h) && Math.abs(ratio(p) - 1) > 0.05 ? 90 : 0;
    const rot = (p.rot + turn) % 360; const side = rot % 180 !== 0;
    const pw = side ? im.height : im.width, ph = side ? im.width : im.height;
    const fit = s.fit || (o.fit === 'fit' && !['collage', 'pola'].includes(o.layout));
    const n = part ? part[2] : 1; const W = s.w * n, H = s.h * n;
    let z = (fit ? Math.min(W / pw, H / ph) : Math.max(W / pw, H / ph)) * (fit ? 1 : p.zoom);
    const ox = Math.max(0, (pw * z - W) / 2), oy = Math.max(0, (ph * z - H) / 2);
    g.save();
    g.beginPath(); g.rect(s.x * k, s.y * k, s.w * k, s.h * k); g.clip();
    const cx = s.x + (part ? W / 2 - part[0] * s.w : s.w / 2) + ox * p.dx, cy = s.y + (part ? H / 2 - part[1] * s.h : s.h / 2) + oy * p.dy;
    g.translate(cx * k, cy * k); g.rotate(rot * Math.PI / 180);
    g.filter = `brightness(${o.bri}%) contrast(${o.con}%) saturate(${o.bw ? 0 : o.sat}%)`;
    g.drawImage(im, -im.width * z * k / 2, -im.height * z * k / 2, im.width * z * k, im.height * z * k);
    g.restore();
    g.filter = 'none';
    if (o.logo && !part && !['id', 'proof', 'poster'].includes(o.layout)) {
      const L0 = o.logo, w = Math.min(s.w, s.h) * o.logoSize / 100, h = w * L0.height / L0.width, m = Math.min(s.w, s.h) * 0.04, at = o.logoAt;
      const x = at === 'c' ? s.x + (s.w - w) / 2 : at[1] === 'r' ? s.x + s.w - w - m : s.x + m, y = at === 'c' ? s.y + (s.h - h) / 2 : at[0] === 'b' ? s.y + s.h - h - m : s.y + m;
      g.globalAlpha = at === 'c' ? 0.28 : 0.92; g.drawImage(L0, x * k, y * k, w * k, h * k); g.globalAlpha = 1;
    }
    if (s.cap) { g.fillStyle = '#222'; g.font = `${2.7 * k}px system-ui, sans-serif`; g.textAlign = 'center'; g.textBaseline = 'top'; g.fillText(p.name.slice(0, 34), (s.x + s.w / 2) * k, (s.y + s.h + 1) * k, s.w * k); }
    if (s.card) {
      const t = o.names ? p.name.replace(/\.[^.]+$/, '') : o.caption, c = s.card, free = c.y + c.h - s.y - s.h;
      if (t) { const font = (z) => `${z * k}px "Segoe Print", "Bradley Hand", "Noteworthy", "Comic Sans MS", cursive, sans-serif`; g.fillStyle = '#2b2b2b'; g.textAlign = 'center'; g.textBaseline = 'middle'; const z = Math.min(8, free * 0.42); g.font = font(z); g.font = font(z * Math.min(1, s.w * k / Math.max(1, g.measureText(t).width))); g.fillText(t, (s.x + s.w / 2) * k, (s.y + s.h + free / 2) * k); }
    }
    if (guides && o.layout === 'id') {
      // Guida del viso: ovale con l'altezza giusta. Non si stampa.
      const [a, b] = o.id[4], f = (a + b) / 2; g.strokeStyle = 'rgba(0,95,184,.85)'; g.lineWidth = Math.max(1, .3 * k); g.setLineDash([1.4 * k, 1 * k]);
      g.beginPath(); g.ellipse((s.x + s.w / 2) * k, (s.y + s.h * .09 + f / 2) * k, f * .36 * k, f / 2 * k, 0, 0, 7); g.stroke(); g.setLineDash([]);
    }
    if (guides && sel === p) { g.strokeStyle = '#ff9500'; g.lineWidth = Math.max(2, .5 * k); g.strokeRect(s.x * k + 1, s.y * k + 1, s.w * k - 2, s.h * k - 2); }
  }
  if (o.frame > 0 && o.layout === 'one') { const s = sheet.items[0].slot, f = o.frame; g.strokeStyle = o.frameColor; g.lineWidth = f * k; g.strokeRect((s.x + f / 2) * k, (s.y + f / 2) * k, (s.w - f) * k, (s.h - f) * k); }
  if (sheet.month && sheet.at) drawMonth(g, sheet.month, sheet.at, k, o.ink);
  if (sheet.strips) {
    g.fillStyle = o.ink || '#333'; g.textAlign = 'center'; g.textBaseline = 'middle';
    // Una o due righe, rimpicciolite se non ci stanno.
    const lines = (o.caption || '').split('\n').slice(0, 2), room = (sheet.sw - 6) * k;
    lines.forEach((t, j) => {
      const mm = lines.length > 1 ? [5, 3.4][j] : 4.6; const font = (z) => `600 ${z * k}px "Segoe UI", system-ui, sans-serif`;
      g.font = font(mm); g.font = font(mm * Math.min(1, room / Math.max(1, g.measureText(t).width)));
      for (let i = 0; i < sheet.strips; i++) g.fillText(t, (i + .5) * sheet.sw * k, (sheet.h - sheet.cap / 2 + (lines.length > 1 ? [-2.6, 2.8][j] : 0) - (lines.length > 1 ? 0.6 : 0)) * k);
    });
  } else if (o.caption && sheet.footer) {
    const font = (z) => `600 ${z * k}px "Segoe UI", system-ui, sans-serif`; g.fillStyle = o.ink || '#333'; g.textAlign = 'center'; g.textBaseline = 'middle';
    g.font = font(6); g.font = font(6 * Math.min(1, (sheet.w - 12) * k / Math.max(1, g.measureText(o.caption).width))); g.fillText(o.caption, sheet.w / 2 * k, (sheet.h - (o.border || 0) / 2 - sheet.footer / 2) * k);
  } else if (o.caption && o.layout === 'one' && o.capAt) {
    const s = sheet.items[0].slot, z = o.capSize, low = under(o), font = (q) => `600 ${q * k}px "Segoe UI", system-ui, sans-serif`, foot = sheet.h - s.y - s.h, m = z * .7 + (o.frame || 0);
    g.font = font(z); g.font = font(z * Math.min(1, (s.w - 2 * m) * k / Math.max(1, g.measureText(o.caption).width))); g.lineJoin = 'round'; g.lineWidth = .16 * z * k; g.fillStyle = o.capColor;
    g.textAlign = low || o.capAt === 'bc' ? 'center' : o.capAt === 'bl' ? 'left' : 'right'; g.textBaseline = low ? 'middle' : 'bottom'; const x = low || o.capAt === 'bc' ? s.x + s.w / 2 : o.capAt === 'bl' ? s.x + m : s.x + s.w - m, y = low ? s.y + s.h + foot / 2 : s.y + s.h - m;
    // Sulla foto un filo scuro o chiaro la fa leggere; sul bordo no, ma mai dello stesso colore.
    if (!low) { g.strokeStyle = lightOf(o.capColor) ? 'rgba(0,0,0,.55)' : 'rgba(255,255,255,.6)'; g.strokeText(o.caption, x * k, y * k); } else if (lightOf(o.capColor) === lightOf(o.bg)) g.fillStyle = lightOf(o.bg) ? '#222' : '#fff';
    g.fillText(o.caption, x * k, y * k);
  } else if (o.caption && o.layout === 'one') {
    g.font = `600 ${4.2 * k}px "Segoe UI", system-ui, sans-serif`; g.textAlign = 'right'; g.textBaseline = 'bottom'; g.lineWidth = .7 * k; g.strokeStyle = 'rgba(0,0,0,.55)'; g.fillStyle = '#fff'; g.lineJoin = 'round';
    const b = (o.border || 0) + 4; g.strokeText(o.caption, (sheet.w - b) * k, (sheet.h - b) * k); g.fillText(o.caption, (sheet.w - b) * k, (sheet.h - b) * k);
  }
  if (o.cut && (sheet.marks || sheet.strips || sheet.poster)) {
    g.strokeStyle = '#777'; g.lineWidth = Math.max(1, .12 * k); const line = (a, b, c, d) => { g.beginPath(); g.moveTo(a * k, b * k); g.lineTo(c * k, d * k); g.stroke(); };
    if (sheet.strips) for (let i = 1; i < sheet.strips; i++) line(i * sheet.sw, 0, i * sheet.sw, sheet.h);
    else if (sheet.marks && o.layout !== 'pola') for (const { slot: s } of sheet.items) for (const [x, y, a, b] of [[s.x, s.y, -1, -1], [s.x + s.w, s.y, 1, -1], [s.x, s.y + s.h, -1, 1], [s.x + s.w, s.y + s.h, 1, 1]]) { line(x + a * .4, y, x + a * 2, y); line(x, y + b * .4, x, y + b * 2); }
  }
  g.restore();
}

// Correzione delle misure: le stampanti senza bordi ingrandiscono un poco.
function scaled(sheet, pct) {
  const f = 100 / pct; if (Math.abs(f - 1) < 1e-4) return sheet;
  const t = (s) => ({ ...s, x: sheet.w / 2 + (s.x - sheet.w / 2) * f, y: sheet.h / 2 + (s.y - sheet.h / 2) * f, w: s.w * f, h: s.h * f, ...(s.card ? { card: t(s.card) } : {}) });
  return { ...sheet, items: sheet.items.map((i) => ({ ...i, slot: t(i.slot) })) };
}

// «Migliora»: la correzione la fa LanUSB su questo PC (improve.rs). Per ogni foto
// si decide una volta sola, sull'anteprima; la stampa usa la stessa.
const BETTER = () => [['', L('Spento', 'Off')], ['light', L('Leggero', 'Gentle')], ['normal', L('Normale', 'Normal')], ['strong', L('Forte', 'Strong')]];
const DOSES = { light: 0.6, normal: 1, strong: 1.35 };
/** Il livello salvato: prima della 0.4.18 era acceso o spento. */
const levelOf = (v, def) => (v === true ? 'normal' : v === undefined || v === null ? def : DOSES[v] ? v : '');
/** Che cosa ha riconosciuto «Migliora» in una foto, in una riga. */
function seenText(plan) {
  let p; try { p = JSON.parse(plan); } catch { return ''; }
  const names = { night: L('notte', 'night'), sunset: L('tramonto', 'sunset'), backlight: L('controluce', 'backlight'), flash: L('flash forte', 'strong flash'), snow: L('fondo chiaro', 'light background'), dark: L('foto scura', 'dark photo'), bright: L('foto troppo chiara', 'photo too bright'), haze: L('foto velata', 'hazy photo'), cast: L('luce colorata', 'coloured light'), bw: L('bianco e nero', 'black and white') };
  const n = (p.faces || []).length, l = [...(n ? [n === 1 ? L('una persona', 'one person') : L(`${n} persone`, `${n} people`)] : []), ...(p.scene || []).map((s) => names[s]).filter(Boolean)];
  return l.length ? `${L('Riconosciuto', 'Recognised')}: ${l.join(', ')}.` : L('Foto già a posto: cambia poco.', 'This photo is already fine: little changes.');
}
async function improvePhoto(im, level, plan, paper = null) {
  const k = Math.min(1, Math.sqrt(60e6 / (im.width * im.height))), c = document.createElement('canvas'), w = c.width = Math.round(im.width * k), h = c.height = Math.round(im.height * k);
  const g = c.getContext('2d', { willReadFrequently: true }); g.imageSmoothingQuality = 'high'; g.drawImage(im, 0, 0, w, h);
  const r = await fetch(`/api/improve?w=${w}&h=${h}&dose=${DOSES[level]}${plan ? `&plan=${enc(plan)}` : ''}${paper && paper.finish ? `&finish=${paper.finish}` : ''}${paper && paper.black != null ? `&black=${paper.black}` : ''}${paper && paper.table ? '&table=1' : ''}`, { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/octet-stream' }, body: new Blob([...(paper && paper.table ? [paper.table] : []), g.getImageData(0, 0, w, h).data]) });
  if (!r.ok) throw new Error(L('foto non migliorata', 'photo not improved'));
  return { level, plan: r.headers.get('x-plan'), im: await createImageBitmap(new ImageData(new Uint8ClampedArray(await r.arrayBuffer()), w, h)) };
}

// Il righello del foglio di prova: la decina di millimetri che ci sta.
const rulerFor = (mm) => Math.max(10, Math.floor((mm - 2 * Math.max(8, mm * 0.06) - 8) / 10) * 10);

/** Formati pronti per le stampanti a rotolo (Epson SureLab, Fujifilm DX): prima
 * quelli del rotolo montato. Se il driver ne ha uno uguale si usa il suo nome.
 * `near`: la larghezza che c'era l'ultima volta, se la stampante adesso non risponde. */
function rollPapers(c, roll, near = 0) {
  if (!c.roll && !roll) return [];
  const on = roll ? roll.width_mm : near;
  const out = [], lim = c.limits || [0, 89, 0, 1000], fin = roll ? finishText(roll.finish).toLowerCase() : '';
  const widths = Object.keys(ROLLS).map(Number).filter((w) => (w === 89 ? on === 89 : w >= lim[0] - 1 && (!lim[2] || w <= lim[2] + 1))).sort((a, b) => (b === on) - (a === on) || a - b);
  for (const w of widths) {
    const here = w === on, seen = new Set(), group = here && roll ? L(`Rotolo montato: ${fin} ${cm(w)} cm`, `Loaded roll: ${fin} ${cm(w)} cm`) : L(`Rotolo da ${cm(w)} cm`, `${cm(w)} cm roll`);
    for (const f of ROLLS[w]) {
      const [len, trim, kind] = f; if (kind === 'gloss' && here && roll && roll.finish !== 'gloss') continue;
      const id = `r${w}-${len}-${trim || 0}${kind === 'pola' ? 'p' : ''}`; if (seen.has(id)) continue; seen.add(id);
      const same = len && c.papers.find((p) => Math.abs(p.w_mm - w) < .7 && Math.abs(p.h_mm - len) < .7);
      out.push({ id, roll: w, here, off: !!roll && !here, group, name: len ? (same ? same.name : `mm:${w}x${len}`) : '', w, h: len, trim: kind === 'pola' ? 0 : trim || 0, pola: kind === 'pola', free: !len, min: Math.max(89, Math.round(lim[1] || 0)), max: Math.min(1000, Math.round(lim[3] || 1000)),
        label: `${formatName(w, f)}${len ? ' cm' : ''}${kind === 'pola' ? ' Polaroid' : trim ? L(' da rifilare', ' to trim') : ''}${kind === 'gloss' && !here ? L(' (solo lucida)', ' (glossy only)') : ''}` });
    }
  }
  return out;
}

/** Foglio di prova della misura della carta: colori, grigi, nitidezza, righelli e bordi. */
async function testSheet(name, paper) {
  const w = paper.w, h = paper.h, k = Math.min(300 / 25.4, Math.sqrt(60e6 / (w * h))), c = canvasOf(Math.round(w * k), Math.round(h * k)), g = c.getContext('2d'), small = Math.min(w, h);
  g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.scale(c.width / w, c.height / h);
  const fs = Math.max(1.7, Math.min(5, small * 0.026)), text = (t, x, y, px = fs, al = 'left', bold = false, col = '#000') => { g.fillStyle = col; g.textAlign = al; g.font = `${bold ? 700 : 400} ${px}px system-ui, "Segoe UI", sans-serif`; g.fillText(t, x, y); };
  const box = (col, x, y, a, b) => { g.fillStyle = col; g.fillRect(x, y, a, b); };
  // Bordi: il primo numero che si legge intero dice quanti millimetri sono stati tagliati.
  g.lineWidth = 0.15; g.strokeStyle = '#000';
  for (let i = 1; i <= 5; i++) { g.strokeStyle = i === 5 ? '#000' : '#888'; g.strokeRect(i, i, w - 2 * i, h - 2 * i); }
  for (let i = 1; i <= 5; i++) { const f = Math.min(1.7, fs), a = w / 2 + (i - 3) * 4, b = h / 2 + (i - 3) * 4; box('#fff', a - 0.8, i - 0.75, 1.6, 1.5); text(i, a, i + 0.55, f, 'center'); box('#fff', a - 0.8, h - i - 0.75, 1.6, 1.5); text(i, a, h - i + 0.55, f, 'center'); box('#fff', i - 0.6, b - 0.9, 1.2, 1.8); text(i, i, b + 0.6, f, 'center'); box('#fff', w - i - 0.6, b - 0.9, 1.2, 1.8); text(i, w - i, b + 0.6, f, 'center'); }
  const mx = Math.max(8, w * 0.06), my = Math.max(8, h * 0.06), W = w - 2 * mx - 8, H = h - 2 * my; let y = my;
  const part = (f, draw) => { const a = H * f; draw(y, a * 0.86); y += a; };
  part(0.09, (t) => { text(`LanUSB · ${name}`, mx, t + fs * 1.1, fs * 1.25, 'left', true); text(`${paper.name || ''} ${num(w, 1)} × ${num(h, 1)} mm · ${new Date().toLocaleString()}`.trim(), mx, t + fs * 2.6, fs * 0.85); });
  part(0.25, (t, a) => { const cs = ['#00ffff', '#ff00ff', '#ffff00', '#ff0000', '#00ff00', '#0000ff', '#000000'], b = a / cs.length; cs.forEach((x, i) => { const l = g.createLinearGradient(mx, 0, mx + W * 0.86, 0); l.addColorStop(0, '#fff'); l.addColorStop(1, x); g.fillStyle = l; g.fillRect(mx, t + i * b, W * 0.86, b * 0.96); box(x, mx + W * 0.87, t + i * b, W * 0.13, b * 0.96); }); });
  part(0.11, (t, a) => { for (let i = 0; i <= 20; i++) { const v = Math.round(255 - i * 12.75); box(`rgb(${v},${v},${v})`, mx + i * W / 21, t, W / 21 + 0.02, a * 0.72); if (i % 5 === 0) text(`${i * 5}%`, mx + (i + 0.5) * W / 21, t + a, fs * 0.75, 'center'); } });
  part(0.1, (t, a) => { const b = W / 12; for (let i = 0; i < 6; i++) { const v = 255 - i * 3, n = i * 6; box(`rgb(${v},${v},${v})`, mx + i * b, t, b, a * 0.72); box(`rgb(${n},${n},${n})`, mx + (6 + i) * b, t, b, a * 0.72); } g.strokeStyle = '#999'; g.strokeRect(mx, t, W / 2, a * 0.72); text(L('chiari', 'lights'), mx, t + a, fs * 0.75); text(L('scuri', 'darks'), mx + W / 2, t + a, fs * 0.75); });
  part(0.1, (t, a) => { ['#fbe3d3', '#f1c7a9', '#dba27c', '#b97a55', '#8a5434', '#4f2f1f', '#7fa7d1', '#4f7a3a'].forEach((x, i) => box(x, mx + i * W / 8, t, W / 8 - 0.4, a)); });
  part(0.12, (t, a) => { const l = g.createLinearGradient(mx, t, mx, t + a); l.addColorStop(0, '#2f6fb5'); l.addColorStop(1, '#eaf3fb'); g.fillStyle = l; g.fillRect(mx, t, W / 2 - 1, a); const q = g.createRadialGradient(mx + W * 0.75, t + a / 2, 0, mx + W * 0.75, t + a / 2, W / 4); q.addColorStop(0, '#b5b5b5'); q.addColorStop(1, '#4a4a4a'); g.fillStyle = q; g.fillRect(mx + W / 2 + 1, t, W / 2 - 1, a); });
  part(0.13, (t, a) => { const one = 1 / k, b = W / 8; g.fillStyle = '#000'; [1, 2, 3].forEach((n, j) => { const at = Math.round((mx + j * b) * k) / k, up = Math.round(t * k) / k; for (let x = 0; x < b * 0.42; x += 2 * n * one) g.fillRect(at + x, up, n * one, a); for (let v = 0; v < a; v += 2 * n * one) g.fillRect(at + b * 0.47, up + v, b * 0.42, n * one); }); let v = t; for (const pt of [4, 5, 6, 8]) { const m = pt * 0.3528; v += m * 1.25; if (v > t + a) break; text(`${pt} pt  ${L('Pranzo d’acqua fa volti sghembi', 'The quick brown fox jumps')} 0123`, mx + W * 0.4, v, m); } });
  // Righelli: di fianco si legge quanto devono misurare.
  const rule = (len, x0, y0, up) => { g.fillStyle = '#000'; for (let i = 0; i <= len; i++) { const l = i % 10 === 0 ? 3 : i % 5 === 0 ? 2.2 : 1.4; if (up) g.fillRect(x0 - l, y0 + i - 0.06, l, 0.12); else g.fillRect(x0 + i - 0.06, y0, 0.12, l); } if (up) g.fillRect(x0 - 0.12, y0 - 0.06, 0.12, len + 0.12); else g.fillRect(x0 - 0.06, y0, len + 0.12, 0.12); };
  const lh = rulerFor(w), lv = rulerFor(h); rule(lh, mx, y + 0.5, false); text(L(`↔ deve misurare ${lh} mm`, `↔ must measure ${lh} mm`), mx, y + 4.2 + fs, fs, 'left', true);
  rule(lv, w - mx, my, true); g.save(); g.translate(w - mx - 4, my + lv / 2); g.rotate(-Math.PI / 2); text(`${lv} mm`, 0, 0, fs, 'center', true); g.restore();
  return new File([await blobOf(c, 'image/png')], L('Foglio di prova.png', 'Test sheet.png'), { type: 'image/png' });
}

/** Il formato salvato con questo nome, scritto anche in un altro modo («10x15», «10 × 15»). */
const presetOf = (name) => { const k = (t) => t.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '').replace(/(\d)x(?=\d)/g, '$1'); return jsonOf('lanusb-print-presets', []).find((x) => k(x.name) === k(name)); };
/** Un logo rimpicciolito, come indirizzo da ricordare. */
async function logoOf(f) {
  const u = URL.createObjectURL(f), im = new Image(); im.src = u;
  try { await im.decode(); const W = im.naturalWidth || 800, H = im.naturalHeight || 800, k = /svg/.test(f.type) ? 1200 / Math.max(W, H) : Math.min(1, 1200 / Math.max(W, H)), c = document.createElement('canvas'); c.width = Math.round(W * k); c.height = Math.round(H * k); c.getContext('2d').drawImage(im, 0, 0, c.width, c.height); return c.toDataURL('image/png'); } finally { URL.revokeObjectURL(u); }
}
const LOGO_AT = () => [['br', L('In basso a destra', 'Bottom right')], ['bl', L('In basso a sinistra', 'Bottom left')], ['tr', L('In alto a destra', 'Top right')], ['tl', L('In alto a sinistra', 'Top left')], ['c', L('Al centro, leggero', 'Centre, faint')]];
const jsonOf = (k, def) => { try { return JSON.parse(localStorage.getItem(k)) || def; } catch (_) { return def; } };

/** Le foto di iPhone e Samsung (HEIC) il browser non le apre: le converte LanUSB. */
const isHeic = (f) => /\.hei[cf]$/i.test(f.name || '') || /^image\/hei[cf]/.test(f.type || '');
async function fromHeic(f) {
  const r = await fetch('/api/heic', { method: 'POST', credentials: 'same-origin', body: f });
  if (!r.ok) throw new Error(L('foto HEIC non leggibile', 'unreadable HEIC photo'));
  const j = new File([await r.blob()], (f.name || 'foto').replace(/\.\w+$/, '') + '.jpg', { type: 'image/jpeg', lastModified: f.lastModified });
  return Object.assign(j, { copies: f.copies });
}

/** Una foto letta: l'originale resta nel file, qui un'anteprima. */
async function loadPhoto(f) {
  if (isHeic(f)) f = await fromHeic(f);
  const b = await createImageBitmap(f), k = Math.min(1, 1500 / Math.max(b.width, b.height));
  const small = k < 1 ? await createImageBitmap(b, { resizeWidth: Math.round(b.width * k), resizeHeight: Math.round(b.height * k), resizeQuality: 'medium' }) : b, p = { file: f, name: f.name || 'foto.jpg', w: b.width, h: b.height, small, count: Math.min(200, f.copies || 1), rot: 0, zoom: 1, dx: 0, dy: 0 };
  if (small !== b) b.close(); return p;
}

/** Un foglio vero, a 300 punti per pollice o più. `cache`: foto intere già aperte. */
const EXACT = ['id', 'card', 'free', 'pola'];
async function sheetCanvas(s, o, cache, paper) {
  let k = (+o.dpi || 300) / 25.4;
  // Un poster a 600 dpi non sta in un canvas: si resta sotto i 120 megapixel.
  k = Math.min(k, 16000 / Math.max(s.w, s.h), Math.sqrt(120e6 / (s.w * s.h)));
  const c = document.createElement('canvas'); c.width = Math.round(s.w * k); c.height = Math.round(s.h * k);
  const need = new Set(s.items.map((x) => x.photo));
  for (const [p, b] of cache) if (!need.has(p)) { b.close(); cache.delete(p); }
  for (const p of need) if (!cache.has(p)) {
    // Molte foto sul foglio: bastano i pixel che si stampano.
    const slot = s.items.find((x) => x.photo === p); const px = Math.max(...s.items.filter((x) => x.photo === p).flatMap((x) => [x.slot.w, x.slot.h])) * k * p.zoom * (slot.part ? slot.part[2] : 1) * 1.6;
    const f = Math.min(1, px / Math.min(p.w, p.h)); let b = await createImageBitmap(p.file);
    const swap = (n) => { b.close(); b = n; };
    if (f < 0.7) swap(await createImageBitmap(b, { resizeWidth: Math.round(b.width * f), resizeHeight: Math.round(b.height * f), resizeQuality: 'high' }));
    if (o.auto && !p.asis) { if (!p.plan) { const t = await improvePhoto(p.small, o.auto, '', paper); p.plan = t.plan; t.im.close(); } swap((await improvePhoto(b, o.auto, p.plan, paper)).im); }
    cache.set(p, b);
  }
  // Le misure trovate con «Controllo dei colori»: attorno al centro del foglio.
  const g = c.getContext('2d'), f = c.real = sizeFix(s.w, s.h, paper, o.chart || EXACT.includes(o.layout)); g.fillStyle = o.bg || '#fff'; g.fillRect(0, 0, c.width, c.height);
  g.translate(c.width / 2, c.height / 2); g.scale(...f); g.translate(-c.width / 2, -c.height / 2);
  drawSheet(g, s, o, k, (p) => cache.get(p));
  c.dpi = k * 25.4; return c;
}

/** Tutti i formati di una stampante: del rotolo, creati in Windows, del driver. */
const photoPapers = (c, roll, near) => [...rollPapers(c, roll, near), ...(c.forms || []).map((p) => ({ name: `mm:${p.w_mm}x${p.h_mm}`, id: 'f:' + p.name, w: p.w_mm, h: p.h_mm, group: L('Formati creati in Windows', 'Sizes created in Windows'), label: `${p.name} · ${cm(p.w_mm)} × ${cm(p.h_mm)} cm` })), ...c.papers.map((p) => ({ name: p.name, w: p.w_mm, h: p.h_mm, group: c.roll ? L('Formati del driver', 'Driver sizes') : '', label: `${p.name} · ${(p.w_mm / 10).toFixed(1).replace('.', DOT)} × ${(p.h_mm / 10).toFixed(1).replace('.', DOT)} cm${p.name === c.default ? L(' (impostata adesso)', ' (set now)') : ''}` }))];

/** `o.preset`: nome del formato salvato da usare, se c'è. `file.copies`: quante.
 * `from`: foto mandate dai telefoni (`phone`) o nostre, scelte dai clienti
 * (`studio`): «Migliora» si ricorda a parte, acceso sulle prime e spento sulle altre. */
async function printStudio(d, files = [], { preset = '', from = '', chart = false, compose = '' } = {}) {
  // Una foto per pezzo di carta: Rapida e Avanzata (lab.js). Qui le composizioni.
  const kept = preset && presetOf(preset); if (kept && kept.layout !== 'one') compose = kept.layout;
  if (!chart && !compose) return photoLab(d, files, { preset, from });
  const feats = await features();
  const capsWait = feats.includes('print-caps') ? srv(`/devices/${enc(d.key)}/print-caps?client=${enc(S.me.name)}`).catch(() => null) : Promise.resolve(null);
  const known = feats.includes('print-paper');
  const supWait = SUPPLIES[d.key] && SUPPLIES[d.key].data ? Promise.resolve(SUPPLIES[d.key].data) : srv(`/devices/${enc(d.key)}/supplies`).catch(() => null);
  const memKey = `lanusb-print:${d.key}`;
  let mem = {}; try { mem = JSON.parse(localStorage.getItem(memKey) || '{}'); } catch (e) { mem = {}; }
  const o = { layout: 'one', fit: 'fill', gap: 2, border: 0, fw: 90, fh: 130, frames: 3, tiles: 2, bri: 100, con: 100, sat: 100, bw: false, cut: true, turn: true, repeat: true, caption: '', scale: 100, dpi: 300, logoAt: 'br', logoSize: 22, months: 12, per: 9, pola: 'big', names: false, ...mem, calFrom: nextMonth() };
  if (compose) o.layout = compose; o.logo = null; o.len = 0; let rib = null, caps = null, paperIs = null;
  // La carta montata: profilo, superficie e correzione dei colori. Chi migliora le foto l'aspetta un attimo.
  const paperWait = known ? paperInfo(d) : Promise.resolve(null), paperSoon = Promise.race([paperWait.catch(() => null), new Promise((r) => setTimeout(r, 6000))]);
  const autoKey = from === 'phone' ? 'autoPhone' : from === 'studio' ? 'autoStudio' : 'auto';
  o.auto = levelOf(mem[autoKey], from === 'phone' ? 'normal' : '');
  o.id = ID_SIZES.find((x) => x[0] === mem.idName) || ID_SIZES[0]; Object.assign(o, { bri: 100, con: 100, sat: 100, bw: false, caption: '' });
  let papers = PAPERS_STD().map(([name, label, w, h]) => ({ name, label, w, h }));
  o.paper = papers[0];
  const photos = []; const direct = []; let page = 0; let sel = null; let sheets = []; let sending = false;
  const sld = (n, t) => `<label>${t} <span class="meta" data-sv="${n}">${o[n]}%</span><input type="range" name="${n}" min="50" max="150" value="${o[n]}"></label>`;
  const done = dialog(`<h3>${compose ? L('Composizioni', 'Compositions') : L('Stampa foto', 'Print photos')} · ${esc(d.name)}</h3>
    <div class="studio">
      <div class="st-left">
        <label class="drop" id="st-drop"><b>${L('Trascina qui foto, cartelle o PDF', 'Drop photos, folders or PDFs here')}</b><span class="meta">${keyName(L('oppure clic per sceglierle, o incolla con Ctrl+V (JPEG, PNG, WebP; anche tante insieme)', 'or click to choose them, or paste with Ctrl+V (JPEG, PNG, WebP; many at once too)'))}</span><input type="file" id="st-files" accept="image/*,.heic,.heif,application/pdf" multiple></label>
        <div class="st-photos" id="st-photos"></div>
        <div class="st-pre" id="st-pre"></div>
        <label class="field">${compose ? L('Composizione', 'Composition') : L('Impaginazione', 'Layout')} <select name="layout">${LAYOUTS().filter(([v]) => !compose || compose === 'one' || !isLab(d) || LAB_LAYOUTS.includes(v) || v === compose).map(([v, l]) => `<option value="${v}">${esc(l)}</option>`).join('')}</select></label>
        <label class="field">${L('Carta', 'Paper')} <select name="paper"></select><span class="meta" id="st-two"></span></label>
        <div id="st-opts" class="fields"></div>
        <label class="field">${L('Qualità', 'Quality')} <select name="dpi"><option value="300">${L('Alta, 300 punti per pollice', 'High, 300 dots per inch')}</option><option value="600">${L('Massima, 600: testi, disegni, stampe piccole', 'Maximum, 600: texts, drawings, small prints')}</option></select></label>
        <label class="field">${L('Migliora le foto', 'Improve the photos')} <select name="auto">${BETTER().map(([v, t]) => `<option value="${v}" ${v === o.auto ? 'selected' : ''}>${t}</option>`).join('')}</select><span class="meta">${from === 'phone' ? L('Acceso da solo sulle foto mandate dai telefoni. L’originale resta com’è.', 'On by itself for photos sent from phones. The original stays as it is.') : L('Luce, colori, contrasto e grana, foto per foto. L’originale resta com’è.', 'Light, colours, contrast and grain, photo by photo. The original stays as it is.')}</span></label>
        <details class="more"><summary>${L('Colori', 'Colours')}</summary><div class="cam-set">${sld('bri', L('Luminosità', 'Brightness'))}${sld('con', L('Contrasto', 'Contrast'))}${sld('sat', L('Saturazione', 'Saturation'))}<label class="chk"><input type="checkbox" name="bw"> ${L('Bianco e nero', 'Black and white')}</label></div><p class="meta">${L('Il profilo colore di ogni foto (Adobe RGB, Display P3…) viene letto e i fogli partono in sRGB: il resto lo fa il driver della stampante.', 'The colour profile of each photo (Adobe RGB, Display P3…) is honoured and the sheets are sent in sRGB: the printer driver does the rest.')}</p></details>
        <details class="more"><summary>${L('Logo o firma', 'Logo or signature')}</summary><div class="st-logo"><label class="btn">${L('Scegli immagine…', 'Choose a picture…')}<input type="file" id="st-logo" accept="image/png,image/webp,image/jpeg,image/svg+xml" hidden></label><button class="btn x" type="button" id="st-logo-x" hidden>${L('Togli', 'Remove')}</button>
          <label class="field">${L('Dove', 'Where')} <select name="logoAt">${LOGO_AT().map(([v, t]) => `<option value="${v}" ${v === o.logoAt ? 'selected' : ''}>${t}</option>`).join('')}</select></label><label>${L('Grandezza', 'Size')} <span class="meta" data-sv="logoSize">${o.logoSize}%</span><input type="range" name="logoSize" min="8" max="60" value="${o.logoSize}"></label></div>
          <p class="meta">${L('Meglio un PNG con lo sfondo trasparente. Resta salvato su questo PC per le prossime stampe.', 'Best a PNG with a transparent background. It stays saved on this PC for the next prints.')}</p></details>
        <details class="more"><summary>${L('Prova e misure della stampante', 'Printer test and sizes')}</summary><p class="meta">${L('Un foglio con colori, grigi, righelli e bordi numerati, sulla carta scelta qui sopra: si vede subito se una testina è sporca, se i colori virano e quanto viene tagliato.', 'A sheet with colours, greys, rulers and numbered edges, on the paper chosen above: it shows at once a dirty head, shifted colours and how much is cut off.')}</p><button class="btn" type="button" id="st-test">${L('Prepara il foglio di prova', 'Prepare the test sheet')}</button>
          <label class="field">${L('Il righello orizzontale misura davvero (mm)', 'The horizontal ruler really measures (mm)')} <input type="number" id="st-ruler" min="5" max="2000" step="0.1"></label><p class="meta" id="st-ruler-msg"></p></details>
      </div>
      <div class="st-right">
        <div class="st-paper"><canvas id="st-view" aria-label="${L('Anteprima del foglio', 'Sheet preview')}"></canvas><p class="st-empty meta" id="st-empty">${L('Qui vedi il foglio come esce dalla stampante', 'Here you see the sheet as it comes out of the printer')}</p></div>
        <div class="st-nav"><button class="btn" type="button" id="st-prev" aria-label="${L('Foglio prima', 'Previous sheet')}">‹</button><span id="st-page" class="meta"></span><button class="btn" type="button" id="st-next" aria-label="${L('Foglio dopo', 'Next sheet')}">›</button></div>
        <div class="st-nav" id="st-cmp" hidden><button class="btn" type="button" id="st-was" aria-pressed="false">${L('Vedi com’era', 'See how it was')}</button><button class="btn" type="button" id="st-asis"></button></div>
        <div class="st-nav" id="st-pp" hidden><button class="btn" type="button" id="st-proof" aria-pressed="false"></button><label class="check" id="st-corr" hidden><input type="checkbox" checked> <span></span></label></div>
        <p class="meta" id="st-paper"></p>
        <p class="meta" id="st-tip">${L('Trascina la foto nel riquadro per spostarla, rotellina per ingrandirla.', 'Drag the photo inside its frame to move it, use the wheel to zoom it.')}</p>
      </div>
    </div>
    <p class="meta" id="st-msg" role="status"></p>
    <div class="dlg-actions"><label class="meta">${L('Copie di ogni foglio', 'Copies of each sheet')} <input type="number" name="copies" min="1" max="99" value="1" style="width:64px"></label><span class="grow"></span><button class="btn" value="" formnovalidate>${L('Annulla', 'Cancel')}</button><button class="btn" type="button" id="st-save">${L('Salva i fogli', 'Save the sheets')}</button><button class="btn p" type="button" id="st-go" disabled>${L('Stampa', 'Print')}</button></div>`, { wide: true, cls: 'dlg-studio' });
  const form = $('#dlg-form'); const view = $('#st-view'); const el = form.elements;
  const msg = (t) => { if ($('#st-msg')) $('#st-msg').textContent = t; };
  const remember = () => chart || localStorage.setItem(memKey, JSON.stringify({ dpi: o.dpi, auto: mem.auto, autoPhone: mem.autoPhone, autoStudio: mem.autoStudio, [autoKey]: o.auto, logoAt: o.logoAt, logoSize: o.logoSize, layout: o.layout, fit: o.fit, gap: o.gap, border: o.border, fw: o.fw, fh: o.fh, frames: o.frames, tiles: o.tiles, cut: o.cut, turn: o.turn, repeat: o.repeat, scale: o.scale, months: o.months, per: o.per, pola: o.pola, names: o.names, idName: o.id[0], paperName: idOf(o.paper) }));
  const idOf = (p) => p.id || p.name || p.label;
  const fillPapers = (def) => {
    const groups = [...new Set(papers.map((p) => p.group || ''))], opt = (g) => papers.map((p, i) => ((p.group || '') === g ? `<option value="${i}">${esc(p.label)}</option>` : '')).join('');
    el.paper.innerHTML = groups.map((g) => (g ? `<optgroup label="${esc(g)}">${opt(g)}</optgroup>` : opt(g))).join('');
    // Stesso formato dell'ultima volta; sul rotolo, se è cambiato, il primo di quello montato.
    const want = mem.paperName || (papers.some((p) => p.here) ? '' : def); let i = papers.findIndex((p) => idOf(p) === want); if (i >= 0 && papers[i].off) i = -1;
    if (i < 0 && papers.some((p) => p.here)) i = papers.findIndex((p) => p.here); if (i < 0) i = papers.findIndex((p) => p.name === def); if (i < 0) i = 0;
    el.paper.value = i; o.paper = papers[i];
  };
  fillPapers();
  el.layout.value = o.layout;
  el.dpi.value = String(o.dpi);
  el.dpi.onchange = () => { o.dpi = +el.dpi.value; };
  Promise.all([capsWait, supWait]).then(([c, sup]) => {
    if (!document.contains(view)) return;
    caps = c; rib = ribbonOf(sup); const roll = rollOf(sup);
    if (!c || (!c.known || !c.papers.length) && !c.roll) return;
    papers = photoPapers(c, roll);
    fillPapers(c.default); options(); draw();
  });

  function options() {
    let h0 = '';
    const num = (n, t, min, max, step = 1) => `<label class="field">${t} <input type="number" data-o="${n}" min="${min}" max="${max}" step="${step}" value="${o[n]}"></label>`;
    const chk = (n, t) => `<label class="chk"><input type="checkbox" data-o="${n}" ${o[n] ? 'checked' : ''}> ${t}</label>`;
    if (o.paper.free) h0 += `<label class="field">${L('Lunghezza mm', 'Length in mm')} <input type="number" data-o="len" min="${o.paper.min}" max="${o.paper.max}" value="${o.len || ''}" placeholder="${L('secondo la foto', 'to suit the photo')}"></label>`;
    const fit = `<label class="field">${L('Nel riquadro', 'In the frame')} <select data-o="fit"><option value="fill" ${o.fit === 'fill' ? 'selected' : ''}>${L('Riempi (ritaglia i bordi)', 'Fill (crops the edges)')}</option><option value="fit" ${o.fit === 'fit' ? 'selected' : ''}>${L('Intera (bordi bianchi)', 'Whole (white borders)')}</option></select></label>`;
    const l = o.layout; let h = h0;
    if (l === 'id') h += `<label class="field">${L('Documento', 'Document')} <select data-o="id">${ID_SIZES.map((x) => `<option value="${x[0]}" ${x === o.id ? 'selected' : ''}>${esc(x[1]())}</option>`).join('')}</select></label>`;
    if (l === 'free') h += num('fw', L('Larghezza mm', 'Width mm'), 10, 600, 0.5) + num('fh', L('Altezza mm', 'Height mm'), 10, 900, 0.5);
    if (l === 'strip') h += num('frames', L('Foto per striscia', 'Photos per strip'), 2, 6);
    if (l === 'poster') h += num('tiles', L('Fogli per lato', 'Sheets per side'), 2, 6);
    if (l === 'cal') h += `<label class="field">${L('Dal mese', 'From month')} <input type="month" data-o="calFrom" min="2000-01" max="2100-12" value="${o.calFrom}"></label>` + num('months', L('Quanti mesi', 'How many months'), 1, 24);
    if (l === 'collage') h += num('per', L('Foto per foglio, al massimo', 'Photos per sheet, at most'), 2, 40);
    if (l === 'pola') h += `<label class="field">${L('Formato', 'Size')} <select data-o="pola"><option value="big" ${o.pola === 'big' ? 'selected' : ''}>${L('Grande 88 × 107 mm', 'Large 88 × 107 mm')}</option><option value="mini" ${o.pola === 'mini' ? 'selected' : ''}>${L('Piccolo 54 × 86 mm', 'Small 54 × 86 mm')}</option></select></label>`;
    if (!['id', 'proof', 'poster', 'collage', 'pola'].includes(l)) h += fit;
    if (['one', '2', '4', '6', '9', 'cal', 'collage'].includes(l)) h += num('border', L('Bordo bianco mm', 'White border mm'), 0, 40);
    if (['2', '4', '6', '9', 'free', 'card', 'collage'].includes(l)) h += num('gap', L('Spazio tra le foto mm', 'Space between photos mm'), 0, 20);
    if (['one', 'strip', 'pola'].includes(l)) h += `<label class="field">${L('Scritta', 'Caption')} <input type="text" data-o="caption" maxlength="60" value="${esc(o.caption)}" placeholder="${L('es. data o nome', 'e.g. date or name')}"></label>`;
    if (['id', 'card', 'free'].includes(l)) h += chk('repeat', L('Riempi il foglio con la stessa foto', 'Fill the sheet with the same photo'));
    if (['2', '4', '6', '9', 'free', 'card'].includes(l)) h += chk('turn', L('Gira le foto per riempire meglio', 'Turn the photos to fill better'));
    if (l === 'pola') h += chk('names', L('Scrivi il nome del file invece della scritta', 'Write the file name instead of the caption')) + chk('cut', L('Contorno da ritagliare', 'Outline to cut along'));
    if (['id', 'card', 'free', 'strip'].includes(l)) h += chk('cut', L('Segni di taglio', 'Cut marks'));
    if (['id', 'card', 'free', 'pola'].includes(l)) h += `<label class="field" title="${L('Stampa, misura una foto con il righello: se esce più grande o più piccola scrivi qui la percentuale (es. 102)', 'Print, measure a photo with a ruler: if it comes out larger or smaller write the percentage here (e.g. 102)')}">${L('La stampante ingrandisce del %', 'The printer enlarges to %')} <input type="number" data-o="scale" min="90" max="110" step="0.1" value="${o.scale}"></label>`;
    $('#st-opts').innerHTML = h;
    $('#st-opts').querySelectorAll('[data-o]').forEach((i) => {
      i.oninput = () => {
        const n = i.dataset.o;
        if (n === 'len') { const v = +i.value; o.len = v >= +i.min && v <= +i.max ? v : 0; } else if (n === 'id') o.id = ID_SIZES.find((x) => x[0] === i.value);
        else if (i.type === 'checkbox') o[n] = i.checked;
        else if (i.type === 'number') { const v = parseFloat(i.value); if (!(v >= +i.min && v <= +i.max)) return; o[n] = v; } else o[n] = i.value;
        draw();
      };
    });
  }

  // Con le misure lette dallo scanner la percentuale scritta a mano non serve.
  const measured = (s) => { const m = paperIs && paperIs.sizes && paperIs.sizes[sizeKey(s.w, s.h)]; return !!(m && m.on); };
  let kpx = 1;
  function draw() {
    if (!document.contains(view)) return;
    const flat = o.paper.free ? { ...o, paper: { ...o.paper, h: o.len || Math.round(o.paper.w * 1.5) } } : o;
    sheets = paginate(flat, photos).map((s) => (o.paper.free && !s.media ? { ...s, media: `mm:${flat.paper.w}x${flat.paper.h}` } : s)).map((s) => scaled(s, EXACT.includes(o.layout) && !measured(s) ? o.scale : 100));
    page = Math.max(0, Math.min(page, sheets.length - 1));
    const s = sheets[page];
    $('#st-empty').hidden = !!s; view.hidden = !s;
    const n = sheets.length + direct.length;
    $('#st-go').disabled = !n || sending || (s && !s.items.length);
    $('#st-page').textContent = s ? L(`Foglio ${page + 1} di ${sheets.length}`, `Sheet ${page + 1} of ${sheets.length}`) + (s.items.length > 1 ? L(` · ${s.items.length} foto`, ` · ${s.items.length} photos`) : '') : '';
    twoNote();
    $('#st-prev').disabled = page <= 0; $('#st-next').disabled = page >= sheets.length - 1;
    if (!s) return;
    if (!s.items.length) msg(L('La misura scelta non ci sta su questa carta.', 'The chosen size does not fit on this paper.')); else if (!sending) msg('');
    const box = view.parentElement; const dpr = Math.min(2, devicePixelRatio || 1);
    const fit = Math.min((box.clientWidth - 24) / s.w, 430 / s.h);
    view.style.width = s.w * fit + 'px'; view.style.height = s.h * fit + 'px';
    view.width = Math.round(s.w * fit * dpr); view.height = Math.round(s.h * fit * dpr);
    kpx = fit; const g = view.getContext('2d'); drawSheet(g, s, o, fit * dpr, pic, { guides: true, sel });
    if (proof && paperIs && paperIs.table) g.putImageData(applyTable(g.getImageData(0, 0, view.width, view.height), paperIs.table), 0, 0);
    $('#st-cmp').hidden = !o.auto || !photos.length; const one = theOne(); $('#st-asis').hidden = !one; if (one) $('#st-asis').textContent = one.asis ? L('Migliora anche questa', 'Improve this one too') : L('Lascia questa com’è', 'Leave this one as it is');
  }
  // Nastro doppio: due foto per volta, tagliate dalla stampante. Devono essere
  // pagine dello stesso lavoro (solo con il driver di Windows).
  const twoUp = () => { const h = halfOf(rib); if (!h || !caps || !caps.custom || direct.length) return false; const a = Math.min(o.paper.w, o.paper.h), b = Math.max(o.paper.w, o.paper.h); return Math.abs(b - h[0]) < 7 && a > h[1] && a < h[2]; };
  const copiesNow = () => Math.max(1, Math.min(99, +el.copies.value || 1));
  function twoNote() {
    const n = sheets.length * copiesNow(), t = $('#st-two'); if (!t) return;
    t.textContent = o.paper.off ? L(`Nella stampante adesso c’è un altro rotolo: monta quello da ${cm(o.paper.roll)} cm.`, `Another roll is loaded right now: load the ${cm(o.paper.roll)} cm one.`) : o.paper.trim ? L(`La stampante taglia a ${cm(o.paper.roll)} cm di larghezza: ai lati si rifila seguendo i segni.`, `The printer cuts ${cm(o.paper.roll)} cm wide: trim the sides along the marks.`)
      : twoUp() ? (n % 2 ? L(`Nastro ${rib.size}: escono due foto per volta, già tagliate. Sono ${n}: con una in più non si spreca mezzo nastro.`, `Ribbon ${rib.size}: two photos at a time, already cut. There are ${n}: one more avoids wasting half a ribbon panel.`) : n ? L(`Nastro ${rib.size}: escono due foto per volta, già tagliate.`, `Ribbon ${rib.size}: two photos at a time, already cut.`) : '') : '';
  }
  el.copies.oninput = twoNote;
  // Come esce su questa carta, dal profilo colore della stampante.
  let proof = false;
  paperWait.then((r) => {
    if (!r || !document.contains(view)) return; const p = paperIs = r;
    const fix = p.fix && !chart; $('#st-pp').hidden = !p.table && !fix; $('#st-proof').hidden = !p.table; $('#st-proof').textContent = p.finish ? L(`Vedi su carta ${finishText(p.finish).toLowerCase()}`, `See on ${finishText(p.finish).toLowerCase()} paper`) : L('Vedi su carta', 'See on paper');
    $('#st-corr').hidden = !fix; $('#st-corr input').checked = p.auto_fix; $('#st-corr span').textContent = L('Correzione dei colori di questa stampante', 'Colour correction of this printer');
    $('#st-proof').onclick = () => { proof = !proof; $('#st-proof').setAttribute('aria-pressed', proof); $('#st-proof').classList.toggle('p', proof); $('#st-paper').textContent = proof ? L(`Neri e colori come li può stampare questa carta (${p.profile}). La carta vera dipende anche dalla luce.`, `Blacks and colours as this paper can print them (${p.profile}). The real sheet also depends on the light.`) : ''; draw(); };
  }).catch(() => {});
  // La foto da mostrare: migliorata appena è pronta.
  let was = false, busy = false, closed = false;
  const theOne = () => sel || (photos.length === 1 ? photos[0] : null);
  const pic = (p) => { if (!o.auto || p.asis) return p.small; if (!p.best || p.best.level !== o.auto) better(); return p.best && !was ? p.best.im : p.small; };
  const free = (p) => { p.gone = true; p.small.close(); if (p.best) p.best.im.close(); };
  async function better() {
    if (busy) return; busy = true; await paperSoon;
    try {
      for (;;) {
        const todo = photos.filter((p) => !p.asis && (!p.best || p.best.level !== o.auto)); if (closed || !o.auto || !todo.length || !document.contains(view)) break;
        if (!sending) msg(L(`Miglioro le foto… ne mancano ${todo.length}`, `Improving the photos… ${todo.length} to go`));
        const p = sel && todo.includes(sel) ? sel : todo[0], b = await improvePhoto(p.small, o.auto, p.plan, paperIs);
        if (p.gone) { b.im.close(); continue; }
        if (p.best) p.best.im.close(); p.best = b; p.plan = b.plan; thumb(photos.indexOf(p)); if (sheets[page] && sheets[page].items.some((i) => i.photo === p)) draw();
      }
      if (!sending && !closed && document.contains(view)) msg('');
    } catch (e) { if (!sending && !closed && document.contains(view)) { o.auto = ''; el.auto.value = ''; thumbs(); draw(); toast(e.message, true); } }
    busy = false;
  }
  $('#st-was').onclick = () => { was = !was; $('#st-was').setAttribute('aria-pressed', was); $('#st-was').classList.toggle('p', was); draw(); };
  $('#st-asis').onclick = () => { const p = theOne(); if (p) { p.asis = !p.asis; thumbs(); draw(); } };
  // Foglio di prova: da solo, senza correzioni né logo.
  let testing = false;
  $('#st-test').onclick = async () => {
    const f = await testSheet(d.name, o.paper); if (!document.contains(view)) return;
    photos.splice(0).forEach(free); direct.length = 0; sel = null; page = 0; testing = true;
    Object.assign(o, { layout: 'one', fit: 'fill', border: 0, bri: 100, con: 100, sat: 100, bw: false, auto: '', caption: '', logo: null }); el.layout.value = 'one'; el.auto.value = ''; el.bw.checked = false;
    for (const n of ['bri', 'con', 'sat']) { el[n].value = 100; form.querySelector(`[data-sv="${n}"]`).textContent = '100%'; }
    options(); await add([f]); msg(L('Stampalo, poi misura il righello orizzontale e scrivi il numero qui a sinistra.', 'Print it, then measure the horizontal ruler and write the number on the left.'));
  };
  $('#st-ruler').oninput = (e) => {
    const want = rulerFor(o.paper.w), v = parseFloat(e.target.value), pct = Math.round(v / want * 1000) / 10, ok = pct >= 90 && pct <= 110;
    $('#st-ruler-msg').textContent = !v ? '' : ok ? (Math.abs(pct - 100) < 0.3 ? L('Misura giusta: nessuna correzione.', 'Right size: no correction.') : L(`La stampante stampa al ${num(pct, 1)}%: fototessere e misure precise vengono corrette da adesso.`, `The printer prints at ${num(pct, 1)}%: ID photos and exact sizes are corrected from now on.`)) : L(`Su questa carta il righello è di ${want} mm: controlla la misura e la carta scelta.`, `On this paper the ruler is ${want} mm: check the measure and the chosen paper.`);
    if (!ok) return; o.scale = pct; localStorage.setItem(memKey, JSON.stringify({ ...jsonOf(memKey, {}), scale: pct })); options(); draw();
  };
  const paint = () => { cancelAnimationFrame(paint.r); paint.r = requestAnimationFrame(draw); };

  function thumb(i) {
    const p = photos[i], c = p && $(`#st-photos [data-i="${i}"] canvas`); if (!c) return;
    const im = o.auto && !p.asis && p.best ? p.best.im : p.small, g = c.getContext('2d'), k = Math.min(112 / im.width, 84 / im.height); g.clearRect(0, 0, 112, 84); g.drawImage(im, (112 - im.width * k) / 2, (84 - im.height * k) / 2, im.width * k, im.height * k);
  }
  function thumbs() {
    $('#st-photos').innerHTML = photos.map((p, i) => `<figure class="st-ph ${p === sel ? 'on' : ''}" data-i="${i}"><canvas width="112" height="84"></canvas><figcaption title="${esc(p.name)}">${esc(p.name)}</figcaption><span class="st-n"><button type="button" data-m aria-label="${L('Una in meno', 'One less')}">−</button><b>${p.count}</b><button type="button" data-p aria-label="${L('Una in più', 'One more')}">+</button><button type="button" data-r title="${L('Gira', 'Rotate')}" aria-label="${L('Gira', 'Rotate')}">↻</button><button type="button" data-x title="${L('Togli', 'Remove')}" aria-label="${L('Togli', 'Remove')}">×</button></span></figure>`).join('') + direct.map((f, i) => `<figure class="st-ph"><div class="st-raw">TIFF</div><figcaption title="${esc(f.name)}">${esc(f.name)}</figcaption><span class="st-n"><button type="button" data-dx="${i}" aria-label="${L('Togli', 'Remove')}">×</button></span></figure>`).join('');
    $('#st-photos').querySelectorAll('[data-i]').forEach((f) => {
      const p = photos[f.dataset.i]; thumb(+f.dataset.i);
      f.onclick = (e) => {
        const b = e.target.closest('button');
        if (b && b.hasAttribute('data-x')) { free(p); photos.splice(photos.indexOf(p), 1); if (sel === p) sel = null; } else if (b && b.hasAttribute('data-r')) { p.rot = (p.rot + 90) % 360; sel = p; } else if (b) p.count = Math.max(0, Math.min(200, p.count + (b.hasAttribute('data-p') ? 1 : -1)));
        else { sel = p; const at = sheets.findIndex((s) => s.items.some((i) => i.photo === p)); if (at >= 0) page = at; }
        thumbs(); draw();
      };
    });
    $('#st-photos').querySelectorAll('[data-dx]').forEach((b) => { b.onclick = () => { direct.splice(b.dataset.dx, 1); thumbs(); draw(); }; });
  }
  $('#st-photos').ctx = (t) => { const f = t.closest('[data-i]'); if (!f) return null; const p = photos[f.dataset.i], b = (k) => () => { const x = $(`#st-photos [data-i="${photos.indexOf(p)}"] [data-${k}]`); if (x) x.click(); }; return [{ t: L('Una copia in più', 'One more copy'), run: b('p') }, { t: L('Una copia in meno', 'One fewer copy'), off: !p.count, run: b('m') }, { t: L('Gira', 'Rotate'), run: b('r') }, null, { t: L('Togli', 'Remove'), bad: true, run: b('x') }]; };
  async function add(list) {
    const all = [...list], no = []; let n = 0;
    await eachPicture(all, msg, async (f) => {
      if (closed || !document.contains(view)) return false;
      n++; if (!f.whole) msg(L(`Lettura delle foto… ${n} di ${Math.max(n, all.length)}`, `Reading the photos… ${n} of ${Math.max(n, all.length)}`));
      try {
        const p = await loadPhoto(f); if (closed) { p.small.close(); return false; }
        photos.push(p);
      } catch (e) { if (closed) return false; if (/tiff?$/i.test(f.name) || /tiff/.test(f.type)) direct.push(f); else no.push(f.name); }
      if (n % 4 === 0) { thumbs(); draw(); }
      return true;
    });
    unreadable(no);
    if (closed) return;
    msg(direct.length ? L('I TIFF si stampano così come sono, uno per foglio.', 'TIFF files are printed as they are, one per sheet.') : '');
    thumbs(); draw();
  }
  // Formati preferiti: impaginazione, carta e opzioni con un nome.
  const KEEP = ['layout', 'fit', 'gap', 'border', 'fw', 'fh', 'frames', 'tiles', 'cut', 'turn', 'repeat', 'scale', 'months', 'per', 'pola', 'names', 'dpi', 'auto', 'caption', 'bri', 'con', 'sat', 'bw'];
  const presets = () => jsonOf('lanusb-print-presets', []);
  function drawPresets(on = '') {
    const l = presets();
    $('#st-pre').innerHTML = l.map((x, i) => `<span class="chip-b${x.name === on ? ' on' : ''}"><button type="button" data-pr="${i}">${esc(x.name)}</button><button type="button" data-prx="${i}" title="${L('Togli questo formato', 'Remove this format')}" aria-label="${L('Togli', 'Remove')} ${esc(x.name)}">×</button></span>`).join('') + `<button type="button" class="chip-n" id="st-pre-add" title="${L('Salva impaginazione, carta e opzioni di adesso con un nome', 'Save the current layout, paper and options with a name')}">＋ ${L('Salva formato', 'Save format')}</button>`;
    $('#st-pre').querySelectorAll('[data-pr]').forEach((b) => { b.onclick = () => {
      const x = l[b.dataset.pr]; for (const k of KEEP) if (k in x && k !== 'auto') o[k] = x[k];
      if (!from && 'auto' in x) o.auto = levelOf(x.auto, '');
      o.id = ID_SIZES.find((z) => z[0] === x.idName) || o.id;
      const i = papers.findIndex((q) => (q.name || q.label) === x.paperName);
      if (i >= 0) { el.paper.value = i; o.paper = papers[i]; }
      el.layout.value = o.layout; el.dpi.value = String(o.dpi); el.auto.value = o.auto; el.bw.checked = o.bw;
      for (const n of ['bri', 'con', 'sat']) { el[n].value = o[n]; form.querySelector(`[data-sv="${n}"]`).textContent = o[n] + '%'; }
      page = 0; options(); thumbs(); draw(); drawPresets(x.name);
      if (i < 0) toast(L(`La carta «${x.paperName}» non c'è su questa stampante: controlla quella scelta`, `This printer does not have the paper “${x.paperName}”: check the chosen one`), true);
    }; });
    $('#st-pre').querySelectorAll('[data-prx]').forEach((b) => { b.onclick = () => { l.splice(b.dataset.prx, 1); localStorage.setItem('lanusb-print-presets', JSON.stringify(l)); drawPresets(); }; });
    $('#st-pre-add').onclick = () => {
      const box = $('#st-pre'); box.innerHTML = `<input type="text" id="st-pre-n" maxlength="30" placeholder="${L('Nome, es. Fototessere DNP', 'Name, e.g. ID photos DNP')}"><button type="button" class="btn p" id="st-pre-ok">${L('Salva', 'Save')}</button>`;
      const n = $('#st-pre-n'); n.focus();
      const ok = () => { const name = n.value.trim(); if (!name) return drawPresets(); const x = { name, idName: o.id[0], paperName: o.paper.name || o.paper.label }; for (const k of KEEP) x[k] = o[k]; localStorage.setItem('lanusb-print-presets', JSON.stringify([...presets().filter((q) => q.name !== name), x].slice(-24))); drawPresets(name); };
      $('#st-pre-ok').onclick = ok; n.onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); ok(); } else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); drawPresets(); } };
    };
  }
  // Logo: rimpicciolito e tenuto su questo PC.
  async function setLogo(src) {
    o.logo = null;
    if (src) { const im = new Image(); im.src = src; try { await im.decode(); o.logo = im; } catch (_) { toast(L('Immagine non leggibile', 'Unreadable image'), true); } }
    if (!document.contains(view)) return;
    $('#st-logo-x').hidden = !o.logo; draw();
  }
  $('#st-logo').onchange = async (e) => {
    const f = e.target.files[0]; e.target.value = ''; if (!f) return;
    try {
      const src = await logoOf(f); try { localStorage.setItem('lanusb-print-logo', src); } catch (_) { toast(L('Logo troppo grande per essere ricordato: vale solo adesso', 'Logo too big to be remembered: it only counts now')); }
      await setLogo(src);
    } catch (_) { toast(L('Immagine non leggibile', 'Unreadable image'), true); }
  };
  $('#st-logo-x').onclick = () => { localStorage.removeItem('lanusb-print-logo'); setLogo(null); };
  el.logoAt.onchange = () => { o.logoAt = el.logoAt.value; draw(); };
  el.logoSize.oninput = () => { o.logoSize = +el.logoSize.value; form.querySelector('[data-sv="logoSize"]').textContent = o.logoSize + '%'; paint(); };
  el.auto.onchange = () => { o.auto = el.auto.value; thumbs(); draw(); };
  drawPresets(); if (localStorage.getItem('lanusb-print-logo')) setLogo(localStorage.getItem('lanusb-print-logo'));
  if (preset) capsWait.then(() => {
    if (!document.contains(view)) return;
    const kn = presetOf(preset), i = kn ? presets().findIndex((x) => x.name === kn.name) : -1, b = i >= 0 && $(`#st-pre [data-pr="${i}"]`);
    if (b) { b.click(); msg(L(`Formato «${preset}» impostato.`, `Format “${preset}” set.`)); } else msg(L(`Ordinate in «${preset}»: scegli carta e impaginazione. Se le salvi con «Salva formato» con questo nome, la prossima volta si impostano da sole.`, `Ordered as “${preset}”: choose paper and layout. If you save them with “Save format” under this name, next time they are set by themselves.`));
  });
  // Foto copiate (Ctrl+C da qualunque programma, anche su un altro PC).
  const paste = (e) => { const f = [...(e.clipboardData ? e.clipboardData.files : [])].filter((x) => /^image\//.test(x.type)); if (f.length) { e.preventDefault(); add(f.map((x, i) => (x.name && x.name !== 'image.png' ? x : new File([x], L('incollata', 'pasted') + (photos.length + i + 1) + '.png', { type: x.type })))); } };
  document.addEventListener('paste', paste);
  $('#st-files').onchange = (e) => { add(e.target.files); e.target.value = ''; };
  const drop = $('#dlg'); const over = (e) => { e.preventDefault(); $('#st-drop').classList.toggle('over', e.type === 'dragover'); };
  drop.ondragover = over; drop.ondragleave = over; drop.ondrop = (e) => { over(e); dropped(e.dataTransfer).then(add); };
  el.layout.onchange = () => { o.layout = el.layout.value; page = 0; options(); draw(); };
  el.paper.onchange = () => { o.paper = papers[el.paper.value]; options(); draw(); };
  for (const n of ['bri', 'con', 'sat']) el[n].oninput = () => { o[n] = +el[n].value; form.querySelector(`[data-sv="${n}"]`).textContent = o[n] + '%'; paint(); };
  el.bw.onchange = () => { o.bw = el.bw.checked; draw(); };
  $('#st-prev').onclick = () => { page--; draw(); }; $('#st-next').onclick = () => { page++; draw(); };
  // Spostare e ingrandire la foto dentro il suo riquadro.
  const hit = (e) => { const r = view.getBoundingClientRect(); const x = (e.clientX - r.left) / kpx, y = (e.clientY - r.top) / kpx; const s = sheets[page]; return s && s.items.find(({ slot: q }) => x >= q.x && x <= q.x + q.w && y >= q.y && y <= q.y + q.h); };
  let drag = null;
  view.onpointerdown = (e) => { const h = hit(e); if (!h) return; if (sel !== h.photo) { sel = h.photo; thumbs(); } drag = { h, x: e.clientX, y: e.clientY, dx: sel.dx, dy: sel.dy }; view.setPointerCapture(e.pointerId); draw(); };
  view.onpointermove = (e) => {
    if (!drag || (o.fit === 'fit' && !['collage', 'pola'].includes(o.layout))) return; const { h } = drag; const n = h.part ? h.part[2] : 1; const p = h.photo;
    const pr = ratio(p); const W = h.slot.w * n, H = h.slot.h * n; const z = pr > W / H ? H : W / pr; // altezza della foto che riempie
    const ox = Math.max(0.01, (z * pr * p.zoom - W) / 2), oy = Math.max(0.01, (z * p.zoom - H) / 2); const lim = (v) => Math.max(-1, Math.min(1, v));
    p.dx = lim(drag.dx + (e.clientX - drag.x) / kpx / ox); p.dy = lim(drag.dy + (e.clientY - drag.y) / kpx / oy); paint();
  };
  view.onpointerup = view.onpointercancel = () => { drag = null; };
  view.onwheel = (e) => { const h = hit(e); if (!h) return; e.preventDefault(); sel = h.photo; sel.zoom = Math.max(1, Math.min(6, sel.zoom * Math.exp(-e.deltaY * 0.0015))); paint(); };

  // Fogli veri a 300 o 600 dpi: una foto intera in memoria alla volta (o poche).
  async function paintSheet(i, cache) {
    const s = sheets[i], c = await sheetCanvas(s, o, cache, paperIs); if (chart) { const { slot, photo: p } = s.items[0]; sheet1 = { key: sizeKey(s.w, s.h), k: Math.min(slot.w / p.w, slot.h / p.h), fix: c.real }; }
    return c;
  }
  async function render(i, cache) {
    const c = await paintSheet(i, cache); return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error(L('foglio non creato', 'sheet not created')))), 'image/jpeg', +o.dpi > 300 ? 1 : 0.97));
  }
  const title = (i) => { const s = sheets[i]; const base = fixName((s.items[0] ? s.items[0].photo.name : 'foto').replace(/\.[^.]+$/, '')); return s.at ? `${L('calendario', 'calendar')}-${s.at.getFullYear()}-${String(s.at.getMonth() + 1).padStart(2, '0')}.jpg` : `${base}${sheets.length > 1 ? `-${i + 1}` : ''}.jpg`; };
  $('#st-save').onclick = async () => {
    const cache = new Map();
    try { for (let i = 0; i < sheets.length; i++) { msg(L(`Foglio ${i + 1} di ${sheets.length}…`, `Sheet ${i + 1} of ${sheets.length}…`)); const u = URL.createObjectURL(await render(i, cache)); downloadUrl(u, title(i)); setTimeout(() => URL.revokeObjectURL(u), 60000); } msg(L('Fogli salvati nella cartella Download', 'Sheets saved in the Downloads folder')); } catch (e) { msg(e.message); }
    cache.forEach((b) => b.close());
  };
  let result = false, sheet1 = null;
  $('#st-go').onclick = async () => {
    if (sending) return; sending = true; $('#st-go').disabled = true; if (!testing) remember();
    const copies = Math.max(1, Math.min(99, +el.copies.value || 1)); const cache = new Map(); const total = sheets.length + direct.length; let n = 0;
    const send = (blob, name, fit, media, times = copies) => sendPrint(d.key, name, { copies: times, media: media || o.paper.name || null, fit, ...(chart || testing ? { color_fix: false } : paperIs && paperIs.fix ? { color_fix: $('#st-corr input').checked } : {}) }, blob, !!chart);
    try {
      await paperSoon;
      if (twoUp() && sheets.length * copies > 1) {
        // Un lavoro con più pagine: al massimo otto immagini, le copie sono pagine.
        for (let i = 0; i < sheets.length;) {
          const images = [], pages = []; let bytes = 0;
          while (i < sheets.length && images.length < 8 && bytes < 90e6 && (pages.length + copies <= 100 || !pages.length)) { msg(L(`Preparo la foto ${++n} di ${total}…`, `Preparing photo ${n} of ${total}…`)); const c = await paintSheet(i++, cache); bytes += c.width * c.height * 3; for (let k = 0; k < copies; k++) pages.push(images.length); images.push(c); }
          if (!document.contains(view) || !$('#dlg').open) throw new Error(L('invio interrotto', 'sending stopped'));
          // Dispari in mezzo alla serie: l'ultima passa al lavoro dopo, in coppia.
          if (pages.length % 2 && i < sheets.length && copies === 1 && pages.length > 1) { pages.pop(); images.pop(); i--; n--; }
          msg(L(`Invio di ${pages.length} foto…`, `Sending ${pages.length} photos…`)); await send(tiffOf(images, pages, images[0].dpi), title(i - 1).replace(/\.jpg$/, '.tif'), 'fill', null, 1);
        }
      } else for (let i = 0; i < sheets.length; i++) { msg(L(`Invio del foglio ${++n} di ${total}…`, `Sending sheet ${n} of ${total}…`)); const b = await render(i, cache); if (!document.contains(view) || !$('#dlg').open) throw new Error(L('invio interrotto', 'sending stopped')); await send(b, title(i), 'fill', sheets[i].media); }
      for (const f of direct) { msg(L(`Invio del foglio ${++n} di ${total}…`, `Sending sheet ${n} of ${total}…`)); await send(f, fixName(f.name), o.fit, o.paper.free ? `mm:${o.paper.w}x${o.len || Math.round(o.paper.w * 1.5)}` : null); }
      result = true; toast(total === 1 ? L('Foto in coda di stampa', 'Photo queued for printing') : L(`${total} fogli in coda di stampa`, `${total} sheets queued for printing`)); closeDialog('ok');
    } catch (e) { sending = false; msg(L('Non inviata: ', 'Not sent: ') + e.message + (n > 1 ? L(` (i primi ${n - 1} fogli sono già in coda)`, ` (the first ${n - 1} sheets are already queued)`) : '')); $('#st-go').disabled = false; }
    cache.forEach((b) => b.close());
  };
  if (chart) { testing = true; Object.assign(o, { chart: true, layout: 'one', fit: 'fit', border: 0, bw: false, auto: '', caption: '', logo: null }); el.layout.value = 'one'; el.auto.value = ''; }
  options(); draw();
  if (files.length) add(files);
  await done;
  document.removeEventListener('paste', paste);
  drop.ondragover = drop.ondragleave = drop.ondrop = null;
  closed = true; photos.splice(0).forEach(free);
  if (result && !chart) { location.hash = '#/attivita'; if (!from) tuckAway(); }
  return chart ? result && sheet1 : result;
}
