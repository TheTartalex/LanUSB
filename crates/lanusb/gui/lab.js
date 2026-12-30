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
const LAB_NAMES = [[89, 127, '9×13'], [102, 152, '10×15'], [127, 178, '13×18'], [152, 203, '15×20'], [152, 229, '15×23'], [203, 254, '20×25'], [203, 305, '20×30'], [152, 152, '15×15'], [127, 127, '13×13'], [203, 203, '20×20'], [210, 297, 'A4']];
/** Sul rotolo il primo numero è la larghezza del rotolo («15×10»), come lo si
 * vede uscire; sugli altri il lato corto. */
function labName(p) {
  if (p.free || !p.h) return L(`${cm(p.w)} a misura`, `${cm(p.w)} custom length`);
  if (p.pola) return `Polaroid ${cm(p.w)}×${cm(p.h)}`;
  const a = p.trim || p.w, x = Math.min(a, p.h), y = Math.max(a, p.h), k = LAB_NAMES.find(([w, h]) => Math.abs(w - x) < 7 && Math.abs(h - y) < 7 && Math.abs((w / h) / (x / y) - 1) < .04);
  const n = k ? k[2] : `${cm(x)}×${cm(y)}`;
  return p.roll && a > p.h ? n.split('×').reverse().join('×') : n;
}
/** Formati da mostrare subito: quelli che escono con la carta o il nastro montati. */
function labReady(papers, roll, rib) {
  let l;
  if (roll) l = papers.filter((p) => p.here && !p.pola && !p.free);
  else {
    const size = rib && /^(\d+)×(\d+)$/.exec(rib.size || ''), max = size ? [size[1] * 10 + 10, size[2] * 10 + 10] : [215, 312];
    // Due foto uguali sullo stesso formato («6x4 x2») non servono: alle coppie pensa LanUSB.
    l = papers.filter((p) => { const a = Math.min(p.w, p.h), b = Math.max(p.w, p.h); return !p.off && !p.free && !p.pola && a >= 85 && a <= max[0] && b <= max[1] && !/[x×*]\s*[2-9]\s*\)?$/i.test(p.name.replace(/\(\d+[x×][\d.]+\)/, '')); });
  }
  const seen = new Set(); return l.filter((p) => { const n = labName(p); if (seen.has(n)) return false; seen.add(n); return true; }).slice(0, 8);
}
/** Finitura detta dal nome che il driver dà alla carta («… Luster [Family]»). */
const labFinish = (t) => (/semi.?gloss|lust(er|re)|satin|pearl|silk|seta|perla/i.test(t) ? 'satin' : /gloss|lucid|brillant|glänz|brillo/i.test(t) ? 'gloss' : /matt|opac|\bmat\b/i.test(t) ? 'matte' : '');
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
  speed: '<path d="M4 17a8 8 0 1 1 16 0"/><path d="m12 16 4-6"/>', better: '<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 16v4M17 18h4"/>',
};
const LAB_SET = ['paper', 'len', 'fit', 'orient', 'border', 'bg', 'frame', 'frameColor', 'caption', 'names', 'capAt', 'capSize', 'capColor', 'bri', 'con', 'sat', 'bw'];
const LAB_ZERO = { orient: '', border: 0, bg: '#ffffff', frame: 0, frameColor: '#000000', caption: '', names: false, capAt: 'br', capSize: 4, capColor: '#ffffff', bri: 100, con: 100, sat: 100, bw: false, len: 0 };

