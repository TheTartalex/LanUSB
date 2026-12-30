// LanUSB: carta, nastro e inchiostri delle stampanti, disegnati.
'use strict';

// Formati delle Epson SureLab (e delle Fujifilm uguali) per larghezza del
// rotolo in mm: [lunghezza, larghezza se si rifila, cosa]. 0 = a misura. In ordine
// da quelli che si stampano di più: i primi sono quelli proposti.
const ROLLS = {
  89: [[127], [89], [0]],
  102: [[152], [136], [102], [180], [135, 90, 'gloss'], [136, 0, 'pola'], [152, 0, 'pola'], [0]],
  127: [[178], [127], [190], [169], [89], [152, 102], [127, 90, 'gloss'], [0]],
  152: [[102], [203], [228], [152], [276], [178, 127], [90, 140, 'gloss'], [102, 0, 'pola'], [0]],
  203: [[305], [254], [203], [152], [102], [178], [225], [0]],
  210: [[297], [148], [0]],
};
const ROLL_FULL = 6500; // cm di un rotolo nuovo
const cm = (mm) => (mm / 10).toLocaleString(LOC, { maximumFractionDigits: 1 });
const finishText = (f) => ({ gloss: L('Lucida', 'Glossy'), satin: L('Satinata', 'Satin'), matte: L('Opaca', 'Matte') })[f] || L('Carta', 'Paper');
const formatName = (roll, [len, wide]) => { const w = wide || roll; return len ? `${cm(w)}×${cm(len)}` : L(`${cm(w)} a misura`, `${cm(w)} custom length`); };
/** Quante foto lunghe `len` mm ci stanno in `left` cm: tra una e l'altra passano 4 mm, l'inizio si perde. */
function photosLeft(left, len) {
  const n = Math.max(0, Math.floor((left - 10) / (len / 10 + .4)));
  return n >= 100 ? Math.floor(n / 10) * 10 : n;
}
const metres = (c) => (c / 100).toLocaleString(LOC, { maximumFractionDigits: c < 1000 ? 1 : 0 }) + ' m';

// I nomi delle sfumature dipendono solo dalla stampante: la scheda si
// ridisegna solo se cambia qualcosa.
const svgId = (s) => 'sp' + String(s).replace(/[^a-z0-9]/gi, '');
/** Il rotolo visto di fianco: la carta è spessa quanto quella rimasta. */
function rollSvg(f, id) {
  const R = 11 + 11.5 * Math.sqrt(Math.max(0, Math.min(1, f))); let s = '';
  for (let r = 10.5; r < R - .6; r += 1.7) s += `<circle cx="24" cy="24" r="${r.toFixed(1)}" fill="none" stroke="#000" stroke-opacity=".1" stroke-width=".5"/>`;
  return `<svg class="roll" viewBox="0 0 48 48" aria-hidden="true"><defs><radialGradient id="${id}" cx=".38" cy=".3" r=".9"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#CFE0F2"/></radialGradient></defs><circle cx="24" cy="24" r="22.5" fill="none" stroke="currentColor" stroke-opacity=".18" stroke-dasharray="2 2.4"/><path d="M24 ${(23.7 + R).toFixed(1)}H47v-2.2H30z" fill="#CFE0F2" stroke="#8FA9C4" stroke-width=".5"/><circle cx="24" cy="24" r="${R.toFixed(1)}" fill="url(#${id})" stroke="#8FA9C4" stroke-width=".7"/>${s}<circle cx="24" cy="24" r="8.6" fill="#B98B5A"/><circle cx="24" cy="24" r="6.3" fill="var(--panel)" stroke="#8A6238" stroke-width=".7"/></svg>`;
}
/** Il nastro di una sublimazione. Passa dal rocchetto di sinistra a quello di
 * destra: il primo si svuota, il secondo si gonfia, e dal centro in poi i
 * colori già usati sfumano nel grigio. */
