// LanUSB: «Stampa foto». Due modi, un clic per passare dall'uno all'altro.
// Rapida: i pulsanti (carta e formato, Adatta, velocità, tipo carta, Migliora) e le
// foto, ognuna con il suo «Adatta» e le sue copie. Avanzata: la foto grande e
// tutte le impostazioni, comprese quelle che offre il driver della stampante.
// Ogni pezzo di carta è una foto; più foto insieme stanno in studio.js.
'use strict';

const LAB_MODELS = new Set('dnp surelab kodak68 kodak69 photo_printer lab_printer canon_selphy mitsubishi_photo citizen_photo hiti_photo sinfonia_photo fuji_lab'.split(' '));
const isLab = (d) => LAB_MODELS.has(M3.which(d)) || !!(SUPPLIES[d.key] && SUPPLIES[d.key].data && SUPPLIES[d.key].data.paper);
const LAB_LAYOUTS = ['id', 'strip', 'collage', 'pola', 'cal', 'proof', 'card'];
// Formati da negozio: il driver ne dà di un poco più grandi, per l'abbondanza.
const LAB_NAMES = [[89, 127, '9×13'], [102, 152, '10×15'], [127, 178, '13×18'], [152, 203, '15×20'], [152, 229, '15×23'], [203, 254, '20×25'], [203, 305, '20×30'], [152, 152, '15×15'], [127, 127, '13×13'], [203, 203, '20×20'], [102, 102, '10×10'], [89, 89, '9×9'], [102, 180, '10×18'], [102, 203, '10×20'], [127, 190, '13×19'], [127, 169, '13×17'], [178, 203, '18×20'], [210, 297, 'A4']];
/** Sul rotolo il primo numero è la larghezza del rotolo («15×10»), come lo si
 * vede uscire; sugli altri il lato corto. */
function labName(p) {
  if (p.free || !p.h) return L(`${cm(p.w)} a misura`, `${cm(p.w)} custom length`);
  if (p.pola) return `Polaroid ${cm(p.w)}×${cm(p.h)}`;
  const a = p.trim || p.w, x = Math.min(a, p.h), y = Math.max(a, p.h), k = LAB_NAMES.find(([w, h]) => Math.abs(w - x) < 7 && Math.abs(h - y) < 7 && Math.abs((w / h) / (x / y) - 1) < .04);
  const n = k ? k[2] : `${cm(x)}×${cm(y)}`;
  return p.roll && a > p.h ? n.split('×').reverse().join('×') : n;
}
// Dal più stampato: l'ordine dei formati quando la carta è in nastri o fogli.
const LAB_FIRST = ['10×15', '15×20', '15×23', '13×18', '20×30', '20×25', '15×15', '20×20', '13×13', '9×13'];
const LAB_TOP = 6;
/** Formati da mostrare subito, dal più stampato: quelli che escono con la carta
 * o il nastro montati. Tutti gli altri stanno nel menu. */
function labReady(papers, roll, rib) {
  let l;
  if (papers.some((p) => p.here)) l = papers.filter((p) => p.here && !p.pola && !p.free && !p.trim);
  else {
    const size = rib && /^(\d+)×(\d+)$/.exec(rib.size || ''), max = size ? [size[1] * 10 + 10, size[2] * 10 + 10] : [215, 312];
    // Due foto uguali sullo stesso formato («6x4 x2») non servono: alle coppie pensa LanUSB.
    l = papers.filter((p) => { const a = Math.min(p.w, p.h), b = Math.max(p.w, p.h); return !p.off && !p.free && !p.pola && a >= 85 && a <= max[0] && b <= max[1] && !/[x×*]\s*[2-9]\s*\)?$/i.test(p.name.replace(/\(\d+[x×][\d.]+\)/, '')); });
    // Il nastro ha la sua larghezza (13, 15 o 20): un 10×15 non esce da quello del 13×18.
    const wide = size && [1, 2].map((i) => [127, 152, 203].find((w) => Math.abs(w - size[i] * 10) < 8)).find(Boolean), fits = wide ? l.filter((p) => Math.abs(p.w - wide) < 10 || Math.abs(p.h - wide) < 10) : [];
    const at = (p) => { const n = labName(p), i = LAB_FIRST.indexOf(n); return (i < 0 ? 99 : i) + (wide === 203 && !n.startsWith('20') ? 100 : 0); };
    l = (fits.length ? fits : l).map((p, i) => [p, at(p), i]).sort((a, b) => a[1] - b[1] || a[2] - b[2]).map((x) => x[0]);
  }
  const seen = new Set(); return l.filter((p) => { const n = labName(p); if (seen.has(n)) return false; seen.add(n); return true; }).slice(0, LAB_TOP);
}
/** Finitura detta dal nome che il driver dà alla carta («… Luster [Family]»). */
const labFinish = (t) => (/semi.?gloss|lust(er|re)|satin|pearl|silk|seta|perla/i.test(t) ? 'satin' : /gloss|lucid|brillant|glänz|brillo/i.test(t) ? 'gloss' : /matt|opac|\bmat\b/i.test(t) ? 'matte' : '');
/** La carta per «Migliora», dal nome che le dà il driver. */
const labKind = (t) => (/metal/i.test(t) ? 'metal' : /fine.?art|cotton|coton|cotone|algod|canvas|\btela\b|toile|leinwand|\brag\b|velvet|watercolou?r|hahnem/i.test(t) ? 'art' : labFinish(t) || (/plain|comune|ordinai?r|normalpapier|normaal papier|zwykły|papel (común|normal|simples)/i.test(t) ? 'plain' : ''));
const surfaceText = (k) => ({ metal: L('Metallizzata', 'Metallic'), art: L('Artistica', 'Fine art'), plain: L('Comune', 'Plain') })[k] || finishText(k);
/** Come si chiama qui una carta del driver: «Lucida», «Satinata», «Opaca» se
 * bastano a distinguerle tutte; con sei o sette tipi diversi i nomi del driver. */
function labMedia(m, c) {
  const all = m.choices.map((x) => labFinish(x.name)); return all.every(Boolean) && new Set(all).size === all.length ? finishText(labFinish(c.name)) : c.name;
}
/** «Velocità»: la qualità come la chiama il driver o, se non c'è, le sue risoluzioni dalla più svelta. */
function labSpeed(list) {
  const q = (list || []).find((x) => x.kind === 'quality') || (list || []).find((x) => x.kind === 'resolution'); if (!q) return null;
  if (q.kind === 'quality') return { ...q, choices: q.choices.map((c) => ({ ...c, note: '' })) };
  const dots = (id) => { const m = id.match(/\d+/g) || [0]; return m[0] * (m[1] || m[0]); }, l = [...q.choices].sort((a, b) => dots(a.id) - dots(b.id)), last = l.length - 1;
  return { ...q, choices: l.map((c, i) => ({ id: c.id, note: /^\d+x\d+$/.test(c.id) ? `${c.id.replace('x', ' × ')} dpi` : c.name, name: i === 0 ? L('Veloce', 'Fast') : i === last ? (last > 1 ? L('Massima qualità', 'Best quality') : L('Alta qualità', 'High quality')) : L('Normale', 'Normal') })) };
}
const dec = (v) => String(v).replace('.', DOT);
const LAB_ICON = {
  paper: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>', fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/><rect x="8" y="8" width="8" height="8" rx="1"/>',
  media: '<rect x="4" y="8" width="13" height="13" rx="1.5"/><path d="M8 8V4.5A1.5 1.5 0 0 1 9.5 3H19a1.5 1.5 0 0 1 1.5 1.5V15a1.5 1.5 0 0 1-1.5 1.5h-2M7.5 17.5l6-6"/>',
  speed: '<path d="M4 17a8 8 0 1 1 16 0"/><path d="m12 16 4-6"/>',  zone: '<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5M10.5 8v5M8 10.5h5"/>',
  foto: '<rect x="3.5" y="5" width="17" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="m5 17 5-4 3 2.5 3-3.5 4 4"/>', colore: '<path d="M12 3.500a8.5 8.5 0 1 0 0 17c1.5 0 2-1 1.5-2.2-.6-1.5.3-2.8 2-2.8h2a3 3 0 0 0 3-3c0-5-3.8-9-8.5-9z"/><path d="M8 11h.01M11 7.500h.01M15.5 8.500h.01"/>',
  bordi: '<rect x="3.5" y="3.5" width="17" height="17" rx="2"/><path d="M8.5 9h7M12 9v7"/>', driver: '<path d="M7 9V4h10v5M7 17H4.500A1.5 1.5 0 0 1 3 15.500v-5A1.5 1.5 0 0 1 4.5 9h15a1.5 1.5 0 0 1 1.5 1.500v5a1.5 1.5 0 0 1-1.5 1.500H17M7 14h10v6H7z"/>', altro: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  better: '<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 16v4M17 18h4"/>',
};
/** Ingrandimento massimo e, sopra questo numero di foto, i volti si cercano solo se lo si chiede. */
const LAB_ZOOM = 4, LAB_FACES = 30;
/** Quanto è grande la foto adattata a un riquadro, in mm, e quanto ne avanza per parte. */
function labCut(p, q) {
  const pr = ratio(p), z = (pr > q.w / q.h ? q.h : q.w / pr) * p.zoom, w = z * pr, h = z;
  return { w, h, ox: Math.max(0, (w - q.w) / 2), oy: Math.max(0, (h - q.h) / 2) };
}
/** Il punto della foto (in frazioni, già girata) che sta al centro della carta. */
const labCentre = (p, q) => { const c = labCut(p, q); return [.5 - c.ox * p.dx / c.w, .5 - c.oy * p.dy / c.h]; };
function labAim(p, q, u, v) {
  const c = labCut(p, q), lim = (n, o) => (o > .01 ? Math.max(-1, Math.min(1, n / o)) : 0);
  p.dx = lim((.5 - u) * c.w, c.ox); p.dy = lim((.5 - v) * c.h, c.oy);
}
/** Zoom tenendo fermo il punto a (mx, my) mm dal centro della carta. */
function labZoom(p, q, z, mx = 0, my = 0) {
  const a = labCut(p, q), [u, v] = labCentre(p, q); p.zoom = Math.max(1, Math.min(LAB_ZOOM, z));
  const b = labCut(p, q); labAim(p, q, u + mx / a.w - mx / b.w, v + my / a.h - my / b.h); p.mine = true;
}
/** Il taglio messo sui volti: tutti dentro con i capelli e le spalle, e un poco
 * più in alto del centro, come si inquadra un ritratto. */