async function photoLab(d, files = [], { preset = '', from = '' } = {}) {
  const feats = await features(), memKey = `lanusb-lab:${d.key}`, mem = jsonOf(memKey, {});
  const capsWait = feats.includes('print-caps') ? srv(`/devices/${enc(d.key)}/print-caps?client=${enc(S.me.name)}`).catch(() => null) : Promise.resolve(null);
  const supWait = srv(`/devices/${enc(d.key)}/supplies`).catch(() => (SUPPLIES[d.key] || {}).data || null);
  const autoKey = from === 'phone' ? 'autoPhone' : from === 'studio' ? 'autoStudio' : 'auto', roller = /surelab|lab_printer/.test(M3.which(d)), photoPrinter = isLab(d);
  const o = { layout: 'one', fit: mem.fit || 'fill', ...LAB_ZERO, cut: true, logo: null, logoAt: 'br', logoSize: 22, gap: 0, auto: levelOf(mem[autoKey], from === 'phone' ? 'normal' : '') }, drv = {};
  let papers = PAPERS_STD().map(([name, label, w, h]) => ({ name, label, w, h, id: label })), caps = null, speed = null, roll = null, rib = null, paperIs = null, correct = null;
  o.paper = papers[0];
  const photos = [], direct = []; let sending = false, closed = false, result = false, next = null, adv = false, cur = 0, one = false, proof = false, was = false, pop = '';
  const four = (k, t) => `<button type="button" class="lab-b" data-four="${k}"><svg viewBox="0 0 24 24" aria-hidden="true">${LAB_ICON[k]}</svg><span><b>${t}</b><small data-v="${k}"></small></span></button>`;
  const here = { key: d.key, add: (l) => { if (closed || sending) return false; add(l); return true; } }; PRINT_NOW = here;
  const done = dialog(`<header class="lab-h"><div><h3>${L('Stampa foto', 'Print photos')}</h3><p class="meta" id="lab-m">${esc(d.name)}</p></div><span class="grow"></span><span class="lab-seg" role="group" aria-label="${L('Modalità', 'Mode')}"><button type="button" data-mode="">${L('Rapida', 'Quick')}</button><button type="button" data-mode="1">${L('Avanzata', 'Advanced')}</button></span></header>
    <section class="lab-four" id="lab-four">${four('paper', L('Carta e formato', 'Paper and size'))}${four('fit', L('Adatta', 'Fit'))}${four('speed', L('Velocità', 'Speed'))}${four('media', L('Tipo carta', 'Paper type'))}${four('better', L('Migliora', 'Improve'))}<div class="lab-pop" id="lab-pop" hidden></div></section>
    <div class="lab-main" id="lab-main"><div class="lab-left"><div class="lab-stage" id="lab-stage" hidden><canvas aria-label="${L('Anteprima della stampa', 'Print preview')}"></canvas></div><div class="lab-grid" id="lab-grid"></div>
      <label class="drop lab-drop" id="lab-drop"><b>${L('Trascina qui foto, cartelle o PDF', 'Drop photos, folders or PDFs here')}</b><span class="meta">${L('oppure clic per sceglierle, o incolla con Ctrl+V', 'or click to choose them, or paste with Ctrl+V')}</span><input type="file" id="lab-files" accept="image/*,application/pdf" multiple></label></div><aside class="lab-side" id="lab-side" hidden></aside></div>
    <footer class="lab-f"><div><b id="lab-sum"></b><p class="meta" id="lab-msg" role="status"></p></div><span class="grow"></span><button class="btn" value="" formnovalidate>${L('Annulla', 'Cancel')}</button><button class="btn p lab-go" type="button" id="lab-go" disabled>${L('Stampa', 'Print')}</button></footer>`, { wide: true, cls: 'dlg-lab' });
  const grid = $('#lab-grid'), stage = $('#lab-stage'), view = stage.querySelector('canvas'), side = $('#lab-side'), alive = () => !closed && document.contains(grid), msg = (t) => { if (alive()) $('#lab-msg').textContent = t; };
  const idOf = (p) => p.id || p.name || p.label;
  /** Bianco e nero chiesto al driver: si vede anche qui. */
  const mono = () => ((caps && caps.options) || []).some((x) => x.kind === 'color' && (/mono|gr[ae]y/i.test(drv[x.key] || '') || x.key === 'dm:color' && drv[x.key] === '1'));
  /** Quello che vale per una foto: le scelte di tutte, poi le sue. */
  const opts = (p) => { const x = { ...o, ...(p ? p.set : {}) }; if (p && x.names) x.caption = p.name.replace(/\.[^.]+$/, ''); if (mono()) x.bw = true; return x; };
  const sheetOf = (p) => { const s = paginate(opts(p), [Object.create(p, { count: { value: 1 } })])[0]; s.items.forEach((i) => { i.photo = p; }); return s; };
  const now = () => photos[Math.min(cur, photos.length - 1)] || null;
  const remember = () => localStorage.setItem(memKey, JSON.stringify({ ...jsonOf(memKey, {}), fit: o.fit, paper: idOf(o.paper), [autoKey]: o.auto, speed: speed ? drv[speed.key] || '' : mem.speed }));
  /** Cambia un'impostazione per tutte le foto o, in Avanzata, solo per quella che si vede. */
  function set(k, v) {
    const p = now(); if (adv && one && p) p.set[k] = v; else { o[k] = v; photos.forEach((x) => { delete x.set[k]; }); if (['fit', 'paper'].includes(k)) remember(); }
  }
  // Nastro doppio: due stampe per pannello, tagliate dalla stampante.
  const isHalf = (q) => { const h = halfOf(rib); if (!h || !caps || !caps.custom) return false; const a = Math.min(q.w, q.h), b = Math.max(q.w, q.h); return Math.abs(b - h[0]) < 7 && a > h[1] && a < h[2]; };
  /** Solo le voci diverse da come è già impostata la stampante. */
  const picks = () => Object.fromEntries(((caps && caps.options) || []).filter((x) => drv[x.key] && drv[x.key] !== x.current).map((x) => [x.key, drv[x.key]]));
  const dpiNow = () => { const r = ((caps && caps.options) || []).find((x) => x.kind === 'resolution'), m = r && /^(\d+)x(\d+)$/.exec(drv[r.key] || ''); return m && Math.min(+m[1], +m[2]) >= 600 ? 600 : roller ? 360 : 300; };

  // ---- i pulsanti della Rapida
  function sizeNote(p) {
    if (p.off) return L(`rotolo da ${cm(p.roll)}`, `${cm(p.roll)} roll`);
    if (p.trim) return L('da rifilare', 'to trim');
    if (roll && p.h) return `≈ ${photosLeft(roll.left_cm, p.h)}`;
    if (rib) return L(`restano ${isHalf(p) ? rib.left * 2 : rib.left}`, `${isHalf(p) ? rib.left * 2 : rib.left} left`);
    return p.free ? L('secondo la foto', 'to suit the photo') : `${cm(Math.min(p.w, p.h))}×${cm(Math.max(p.w, p.h))} cm`;
  }
  const choose = (list, opt) => [...new Set(list.map((p) => p.group || ''))].map((g) => { const r = list.filter((p) => (p.group || '') === g).map(opt).join(''); return g ? `<optgroup label="${esc(g)}">${r}</optgroup>` : r; }).join('');
  const drvOf = (x) => drv[x.key] || x.current || '';
  const media = () => ((caps && caps.options) || []).find((x) => (x.kind === 'media' || x.kind === 'finish') && x.choices.length > 1);
  /** La voce del driver per la carta che la stampante dice di avere montata; con
   * più voci possibili non si tira a indovinare. */
  const loaded = (m) => { const l = m && roll && roll.finish ? m.choices.filter((c) => labFinish(c.name) === roll.finish) : []; const low = (t) => (t || '').toLowerCase(), n = low(roll && roll.name); return (n && l.find((c) => low(c.name).startsWith(n))) || (l.length === 1 ? l[0] : null) || l.find((c) => c.id === m.current) || null; };
  function buttons() {
    const v = (k, t) => { $(`#lab-four [data-v="${k}"]`).textContent = t; }, b = (k) => $(`#lab-four [data-four="${k}"]`), on = (k, x) => { b(k).classList.toggle('on', x); b(k).setAttribute('aria-pressed', x); };
    const m = media(), mc = m && m.choices.find((c) => c.id === drvOf(m)), kinds = new Set(photos.map((p) => idOf(opts(p).paper)));
    v('paper', [kinds.size > 1 ? L('formati diversi', 'different sizes') : labName(photos.length ? opts(photos[0]).paper : o.paper), m || !roll ? '' : finishText(roll.finish).toLowerCase()].filter(Boolean).join(' · '));
    // Il tipo di carta è già quello montato; se se ne sceglie un altro lo si dice.
    const in_ = loaded(m), other = !!in_ && !!mc && in_ !== mc; $('#lab-four').classList.toggle('five', !!m); b('media').hidden = !m; if (m) b('media').querySelector('b').textContent = lineName(m); b('media').classList.toggle('odd', other);
    if (m) v('media', !mc ? L('Come la stampante', 'As the printer is set') : other ? L(`${labMedia(m, mc)} · montata: ${labMedia(m, in_).toLowerCase()}`, `${labMedia(m, mc)} · loaded: ${labMedia(m, in_).toLowerCase()}`) : in_ ? L(`${labMedia(m, mc)} · quella montata`, `${labMedia(m, mc)} · the loaded one`) : labMedia(m, mc));
    const n = photos.filter((p) => opts(p).fit === 'fill').length, all = photos.length ? n === photos.length : o.fit === 'fill';
    v('fit', all ? L('Tutte: riempiono la carta', 'All: they fill the paper') : n ? L(`${n} su ${photos.length}`, `${n} of ${photos.length}`) : L('No: foto intere', 'No: whole photos')); on('fit', all); b('fit').classList.toggle('some', !all && n > 0);
    const c = speed && speed.choices.find((x) => x.id === drvOf(speed)); v('speed', speed ? (c ? c.name : L('Come la stampante', 'As the printer is set')) : L('La decide la stampante', 'The printer decides')); b('speed').disabled = !speed;
    v('better', o.auto ? L('Acceso', 'On') + (o.auto === 'normal' ? '' : ` · ${BETTER().find((x) => x[0] === o.auto)[1].toLowerCase()}`) : L('Spento', 'Off')); on('better', !!o.auto);
    for (const k of ['paper', 'speed', 'media']) b(k).setAttribute('aria-expanded', pop === k);
  }
  function tiles() {
    const ready = labReady(papers, roll, rib), used = new Set((adv && one && now() ? [now()] : photos).map((p) => idOf(opts(p).paper))); if (!used.size) used.add(idOf(o.paper));
    const list = ready.length ? ready : papers.slice(0, 6), all = [...list, ...papers.filter((p) => used.has(idOf(p)) && !list.includes(p))], top = Math.max(...all.map((p) => Math.max(p.w, p.h || p.w * 1.5)));
    return `<div class="lab-sizes">${all.map((p) => { const w = p.trim || p.w, h = p.h || p.w * 1.5, k = 46 / top, on = used.has(idOf(p)), [sw, sh] = p.roll ? [w, h] : [Math.min(w, h), Math.max(w, h)]; return `<button type="button" class="lab-size${on ? ' on' : ''}${p.off ? ' off' : ''}" data-size="${papers.indexOf(p)}" aria-pressed="${on}"><i><s style="width:${Math.round(sw * k)}px;height:${Math.round(sh * k)}px"></s></i><b>${esc(labName(p))}</b><small>${esc(sizeNote(p))}</small></button>`; }).join('')}</div>${papers.length > all.length ? `<label class="lab-more">${L('Altri formati', 'Other sizes')} <select data-other><option value="">${L('Scegli…', 'Choose…')}</option>${choose(papers.filter((p) => !all.includes(p)), (p) => `<option value="${papers.indexOf(p)}">${esc(p.label)}</option>`)}</select></label>` : ''}`;
  }
  const lineName = (x) => (x.kind === 'media' ? L('Tipo carta', 'Paper type') : x.kind === 'finish' ? L('Finitura', 'Finish') : x.name), nameOf = (x, c) => (x === media() ? labMedia(x, c) : c.name);
  const line = (x) => `<div class="lab-line"><span>${esc(lineName(x))}</span>${x.choices.length <= 4 ? `<span class="lab-seg">${x.choices.map((c) => `<button type="button" data-drv="${esc(x.key)}" data-id="${esc(c.id)}" class="${c.id === drvOf(x) ? 'on' : ''}" aria-pressed="${c.id === drvOf(x)}" title="${esc(c.name)}">${esc(nameOf(x, c))}</button>`).join('')}</span>` : `<select data-dsel="${esc(x.key)}">${x.current ? '' : `<option value="">${L('Come la stampante', 'As the printer is set')}</option>`}${x.choices.map((c) => `<option value="${esc(c.id)}" ${c.id === drvOf(x) ? 'selected' : ''}>${esc(c.name)}</option>`).join('')}</select>`}</div>`;
  function openPop(k) {
    pop = pop === k ? '' : k; const box = $('#lab-pop'); box.hidden = !pop; box.dataset.at = pop;
    if (pop === 'paper') box.innerHTML = tiles();
    if (pop === 'media') { const m = media(), in_ = loaded(m); box.innerHTML = `<div class="lab-sp">${m.choices.map((c) => { const n = labMedia(m, c), sub = [n === c.name ? '' : c.name, in_ === c ? L('montata adesso', 'loaded now') : ''].filter(Boolean); return `<button type="button" class="lab-size${c.id === drvOf(m) ? ' on' : ''}" data-drv="${esc(m.key)}" data-id="${esc(c.id)}" aria-pressed="${c.id === drvOf(m)}"><b>${esc(n)}</b>${sub.map((t) => `<small>${esc(t)}</small>`).join('')}</button>`; }).join('')}</div>`; }
    if (pop === 'speed') box.innerHTML = `<div class="lab-sp">${speed.choices.map((c) => `<button type="button" class="lab-size${c.id === drvOf(speed) ? ' on' : ''}" data-drv="${esc(speed.key)}" data-id="${esc(c.id)}" aria-pressed="${c.id === drvOf(speed)}"><b>${esc(c.name)}</b>${c.note ? `<small>${esc(c.note)}</small>` : ''}</button>`).join('')}</div>`;
    buttons();
  }
  /** Clic e scelte uguali nei riquadri della Rapida e nel pannello dell'Avanzata. */
  function common(e) {
    const t = e.target, s = t.closest('[data-size]'), v = t.closest('[data-drv]');
    if (e.type === 'change') { if (t.matches('[data-other]') && t.value) set('paper', papers[t.value]); else if (t.dataset.dsel) { if (t.value) drv[t.dataset.dsel] = t.value; else delete drv[t.dataset.dsel]; } else return false; } else if (s) set('paper', papers[s.dataset.size]); else if (v) drv[v.dataset.drv] = v.dataset.id; else return false;
    const id = pop; remember(); if (id) { pop = ''; openPop(id); const f = $('#lab-pop .on'); if (f) f.focus(); } refresh(); return true;
  }
  $('#lab-pop').onclick = $('#lab-pop').onchange = common;
  $('#lab-four').onclick = (e) => {
    const b = e.target.closest('[data-four]'); if (!b) return; const k = b.dataset.four;
    if (['paper', 'speed', 'media'].includes(k)) return openPop(k); openPop('');
    if (k === 'fit') set('fit', photos.length && photos.some((p) => opts(p).fit !== 'fill') || !photos.length && o.fit !== 'fill' ? 'fill' : 'fit');
    if (k === 'better') { o.auto = o.auto ? '' : 'normal'; photos.forEach((p) => { p.asis = false; }); remember(); }
    refresh();
  };

  // ---- le stampe
  const shown = (p) => { if (!o.auto || p.asis || was && adv && p === now()) return p.small; if (!p.best || p.best.level !== o.auto) better(); return p.best ? p.best.im : p.small; };
  /** Punti per pollice veri: sotto 150 si vede sgranata. */
  const sharp = (p) => { const q = sheetOf(p).items[0].slot, tall = p.rot % 180, w = tall ? p.h : p.w, h = tall ? p.w : p.h, f = opts(p).fit === 'fill' ? Math.min(w / q.w, h / q.h) : Math.max(w / q.w, h / q.h); return f / p.zoom * 25.4; };
  function paintCard(i) {
    const p = photos[i], f = grid.querySelector(`[data-i="${i}"]`); if (!f || !p) return;
    const c = f.querySelector('canvas'), s = sheetOf(p), box = adv ? 78 : 176, k = Math.min(box / s.w, box / s.h), r = Math.min(2, devicePixelRatio || 1);
    c.style.width = `${s.w * k}px`; c.style.height = `${s.h * k}px`; c.width = Math.round(s.w * k * r); c.height = Math.round(s.h * k * r); drawSheet(c.getContext('2d'), s, opts(p), k * r, shown, {});
    f.classList.toggle('no', !p.count); f.querySelector('.lab-n b').textContent = p.count; if (adv) return;
    const on = opts(p).fit === 'fill', b = f.querySelector('.lab-fit'); b.classList.toggle('on', on); b.setAttribute('aria-pressed', on);
    f.querySelector('.lab-low').hidden = sharp(p) >= 150;
  }
  function cards() {
    const copies = `<span class="lab-n" title="${L('Copie', 'Copies')}"><button type="button" data-m aria-label="${L('Una in meno', 'One less')}">−</button><b></b><button type="button" data-p aria-label="${L('Una in più', 'One more')}">+</button></span>`, fitTip = L('Acceso: la foto riempie la carta e quello che avanza si taglia. Spento: foto intera, con i bordi bianchi.', 'On: the photo fills the paper and what is left over is cut. Off: whole photo, with white borders.');
    $(`#lab-four [data-four="fit"]`).title = fitTip;
    grid.innerHTML = photos.map((p, i) => `<figure class="lab-c${adv && i === cur ? ' on' : ''}" data-i="${i}"><button type="button" class="lab-pic" data-pick title="${adv ? esc(p.name) : fitTip}" aria-label="${esc(p.name)}"><canvas></canvas></button><button type="button" class="lab-x" data-x title="${L('Togli', 'Remove')}" aria-label="${L('Togli', 'Remove')} ${esc(p.name)}">×</button>
      <figcaption>${adv ? '' : `<button type="button" class="lab-fit" data-fit><i></i>${L('Adatta', 'Fit')}</button>`}${copies}</figcaption>${adv ? '' : `<em class="lab-low" hidden title="${L('Pochi punti per questo formato: può uscire sgranata. Meglio un formato più piccolo.', 'Few pixels for this size: it may look soft. A smaller size is better.')}">${L('risoluzione bassa', 'low resolution')}</em>`}</figure>`).join('')
      + direct.map((f, i) => `<figure class="lab-c"><div class="lab-pic" title="${esc(f.name)}"><div class="st-raw">TIFF</div></div><button type="button" class="lab-x" data-dx="${i}" aria-label="${L('Togli', 'Remove')}">×</button></figure>`).join('');
    photos.forEach((_, i) => paintCard(i)); $('#lab-drop').classList.toggle('small', photos.length + direct.length > 0);
  }
  grid.onclick = (e) => {
    const dx = e.target.closest('[data-dx]'); if (dx) { direct.splice(dx.dataset.dx, 1); return refresh(); }
    const f = e.target.closest('[data-i]'), b = e.target.closest('button'); if (!f || !b) return; const i = +f.dataset.i, p = photos[i];
    if (b.hasAttribute('data-x')) { gone(p); photos.splice(i, 1); cur = Math.max(0, Math.min(cur, photos.length - 1)); return refresh(); }
    if (adv && b.hasAttribute('data-pick')) { cur = i; return refresh(); }
    if (b.hasAttribute('data-pick') || b.hasAttribute('data-fit')) { p.set.fit = opts(p).fit === 'fill' ? 'fit' : 'fill'; paintCard(i); return buttons(); }
    p.count = Math.max(0, Math.min(200, p.count + (b.hasAttribute('data-p') ? 1 : -1))); paintCard(i); sum();
  };
  function refresh() { if (!alive()) return; if (adv) panel(); mode(); buttons(); cards(); big(); sum(); }

  // ---- il conto: stampe, carta, nastro
  function sum() {
    const n = photos.reduce((a, p) => a + p.count, 0) + direct.length, per = new Map(); let mm = 0, half = 0, full = direct.length, off = null, trim = false;
    for (const p of photos) if (p.count) { const q = opts(p).paper, s = sheetOf(p), nm = labName(q); per.set(nm, (per.get(nm) || 0) + p.count); mm += ((q.free ? (Math.abs(s.w - q.w) < .1 ? s.h : s.w) : q.h) + 4) * p.count; if (isHalf(q)) half += p.count; else full += p.count; if (q.off) off = q; trim = trim || !!q.trim; }
    const go = $('#lab-go'); go.disabled = !n || sending; go.textContent = n ? (n === 1 ? L('Stampa 1 foto', 'Print 1 photo') : L(`Stampa ${n} foto`, `Print ${n} photos`)) : L('Stampa', 'Print');
    const panels = Math.ceil(half / 2) + full, bits = []; $('#lab-sum').textContent = [...per].map(([k, v]) => `${v} × ${k}`).join(' · ');
    if (n) {
      if (off) bits.push(L(`Nella stampante adesso c’è un altro rotolo: monta quello da ${cm(off.roll)} cm.`, `Another roll is loaded right now: load the ${cm(off.roll)} cm one.`));
      else if (roll) bits.push(mm / 10 > roll.left_cm ? L(`Servono ${metres(mm / 10)} di carta: sul rotolo ne restano ${metres(roll.left_cm)}.`, `${metres(mm / 10)} of paper needed: ${metres(roll.left_cm)} left on the roll.`) : L(`Usa ${metres(mm / 10)} di rotolo su ${metres(roll.left_cm)}.`, `Uses ${metres(mm / 10)} of the roll, out of ${metres(roll.left_cm)}.`));
      else if (rib) { bits.push(panels > rib.left ? L(`Il nastro non basta: servono ${panels} stampe, ne restano ${rib.left}.`, `Not enough ribbon: ${panels} prints needed, ${rib.left} left.`) : L(`Dopo questa stampa ne restano ${rib.left - panels} sul nastro.`, `${rib.left - panels} prints left on the ribbon after this.`)); if (half) bits.push(half % 2 ? L('Escono a due a due: con una in più non si spreca mezzo nastro.', 'They come out two at a time: one more avoids wasting half a panel.') : L('Escono a due a due, già tagliate.', 'They come out two at a time, already cut.')); }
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
    const s = sheetOf(p), r = Math.min(2, devicePixelRatio || 1), k = kpx = Math.max(.1, Math.min((stage.clientWidth - 40) / s.w, (stage.clientHeight - 40) / s.h)); view.style.width = `${s.w * k}px`; view.style.height = `${s.h * k}px`; view.width = Math.round(s.w * k * r); view.height = Math.round(s.h * k * r);
    const g = view.getContext('2d', { willReadFrequently: true }); drawSheet(g, s, opts(p), k * r, shown, {}); if (proof && paperIs && paperIs.table) g.putImageData(applyTable(g.getImageData(0, 0, view.width, view.height), paperIs.table), 0, 0);
  }
  const paint = () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(() => { if (!alive()) return; big(); if (adv && one) paintCard(cur); else photos.forEach((_, i) => paintCard(i)); sum(); }); };
  view.onpointerdown = (e) => { const p = now(); drag = { x: e.clientX, y: e.clientY, dx: p.dx, dy: p.dy }; view.setPointerCapture(e.pointerId); };
  view.onpointermove = (e) => { const p = now(); if (!drag || opts(p).fit === 'fit') return; const q = sheetOf(p).items[0].slot, pr = ratio(p), z = pr > q.w / q.h ? q.h : q.w / pr, ox = Math.max(.01, (z * pr * p.zoom - q.w) / 2), oy = Math.max(.01, (z * p.zoom - q.h) / 2), lim = (n) => Math.max(-1, Math.min(1, n)); p.dx = lim(drag.dx + (e.clientX - drag.x) / kpx / ox); p.dy = lim(drag.dy + (e.clientY - drag.y) / kpx / oy); paint(); };
  view.onpointerup = view.onpointercancel = () => { drag = null; };
  stage.onwheel = (e) => { const p = now(); if (!p) return; e.preventDefault(); p.zoom = Math.max(1, Math.min(4, p.zoom * Math.exp(-e.deltaY * .0015))); const z = side.querySelector('[data-zoom]'); if (z) z.value = p.zoom * 100; paint(); };
  const shut = new Set(jsonOf('lanusb-lab-shut', []));
  function panel() {
    const p = now(), x = { ...opts(one ? p : null), bw: (one && p && 'bw' in p.set ? p.set.bw : o.bw) }, q = x.paper, seg = (n, list) => `<span class="lab-seg">${list.map(([v, t]) => `<button type="button" data-k="${n}" data-val="${v}" class="${String(x[n]) === String(v) ? 'on' : ''}" aria-pressed="${String(x[n]) === String(v)}">${t}</button>`).join('')}</span>`;
    const row = (t, c) => `<div class="lab-line"><span>${t}</span>${c}</div>`, sld = (n, t, a, b, u = '%', st = 1) => `<label class="lab-r"><span>${t}</span><output>${dec(x[n])}${u}</output><input type="range" data-r="${n}" data-u="${u}" min="${a}" max="${b}" step="${st}" value="${x[n]}"></label>`, col = (n) => `<input type="color" data-c="${n}" value="${x[n]}">`;
    const sec = (id, t, body) => `<details class="lab-sec" data-sec="${id}" ${shut.has(id) ? '' : 'open'}><summary>${t}</summary>${body}</details>`, list = (caps && caps.options) || [], pres = jsonOf('lanusb-print-presets', []).filter((z) => z.layout === 'one'), top = side.scrollTop;
    side.innerHTML = `<div class="lab-scope"><span class="lab-seg"><button type="button" data-one="" class="${one ? '' : 'on'}" aria-pressed="${!one}">${L('Tutte le foto', 'All photos')}</button><button type="button" data-one="1" class="${one ? 'on' : ''}" aria-pressed="${one}" ${p ? '' : 'disabled'}>${L('Solo questa', 'Only this one')}</button></span></div>
      ${sec('carta', L('Carta', 'Paper'), row(L('Formato', 'Size'), `<select data-paper>${choose(papers, (z) => `<option value="${papers.indexOf(z)}" ${z === q ? 'selected' : ''}>${esc(z.label)}</option>`)}</select>`) + (q.free ? row(L('Lunghezza mm', 'Length mm'), `<input type="number" data-num="len" min="${q.min}" max="${q.max}" value="${x.len || ''}" placeholder="${L('secondo la foto', 'to suit the photo')}">`) : '') + row(L('Verso', 'Orientation'), seg('orient', [['', L('Automatico', 'Automatic')], ['v', L('Verticale', 'Portrait')], ['h', L('Orizzontale', 'Landscape')]])))}
      ${list.length ? sec('driver', L('Impostazioni del driver', 'Driver settings'), list.map(line).join('') + `<p class="meta">${L('Valgono per tutte le foto di questa stampa. La stampante resta impostata com’è.', 'They apply to all the photos of this print. The printer keeps its own settings.')}</p>`) : ''}
      ${sec('foto', L('Foto', 'Photo'), row(L('Sulla carta', 'On the paper'), seg('fit', [['fill', L('Adatta', 'Fit')], ['fit', L('Intera', 'Whole')]])) + (p ? row(L('Gira', 'Rotate'), `<span class="lab-seg"><button type="button" data-turn="270" aria-label="${L('Gira a sinistra', 'Rotate left')}">↺</button><button type="button" data-turn="90" aria-label="${L('Gira a destra', 'Rotate right')}">↻</button></span>`) + `<label class="lab-r"><span>${L('Ingrandimento', 'Zoom')}</span><output></output><input type="range" data-zoom min="100" max="400" value="${Math.round(p.zoom * 100)}"></label>` : '')
        + row(L('Migliora', 'Improve'), `<select data-auto>${BETTER().map(([v, t]) => `<option value="${v}" ${v === o.auto ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + (o.auto && p ? `<label class="chk"><input type="checkbox" data-asis ${p.asis ? 'checked' : ''}> ${L('Questa foto lasciala com’è', 'Leave this photo as it is')}</label><label class="chk"><input type="checkbox" data-was ${was ? 'checked' : ''}> ${L('Vedi com’era', 'See how it was')}</label>` : '') + sld('bri', L('Luminosità', 'Brightness'), 50, 150) + sld('con', L('Contrasto', 'Contrast'), 50, 150) + sld('sat', L('Saturazione', 'Saturation'), 0, 200) + `<label class="chk"><input type="checkbox" data-b="bw" ${x.bw ? 'checked' : ''}> ${L('Bianco e nero', 'Black and white')}</label>`
        + (paperIs && paperIs.table ? `<label class="chk"><input type="checkbox" data-proof ${proof ? 'checked' : ''}> ${paperIs.finish ? L(`Vedi su carta ${finishText(paperIs.finish).toLowerCase()}`, `See on ${finishText(paperIs.finish).toLowerCase()} paper`) : L('Vedi su carta', 'See on paper')}</label>` : '') + (paperIs && paperIs.fix ? `<label class="chk"><input type="checkbox" data-corr ${correct ? 'checked' : ''}> ${L('Correzione dei colori di questa stampante', 'Colour correction of this printer')}</label>` : ''))}
      ${sec('bordi', L('Bordi e riquadri', 'Borders and frames'), sld('border', L('Bordo', 'Border'), 0, 40, ' mm') + row(L('Colore del bordo', 'Border colour'), col('bg')) + sld('frame', L('Riquadro attorno alla foto', 'Frame around the photo'), 0, 8, ' mm', .5) + row(L('Colore del riquadro', 'Frame colour'), col('frameColor')))}
      ${sec('scritta', L('Scritta', 'Caption'), `<input type="text" data-t="caption" maxlength="60" value="${esc(x.names ? '' : x.caption)}" ${x.names ? 'disabled' : ''} placeholder="${L('es. data o nome', 'e.g. date or name')}" aria-label="${L('Scritta', 'Caption')}"><label class="chk"><input type="checkbox" data-b="names" ${x.names ? 'checked' : ''}> ${L('Il nome del file', 'The file name')}</label>` + row(L('Dove', 'Where'), `<select data-s="capAt">${[['br', L('In basso a destra', 'Bottom right')], ['bc', L('In basso al centro', 'Bottom centre')], ['bl', L('In basso a sinistra', 'Bottom left')], ['under', L('Sotto la foto, sul bordo', 'Below the photo, on the border')]].map(([v, t]) => `<option value="${v}" ${v === x.capAt ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + sld('capSize', L('Grandezza', 'Size'), 2, 20, ' mm', .5) + row(L('Colore', 'Colour'), col('capColor')))}
      ${sec('logo', L('Logo o firma', 'Logo or signature'), `<div class="lab-line"><label class="btn">${L('Scegli immagine…', 'Choose a picture…')}<input type="file" data-logo accept="image/png,image/webp,image/jpeg,image/svg+xml" hidden></label>${o.logo ? `<button type="button" class="btn" data-nologo>${L('Togli', 'Remove')}</button>` : ''}</div>` + (o.logo ? row(L('Dove', 'Where'), `<select data-s="logoAt">${LOGO_AT().map(([v, t]) => `<option value="${v}" ${v === o.logoAt ? 'selected' : ''}>${t}</option>`).join('')}</select>`) + sld('logoSize', L('Grandezza', 'Size'), 8, 60) : ''))}
      ${sec('altro', L('Più foto su un foglio', 'Several photos on a sheet'), `<div class="lab-comps">${LAYOUTS().filter(([v]) => (photoPrinter ? LAB_LAYOUTS.includes(v) : v !== 'one')).map(([v, t]) => `<button type="button" class="btn" data-comp="${v}">${esc(t)}</button>`).join('')}<button type="button" class="btn" data-comp="one">${L('Foglio di prova e misure', 'Test sheet and sizes')}</button></div>`)}
      ${sec('salva', L('Impostazioni salvate', 'Saved settings'), `<div class="lab-comps">${pres.map((z) => `<span class="chip-b"><button type="button" data-pre="${esc(z.name)}">${esc(z.name)}</button><button type="button" data-prex="${esc(z.name)}" aria-label="${L('Togli', 'Remove')} ${esc(z.name)}">×</button></span>`).join('')}</div><div class="lab-line"><input type="text" data-prename maxlength="30" placeholder="${L('Nome', 'Name')}" aria-label="${L('Nome', 'Name')}"><button type="button" class="btn" data-save>${L('Salva', 'Save')}</button></div>`)}
      <button type="button" class="btn" data-zero>${L('Rimetti tutto com’era', 'Put everything back')}</button>`;
    side.scrollTop = top; side.querySelectorAll('details').forEach((s) => { s.ontoggle = () => { if (s.open) shut.delete(s.dataset.sec); else shut.add(s.dataset.sec); localStorage.setItem('lanusb-lab-shut', JSON.stringify([...shut])); }; });
  }
  side.oninput = (e) => {
    const t = e.target, D = t.dataset, p = now();
    if (D.r) { const v = +t.value; if (D.r === 'logoSize') o.logoSize = v; else set(D.r, v); t.previousElementSibling.textContent = dec(v) + D.u; } else if (D.c) set(D.c, t.value); else if (D.t) set(D.t, t.value); else if ('zoom' in D) p.zoom = t.value / 100; else if (D.num) { const v = +t.value; set(D.num, v >= +t.min && v <= +t.max ? v : 0); } else return;
    paint();
  };
  side.onchange = (e) => {
    const t = e.target, D = t.dataset, p = now(); if (common(e)) return;
    if ('paper' in D) set('paper', papers[t.value]); else if (D.s) { if (D.s === 'logoAt') o.logoAt = t.value; else set(D.s, t.value); } else if (D.b) set(D.b, t.checked); else if ('auto' in D) { o.auto = t.value; remember(); } else if ('asis' in D) p.asis = t.checked; else if ('proof' in D) proof = t.checked; else if ('was' in D) was = t.checked; else if ('corr' in D) correct = t.checked; else if ('logo' in D) return readLogo(t.files[0]); else return;
    refresh();
  };
  side.onclick = (e) => {
    const b = e.target.closest('button'); if (!b) return; const D = b.dataset, p = now(); if (common(e)) return;
    if (D.k) set(D.k, D.val); else if ('one' in D) one = !!D.one; else if (D.turn) (one ? [p] : photos).forEach((x) => { x.rot = (x.rot + +D.turn) % 360; });
    else if ('zero' in D) { Object.assign(o, LAB_ZERO, { fit: 'fill' }); Object.keys(drv).forEach((k) => delete drv[k]); photos.forEach((x) => { x.set = {}; Object.assign(x, { rot: 0, zoom: 1, dx: 0, dy: 0, asis: false }); }); remember(); } else if ('nologo' in D) { localStorage.removeItem('lanusb-print-logo'); o.logo = null; } else if (D.pre) usePreset(D.pre); else if (D.prex) localStorage.setItem('lanusb-print-presets', JSON.stringify(jsonOf('lanusb-print-presets', []).filter((x) => x.name !== D.prex)));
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
  const esc1 = (e) => { if (e.key === 'Escape' && pop) { e.preventDefault(); e.stopPropagation(); openPop(''); } }, away = (e) => { if (pop && !e.target.closest('#lab-four')) openPop(''); };
  document.addEventListener('keydown', esc1, true); $('#dlg').addEventListener('pointerdown', away);
  const seen = new ResizeObserver(() => { if (alive()) big(); }); seen.observe(stage);

  // ---- «Migliora», una foto alla volta
  let busy = false; const gone = (p) => { p.gone = true; p.small.close(); if (p.best) p.best.im.close(); };
  const paperWait = feats.includes('print-paper') ? paperInfo(d) : Promise.resolve(null), paperSoon = Promise.race([paperWait.catch(() => null), new Promise((r) => setTimeout(r, 6000))]);
  async function better() {
    if (busy) return; busy = true; await paperSoon;
    try {
      for (;;) {
        const todo = photos.filter((p) => !p.asis && (!p.best || p.best.level !== o.auto)); if (!alive() || !o.auto || !todo.length) break;
        if (!sending) msg(L(`Miglioro le foto… ne mancano ${todo.length}`, `Improving the photos… ${todo.length} to go`));
        const p = adv && todo.includes(now()) ? now() : todo[0], b = await improvePhoto(p.small, o.auto, p.plan, paperIs); if (p.gone) { b.im.close(); continue; }
        if (p.best) p.best.im.close(); p.best = b; p.plan = b.plan; if (alive()) { paintCard(photos.indexOf(p)); if (p === now()) big(); }
      }
    } catch (e) { if (alive() && !sending) { o.auto = ''; refresh(); toast(e.message, true); } }
    busy = false; if (alive()) sum();
  }
  paperWait.then((r) => { if (!r || !alive()) return; paperIs = r; if (correct === null) correct = r.auto_fix; if (adv) panel(); }).catch(() => {});

  // ---- foto da aggiungere
  async function add(list) {
    const all = [...list]; let n = 0;
    await eachPicture(all, msg, async (f) => {
      if (!alive()) return false; n++; if (!f.whole) msg(L(`Lettura delle foto… ${n} di ${Math.max(n, all.length)}`, `Reading the photos… ${n} of ${Math.max(n, all.length)}`));
      try { const p = await loadPhoto(f); if (!alive()) { p.small.close(); return false; } p.set = f.whole ? { fit: 'fit' } : {}; photos.push(p); } catch (e) { if (!alive()) return false; if (/tiff?$/i.test(f.name) || /tiff/.test(f.type)) direct.push(f); else toast(L(`${f.name}: immagine non leggibile`, `${f.name}: unreadable image`), true); }
      if (n % 6 === 0) refresh();
      return true;
    });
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
    const cache = new Map(), todo = photos.filter((p) => p.count), total = todo.length + direct.length, options = picks(); let n = 0, sent = 0;
    const send = async (blob, name, media, times, fit = 'fill') => { if (!alive() || !$('#dlg').open) throw new Error(L('invio interrotto', 'sending stopped')); await srv(`/devices/${enc(d.key)}/print?client=${enc(S.me.name)}&name=${enc(name)}&settings=${enc(JSON.stringify({ copies: times, media: media || null, fit, options, ...(paperIs && paperIs.fix ? { color_fix: !!correct } : {}) }))}`, { method: 'POST', body: blob, headers: { 'content-type': 'application/octet-stream' } }); sent += 1; };
    const paintFull = async (p) => { msg(L(`Preparo la foto ${++n} di ${total}…`, `Preparing photo ${n} of ${total}…`)); return sheetCanvas(sheetOf(p), opts(p), cache, paperIs); };
    const name = (p) => fixName(p.name.replace(/\.[^.]+$/, ''));
    try {
      await paperSoon;
      // Formato per formato: sul nastro doppio le piccole viaggiano a coppie, in un lavoro solo.
      const groups = new Map(); for (const p of todo) { const q = opts(p).paper, k = idOf(q); if (!groups.has(k)) groups.set(k, { q, list: [] }); groups.get(k).list.push(p); }
      for (const { q, list } of groups.values()) {
        const row = list.flatMap((p) => Array(p.count).fill(p));
        if (isHalf(q) && row.length > 1) {
          for (let i = 0; i < row.length;) {
            const images = [], pages = [], at = new Map(); let bytes = 0;
            while (i < row.length && pages.length < 100) {
              const p = row[i]; if (!at.has(p)) { if (images.length >= 8 || bytes > 90e6) break; const c = await paintFull(p); bytes += c.width * c.height * 3; at.set(p, images.length); images.push(c); }
              pages.push(at.get(p)); i++;
            }
            // Dispari in mezzo alla serie: l'ultima passa al lavoro dopo, in coppia.
            if (pages.length % 2 && i < row.length && pages.length > 1) { const l = pages.pop(); i--; if (!pages.includes(l)) { images.pop(); n--; } }
            await send(tiffOf(images, pages, images[0].dpi), `${name(row[i - 1])}.tif`, q.name, 1);
          }
        } else for (const p of list) { const s = sheetOf(p), c = await paintFull(p), b = await new Promise((ok, no) => c.toBlob((x) => (x ? ok(x) : no(new Error(L('foglio non creato', 'sheet not created')))), 'image/jpeg', .97)); await send(b, `${name(p)}.jpg`, s.media || q.name, p.count); }
      }
      for (const f of direct) { msg(L(`Preparo la foto ${++n} di ${total}…`, `Preparing photo ${n} of ${total}…`)); await send(f, fixName(f.name), o.paper.free ? null : o.paper.name, 1, o.fit); }
      const all = todo.reduce((a, p) => a + p.count, 0) + direct.length; result = true; toast(all === 1 ? L('Foto in coda di stampa', 'Photo queued for printing') : L(`${all} foto in coda di stampa`, `${all} photos queued for printing`)); closeDialog('ok');
    } catch (e) { sending = false; if (alive()) { sum(); msg(L('Non inviata: ', 'Not sent: ') + e.message + (sent ? L(` (${sent} lavori sono già in coda)`, ` (${sent} jobs are already queued)`) : '')); } }
    cache.forEach((b) => b.close());
  };

  Promise.all([capsWait, supWait]).then(([c, sup]) => {
    if (!alive()) return; caps = c; rib = ribbonOf(sup); roll = rollOf(sup); speed = labSpeed(c && c.options); if (speed && mem.speed && speed.choices.some((x) => x.id === mem.speed)) drv[speed.key] = mem.speed;
    const in_ = loaded(media()); if (in_) drv[media().key] = in_.id;
    $('#lab-m').textContent = [d.name, roll ? L(`carta ${finishText(roll.finish).toLowerCase()} da ${cm(roll.width_mm)} cm, restano ${metres(roll.left_cm)}`, `${finishText(roll.finish).toLowerCase()} ${cm(roll.width_mm)} cm roll, ${metres(roll.left_cm)} left`) : rib ? L(`nastro ${rib.size || ''}, ${rib.left} stampe`, `ribbon ${rib.size || ''}, ${rib.left} prints`) : ''].filter(Boolean).join(' · ');
    if (c && (c.known && c.papers.length || c.roll)) papers = photoPapers(c, roll);
    const ready = labReady(papers, roll, rib), ask = /(\d+)\s*[x×]\s*(\d+)/i.exec(preset), key = (s) => s.replace(/[^\d×]/g, ''), want = ask && [...ready, ...papers].find((p) => { const n = key(labName(p)); return n === `${ask[1]}×${ask[2]}` || n === `${ask[2]}×${ask[1]}`; }), old = papers.find((p) => idOf(p) === mem.paper && !p.off);
    o.paper = want || (old && (!mem.paper || ready.includes(old) || !roll) ? old : null) || (c && papers.find((p) => p.name === c.default && (ready.includes(p) || !photoPrinter))) || ready[0] || papers[0]; const saved = preset && presetOf(preset); if (saved) usePreset(saved.name); refresh();
    if (preset) msg(want || saved ? L(`Formato «${preset}» impostato.`, `Format “${preset}” set.`) : L(`Ordinate in «${preset}»: scegli carta e formato.`, `Ordered as “${preset}”: choose paper and size.`));
  });
  refresh(); if (files.length) add(files);
  await done;
  closed = true; if (PRINT_NOW === here) PRINT_NOW = null; seen.disconnect(); document.removeEventListener('paste', paste); document.removeEventListener('keydown', esc1, true); $('#dlg').removeEventListener('pointerdown', away); drop.ondragover = drop.ondragleave = drop.ondrop = null; photos.splice(0).forEach(gone);
  if (next) return next();
  if (result) { location.hash = '#/attivita'; if (!from) tuckAway(); }
  return result;
}