function ribbonSvg(f, id) {
  const u = Math.max(0, Math.min(1, f)), W = 268, H = 78, t = 13, h = 52, pw = 25, size = (v) => 13 + 57 * v ** 0.7, wl = size(u), wr = size(1 - u), x0 = 1 + wl, x1 = W - 1 - wr, n = (v) => v.toFixed(1);
  const stops = (l) => l.map(([o, c, a]) => `<stop offset="${o}" stop-color="${c}"${a === undefined ? '' : ` stop-opacity="${a}"`}/>`).join('');
  const core = (x, w, g, top) => {
    let turns = ''; for (let v = 5; v < w - 3; v += 4.5) turns += `<rect x="${n(x + v)}" y="${t - 3}" width=".7" height="${h + 6}" fill="#000" fill-opacity=".13"/>`;
    return `<rect x="${n(x + w / 2 - 4)}" y="2" width="8" height="${H - 4}" rx="3" fill="#6B7482"/><rect x="${n(x + w / 2 - 4)}" y="2" width="3" height="${H - 4}" rx="1.5" fill="#fff" fill-opacity=".35"/><rect x="${n(x)}" y="${t - 4}" width="${n(w)}" height="${h + 8}" rx="${n(Math.min(9, w / 3))}" fill="url(#${id}${g})"/>${turns}<ellipse cx="${n(x + w / 2)}" cy="${t - 2}" rx="${n(w / 2 - 1.5)}" ry="3" fill="${top}"/>`;
  };
  // I pannelli scorrono verso destra a ogni stampa.
  let s = '', lines = ''; const cols = ['#FFD21A', '#E4137F', '#00A4E4', '']; let k = 0;
  for (let x = x0 - pw + (1 - u) * 400 % pw; x < x1; x += pw, k++) {
    s += `<rect x="${n(x)}" y="${t}" width="${pw}" height="${h}" fill="${cols[k % 4] || '#DDE8F2'}"/>${cols[k % 4] ? '' : `<path d="M${n(x + 4)} ${t + h}L${n(x + 15)} ${t}h5L${n(x + 9)} ${t + h}z" fill="#fff" fill-opacity=".8"/>`}`;
    lines += `<rect x="${n(x + pw - .6)}" y="${t}" width="1.2" height="${h}" fill="#1B2430" fill-opacity=".5"/>`;
  }
  const band = `x="${n(x0)}" y="${t}" width="${n(x1 - x0)}" height="${h}"`;
  return `<svg class="rib" viewBox="0 0 ${W} ${H}" aria-hidden="true"><defs><clipPath id="${id}c"><rect ${band}/></clipPath><linearGradient id="${id}a">${stops([[0, '#2B3350'], [.28, '#56629A'], [.45, '#8C98CF'], [.7, '#4B5688'], [1, '#262D48']])}</linearGradient><linearGradient id="${id}b">${stops([[0, '#6E7681'], [.35, '#B4BCC6'], [1, '#666E79']])}</linearGradient><linearGradient id="${id}g">${stops([[0, '#8D949E', 0], [.46, '#8D949E', 0], [.72, '#8D949E', .82], [1, '#7F868F', .97]])}</linearGradient><linearGradient id="${id}s" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".42"/><stop offset=".22" stop-color="#fff" stop-opacity=".06"/><stop offset=".75" stop-opacity="0"/><stop offset="1" stop-opacity=".2"/></linearGradient><linearGradient id="${id}e"><stop offset="0" stop-opacity=".34"/><stop offset=".09" stop-opacity="0"/><stop offset=".91" stop-opacity="0"/><stop offset="1" stop-opacity=".34"/></linearGradient></defs><g clip-path="url(#${id}c)">${s}<rect ${band} fill="url(#${id}g)"/>${lines}<rect ${band} fill="url(#${id}s)"/><rect ${band} fill="url(#${id}e)"/></g>${core(1, wl, 'a', '#A9B4E2')}${core(W - 1 - wr, wr, 'b', '#D3D9E0')}</svg>`;
}
// Nastri che fanno due foto per volta, tagliate dalla stampante: [lato della carta, lato più corto, più lungo, nome].
const HALVES = { '13×18': [127, 85, 93, '9×13'], '15×20': [152, 98, 107, '10×15'], '15×23': [152, 98, 118, '10×15'] };