function labFaces(p, q) {
  const turn = { 0: (f) => f, 90: (f) => ({ x: 1 - f.y - f.h, y: f.x, w: f.h, h: f.w }), 180: (f) => ({ x: 1 - f.x - f.w, y: 1 - f.y - f.h, w: f.w, h: f.h }), 270: (f) => ({ x: f.y, y: 1 - f.x - f.w, w: f.h, h: f.w }) }[p.rot % 360];
  // Le facce piccolissime sullo sfondo non contano, né quelle dubbie se ce n'è una sicura.
  const best = Math.max(...p.faces.map((f) => f.score)), all = p.faces.filter((f) => f.score > best - .2).map(turn), top = Math.max(...all.map((f) => f.w * f.h)), l = all.filter((f) => f.w * f.h >= top * .15), c = labCut(p, q), vw = q.w / c.w, vh = q.h / c.h;
  const x0 = Math.min(...l.map((f) => f.x - f.w * .25)), x1 = Math.max(...l.map((f) => f.x + f.w * 1.25)), y0 = Math.min(...l.map((f) => f.y - f.h * .5)), y1 = Math.max(...l.map((f) => f.y + f.h * 1.4));
  const mean = (k) => { const w = l.reduce((a, f) => a + f.w * f.h, 0); return l.reduce((a, f) => a + k(f) * f.w * f.h, 0) / w; }, keep = (v, a, b, size) => Math.min(a + size / 2, Math.max(b - size / 2, v));
  const u = x1 - x0 <= vw ? (x0 + x1) / 2 : mean((f) => f.x + f.w / 2), m = mean((f) => f.y + f.h / 2);
  labAim(p, q, u, y1 - y0 <= vh ? keep(m + vh * .08, y0, y1, vh) : m);
}
/** I volti di una foto, trovati dal programma su questo PC. */
async function labLook(p) {
  const k = Math.min(1, 640 / Math.max(p.small.width, p.small.height)), c = document.createElement('canvas'); c.width = Math.max(16, Math.round(p.small.width * k)); c.height = Math.max(16, Math.round(p.small.height * k));
  const g = c.getContext('2d', { willReadFrequently: true }); g.imageSmoothingQuality = 'high'; g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(p.small, 0, 0, c.width, c.height);
  const f = await fetch(`/api/faces?w=${c.width}&h=${c.height}`, { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/octet-stream' }, body: g.getImageData(0, 0, c.width, c.height).data });
  return f.ok ? f.json() : [];
}
/** Stesso modello: stesso driver, stessi formati, stessi colori. */
const twinOf = (a, b) => !!a.vid && a.vid === b.vid && a.pid === b.pid;
/** Smistamento della coda: questa stampante e quelle del suo gruppo, prima le uguali. */
const poolId = (x) => (x.pool ? x.pool_id || `${x.vid}:${x.pid}` : '');
const poolOf = (d) => [d, ...(d.pool ? S.devices.filter((x) => x.key !== d.key && poolId(x) === poolId(d) && x.kind === 'printer' && x.online && !holderOf(x) && servicesOf(x).includes('print')).sort((a, b) => twinOf(b, d) - twinOf(a, d)) : [])];
/** Le stesse divise per carta: chi ha la stessa sta insieme, ma modelli diversi solo se
 * lo si è chiesto (i colori cambiano un po'); se no la fa la prima. La prima è quella
 * di `d`; chi non dice che carta ha resta fuori. */
function labSources(pool, sups) {
  const raw = pool.map((d, i) => { const r = rollOf(sups[i]), w = d.pool_roll; return { d, sup: sups[i], roll: w ? (r && Math.abs(r.width_mm - w) <= 2 ? r : { width_mm: w, left_cm: null, finish: '' }) : r, rib: ribbonOf(sups[i]) }; });
  const twin = (x) => { const a = x.sup && x.sup.paper; return !!a && a.guess && !x.d.pool_roll && raw.some((y) => y !== x && y.sup && y.sup.paper && y.sup.paper.width_mm === a.width_mm && y.sup.paper.left_cm === a.left_cm); };
  const same = (a, b) => (a.roll && b.roll ? Math.abs(a.roll.width_mm - b.roll.width_mm) <= 2 && (a.roll.finish === b.roll.finish || !a.roll.finish || !b.roll.finish) : !!a.rib && !!b.rib && a.rib.size === b.rib.size);
  const add = (a, b, k) => (a && b ? { ...a, [k]: a[k] == null || b[k] == null ? null : a[k] + b[k] } : a), out = [];
  raw.forEach((x, i) => {
    if (i && (twin(x) || (!x.roll && !x.rib))) return; const s = out.find((y) => same(y, x));
    if (s && !pool[0].pool_mix && !twinOf(s.units[0], x.d)) return;
    if (s) { s.units.push(x.d); s.roll = add(s.roll, x.roll, 'left_cm'); s.rib = add(s.rib, x.rib, 'left'); } else out.push({ units: [x.d], roll: x.roll, rib: x.rib, info: null, mid: '', mate: i > 0 && !twinOf(x.d, pool[0]) });
  });
  return out;
}
const LAB_SET = ['paper', 'len', 'fit', 'orient', 'border', 'bg', 'frame', 'frameColor', 'caption', 'names', 'capAt', 'capSize', 'capColor', 'bri', 'con', 'sat', 'bw'];
const LAB_ZERO = { orient: '', border: 0, bg: '#ffffff', frame: 0, frameColor: '#000000', caption: '', names: false, capAt: 'br', capSize: 4, capColor: '#ffffff', bri: 100, con: 100, sat: 100, bw: false, len: 0 };

async function photoLab(d, files = [], { preset = '', from = '' } = {}) {
  const feats = await features(), memKey = `lanusb-lab:${d.key}`, mem = jsonOf(memKey, {});
  const capsWait = feats.includes('print-caps') ? srv(`/devices/${enc(d.key)}/print-caps?client=${enc(S.me.name)}`).catch(() => null) : Promise.resolve(null);
  const supWait = srv(`/devices/${enc(d.key)}/supplies`).catch(() => (SUPPLIES[d.key] || {}).data || null);
  const autoKey = from === 'phone' ? 'autoPhone' : from === 'studio' ? 'autoStudio' : 'auto', roller = /surelab|lab_printer/.test(M3.which(d)), photoPrinter = isLab(d);
  const o = { layout: 'one', fit: mem.fit || 'fill', ...LAB_ZERO, cut: true, logo: null, logoAt: 'br', logoSize: 22, gap: 0, auto: levelOf(mem[autoKey], from === 'phone' ? 'normal' : '') }, drv = {};
  let papers = PAPERS_STD().map(([name, label, w, h]) => ({ name, label, w, h, id: label })), caps = null, speed = null, roll = null, rib = null, paperIs = null, correct = null, sup = null, near = 0, alone = false;
  o.paper = papers[0];
  // Con lo smistamento della coda, una voce per ogni carta montata nel gruppo; se no solo la prima.
  // Di un altro modello servono anche i formati e le voci del suo driver.
  const pool = feats.includes('pool') ? poolOf(d) : [d], other = new Map(), mateDrv = {}, othersWait = Promise.all(pool.slice(1).filter((x) => !twinOf(x, d)).map((x) => srv(`/devices/${enc(x.key)}/print-caps?client=${enc(S.me.name)}`).then((c) => other.set(x.key, c)).catch(() => null))), supsWait = Promise.all(pool.slice(1).map((x) => srv(`/devices/${enc(x.key)}/supplies`).catch(() => null)));
  let sups = [], srcs = [{ units: [d], roll: null, rib: null, info: null, mid: '' }];
  const capsOf = (x) => (x.mate ? x.caps : caps), dOf = (x) => (x.mate ? x.drv : drv), linesOf = (x) => (capsOf(x) || {}).options || [], speedOf = (x) => (x.mate ? x.speed : speed);
  const srcOf = (q) => (q && srcs.includes(q.src) ? q.src : srcs[0]), srcIs = (p) => srcOf(opts(p).paper), infoOf = (p) => { const x = srcIs(p); return x === srcs[0] ? paperIs : x.info; }, profiles = new Map();
  /** La superficie della foto: il tipo di carta scelto, se no quella montata. Le
   * stampanti a nastro fanno l'opaco con la pellicola: il nero resta nero. */
  const finOf = (p) => { const x = srcIs(p), m = media(x), id = m && ((x === srcs[0] ? dOf(x)[m.key] : x.mid) || m.current), c = m && m.choices.find((z) => z.id === id), k = (c && labKind(c.name)) || (x.roll && x.roll.finish) || (infoOf(p) || {}).finish || ''; return x.rib && k === 'matte' ? 'satin' : k; };
  /** La carta con cui preparare la foto. Se non è quella montata il suo profilo si
   * chiede al server; finché non arriva basta la superficie. */
  const sheetFor = (p) => {
    const x = srcIs(p), is = infoOf(p), f = finOf(p); if (!is || !f || is.finish === f || x.rib) return is && f && is.finish !== f ? { ...is, finish: f } : is || (f ? { finish: f } : null);
    const key = `${x.units[0].key} ${f}`; if (!profiles.has(key)) { profiles.set(key, null); if (['gloss', 'satin', 'matte'].includes(f)) paperInfo(x.units[0], f).then((r) => { if (r.finish !== f || !r.table || !alive()) return; profiles.set(key, r); if (o.auto || proof) refresh(); }).catch(() => {}); }
    const r = profiles.get(key); return { ...is, finish: f, black: r ? r.black : null, table: r ? r.table : null, profile: r ? r.profile : '' };
  };
  const madeFor = (p) => { const s = sheetFor(p); return s ? `${s.finish || ''}${s.table ? '+' : ''}` : ''; };
  /** Le carte delle foto che si stampano: di solito una sola. */
  const inUse = () => [...new Set(photos.map(srcIs))], cs = () => (adv && one && now() ? srcIs(now()) : inUse()[0] || srcOf(o.paper));
  const srcName = (x) => (x.roll ? `${x.roll.finish ? finishText(x.roll.finish) : L('Rotolo', 'Roll')} ${cm(x.roll.width_mm)} cm` : x.rib ? L(`Nastro ${x.rib.size || ''}`, `Ribbon ${x.rib.size || ''}`) : L('Carta', 'Paper')), srcWho = (x) => x.units.map((u) => u.name).join(' + ');
  /** Il formato con quel nome («15×20», «20x15»): prima tra quelli pronti. */
  const byName = (t) => { const ask = /(\d+)\s*[x×]\s*(\d+)/i.exec(t || ''), key = (n) => n.replace(/[^\d×]/g, ''), kept = t && presetOf(t); return (ask && [...readyAll(), ...papers].find((q) => { const n = key(labName(q)); return n === `${ask[1]}×${ask[2]}` || n === `${ask[2]}×${ask[1]}`; })) || (kept && papers.find((q) => (q.name || q.label) === kept.paperName)) || null; };
  const readyOf = (x) => labReady(papers.filter((q) => srcOf(q) === x), x.roll, x.rib).slice(0, srcs.length < 2 ? LAB_TOP : srcs.length === 2 ? 4 : 3), readyAll = () => srcs.flatMap(readyOf);
  const photos = [], direct = [], chosen = new Set(); let sending = false, closed = false, result = false, next = null, adv = false, cur = 0, one = false, proof = false, was = false, pop = '', centre = null, tab = localStorage.getItem('lanusb-lab-tab') || 'carta', cutting = null;
  const four = (k, t) => `<button type="button" class="lab-b" data-four="${k}"><svg viewBox="0 0 24 24" aria-hidden="true">${LAB_ICON[k]}</svg><span><b>${t}</b><small data-v="${k}"></small></span></button>`;
  /** Zoom e zona: gli stessi comandi sotto la foto grande e nella finestra del taglio. */
  const zoomBar = (full) => `<div class="lab-zoom"><button type="button" data-z="out" title="${L('Rimpicciolisci', 'Zoom out')}" aria-label="${L('Rimpicciolisci', 'Zoom out')}">−</button><input type="range" data-z="at" min="100" max="${LAB_ZOOM * 100}" value="100" aria-label="${L('Ingrandimento', 'Zoom')}"><button type="button" data-z="in" title="${L('Ingrandisci', 'Zoom in')}" aria-label="${L('Ingrandisci', 'Zoom in')}">+</button><output>100%</output><i></i><button type="button" data-z="faces" title="${L('Metti il taglio sui volti', 'Put the crop on the faces')}">${L('Sui volti', 'On the faces')}</button><button type="button" data-z="mid" title="${L('Taglio al centro, senza ingrandimento', 'Crop in the centre, no zoom')}">${L('Al centro', 'Centred')}</button>${full ? `<button type="button" data-z="l" title="${L('Gira a sinistra', 'Rotate left')}" aria-label="${L('Gira a sinistra', 'Rotate left')}">↺</button><button type="button" data-z="r" title="${L('Gira a destra', 'Rotate right')}" aria-label="${L('Gira a destra', 'Rotate right')}">↻</button>` : `<button type="button" data-z="zone" title="${L('Vedi anche quello che si taglia (doppio clic sulla foto)', 'See also what is cut off (double click on the photo)')}">${L('Scegli la zona', 'Choose the area')}</button>`}</div>`;
  const here = { key: d.key, add: (l) => { if (closed || sending) return false; add(l); return true; } }; PRINT_NOW = here;
  const done = dialog(`<header class="lab-h"><div><h3>${L('Stampa foto', 'Print photos')}</h3><p class="meta" id="lab-m">${esc(d.name)}</p></div><span class="grow"></span><span class="lab-seg" role="group" aria-label="${L('Modalità', 'Mode')}"><button type="button" data-mode="">${L('Rapida', 'Quick')}</button><button type="button" data-mode="1">${L('Avanzata', 'Advanced')}</button></span></header>
    <section class="lab-four" id="lab-four">${four('paper', L('Misure e formato', 'Size and format'))}${four('fit', L('Adatta', 'Fit'))}${four('speed', L('Velocità', 'Speed'))}${four('media', L('Tipo carta', 'Paper type'))}${four('better', L('Migliora', 'Improve'))}<div class="lab-pop" id="lab-pop" hidden></div></section>
    <div class="lab-main" id="lab-main"><div class="lab-left"><div class="lab-ask" id="lab-ask" hidden></div><div class="lab-ask" id="lab-pk" hidden></div><div class="lab-stage" id="lab-stage" hidden><canvas aria-label="${L('Anteprima della stampa', 'Print preview')}"></canvas>${zoomBar('')}</div><div class="lab-grid" id="lab-grid"></div>
      <label class="drop lab-drop" id="lab-drop"><b>${L('Trascina qui foto, cartelle o PDF', 'Drop photos, folders or PDFs here')}</b><span class="meta">${L('oppure clic per sceglierle, o incolla con Ctrl+V', 'or click to choose them, or paste with Ctrl+V')}</span><input type="file" id="lab-files" accept="image/*,.heic,.heif,application/pdf" multiple></label></div><aside class="lab-side" id="lab-side" hidden></aside></div>
    <footer class="lab-f"><div><b id="lab-sum"></b><p class="meta" id="lab-msg" role="status"></p></div><span class="grow"></span><button class="btn" value="" formnovalidate>${L('Annulla', 'Cancel')}</button><button class="btn p lab-go" type="button" id="lab-go" disabled>${L('Stampa', 'Print')}</button></footer>
    <section class="lab-cut" id="lab-cut" role="group" aria-label="${L('Taglio', 'Crop')}" hidden><header><b></b><span class="meta"></span></header><canvas tabindex="0" aria-label="${L('Trascina per scegliere la zona, rotellina per lo zoom', 'Drag to choose the area, wheel to zoom')}"></canvas><footer>${zoomBar(1)}<span class="lab-cut-b"><button type="button" class="btn" data-cut="no">${L('Annulla', 'Cancel')}</button><button type="button" class="btn p" data-cut="ok">${L('Fatto', 'Done')}</button></span></footer></section>`, { wide: true, cls: 'dlg-lab' });
  const grid = $('#lab-grid'), stage = $('#lab-stage'), view = stage.querySelector('canvas'), side = $('#lab-side'), alive = () => !closed && document.contains(grid), msg = (t) => { if (alive()) $('#lab-msg').textContent = t; };
  const idOf = (p) => p.id || p.name || p.label;
  /** Bianco e nero chiesto al driver: si vede anche qui. */
  const mono = (at) => linesOf(at).some((x) => x.kind === 'color' && (/mono|gr[ae]y/i.test(dOf(at)[x.key] || '') || x.key === 'dm:color' && dOf(at)[x.key] === '1'));
  /** Quello che vale per una foto: le scelte di tutte, poi le sue. */
  const opts = (p) => { const x = { ...o, ...(p ? p.set : {}) }; if (p && x.names) x.caption = p.name.replace(/\.[^.]+$/, ''); if (mono(srcOf(x.paper))) x.bw = true; return x; };
  const sheetOf = (p) => { const s = paginate(opts(p), [Object.create(p, { count: { value: 1 } })])[0]; s.items.forEach((i) => { i.photo = p; }); return s; };
  const now = () => photos[Math.min(cur, photos.length - 1)] || null;
  const remember = () => localStorage.setItem(memKey, JSON.stringify({ ...jsonOf(memKey, {}), fit: o.fit, paper: idOf(o.paper), [autoKey]: o.auto, speed: speed ? drv[speed.key] || '' : mem.speed }));
  /** Cambia un'impostazione per tutte le foto o, in Avanzata, solo per quella che si vede. */
  function set(k, v) {
    const p = now(); if (chosen.size && LAB_SET.includes(k)) chosen.forEach((x) => { x.set[k] = v; }); else if (adv && one && p) p.set[k] = v; else { o[k] = v; const all = k !== 'paper' || photos.every((x) => x.extra); photos.forEach((x) => { if (all || !x.extra) delete x.set[k]; }); if (['fit', 'paper'].includes(k)) remember(); }
  }
  // Nastro doppio: due stampe per pannello, tagliate dalla stampante.
  const isHalf = (q) => { const x = srcOf(q), h = halfOf(x.rib); if (!h || !(capsOf(x) || {}).custom) return false; const a = Math.min(q.w, q.h), b = Math.max(q.w, q.h); return Math.abs(b - h[0]) < 7 && a > h[1] && a < h[2]; };
  /** Solo le voci diverse da come è già impostata la stampante. */
  const chosenMedia = (x = srcs[0]) => { const m = media(x), v = (y) => (y === m && x !== srcs[0] ? x.mid : dOf(x)[y.key]); return Object.fromEntries(linesOf(x).filter((y) => v(y) && v(y) !== y.current).map((y) => [y.key, v(y)])); };
  /** Il tipo di carta è di ogni rotolo, le altre voci di tutta la stampa. */
  const setDrv = (k, v) => { const m = media(), x = cs(); if (m && m.key === k && x !== srcs[0]) x.mid = v; else if (v) dOf(x)[k] = v; else delete dOf(x)[k]; };
  const dpiNow = () => { const r = ((caps && caps.options) || []).find((x) => x.kind === 'resolution'), m = r && /^(\d+)x(\d+)$/.exec(drv[r.key] || ''); return m && Math.min(+m[1], +m[2]) >= 600 ? 600 : roller ? 360 : 300; };

  // ---- i pulsanti della Rapida
  function sizeNote(p) {
    if (p.off) return L(`rotolo da ${cm(p.roll)}`, `${cm(p.roll)} roll`);
    const { roll, rib } = srcOf(p);
    if (p.trim) return L('da rifilare', 'to trim');
    if (roll && roll.left_cm != null && p.h) return `≈ ${photosLeft(roll.left_cm, p.h)}`;
    if (rib) return L(`restano ${isHalf(p) ? rib.left * 2 : rib.left}`, `${isHalf(p) ? rib.left * 2 : rib.left} left`);
    return p.free ? L('secondo la foto', 'to suit the photo') : `${cm(Math.min(p.w, p.h))}×${cm(Math.max(p.w, p.h))} cm`;
  }
  const choose = (list, opt) => [...new Set(list.map((p) => p.group || ''))].map((g) => { const r = list.filter((p) => (p.group || '') === g).map(opt).join(''); return g ? `<optgroup label="${esc(g)}">${r}</optgroup>` : r; }).join('');
  const drvOf = (x) => (x === media() && cs() !== srcs[0] ? cs().mid : dOf(cs())[x.key]) || x.current || '';
  const media = (at = cs()) => linesOf(at).find((x) => (x.kind === 'media' || x.kind === 'finish') && x.choices.length > 1);
  /** La voce del driver per la carta che la stampante dice di avere montata; con
   * più voci possibili non si tira a indovinare. */
  const loaded = (m, roll = cs().roll) => { const l = m && roll && roll.finish ? m.choices.filter((c) => labFinish(c.name) === roll.finish) : []; const low = (t) => (t || '').toLowerCase(), n = low(roll && roll.name); return (n && l.find((c) => low(c.name).startsWith(n))) || (l.length === 1 ? l[0] : null) || l.find((c) => c.id === m.current) || null; };
  function buttons() {
    const v = (k, t) => { $(`#lab-four [data-v="${k}"]`).textContent = t; }, b = (k) => $(`#lab-four [data-four="${k}"]`), on = (k, x) => { b(k).classList.toggle('on', x); b(k).setAttribute('aria-pressed', x); };
    const m = media(), mc = m && m.choices.find((c) => c.id === drvOf(m)), kinds = new Set(photos.map((p) => idOf(opts(p).paper)));
    v('paper', kinds.size > 1 ? L('formati diversi', 'different sizes') : labName(photos.length ? opts(photos[0]).paper : o.paper));
    // Il tipo di carta è già quello montato; se se ne sceglie un altro lo si dice.
    const in_ = loaded(m), other = !!in_ && !!mc && in_ !== mc; $('#lab-four').classList.toggle('five', !!m); b('media').hidden = !m; const mixed = !!m && inUse().length > 1; b('media').disabled = mixed; if (m) b('media').querySelector('b').textContent = lineName(m); b('media').classList.toggle('odd', other && !mixed);
    if (m) v('media', mixed ? L('Quella montata in ognuna', 'The one loaded in each') : !mc ? L('Come la stampante', 'As the printer is set') : other ? L(`${labMedia(m, mc)} · montata: ${labMedia(m, in_).toLowerCase()}`, `${labMedia(m, mc)} · loaded: ${labMedia(m, in_).toLowerCase()}`) : in_ ? L(`${labMedia(m, mc)} · quella montata`, `${labMedia(m, mc)} · the loaded one`) : labMedia(m, mc));
    const n = photos.filter((p) => opts(p).fit === 'fill').length, all = photos.length ? n === photos.length : o.fit === 'fill';
    v('fit', all ? L('Tutte: riempiono la carta', 'All: they fill the paper') : n ? L(`${n} su ${photos.length}`, `${n} of ${photos.length}`) : L('No: foto intere', 'No: whole photos')); on('fit', all); b('fit').classList.toggle('some', !all && n > 0);
    // Modelli diversi hanno velocità diverse: per cambiarle c'è l'Avanzata, foto per foto.
    const sp = speedOf(cs()), c = sp && sp.choices.find((x) => x.id === drvOf(sp)), each = inUse().length > 1 && inUse().some((x) => x.mate); v('speed', each ? L('Ognuna la sua', 'Each its own') : sp ? (c ? c.name : L('Come la stampante', 'As the printer is set')) : L('La decide la stampante', 'The printer decides')); b('speed').disabled = !sp || each;
    v('better', o.auto ? L('Acceso', 'On') + (o.auto === 'normal' ? '' : ` · ${BETTER().find((x) => x[0] === o.auto)[1].toLowerCase()}`) : L('Spento', 'Off')); on('better', !!o.auto);
    for (const k of ['paper', 'speed', 'media']) b(k).setAttribute('aria-expanded', pop === k);
  }
  function tiles() {
    const used = new Set((adv && one && now() ? [now()] : photos).map((p) => idOf(opts(p).paper))); if (!used.size) used.add(idOf(o.paper));
    const list = srcs.map((x) => { const l = readyOf(x), a = l.length || x !== srcs[0] ? l : papers.slice(0, 6); return [x, [...a, ...papers.filter((p) => srcOf(p) === x && used.has(idOf(p)) && !a.includes(p))]]; }), all = list.flatMap((x) => x[1]), top = Math.max(...all.map((p) => Math.max(p.w, p.h || p.w * 1.5)));
    const tile = (p) => { const w = p.trim || p.w, h = p.h || p.w * 1.5, k = 46 / top, on = used.has(idOf(p)), [sw, sh] = p.roll ? [w, h] : [Math.min(w, h), Math.max(w, h)]; return `<button type="button" class="lab-size${on ? ' on' : ''}${p.off ? ' off' : ''}" data-size="${papers.indexOf(p)}" aria-pressed="${on}"><i><s style="width:${Math.round(sw * k)}px;height:${Math.round(sh * k)}px"></s></i><b>${esc(labName(p))}</b><small>${esc(sizeNote(p))}</small></button>`; };
    return list.map(([x, l]) => `${srcs.length > 1 ? `<h5 class="lab-src">${esc(srcName(x))} <small>${esc(srcWho(x))}</small></h5>` : ''}<div class="lab-sizes">${l.map(tile).join('')}</div>`).join('') + (papers.length > all.length ? `<label class="lab-more">${L('Altri formati', 'Other sizes')} <select data-other><option value="">${L('Scegli…', 'Choose…')}</option>${choose(papers.filter((p) => !all.includes(p)), (p) => `<option value="${papers.indexOf(p)}">${esc(p.label)}</option>`)}</select></label>` : '');
  }
  const lineName = (x) => (x.kind === 'media' ? L('Tipo carta', 'Paper type') : x.kind === 'finish' ? L('Finitura', 'Finish') : x.name), nameOf = (x, c) => (x === media() ? labMedia(x, c) : c.name);
  const line = (x) => `<div class="lab-line"><span>${esc(lineName(x))}</span>${x.choices.length <= 4 ? `<span class="lab-seg">${x.choices.map((c) => `<button type="button" data-drv="${esc(x.key)}" data-id="${esc(c.id)}" class="${c.id === drvOf(x) ? 'on' : ''}" aria-pressed="${c.id === drvOf(x)}" title="${esc(c.name)}">${esc(nameOf(x, c))}</button>`).join('')}</span>` : `<select data-dsel="${esc(x.key)}">${x.current ? '' : `<option value="">${L('Come la stampante', 'As the printer is set')}</option>`}${x.choices.map((c) => `<option value="${esc(c.id)}" ${c.id === drvOf(x) ? 'selected' : ''}>${esc(c.name)}</option>`).join('')}</select>`}</div>`;
  function openPop(k) {
    pop = pop === k ? '' : k; const box = $('#lab-pop'); box.hidden = !pop; box.dataset.at = pop;
    if (pop === 'paper') box.innerHTML = tiles();
    if (pop === 'media') { const m = media(), in_ = loaded(m); box.innerHTML = `<div class="lab-sp">${m.choices.map((c) => { const n = labMedia(m, c), sub = [n === c.name ? '' : c.name, in_ === c ? L('montata adesso', 'loaded now') : ''].filter(Boolean); return `<button type="button" class="lab-size${c.id === drvOf(m) ? ' on' : ''}" data-drv="${esc(m.key)}" data-id="${esc(c.id)}" aria-pressed="${c.id === drvOf(m)}"><b>${esc(n)}</b>${sub.map((t) => `<small>${esc(t)}</small>`).join('')}</button>`; }).join('')}</div>`; }
    const speed = speedOf(cs()); if (pop === 'speed') box.innerHTML = `<div class="lab-sp">${speed.choices.map((c) => `<button type="button" class="lab-size${c.id === drvOf(speed) ? ' on' : ''}" data-drv="${esc(speed.key)}" data-id="${esc(c.id)}" aria-pressed="${c.id === drvOf(speed)}"><b>${esc(c.name)}</b>${c.note ? `<small>${esc(c.note)}</small>` : ''}</button>`).join('')}</div>`;
    buttons();
  }
  /** Clic e scelte uguali nei riquadri della Rapida e nel pannello dell'Avanzata. */
  function common(e) {
    const t = e.target, s = t.closest('[data-size]'), v = t.closest('[data-drv]');
    if (e.type === 'change') { if (t.matches('[data-other]') && t.value) set('paper', papers[t.value]); else if (t.dataset.dsel) { setDrv(t.dataset.dsel, t.value); } else return false; } else if (s) set('paper', papers[s.dataset.size]); else if (v) setDrv(v.dataset.drv, v.dataset.id); else return false;
    const id = pop; remember(); if (id) { pop = ''; openPop(id); const f = $('#lab-pop .on'); if (f) f.focus(); } refresh(); return true;
  }
  $('#lab-pop').onclick = $('#lab-pop').onchange = common;
  $('#lab-four').onclick = (e) => {
    const b = e.target.closest('[data-four]'); if (!b) return; const k = b.dataset.four;
    if (['paper', 'speed', 'media'].includes(k)) return openPop(k); openPop('');
    if (k === 'fit') set('fit', photos.length && photos.some((p) => (!chosen.size || chosen.has(p)) && opts(p).fit !== 'fill') || !photos.length && o.fit !== 'fill' ? 'fill' : 'fit');
    if (k === 'better') { o.auto = o.auto ? '' : 'normal'; photos.forEach((p) => { p.asis = false; }); remember(); }
    refresh();
  };

  // ---- le stampe
  const shown = (p) => { if (!o.auto || p.asis || was && adv && p === now()) return p.small; if (!p.best || p.best.level !== o.auto || p.best.fin !== madeFor(p)) better(); return p.best ? p.best.im : p.small; };
  /** Punti per pollice veri: sotto 150 si vede sgranata. */
  const sharp = (p) => { const q = sheetOf(p).items[0].slot, tall = p.rot % 180, w = tall ? p.h : p.w, h = tall ? p.w : p.h, f = opts(p).fit === 'fill' ? Math.min(w / q.w, h / q.h) : Math.max(w / q.w, h / q.h); return f / p.zoom * 25.4; };
  function paintCard(i) {
    const p = photos[i], f = grid.querySelector(`[data-i="${i}"]`); if (!f || !p) return;
    const c = f.querySelector('canvas'), s = sheetOf(p), box = adv ? 78 : 176, k = Math.min(box / s.w, box / s.h), r = Math.min(2, devicePixelRatio || 1);
    c.style.width = `${s.w * k}px`; c.style.height = `${s.h * k}px`; c.width = Math.round(s.w * k * r); c.height = Math.round(s.h * k * r); drawSheet(c.getContext('2d'), s, opts(p), k * r, shown, {});
    f.classList.toggle('no', !p.count); f.querySelector('.lab-n b').textContent = p.count; if (adv) return;
    const q = opts(p).paper, m = f.querySelector('[data-fmt]'); m.innerHTML = `<option value="${papers.indexOf(q)}" selected>${esc(labName(q))}</option>`; m.dataset.full = '';
    const on = opts(p).fit === 'fill', b = f.querySelector('.lab-fit'); b.classList.toggle('on', on); b.setAttribute('aria-pressed', on);
    f.querySelector('.lab-low').hidden = sharp(p) >= 150; const z = f.querySelector('.lab-zo'); z.classList.toggle('on', on && (p.zoom > 1.005 || !!p.mine)); z.querySelector('b').textContent = on && p.zoom > 1.005 ? `${Math.round(p.zoom * 100)}%` : '';
  }
  function cards() {
    const copies = `<span class="lab-n" title="${L('Copie', 'Copies')}"><button type="button" data-m aria-label="${L('Una in meno', 'One less')}">−</button><b></b><button type="button" data-p aria-label="${L('Una in più', 'One more')}">+</button></span>`, fitTip = L('Acceso: la foto riempie la carta e quello che avanza si taglia. Spento: foto intera, con i bordi bianchi.', 'On: the photo fills the paper and what is left over is cut. Off: whole photo, with white borders.');
    $(`#lab-four [data-four="fit"]`).title = fitTip;
    grid.innerHTML = photos.map((p, i) => `<figure class="lab-c${adv && i === cur ? ' on' : ''}${chosen.has(p) ? ' pk' : ''}" data-i="${i}"><button type="button" class="lab-pic" data-pick title="${adv ? esc(p.name) : fitTip}" aria-label="${esc(p.name)}"><canvas></canvas></button>${adv ? '' : `<button type="button" class="lab-zo" data-zo title="${L('Zoom e zona da stampare (doppio clic sulla foto)', 'Zoom and area to print (double click on the photo)')}" aria-label="${L('Zoom e zona da stampare', 'Zoom and area to print')}"><svg viewBox="0 0 24 24" aria-hidden="true">${LAB_ICON.zone}</svg><b></b></button>`}<button type="button" class="lab-x" data-x title="${L('Togli', 'Remove')}" aria-label="${L('Togli', 'Remove')} ${esc(p.name)}">×</button>
      <figcaption>${adv ? '' : `<button type="button" class="lab-fit" data-fit><i></i>${L('Adatta', 'Fit')}</button>`}${copies}</figcaption>${adv ? '' : `<div class="lab-fmt"><select data-fmt aria-label="${L('Formato di questa foto', 'Size of this photo')}"></select><button type="button" data-dup title="${L('Stampa questa foto anche in un altro formato', 'Print this photo in another size too')}">${L('+ formato', '+ size')}</button></div><em class="lab-low" hidden title="${L('Pochi punti per questo formato: può uscire sgranata. Meglio un formato più piccolo.', 'Few pixels for this size: it may look soft. A smaller size is better.')}">${L('risoluzione bassa', 'low resolution')}</em>`}</figure>`).join('')
      + direct.map((f, i) => `<figure class="lab-c"><div class="lab-pic" title="${esc(f.name)}"><div class="st-raw">TIFF</div></div><button type="button" class="lab-x" data-dx="${i}" aria-label="${L('Togli', 'Remove')}">×</button></figure>`).join('');
    photos.forEach((_, i) => paintCard(i)); $('#lab-drop').classList.toggle('small', photos.length + direct.length > 0);
  }
  /** L'elenco dei formati si riempie quando lo si apre: con tante foto è lungo. */
  const fillFmt = (e) => {
    const t = e.target.closest('[data-fmt]'); if (!t || t.dataset.full) return; const v = t.value, list = srcs.map((x) => [x, readyOf(x)]), top = list.flatMap((x) => x[1]), opt = (q, n) => `<option value="${papers.indexOf(q)}">${esc(n)}</option>`;
    t.innerHTML = list.map(([x, l]) => `<optgroup label="${esc(srcs.length > 1 ? `${srcName(x)} · ${srcWho(x)}` : srcName(x))}">${l.map((q) => opt(q, labName(q))).join('')}</optgroup>`).join('') + choose(papers.filter((q) => !top.includes(q)), (q) => opt(q, q.label)); t.value = v; t.dataset.full = 1;
  };
  for (const k of ['pointerdown', 'focusin', 'keydown']) grid.addEventListener(k, fillFmt, true);
  /** Le foto su cui agire: tutte quelle scelte, se `p` è tra quelle. */
  const mates = (p) => (chosen.has(p) ? photos.filter((x) => chosen.has(x)) : [p]);
  const count = (p, n) => { for (const x of mates(p)) { x.count = Math.max(0, Math.min(200, x.count + n)); paintCard(photos.indexOf(x)); } sum(); };
  const take = (p) => { const l = mates(p), at = photos[cur]; for (const x of l) { gone(x); photos.splice(photos.indexOf(x), 1); chosen.delete(x); } cur = Math.max(0, photos.includes(at) ? photos.indexOf(at) : Math.min(cur, photos.length - 1)); refresh(); };
  const turn = (p) => { for (const x of mates(p)) { x.rot = (x.rot + 90) % 360; x.dx = x.dy = 0; x.mine = false; } refresh(); };
  const flipFit = (p) => { const v = opts(p).fit === 'fill' ? 'fit' : 'fill'; for (const x of mates(p)) { x.set.fit = v; aim(x); paintCard(photos.indexOf(x)); } buttons(); look(); };
  const sizeTo = (p, q) => { for (const x of mates(p)) { x.set.paper = q; aim(x); } refresh(); };
  /** Quante foto sono scelte, e che le modifiche valgono solo per loro. */
  function picked() {
    for (const p of [...chosen]) if (!photos.includes(p)) chosen.delete(p);
    grid.querySelectorAll('[data-i]').forEach((f) => f.classList.toggle('pk', chosen.has(photos[f.dataset.i]))); const b = $('#lab-pk'), n = chosen.size; b.hidden = !n;
    b.innerHTML = n ? `<span>${n === 1 ? L('<b>1 foto scelta.</b> Quello che cambi vale solo per lei.', '<b>1 photo selected.</b> What you change only applies to it.') : L(`<b>${n} foto scelte.</b> Quello che cambi vale solo per loro.`, `<b>${n} photos selected.</b> What you change only applies to them.`)}</span><button type="button" class="btn">${L('Togli la selezione', 'Clear selection')}</button>` : '';
  }
  $('#lab-pk').onclick = (e) => { if (e.target.closest('button')) { chosen.clear(); picks_(); } };
  const picks_ = () => { const f = chosen.values().next().value; if (adv && f && !chosen.has(now())) { cur = photos.indexOf(f); return refresh(); } picked(); if (adv) panel(); };
  const rows = picks({ box: grid, row: '[data-i]', id: (f) => photos[f.dataset.i], sel: chosen, draw: picks_, del: (l) => take(l[0]), key: labKey });
  /** + e − copie, R gira, Canc toglie, le frecce cambiano foto, Ctrl+P stampa. */
  function labKey(e) {
    if (cutting || pop) return 'no'; const more = e.ctrlKey || e.metaKey, p = adv ? now() : chosen.values().next().value, k = e.key;
    if (more && k.toLowerCase() === 'p') { $('#lab-go').click(); return true; } if (more || e.altKey || !p) return false;
    if (k === '+' || k === '-') count(p, k === '+' ? 1 : -1); else if (k.toLowerCase() === 'r') turn(p); else if (k === 'Delete' && !chosen.size) take(p);
    else if (adv && (k === 'ArrowLeft' || k === 'ArrowRight')) { const i = cur + (k === 'ArrowRight' ? 1 : -1); if (!photos[i]) return true; cur = i; chosen.clear(); refresh(); const f = grid.querySelector(`[data-i="${i}"]`); if (f) f.scrollIntoView({ block: 'nearest', inline: 'nearest' }); } else return false;
    return true;
  }
  /** Il tasto destro su una foto: se è tra quelle scelte vale per tutte. */
  grid.ctx = (t) => {
    const f = t.closest('[data-i]'); if (!f) return null; const p = photos[f.dataset.i], n = mates(p).length, now_ = idOf(opts(p).paper), ready = readyAll(), sizes = (ready.length ? ready : papers.slice(0, 8)).filter((q) => !q.off), at = photos.indexOf(p);
    return [n > 1 && { head: L(`${n} selezionate`, `${n} selected`) }, { t: L('Adatta alla carta', 'Fit to the paper'), on: opts(p).fit === 'fill', run: () => flipFit(p) }, { t: L('Formato', 'Size'), sub: sizes.map((q) => ({ t: labName(q) + (srcs.length > 1 ? ` · ${srcWho(srcOf(q))}` : ''), on: idOf(q) === now_, run: () => sizeTo(p, q) })) }, n === 1 && { t: L('Anche in un altro formato', 'In another size too'), run: () => another(at) }, n === 1 && { t: L('Zoom e taglio…', 'Zoom and crop…'), run: () => openCut(at) }, { t: L('Gira', 'Rotate'), k: 'R', run: () => turn(p) }, null,
      { t: L('Una copia in più', 'One more copy'), k: '+', run: () => count(p, 1) }, { t: L('Una copia in meno', 'One less copy'), k: '−', off: !p.count, run: () => count(p, -1) }, null, !chosen.has(p) && { t: L('Seleziona', 'Select'), k: L('Ctrl+clic', 'Ctrl+click'), run: () => { chosen.add(p); picks_(); } }, { t: L('Seleziona tutto', 'Select all'), k: 'Ctrl+A', run: rows.all }, chosen.size > 0 && { t: L('Togli la selezione', 'Clear selection'), k: 'Esc', run: () => { chosen.clear(); picks_(); } }, null, { t: L('Togli', 'Remove'), k: chosen.has(p) || adv ? L('Canc', 'Del') : '', bad: true, run: () => take(p) }].filter((i) => i !== false);
  };
  view.ctx = () => { const p = now(); return p && grid.ctx(grid.querySelector(`[data-i="${cur}"]`)); };
  grid.onchange = (e) => { const t = e.target.closest('[data-fmt]'); if (t) sizeTo(photos[+t.closest('[data-i]').dataset.i], papers[t.value]); };
  /** La stessa foto anche in un altro formato: il primo che non ha già. */
  function another(i) {
    const p = photos[i], has = new Set(photos.filter((x) => x.file === p.file).map((x) => labName(opts(x).paper))), q = [...readyAll(), ...papers].find((x) => !x.off && !x.free && !has.has(labName(x))); if (!q) return;
    let at = i; while (photos[at + 1] && photos[at + 1].file === p.file) at++;
    const n = { ...p, set: { ...p.set, paper: q }, best: null, count: Math.max(1, p.count), extra: true }; photos.splice(at + 1, 0, n); aim(n); refresh();
    const f = grid.querySelector(`[data-i="${at + 1}"]`); if (f) { f.scrollIntoView({ block: 'nearest' }); f.querySelector('[data-fmt]').focus({ preventScroll: true }); }
  }
  let tap = 0;
  grid.onclick = (e) => {
    const dx = e.target.closest('[data-dx]'); if (dx) { direct.splice(dx.dataset.dx, 1); return refresh(); }
    const f = e.target.closest('[data-i]'), b = e.target.closest('button'); if (!f || !b) return; const i = +f.dataset.i, p = photos[i]; if (b.hasAttribute('data-dup')) return another(i);
    if (b.hasAttribute('data-x')) return take(p);
    clearTimeout(tap);
    if (b.hasAttribute('data-zo') || b.hasAttribute('data-pick') && e.detail > 1) return openCut(i);
    if (adv && b.hasAttribute('data-pick')) { cur = i; return refresh(); }
    const flip = () => { if (alive()) flipFit(p); };
    // Il primo clic aspetta un attimo: con il secondo si apre il taglio.
    if (b.hasAttribute('data-pick')) { if (e.detail) tap = setTimeout(flip, 260); else flip(); return; }
    if (b.hasAttribute('data-fit')) return flip();
    count(p, b.hasAttribute('data-p') ? 1 : -1);
  };
  function refresh() { if (!alive()) return; photos.forEach(aim); if (adv) panel(); mode(); buttons(); cards(); picked(); big(); sum(); ask(); look(); }

  // ---- «Adatta» sui volti: il taglio non prende le teste
  const slotOf = (p) => sheetOf(p).items[0].slot, fills = (p) => opts(p).fit === 'fill';
  /** Dove cade il taglio di una foto che nessuno ha spostato a mano. */
  function aim(p) {
    if (p.mine || !fills(p)) return;
    if (centre !== false && p.faces && p.faces.length) labFaces(p, slotOf(p)); else p.dx = p.dy = 0;
  }
  const wanted = () => (centre === null ? photos.length <= LAB_FACES : centre), unseen = () => photos.filter((p) => !p.faces && !p.gone && fills(p));
  async function see(p) { if (!p.faces) { const f = await labLook(p).catch(() => []); if (!p.gone) p.faces = f; } if (!p.gone) aim(p); }
  let looking = false;
  async function look() {
    if (looking || !wanted()) return; looking = true;
    for (let l; alive() && wanted() && (l = unseen()).length;) {
      if (!sending && !busy && l.length > 3) msg(L(`Cerco i volti… ne mancano ${l.length}`, `Looking for faces… ${l.length} to go`));
      const p = adv && l.includes(now()) ? now() : l[0]; await see(p); if (!alive()) break;
      paintCard(photos.indexOf(p)); if (p === now()) big();
    }
    looking = false; if (alive()) sum();
  }
  /** Con tante foto lo decide chi stampa. */
  function ask() {
    const b = $('#lab-ask'), on = centre === null && photos.length > LAB_FACES && unseen().length > 0; if (b.hidden === !on) return; b.hidden = !on;
    b.innerHTML = on ? `<span>${L(`<b>${photos.length} foto.</b> Vuoi che il taglio di «Adatta» segua i volti?`, `<b>${photos.length} photos.</b> Should the “Fit” crop follow the faces?`)}</span><button type="button" class="btn p" data-c="1">${L('Centra sui volti', 'Centre on the faces')}</button><button type="button" class="btn" data-c="">${L('Lascia al centro', 'Leave it centred')}</button>` : '';
  }
  $('#lab-ask').onclick = (e) => { const b = e.target.closest('[data-c]'); if (b) { centre = !!b.dataset.c; refresh(); } };

  // ---- il taglio: la foto intera, con la parte che si stampa in evidenza
  const cutBox = $('#lab-cut'), cutView = cutBox.querySelector('canvas'); let cutK = 1, hold = null;
  function openCut(i) {
    const p = photos[i]; if (!p || sending) return; openPop(''); cur = i;
    cutting = { p, was: { zoom: p.zoom, dx: p.dx, dy: p.dy, rot: p.rot, mine: p.mine, fit: p.set.fit } };
    if (!fills(p)) p.set.fit = 'fill'; aim(p); see(p).then(() => { if (cutting && cutting.p === p) paintCut(); });
    cutBox.hidden = false; cutBox.querySelector('header b').textContent = p.name; paintCut(); cutView.focus({ preventScroll: true });
  }
  function closeCut(ok) {
    if (!cutting) return; const { p, was: w } = cutting; cutting = null; hold = null; cutBox.hidden = true;
    if (!ok) { const { fit, ...x } = w; Object.assign(p, x); if (fit) p.set.fit = fit; else delete p.set.fit; } refresh();
    const f = grid.querySelector(`[data-i="${photos.indexOf(p)}"] .lab-pic`); if (f) f.focus({ preventScroll: true });
  }
  function bars() {
    const p = cutting ? cutting.p : now(); if (!p) return;
    for (const b of [stage, cutBox]) { const z = Math.round(p.zoom * 100), r = b.querySelector('.lab-zoom input'), f = b.querySelector('[data-z=faces]'); r.value = z; b.querySelector('.lab-zoom output').textContent = `${z}%`; f.disabled = !!p.faces && !p.faces.length; f.title = f.disabled ? L('In questa foto non si vedono volti', 'No faces can be seen in this photo') : L('Metti il taglio sui volti', 'Put the crop on the faces'); b.querySelector('[data-z=mid]').disabled = !p.dx && !p.dy && z === 100; }
  }
  function paintCut() {
    if (!cutting || !alive()) return; const p = cutting.p, q = slotOf(p), W = cutView.clientWidth, H = cutView.clientHeight, r = Math.min(2, devicePixelRatio || 1), full = { ...p, zoom: 1 }, f = labCut(full, q);
    // La foto non ingrandita ci sta sempre tutta, dovunque sia il taglio.
    const k = cutK = Math.max(.1, Math.min((W - 32) / Math.max(f.w + 2 * f.ox, q.w), (H - 32) / Math.max(f.h + 2 * f.oy, q.h))), c = labCut(p, q), im = shown(p), side = p.rot % 180 !== 0;
    cutView.width = Math.round(W * r); cutView.height = Math.round(H * r); const g = cutView.getContext('2d'); g.scale(r, r); g.translate(W / 2, H / 2); g.imageSmoothingQuality = 'high';
    const pic = () => { g.save(); g.translate(c.ox * p.dx * k, c.oy * p.dy * k); g.rotate(p.rot * Math.PI / 180); const w = (side ? c.h : c.w) * k, h = (side ? c.w : c.h) * k; g.drawImage(im, -w / 2, -h / 2, w, h); g.restore(); };
    pic(); g.fillStyle = 'rgba(12,16,26,.66)'; g.fillRect(-W / 2, -H / 2, W, H); const x = -q.w * k / 2, y = -q.h * k / 2, w = q.w * k, h = q.h * k; g.save(); g.beginPath(); g.rect(x, y, w, h); g.clip(); pic();
    if (hold) { g.strokeStyle = 'rgba(255,255,255,.55)'; g.lineWidth = 1; g.beginPath(); for (const t of [1 / 3, 2 / 3]) { g.moveTo(x + w * t, y); g.lineTo(x + w * t, y + h); g.moveTo(x, y + h * t); g.lineTo(x + w, y + h * t); } g.stroke(); }
    g.restore(); g.strokeStyle = '#fff'; g.lineWidth = 2; g.strokeRect(x, y, w, h);
    const low = sharp(p) < 150; cutBox.querySelector('header .meta').textContent = [labName(opts(p).paper), low ? L('risoluzione bassa: può uscire sgranata', 'low resolution: it may look soft') : L('trascina per scegliere la zona, rotellina per lo zoom', 'drag to choose the area, wheel to zoom')].join(' · '); cutBox.classList.toggle('low', low); bars();
  }
  const after = () => { if (cutting) paintCut(); else { bars(); paint(); } };
  /** I comandi di zoom e zona, uguali nei due posti. */
  function zoomDo(e) {
    const t = e.target.closest('[data-z]'), p = cutting ? cutting.p : now(); if (!t || !p) return; const q = slotOf(p), z = t.dataset.z;
    if (e.type === 'input') { if (z === 'at') { labZoom(p, q, t.value / 100); after(); } return; } if (z === 'at') return;
    if (z === 'zone') return openCut(cur); if (!cutting && !fills(p)) set('fit', 'fill');
    if (z === 'in' || z === 'out') labZoom(p, q, p.zoom * (z === 'in' ? 1.1 : 1 / 1.1));
    if (z === 'l' || z === 'r') { p.rot = (p.rot + (z === 'l' ? 270 : 90)) % 360; p.mine = false; p.dx = p.dy = 0; aim(p); }
    if (z === 'mid') { p.zoom = 1; p.dx = p.dy = 0; p.mine = true; }
    if (z === 'faces') return void see(p).then(() => { if (!alive()) return; if (p.faces.length) { labFaces(p, slotOf(p)); p.mine = false; if (centre === false) p.mine = true; } else toast(L('In questa foto non si vedono volti', 'No faces can be seen in this photo')); after(); });
    after();
  }
  for (const b of [stage.querySelector('.lab-zoom'), cutBox.querySelector('.lab-zoom')]) b.onclick = b.oninput = zoomDo;
  cutBox.querySelector('.lab-cut-b').onclick = (e) => { const b = e.target.closest('[data-cut]'); if (b) closeCut(b.dataset.cut === 'ok'); };
  cutView.onpointerdown = (e) => { const p = cutting.p; hold = { x: e.clientX, y: e.clientY, dx: p.dx, dy: p.dy }; cutView.setPointerCapture(e.pointerId); paintCut(); };
  cutView.onpointermove = (e) => { if (hold && cutting) { slide(cutting.p, hold, e, cutK); paintCut(); } };
  cutView.onpointerup = cutView.onpointercancel = () => { hold = null; paintCut(); };
  cutView.ondblclick = () => closeCut(true);
  cutBox.onwheel = (e) => { if (!cutting) return; e.preventDefault(); const b = cutView.getBoundingClientRect(), p = cutting.p; labZoom(p, slotOf(p), p.zoom * Math.exp(-e.deltaY * .0015), (e.clientX - b.left - b.width / 2) / cutK, (e.clientY - b.top - b.height / 2) / cutK); paintCut(); };
  function slide(p, from, e, k) {
    const c = labCut(p, slotOf(p)), lim = (n) => Math.max(-1, Math.min(1, n)); p.mine = true;
    if (c.ox > .01) p.dx = lim(from.dx + (e.clientX - from.x) / k / c.ox); if (c.oy > .01) p.dy = lim(from.dy + (e.clientY - from.y) / k / c.oy);
  }
  /** Esc annulla, Invio va bene, le frecce spostano, + e − ingrandiscono. */
  function cutKey(e) {
    if (!cutting) return false; const p = cutting.p, step = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key], stop = () => { e.preventDefault(); e.stopPropagation(); };
    if (e.key === 'Escape') { stop(); closeCut(false); } else if (e.key === 'Enter' && !e.target.closest('button')) { stop(); closeCut(true); }
    else if (step && !e.target.matches('input')) { stop(); slide(p, { x: 0, y: 0, dx: p.dx, dy: p.dy }, { clientX: step[0] * 8, clientY: step[1] * 8 }, cutK); paintCut(); }
    else if (e.key === '+' || e.key === '-') { stop(); labZoom(p, slotOf(p), p.zoom * (e.key === '+' ? 1.1 : 1 / 1.1)); paintCut(); }
    return true;
  }

  // ---- il conto: stampe, carta, nastro
  function sum() {
    const n = photos.reduce((a, p) => a + p.count, 0) + direct.length, per = new Map(), use = new Map(); let off = null, trim = false;
    const of = (x) => { if (!use.has(x)) use.set(x, { mm: 0, half: 0, full: 0 }); return use.get(x); }; if (direct.length) of(srcs[0]).full = direct.length;
    for (const p of photos) if (p.count) { const q = opts(p).paper, s = sheetOf(p), nm = labName(q), u = of(srcOf(q)); per.set(nm, (per.get(nm) || 0) + p.count); u.mm += ((q.free ? (Math.abs(s.w - q.w) < .1 ? s.h : s.w) : q.h) + 4) * p.count; if (isHalf(q)) u.half += p.count; else u.full += p.count; if (q.off) off = q; trim = trim || !!q.trim; }
    const go = $('#lab-go'); go.disabled = !n || sending; go.textContent = n ? (n === 1 ? L('Stampa 1 foto', 'Print 1 photo') : L(`Stampa ${n} foto`, `Print ${n} photos`)) : L('Stampa', 'Print');
    const bits = []; $('#lab-sum').textContent = [...per].map(([k, v]) => `${v} × ${k}`).join(' · ');
    if (n) {
      if (off) bits.push(L(`Nella stampante adesso c’è un altro rotolo: monta quello da ${cm(off.roll)} cm.`, `Another roll is loaded right now: load the ${cm(off.roll)} cm one.`));
      else for (const [{ roll, rib, units }, { mm, half, full }] of use) {
        const panels = Math.ceil(half / 2) + full, at = bits.length;
        if (roll && roll.left_cm != null) bits.push(mm / 10 > roll.left_cm ? L(`Servono ${metres(mm / 10)} di carta: sul rotolo ne restano ${metres(roll.left_cm)}.`, `${metres(mm / 10)} of paper needed: ${metres(roll.left_cm)} left on the roll.`) : L(`Usa ${metres(mm / 10)} di rotolo su ${metres(roll.left_cm)}.`, `Uses ${metres(mm / 10)} of the roll, out of ${metres(roll.left_cm)}.`));
        else if (rib) { bits.push(panels > rib.left ? L(`Il nastro non basta: servono ${panels} stampe, ne restano ${rib.left}.`, `Not enough ribbon: ${panels} prints needed, ${rib.left} left.`) : L(`Dopo questa stampa ne restano ${rib.left - panels} sul nastro.`, `${rib.left - panels} prints left on the ribbon after this.`)); if (half) bits.push(half % 2 ? L('Escono a due a due: con una in più non si spreca mezzo nastro.', 'They come out two at a time: one more avoids wasting half a panel.') : L('Escono a due a due, già tagliate.', 'They come out two at a time, already cut.')); }
        // Con più stampanti si dice chi fa cosa.
        if (srcs.length > 1 || units.length > 1) { const who = `${units.map((u) => u.name).join(' + ')}: ${half + full}.`; if (bits[at]) bits[at] = `${who} ${bits[at]}`; else bits.push(who); }
      }
      if (trim) bits.push(L('Alcune si rifilano ai lati seguendo i segni.', 'Some have to be trimmed along the marks.'));
    }
    if (!sending && !busy) msg(bits.join(' '));
  }

  // ---- Avanzata: foto grande e pannello
  let kpx = 1, drag = null, raf = 0;
  function mode() {
    $('#lab-four').hidden = adv; side.hidden = !adv; stage.hidden = !adv || !photos.length; $('#lab-main').classList.toggle('adv', adv); if (adv && pop) openPop('');
    document.querySelectorAll('.dlg-lab [data-mode]').forEach((b) => { const x = !!b.dataset.mode === adv; b.classList.toggle('on', x); b.setAttribute('aria-pressed', x); });
  }
  function big() {
    const p = now(); if (!adv || !p || stage.hidden) return;
    const s = sheetOf(p), r = Math.min(2, devicePixelRatio || 1), k = kpx = Math.max(.1, Math.min((stage.clientWidth - 40) / s.w, (stage.clientHeight - 104) / s.h)); view.style.width = `${s.w * k}px`; view.style.height = `${s.h * k}px`; view.width = Math.round(s.w * k * r); view.height = Math.round(s.h * k * r);
    const g = view.getContext('2d', { willReadFrequently: true }); drawSheet(g, s, opts(p), k * r, shown, {}); const is = sheetFor(p); if (proof && is && is.table) g.putImageData(applyTable(g.getImageData(0, 0, view.width, view.height), is.table), 0, 0); bars();
  }
  const paint = () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(() => { if (!alive()) return; big(); if (adv && one && !chosen.size) paintCard(cur); else photos.forEach((_, i) => paintCard(i)); sum(); }); };
  view.onpointerdown = (e) => { const p = now(); drag = { x: e.clientX, y: e.clientY, dx: p.dx, dy: p.dy }; view.setPointerCapture(e.pointerId); };
  view.onpointermove = (e) => { const p = now(); if (!drag || !fills(p) || (e.clientX === drag.x && e.clientY === drag.y)) return; slide(p, drag, e, kpx); paint(); };
  view.onpointerup = view.onpointercancel = () => { drag = null; };
  view.ondblclick = () => openCut(cur);
  stage.onwheel = (e) => { const p = now(); if (!p || !fills(p)) return; e.preventDefault(); const b = view.getBoundingClientRect(); labZoom(p, slotOf(p), p.zoom * Math.exp(-e.deltaY * .0015), (e.clientX - b.left - b.width / 2) / kpx, (e.clientY - b.top - b.height / 2) / kpx); bars(); paint(); };
  const seenOf = (p) => { const f = finOf(p); return p.asis || !p.plan ? '' : `${seenText(p.plan)}${f ? ` ${L('Preparata per la carta', 'Prepared for the paper')}: ${surfaceText(f).toLowerCase()}.` : ''}`; }, told = () => { const e = $('#lab-seen'), p = now(); if (e && p) e.textContent = seenOf(p); };
  function panel() {
    const p = now(), mine = one || chosen.size > 0, x = { ...opts(mine ? p : null), bw: (mine && p && 'bw' in p.set ? p.set.bw : o.bw) }, q = x.paper, seg = (n, list) => `<span class="lab-seg">${list.map(([v, t]) => `<button type="button" data-k="${n}" data-val="${v}" class="${String(x[n]) === String(v) ? 'on' : ''}" aria-pressed="${String(x[n]) === String(v)}">${t}</button>`).join('')}</span>`;
    const row = (t, c) => `<div class="lab-line"><span>${t}</span>${c}</div>`, sld = (n, t, a, b, u = '%', st = 1) => `<label class="lab-r"><span>${t}</span><output>${dec(x[n])}${u}</output><input type="range" data-r="${n}" data-u="${u}" min="${a}" max="${b}" step="${st}" value="${x[n]}"></label>`, col = (n) => `<input type="color" data-c="${n}" value="${x[n]}">`;
    const list = linesOf(cs()), m = media(), sp = speedOf(cs()) && list.find((z) => z.key === speedOf(cs()).key), mixed = srcs.some((z) => z.mate), rest = list.filter((z) => z !== m && z !== sp), pres = jsonOf('lanusb-print-presets', []).filter((z) => z.layout === 'one');
    const chk = (a, on, t) => `<label class="chk"><input type="checkbox" ${a} ${on ? 'checked' : ''}> ${t}</label>`, part = (t, body) => `<section class="lab-sec">${t ? `<h4>${t}</h4>` : ''}${body}</section>`, moved = (l) => l.some((z) => dOf(cs())[z.key] && dOf(cs())[z.key] !== z.current);
    const TABS = [['carta', 'paper', L('Carta', 'Paper'), !!(x.orient || x.len)], ['foto', 'foto', L('Foto', 'Photo'), !!p && (p.zoom > 1.005 || !!p.mine || p.rot > 0)], ['colore', 'colore', L('Colore', 'Colour'), !!(o.auto || x.bw || x.bri !== 100 || x.con !== 100 || x.sat !== 100)], ['bordi', 'bordi', L('Bordi e testo', 'Borders and text'), !!(x.border || x.frame || x.caption || x.names || o.logo)], ['driver', 'driver', L('Stampante', 'Printer'), moved(rest)], ['altro', 'altro', L('Altro', 'More'), false]];
    if (!TABS.some((t) => t[0] === tab)) tab = 'carta'; const same = side.dataset.tab === tab, old = side.querySelector('.lab-body'), top = same && old ? old.scrollTop : 0; side.dataset.tab = tab;
    const body = {
      carta: () => part(L('Formato', 'Size'), tiles() + (q.free ? row(L('Lunghezza mm', 'Length mm'), `<input type="number" data-num="len" min="${q.min}" max="${q.max}" value="${x.len || ''}" placeholder="${L('secondo la foto', 'to suit the photo')}">`) : '')) + part('', row(L('Verso', 'Orientation'), seg('orient', [['', L('Automatico', 'Automatic')], ['v', L('Verticale', 'Portrait')], ['h', L('Orizzontale', 'Landscape')]]))) + (m || sp ? part('', (m ? line(m) : '') + (sp ? line(sp) : '')) : ''),
      foto: () => part('', row(L('Sulla carta', 'On the paper'), seg('fit', [['fill', L('Adatta', 'Fit')], ['fit', L('Intera', 'Whole')]])) + `<p class="meta">${x.fit === 'fill' ? L('Riempie la carta: quello che avanza si taglia. Trascina la foto per scegliere la zona, rotellina per lo zoom, doppio clic per vedere anche quello che si taglia.', 'It fills the paper and what is left over is cut. Drag the photo to choose the area, use the wheel to zoom, double click to see also what is cut off.') : L('Si vede tutta, con i bordi bianchi dove la carta avanza.', 'All of it is visible, with white borders where the paper is left over.')}</p>`)
        + part(L('Volti', 'Faces'), chk('data-centre', wanted(), L('Centra il taglio sui volti', 'Centre the crop on the faces')) + `<p class="meta">${L('Li trova questo PC, le foto non escono. Le foto che sposti a mano restano dove le metti.', 'This PC finds them, the photos never leave it. Photos you move by hand stay where you put them.')}</p>`)
        + (p ? part('', row(L('Gira', 'Rotate'), `<span class="lab-seg"><button type="button" data-turn="270" aria-label="${L('Gira a sinistra', 'Rotate left')}">↺ ${L('A sinistra', 'Left')}</button><button type="button" data-turn="90" aria-label="${L('Gira a destra', 'Rotate right')}">↻ ${L('A destra', 'Right')}</button></span>`)) : ''),
      colore: () => part('', row(L('Migliora', 'Improve'), `<select data-auto>${BETTER().map(([v, t]) => `<option value="${v}" ${v === o.auto ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + (o.auto && p ? chk('data-asis', p.asis, L('Questa foto lasciala com’è', 'Leave this photo as it is')) + chk('data-was', was, L('Vedi com’era', 'See how it was')) + `<p class="meta" id="lab-seen">${esc(seenOf(p))}</p>` : ''))
        + part(L('A mano', 'By hand'), sld('bri', L('Luminosità', 'Brightness'), 50, 150) + sld('con', L('Contrasto', 'Contrast'), 50, 150) + sld('sat', L('Saturazione', 'Saturation'), 0, 200) + chk('data-b="bw"', x.bw, L('Bianco e nero', 'Black and white')))
        + (paperIs && (paperIs.table || paperIs.fix) ? part('', (paperIs.table ? chk('data-proof', proof, p && finOf(p) ? L(`Vedi su carta ${surfaceText(finOf(p)).toLowerCase()}`, `See on ${surfaceText(finOf(p)).toLowerCase()} paper`) : L('Vedi su carta', 'See on paper')) : '') + (paperIs.fix ? chk('data-corr', correct, L('Correzione dei colori di questa stampante', 'Colour correction of this printer')) : '')) : ''),
      bordi: () => part(L('Bordi e riquadri', 'Borders and frames'), sld('border', L('Bordo', 'Border'), 0, 40, ' mm') + row(L('Colore del bordo', 'Border colour'), col('bg')) + sld('frame', L('Riquadro attorno alla foto', 'Frame around the photo'), 0, 8, ' mm', .5) + row(L('Colore del riquadro', 'Frame colour'), col('frameColor')))
        + part(L('Scritta', 'Caption'), `<input type="text" data-t="caption" maxlength="60" value="${esc(x.names ? '' : x.caption)}" ${x.names ? 'disabled' : ''} placeholder="${L('es. data o nome', 'e.g. date or name')}" aria-label="${L('Scritta', 'Caption')}">` + chk('data-b="names"', x.names, L('Il nome del file', 'The file name')) + row(L('Dove', 'Where'), `<select data-s="capAt">${[['br', L('In basso a destra', 'Bottom right')], ['bc', L('In basso al centro', 'Bottom centre')], ['bl', L('In basso a sinistra', 'Bottom left')], ['under', L('Sotto la foto, sul bordo', 'Below the photo, on the border')]].map(([v, t]) => `<option value="${v}" ${v === x.capAt ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + sld('capSize', L('Grandezza', 'Size'), 2, 20, ' mm', .5) + row(L('Colore', 'Colour'), col('capColor')))
        + part(L('Logo o firma', 'Logo or signature'), `<div class="lab-comps"><label class="btn">${L('Scegli immagine…', 'Choose a picture…')}<input type="file" data-logo accept="image/png,image/webp,image/jpeg,image/svg+xml" hidden></label>${o.logo ? `<button type="button" class="btn" data-nologo>${L('Togli', 'Remove')}</button>` : ''}</div>` + (o.logo ? row(L('Dove', 'Where'), `<select data-s="logoAt">${LOGO_AT().map(([v, t]) => `<option value="${v}" ${v === o.logoAt ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + sld('logoSize', L('Grandezza', 'Size'), 8, 60) : '')),
      driver: () => (pool.length > 1 ? part(L('Smistamento della coda', 'Queue sorting'), chk('data-pool', !alone, L('Smista tra queste stampanti', 'Sort between these printers')) + `<p class="meta">${esc(pool.map((u) => u.name).join(' · '))}</p>`) : '') + part(mixed ? esc(srcWho(cs())) : '', (rest.length ? rest.map(line).join('') : '') + `<p class="meta">${rest.length ? mixed ? L('Valgono per le foto che stampa lei. Per le altre stampanti scegli una loro foto e «Solo questa».', 'They apply to the photos it prints. For the other printers choose one of their photos and “Only this one”.') : L('Valgono per tutte le foto di questa stampa. La stampante resta impostata com’è.', 'They apply to all the photos of this print. The printer keeps its own settings.') : L('Il driver di questa stampante non offre altre scelte.', 'The driver of this printer offers no other choices.')}</p>`),
      altro: () => part(L('Più foto su un foglio', 'Several photos on a sheet'), `<div class="lab-comps">${LAYOUTS().filter(([v]) => (photoPrinter ? LAB_LAYOUTS.includes(v) : v !== 'one')).map(([v, t]) => `<button type="button" class="btn" data-comp="${v}">${esc(t)}</button>`).join('')}<button type="button" class="btn" data-comp="one">${L('Foglio di prova e misure', 'Test sheet and sizes')}</button></div>`)
        + part(L('Impostazioni salvate', 'Saved settings'), `${pres.length ? `<div class="lab-comps">${pres.map((z) => `<span class="chip-b"><button type="button" data-pre="${esc(z.name)}">${esc(z.name)}</button><button type="button" data-prex="${esc(z.name)}" aria-label="${L('Togli', 'Remove')} ${esc(z.name)}">×</button></span>`).join('')}</div>` : ''}<div class="lab-save"><input type="text" data-prename maxlength="30" placeholder="${L('Nome', 'Name')}" aria-label="${L('Nome', 'Name')}"><button type="button" class="btn" data-save>${L('Salva', 'Save')}</button></div>`)
        + part('', `<button type="button" class="btn" data-zero>${L('Rimetti tutto com’era', 'Put everything back')}</button>`),
    }[tab]();
    side.innerHTML = `<nav class="lab-tabs" role="tablist" aria-orientation="vertical">${TABS.map(([k, ic, t, on]) => `<button type="button" role="tab" data-tab="${k}" aria-selected="${k === tab}" class="${k === tab ? 'on' : ''}"><svg viewBox="0 0 24 24" aria-hidden="true">${LAB_ICON[ic]}</svg><span>${t}</span>${on ? `<i title="${L('Modificato', 'Changed')}"></i>` : ''}</button>`).join('')}</nav>
      <div class="lab-body" role="tabpanel">${['driver', 'altro'].includes(tab) ? '' : `<div class="lab-scope">${chosen.size ? `<b>${chosen.size === 1 ? L('1 foto scelta', '1 photo selected') : L(`${chosen.size} foto scelte`, `${chosen.size} photos selected`)}</b>` : `<span class="lab-seg"><button type="button" data-one="" class="${one ? '' : 'on'}" aria-pressed="${!one}">${L('Tutte le foto', 'All photos')}</button><button type="button" data-one="1" class="${one ? 'on' : ''}" aria-pressed="${one}" ${p ? '' : 'disabled'}>${L('Solo questa', 'Only this one')}</button></span>`}</div>`}${body}</div>`;
    side.querySelector('.lab-body').scrollTop = top;
  }
  side.oninput = (e) => {
    const t = e.target, D = t.dataset, p = now();
    if (D.r) { const v = +t.value; if (D.r === 'logoSize') o.logoSize = v; else set(D.r, v); t.previousElementSibling.textContent = dec(v) + D.u; } else if (D.c) set(D.c, t.value); else if (D.t) set(D.t, t.value); else if (D.num) { const v = +t.value; set(D.num, v >= +t.min && v <= +t.max ? v : 0); } else return;
    paint();
  };
  side.onchange = (e) => {
    const t = e.target, D = t.dataset, p = now(); if (common(e)) return;
    if ('centre' in D) { centre = t.checked; if (centre) photos.forEach((x) => { if (x.zoom <= 1.005) x.mine = false; }); } else if (D.s) { if (D.s === 'logoAt') o.logoAt = t.value; else set(D.s, t.value); } else if (D.b) set(D.b, t.checked); else if ('auto' in D) { o.auto = t.value; remember(); } else if ('asis' in D) p.asis = t.checked; else if ('proof' in D) proof = t.checked; else if ('was' in D) was = t.checked; else if ('corr' in D) correct = t.checked; else if ('pool' in D) { alone = !t.checked; build(); } else if ('logo' in D) return readLogo(t.files[0]); else return;
    refresh();
  };
  side.onclick = (e) => {
    const b = e.target.closest('button'); if (!b) return; const D = b.dataset, p = now(); if (common(e)) return;
    if (D.tab) { tab = D.tab; localStorage.setItem('lanusb-lab-tab', tab); panel(); const f = side.querySelector('.lab-tabs .on'); return f && f.focus(); }
    if (D.k) set(D.k, D.val); else if ('one' in D) one = !!D.one; else if (D.turn) (chosen.size ? [...chosen] : one ? [p] : photos).forEach((x) => { x.rot = (x.rot + +D.turn) % 360; x.dx = x.dy = 0; x.mine = false; });
    else if ('zero' in D) { Object.assign(o, LAB_ZERO, { fit: 'fill' }); for (const z of [drv, ...Object.values(mateDrv)]) Object.keys(z).forEach((k) => delete z[k]); photos.forEach((x) => { x.set = {}; Object.assign(x, { rot: 0, zoom: 1, dx: 0, dy: 0, mine: false, asis: false }); }); remember(); } else if ('nologo' in D) { localStorage.removeItem('lanusb-print-logo'); o.logo = null; } else if (D.pre) usePreset(D.pre); else if (D.prex) localStorage.setItem('lanusb-print-presets', JSON.stringify(jsonOf('lanusb-print-presets', []).filter((x) => x.name !== D.prex)));
    else if ('save' in D) { const name = side.querySelector('[data-prename]').value.trim(); if (!name) return side.querySelector('[data-prename]').focus(); const x = { name, layout: 'one', paperName: o.paper.name || o.paper.label, fit: o.fit, auto: o.auto, drv: { ...drv } }; for (const k of LAB_SET) if (k !== 'paper') x[k] = o[k]; localStorage.setItem('lanusb-print-presets', JSON.stringify([...jsonOf('lanusb-print-presets', []).filter((q) => q.name !== name), x].slice(-24))); toast(L(`«${name}» salvato`, `“${name}” saved`)); }
    else if (D.comp) { const f = photos.map((x) => Object.assign(x.file, { copies: x.count || 1 })); next = () => printStudio(d, f, { compose: D.comp, from }); return closeDialog(''); } else return;
    refresh();
  };
  function usePreset(name) {
    const x = jsonOf('lanusb-print-presets', []).find((q) => q.name === name); if (!x) return; const i = papers.findIndex((q) => (q.name || q.label) === x.paperName);
    for (const k of LAB_SET) if (k in x && k !== 'paper') o[k] = x[k]; if (!from && 'auto' in x) o.auto = levelOf(x.auto, ''); if (i >= 0) o.paper = papers[i]; Object.assign(drv, x.drv || {}); photos.forEach((p) => { p.set = {}; });
    if (i < 0) toast(L(`La carta «${x.paperName}» non c'è su questa stampante: controlla quella scelta`, `This printer does not have the paper “${x.paperName}”: check the chosen one`), true);
  }
  async function readLogo(f) {
    if (!f) return; const src = await logoOf(f).catch(() => ''); if (!src) return toast(L('Immagine non leggibile', 'Unreadable image'), true);
    try { localStorage.setItem('lanusb-print-logo', src); } catch (_) { toast(L('Logo troppo grande per essere ricordato: vale solo adesso', 'Logo too big to be remembered: it only counts now')); }
    const im = new Image(); im.src = src; await im.decode(); o.logo = im; refresh();
  }
  document.querySelectorAll('.dlg-lab [data-mode]').forEach((b) => { b.onclick = () => { adv = !!b.dataset.mode; one = false; refresh(); }; });
  const esc1 = (e) => { if (cutKey(e)) return; if (e.key === 'Escape' && pop) { e.preventDefault(); e.stopPropagation(); openPop(''); } }, away = (e) => { if (pop && !e.target.closest('#lab-four')) openPop(''); };
  document.addEventListener('keydown', esc1, true); $('#dlg').addEventListener('pointerdown', away);
  const seen = new ResizeObserver(() => { if (alive()) { big(); paintCut(); } }); seen.observe(stage); seen.observe(cutBox);

  // ---- «Migliora», una foto alla volta
  let busy = false; const gone = (p) => { p.gone = true; if (!photos.some((x) => x !== p && x.small === p.small)) p.small.close(); if (p.best) p.best.im.close(); };
  const paperWait = feats.includes('print-paper') ? paperInfo(d) : Promise.resolve(null), paperSoon = Promise.race([paperWait.catch(() => null), new Promise((r) => setTimeout(r, 6000))]);
  async function better() {
    if (busy) return; busy = true; await paperSoon;
    try {
      for (;;) {
        const todo = photos.filter((p) => !p.asis && (!p.best || p.best.level !== o.auto || p.best.fin !== madeFor(p))); if (!alive() || !o.auto || !todo.length) break;
        if (!sending) msg(L(`Miglioro le foto… ne mancano ${todo.length}`, `Improving the photos… ${todo.length} to go`));
        const p = adv && todo.includes(now()) ? now() : todo[0], fin = madeFor(p), b = Object.assign(await improvePhoto(p.small, o.auto, p.plan, sheetFor(p)), { fin }); if (p.gone) { b.im.close(); continue; }
        if (p.best) p.best.im.close(); p.best = b; p.plan = b.plan; if (alive()) { paintCard(photos.indexOf(p)); if (p === now()) { big(); told(); } }
      }
    } catch (e) { if (alive() && !sending) { o.auto = ''; refresh(); toast(e.message, true); } }
    busy = false; if (alive()) sum();
  }
  paperWait.then((r) => { if (!r || !alive()) return; paperIs = r; if (correct === null) correct = r.auto_fix; if (adv) panel(); }).catch(() => {});

  // ---- foto da aggiungere
  /** Un ordine con più formati: ogni foto prende il suo, appena si sa che carta c'è. */
  let known = false; const lost = new Set();
  function settle() {
    if (!known) return; for (const p of photos) if (p.fmt) { const q = byName(p.fmt); if (q) { p.set.paper = q; p.extra = true; } else lost.add(p.fmt); delete p.fmt; }
    if (lost.size) toast(L(`Formati da scegliere a mano: ${[...lost].join(', ')}`, `Sizes to choose by hand: ${[...lost].join(', ')}`), true); lost.clear();
  }
  async function add(list) {
    const all = [...list], no = []; let n = 0;
    await eachPicture(all, msg, async (f) => {
      if (!alive()) return false; n++; if (!f.whole) msg(L(`Lettura delle foto… ${n} di ${Math.max(n, all.length)}`, `Reading the photos… ${n} of ${Math.max(n, all.length)}`));
      try { const p = await loadPhoto(f); if (!alive()) { p.small.close(); return false; } p.set = f.whole ? { fit: 'fit' } : {}; if (f.fmt) p.fmt = f.fmt; photos.push(p); settle(); aim(p); } catch (e) { if (!alive()) return false; if (/tiff?$/i.test(f.name) || /tiff/.test(f.type)) direct.push(f); else no.push(f.name); }
      if (n % 6 === 0) refresh();
      return true;
    });
    unreadable(no);
    refresh();
  }
  const paste = (e) => { const f = [...(e.clipboardData ? e.clipboardData.files : [])].filter((x) => /^image\//.test(x.type)); if (f.length) { e.preventDefault(); add(f.map((x, i) => (x.name && x.name !== 'image.png' ? x : new File([x], L('incollata', 'pasted') + (photos.length + i + 1) + '.png', { type: x.type })))); } };
  document.addEventListener('paste', paste);
  const drop = $('#dlg'), over = (e) => { e.preventDefault(); if ($('#lab-drop')) $('#lab-drop').classList.toggle('over', e.type === 'dragover'); };
  drop.ondragover = over; drop.ondragleave = over; drop.ondrop = (e) => { over(e); dropped(e.dataTransfer).then(add); };
  $('#lab-files').onchange = (e) => { add(e.target.files); e.target.value = ''; };

  // ---- stampa
  $('#lab-go').onclick = async () => {
    if (sending) return; sending = true; openPop(''); $('#lab-go').disabled = true; remember(); o.dpi = dpiNow();
    const cache = new Map(), todo = photos.filter((p) => p.count), total = todo.length + direct.length, went = new Map(); let n = 0, sent = 0;
    const send = async (blob, name, media, times, fit = 'fill', x = srcs[0], prints = times) => { const is = x === srcs[0] ? paperIs : x.info; if (!alive() || !$('#dlg').open) throw new Error(L('invio interrotto', 'sending stopped')); const j = await sendPrint(x.units[0].key, name, { copies: times, media: media || null, fit, options: chosenMedia(x), ...(is && is.fix ? { color_fix: !!correct } : {}) }, blob, alone && pool.length > 1); for (const [k, v] of j && j.parts && j.parts.length ? j.parts : [[(j && j.device_name) || d.name, prints]]) went.set(k, (went.get(k) || 0) + v); sent += 1; };
    const paintFull = async (p) => { if (wanted() && fills(p)) await see(p); msg(L(`Preparo la foto ${++n} di ${total}…`, `Preparing photo ${n} of ${total}…`)); return sheetCanvas(sheetOf(p), opts(p), cache, sheetFor(p)); };
    const name = (p) => fixName(p.name.replace(/\.[^.]+$/, ''));
    try {
      await paperSoon;
      // Formato per formato: sul nastro doppio le piccole viaggiano a coppie, in un lavoro solo.
      const groups = new Map(); for (const p of todo) { const q = opts(p).paper, k = idOf(q); if (!groups.has(k)) groups.set(k, { q, list: [] }); groups.get(k).list.push(p); }
      for (const { q, list } of groups.values()) {
        // Con due stampanti uguali serie più corte, così se le dividono.
        const x = srcOf(q), max = x.units.length > 1 ? 20 : 100;
        const row = list.flatMap((p) => Array(p.count).fill(p));
        if (isHalf(q) && row.length > 1) {
          for (let i = 0; i < row.length;) {
            const images = [], pages = [], at = new Map(); let bytes = 0;
            while (i < row.length && pages.length < max) {
              const p = row[i]; if (!at.has(p)) { if (images.length >= 8 || bytes > 90e6) break; const c = await paintFull(p); bytes += c.width * c.height * 3; at.set(p, images.length); images.push(c); }
              pages.push(at.get(p)); i++;
            }
            // Dispari in mezzo alla serie: l'ultima passa al lavoro dopo, in coppia.
            if (pages.length % 2 && i < row.length && pages.length > 1) { const l = pages.pop(); i--; if (!pages.includes(l)) { images.pop(); n--; } }
            await send(tiffOf(images, pages, images[0].dpi), `${name(row[i - 1])}.tif`, q.name, 1, 'fill', x, pages.length);
          }
        } else for (const p of list) { const s = sheetOf(p), c = await paintFull(p), b = await new Promise((ok, no) => c.toBlob((x) => (x ? ok(x) : no(new Error(L('foglio non creato', 'sheet not created')))), 'image/jpeg', .97)); await send(b, `${name(p)}.jpg`, s.media || q.name, p.count, 'fill', x); }
      }
      for (const f of direct) { msg(L(`Preparo la foto ${++n} di ${total}…`, `Preparing photo ${n} of ${total}…`)); await send(f, fixName(f.name), o.paper.free ? null : o.paper.name, 1, o.fit); }
      const all = todo.reduce((a, p) => a + p.count, 0) + direct.length; result = true; toast(went.size > 1 ? L(`${all} foto in coda di stampa`, `${all} photos queued for printing`) + ` · ${[...went].map(([k, v]) => `${k}: ${v}`).join(' · ')}` : all === 1 ? L('Foto in coda di stampa', 'Photo queued for printing') : L(`${all} foto in coda di stampa`, `${all} photos queued for printing`)); closeDialog('ok');
    } catch (e) { sending = false; if (alive()) { sum(); msg(L('Non inviata: ', 'Not sent: ') + e.message + (sent ? L(` (${sent} lavori sono già in coda)`, ` (${sent} jobs are already queued)`) : '')); } }
    cache.forEach((b) => b.close());
  };

  /** Le carte montate e i loro formati: all'inizio, e quando si accende o si spegne lo smistamento. */
  function build() {
    const c = caps, was = o.paper && labName(o.paper), all = labSources(alone ? [d] : pool, [sup, ...sups]); for (const x of all) if (x.mate) { const k = x.units[0].key; x.caps = other.get(k); x.drv = mateDrv[k] = mateDrv[k] || {}; x.speed = labSpeed((x.caps || {}).options); }
    // Un altro modello di cui non si sanno i formati resta fuori.
    srcs = all.filter((x) => !x.mate || (x.caps && (x.caps.known && x.caps.papers.length || x.caps.roll))); ({ roll, rib } = srcs[0]);
    for (const x of srcs.slice(1)) { const m = media(x), l = m && loaded(m, x.roll); x.mid = l ? l.id : ''; if (feats.includes('print-paper')) paperInfo(x.units[0]).then((r) => { if (!alive()) return; x.info = r; if (correct === null && r.fix) correct = r.auto_fix; }).catch(() => {}); }
    if (c && (c.known && c.papers.length || c.roll)) {
      papers = photoPapers(c, roll, near).filter((p) => !p.off || !srcs.some((x, i) => i && x.roll && Math.abs(x.roll.width_mm - p.roll) <= 2));
      // Dalle altre solo quello che esce con la loro carta; il resto è già nell'elenco.
      srcs.forEach((x, i) => { if (!i) return; const l = photoPapers(capsOf(x), x.roll); papers.push(...(x.roll ? l.filter((p) => p.here) : labReady(l, null, x.rib)).map((p) => ({ ...p, id: `${idOf(p)}@${x.units[0].key}`, src: x, group: `${srcName(x)} · ${srcWho(x)}` }))); });
    }
    $('#lab-m').textContent = srcs.length > 1 || srcs[0].units.length > 1 ? L('Smistamento: ', 'Sorting: ') + srcs.map((x) => `${srcWho(x)} (${srcName(x).toLowerCase()})`).join(' · ') : [d.name, roll ? (roll.left_cm == null ? srcName(srcs[0]) : L(`carta ${finishText(roll.finish).toLowerCase()} da ${cm(roll.width_mm)} cm, restano ${metres(roll.left_cm)}`, `${finishText(roll.finish).toLowerCase()} ${cm(roll.width_mm)} cm roll, ${metres(roll.left_cm)} left`)) : rib ? L(`nastro ${rib.size || ''}, ${rib.left} stampe`, `ribbon ${rib.size || ''}, ${rib.left} prints`) : ''].filter(Boolean).join(' · ');
    // I formati scelti si ritrovano nell'elenco nuovo; quelli che non ci sono più tornano a quello di tutte.
    const find = (q) => q && (papers.find((p) => idOf(p) === idOf(q)) || papers.find((p) => labName(p) === labName(q) && !p.off));
    for (const p of photos) if (p.set.paper) { const q = find(p.set.paper); if (q) p.set.paper = q; else { delete p.set.paper; p.extra = false; } }
    if (was) o.paper = find(o.paper) || readyAll()[0] || papers[0];
  }
  Promise.all([capsWait, supWait, supsWait, othersWait]).then(([c, s, l]) => {
    if (!alive()) return; caps = c; sup = s; sups = l; speed = labSpeed(c && c.options); if (speed && mem.speed && speed.choices.some((x) => x.id === mem.speed)) drv[speed.key] = mem.speed;
    // Il rotolo dell'ultima volta: se adesso la stampante non lo dice si parte da quello, o da quello del suo driver.
    const r = rollOf(s), set = c && c.papers.find((p) => p.name === c.default); if (r) localStorage.setItem(memKey, JSON.stringify({ ...jsonOf(memKey, {}), roll: r.width_mm }));
    near = r ? 0 : mem.roll || (set && Object.keys(ROLLS).map(Number).find((w) => Math.abs(w - set.w_mm) < 2)) || 0;
    build(); const in_ = loaded(media(), roll); if (in_) drv[media().key] = in_.id;
    const ready = readyAll(), want = preset && byName(preset), old = papers.find((p) => idOf(p) === mem.paper && !p.off);
    o.paper = want || (old && (!mem.paper || ready.includes(old) || !roll) ? old : null) || (c && papers.find((p) => p.name === c.default && (ready.includes(p) || !photoPrinter))) || ready[0] || papers[0]; const saved = preset && presetOf(preset); if (saved) usePreset(saved.name); known = true; settle(); refresh();
    if (preset) msg(want || saved ? L(`Formato «${preset}» impostato.`, `Format “${preset}” set.`) : L(`Ordinate in «${preset}»: scegli carta e formato.`, `Ordered as “${preset}”: choose paper and size.`));
  });
  refresh(); if (files.length) add(files);
  await done;
  closed = true; if (PRINT_NOW === here) PRINT_NOW = null; seen.disconnect(); document.removeEventListener('paste', paste); document.removeEventListener('keydown', esc1, true); $('#dlg').removeEventListener('pointerdown', away); drop.ondragover = drop.ondragleave = drop.ondrop = null; photos.splice(0).forEach(gone);
  if (next) return next();
  if (result) { location.hash = '#/attivita'; if (!from) tuckAway(); }
  return result;
}