const BIN_SVG = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 13h9l1-13M10.3 10.5l.4 6M13.7 10.5l-.4 6"/></svg>';
/** Le vaschette: una per colore, poi la tanica di manutenzione con il cestino. */
function tanksHtml(list, names) {
  return `<span class="inks">${list.map((s) => {
    const waste = s.kind === 'waste', c = /^#[0-9a-f]{6}$/i.test(s.color || '') ? s.color : '#9AA6B4', t = waste ? L(`Tanica di manutenzione: libera al ${s.level}%`, `Maintenance tank: ${s.level}% free`) : `${s.name}: ${s.level}%`;
    return `<span class="ink${waste ? ' mt' : ''}${s.low ? ' low' : ''}" title="${esc(t)}"><span class="tank" style="--l:${s.level}%;--c:${c}">${waste ? BIN_SVG : ''}</span>${s.level}%${names ? `<span class="n">${waste ? L('Tanica libera', 'Tank free') : esc(s.name)}</span>` : ''}</span>`;
  }).join('')}</span>`;
}
const tanksOf = (r) => { const l = ((r && r.supplies) || []).filter((s) => s.level != null && s.left == null); return l.length <= 8 ? l : []; };
const ribbonOf = (r) => (r && r.paper && r.paper.kind === 'ribbon' && r.paper.left != null ? r.paper : null);
const rollOf = (r) => (r && r.paper && r.paper.kind === 'roll' && r.paper.left_cm != null ? r.paper : null);
const ribbonFill = (p) => (p.full ? p.left / p.full : Math.min(1, p.left / 400));
const ribbonLow = (r) => (r.supplies || []).some((s) => s.low);

/** Riquadro nella scheda della stampante; vuoto se non si sa niente. */
const halfOf = (rib) => (rib && rib.size ? HALVES[rib.size] : null);
const swapText = (roll) => L(`Rotolo rimesso alle ${roll.swapped}. Se è nuovo imposta tipo di carta e metri nello Strumento di manutenzione Epson, «Impostazioni carta»: la stampante non lo capisce da sola e continua il conto di prima.`, `Roll put back at ${roll.swapped}. If it is new, set the paper type and metres in the Epson Maintenance Tool, “Paper Settings”: the printer cannot tell by itself and keeps the previous count.`);
function supplyBlock(d) {
  const r = SUPPLIES[d.key] && SUPPLIES[d.key].data, id = svgId(d.key), rib = ribbonOf(r), roll = rollOf(r), tanks = tanksOf(r);
  if (!rib && !roll && !tanks.length) return '';
  let top = '', bottom = '';
  if (rib) {
    top = `<span><b>${rib.size ? L(`Nastro ${esc(rib.size)}`, `Ribbon ${esc(rib.size)}`) : L('Nastro', 'Ribbon')}</b><small>${[rib.full ? L(`da ${rib.full} stampe`, `for ${rib.full} prints`) : '', halfOf(rib) ? L(`o ${rib.left * 2} da ${halfOf(rib)[3]}`, `or ${rib.left * 2} of ${halfOf(rib)[3]}`) : ''].filter(Boolean).join(' · ')}</small></span><span class="big${ribbonLow(r) ? ' low' : ''}"><b>${rib.left}</b><small>${rib.left === 1 ? L('stampa rimasta', 'print left') : L('stampe rimaste', 'prints left')}</small></span>`;
    bottom = ribbonSvg(ribbonFill(rib), id);
  } else {
    if (roll) {
      const main = (ROLLS[roll.width_mm] || [])[0];
      top = `${rollSvg(roll.left_cm / ROLL_FULL, id)}<span><b>${finishText(roll.finish)} ${cm(roll.width_mm)} cm</b><small>${main ? L(`circa ${photosLeft(roll.left_cm, main[0])} foto ${formatName(roll.width_mm, main)}`, `about ${photosLeft(roll.left_cm, main[0])} photos ${formatName(roll.width_mm, main)}`) : ''}</small>${roll.swapped ? `<small class="swap" title="${esc(swapText(roll))}">${L('Rotolo nuovo?', 'New roll?')}</small>` : ''}</span><span class="big${roll.left_cm <= 300 ? ' low' : ''}"><b>${metres(roll.left_cm)}</b><small>${L('rimasti', 'left')}</small></span>`;
    }
    bottom = tanks.length ? tanksHtml(tanks) : '';
  }
  return `<button class="sup" type="button" data-act="supply" data-key="${esc(d.key)}" title="${L('Carta, inchiostri e formati', 'Paper, inks and formats')}">${top ? `<span class="sup-top">${top}</span>` : ''}${bottom}</button>`;
}

/** «letto adesso», «letto 5 minuti fa»… */
function readWhen(r) {
  const s = r.read_at ? Math.max(0, Date.now() / 1000 - r.read_at) : 0;
  if (s < 180) return L('letto adesso', 'read just now');
  if (s < 3600) return L(`letto ${Math.round(s / 60)} minuti fa`, `read ${Math.round(s / 60)} minutes ago`);
  return L(`letto il ${new Date(r.read_at * 1000).toLocaleString(LOC, { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })}`, `read on ${new Date(r.read_at * 1000).toLocaleString(LOC, { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' })}`);
}

/** La finestra con tutto: vaschette grandi, rotolo o nastro, formati. */
function supplyDialog(d) {
  const r = SUPPLIES[d.key] && SUPPLIES[d.key].data; if (!r) return;
  const id = svgId(d.key) + 'w', rib = ribbonOf(r), roll = rollOf(r), tanks = tanksOf(r), waste = tanks.some((s) => s.kind === 'waste');
  const w = document.createElement('dialog'); w.className = 'sd'; w.setAttribute('aria-labelledby', 'sd-t');
  const state = { processing: L('In stampa', 'Printing'), stopped: L('Ferma', 'Stopped'), idle: L('Pronta', 'Ready') }[r.state] || '';
  const inks = tanks.length ? `<div class="sd-box"><h4>${L('Inchiostri', 'Inks')}${waste ? `<small>${L('e tanica di manutenzione', 'and maintenance tank')}</small>` : ''}</h4>${tanksHtml(tanks, true)}</div>` : '';
  const paper = roll ? `<div class="sd-box"><h4>${L('Carta montata', 'Loaded paper')}</h4><div class="sd-roll">${rollSvg(roll.left_cm / ROLL_FULL, id)}<div><b>${metres(roll.left_cm)}</b><span>${L('rimasti nel rotolo', 'left on the roll')}</span><strong>${finishText(roll.finish)} · ${cm(roll.width_mm)} cm</strong><span>${esc(roll.name || '')}</span></div></div>${roll.swapped ? `<p class="sd-swap">${esc(swapText(roll))}</p>` : ''}</div>` : '';
  const ribbon = rib ? `<div class="sd-box sd-rib"><h4>${rib.size ? L(`Nastro ${esc(rib.size)}`, `Ribbon ${esc(rib.size)}`) : L('Nastro', 'Ribbon')}</h4>${ribbonSvg(ribbonFill(rib), id)}<div class="sd-nums"><div class="${ribbonLow(r) ? 'low' : ''}"><b>${rib.left}</b><span>${L('stampe rimaste', 'prints left')}</span></div>${rib.full ? `<div><b>${Math.max(0, rib.full - rib.left)}</b><span>${L('già fatte', 'already made')}</span></div>${halfOf(rib) ? `<div><b>${rib.left * 2}</b><span>${L(`se stampi ${halfOf(rib)[3]}`, `if you print ${halfOf(rib)[3]}`)}</span></div>` : ''}<div><b>${rib.full}</b><span>${L('con un nastro nuovo', 'with a new ribbon')}</span></div>` : ''}</div>
    <p class="meta">${L('Il conto è del nastro, non della carta: quella montata può avere un altro formato.', 'The count is for the ribbon, not the paper: the loaded paper may be a different size.')}${halfOf(rib) ? ' ' + L(`Con «Stampa foto» le ${halfOf(rib)[3]} partono a due a due e la stampante le taglia.`, `“Print photos” sends the ${halfOf(rib)[3]} two at a time and the printer cuts them.`) : ''}</p></div>` : '';
  w.innerHTML = `<div class="sd-in"><header><span class="sd-ic">${deviceIcon(d)}</span><div><h3 id="sd-t">${esc(d.name)}</h3><p class="meta">${[state, readWhen(r)].filter(Boolean).join(' · ')}</p></div><button class="btn" type="button" data-mini title="${L('Una finestrella piccola che resta sopra le altre', 'A small window that stays above the others')}">${L('Tieni in vista', 'Keep in view')}</button><button class="btn ic" type="button" data-x aria-label="${L('Chiudi', 'Close')}">✕</button></header>
    ${ribbon || `<div class="sd-two${inks && paper ? '' : ' one'}">${inks}${paper}</div>`}${roll && ROLLS[roll.width_mm] ? '<section class="sd-fm"></section>' : ''}</div>`;
  const box = w.querySelector('.sd-fm'), kinds = roll && roll.finish !== 'matte' ? ['gloss', 'satin'] : [roll && roll.finish];
  function formats(width, fin) {
    const here = width === roll.width_mm && fin === roll.finish;
    const list = ROLLS[width].filter((f) => f[2] !== 'gloss' || fin === 'gloss');
    const shape = ([len, wide]) => { const a = (wide || width) / 10, b = (len || width * 1.2) / 10, k = 36 / Math.max(a, b); return `<i style="width:${Math.round(a * k)}px;height:${Math.round(b * k)}px"${len ? '' : ' class="free"'}></i>`; };
    const info = (f) => (f[0] ? [here ? `≈ ${photosLeft(roll.left_cm, f[0])}` : '', f[2] === 'pola' ? 'Polaroid' : f[1] ? L('rifilata', 'trimmed') : ''].filter(Boolean).join(' · ') : L('lunghezza libera', 'any length'));
    const others = kinds.flatMap((k) => Object.keys(ROLLS).filter((x) => x !== '89' || roll.width_mm === 89).map((x) => [+x, k])).filter(([x, k]) => x !== width || k !== fin);
    box.innerHTML = `<h4>${here ? L('Formati pronti con questo rotolo', 'Sizes ready with this roll') : L(`Con il rotolo ${finishText(fin).toLowerCase()} da ${cm(width)} cm`, `With the ${finishText(fin).toLowerCase()} ${cm(width)} cm roll`)}<small>${here ? L('quante foto restano, circa', 'about how many photos are left') : L('serve cambiare rotolo', 'the roll must be changed')}</small></h4>
      <div class="sd-list${here ? '' : ' off'}">${list.map((f) => `<div class="sd-f"><span class="sh">${shape(f)}</span><div><b>${formatName(width, f)}</b><small>${info(f)}</small></div></div>`).join('')}</div>
      <div class="sd-oth"><span>${L('Altri rotoli:', 'Other rolls:')}</span>${others.map(([x, k]) => `<button type="button" data-w="${x}" data-k="${k}"${x === roll.width_mm && k === roll.finish ? ' class="now"' : ''}>${finishText(k)} ${cm(x)}</button>`).join('')}</div>`;
    box.querySelectorAll('[data-w]').forEach((b) => { b.onclick = () => formats(+b.dataset.w, b.dataset.k); });
  }
  if (box) formats(roll.width_mm, roll.finish);
  document.body.append(w); w.onclose = () => w.remove();
  w.querySelector('[data-mini]').onclick = () => { w.close(); miniWindow(d.key); };
  w.querySelector('[data-x]').onclick = () => w.close(); w.onclick = (e) => { if (e.target === w) w.close(); };
  w.showModal();
}
