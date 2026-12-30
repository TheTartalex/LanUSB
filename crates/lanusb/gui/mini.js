// LanUSB: finestrella di una stampante, sempre in primo piano: stato, chi la usa,
// carta, nastro e inchiostri. Si apre da «Tieni in vista» e da sola quando si
// prende una stampante in USB fisico. Le foto, le cartelle e i PDF lasciati qui sopra
// aprono «Stampa foto».
'use strict';

const MINI = { img: {}, win: null, key: '', auto: false, last: '' };
const miniAuto = () => localStorage.getItem('lanusb-mini') !== 'no';
const miniPrinters = () => S.devices.filter((d) => d.kind === 'printer' && d.mode !== 'disabled');

/** `auto`: aperta da sola, si chiude quando la stampante torna libera. */
async function miniWindow(key, auto = false) {
  MINI.key = key; MINI.auto = auto; MINI.last = '';
  if (MINI.win && !MINI.win.closed) return miniDraw();
  const size = { width: 340, height: 288 }; let w = null;
  try { if (window.documentPictureInPicture) w = await documentPictureInPicture.requestWindow(size); } catch (_) { /* si prova con una finestra */ }
  // Senza finestre in primo piano (Firefox, Safari) una finestra piccola normale.
  if (!w) w = window.open('', 'lanusb-mini', `popup,width=${size.width},height=${size.height}`);
  if (!w) return toast(L('Il browser ha bloccato la finestrella', 'The browser blocked the small window'), true);
  MINI.win = w; const doc = w.document;
  doc.head.innerHTML = '<meta charset="utf-8"><title>LanUSB</title>';
  // Gli stili si copiano dentro: la finestrella non ha un indirizzo suo da cui caricarli.
  const css = doc.createElement('style'); doc.head.append(css);
  try { css.textContent = await (await fetch(document.querySelector('#css').href)).text(); } catch (_) { /* resta senza grafica */ }
  if (w.closed) return;
  for (const a of document.documentElement.attributes) doc.documentElement.setAttribute(a.name, a.value);
  doc.body.className = 'mini'; doc.body.innerHTML = '';
  const end = () => { if (MINI.win === w) MINI.win = null; w.clearInterval(MINI.timer); };
  w.addEventListener('pagehide', end);
  doc.body.onchange = (e) => { if (e.target.matches('[data-m=pick]')) { const k = e.target.value; e.target.blur(); miniWindow(k); } };
  // Quello che si lascia qui sopra va in «Stampa foto», nella finestra grande.
  const over = (e) => { const d = S.devices.find((x) => x.key === MINI.key); e.preventDefault(); if (e.dataTransfer) e.dataTransfer.dropEffect = miniPrints(d) ? 'copy' : 'none'; doc.body.dataset.drop = miniPrints(d) ? L('Lascia qui per stampare', 'Drop here to print') : L('Da qui non si può stampare', 'You cannot print from here'); doc.body.classList.add('over'); };
  doc.addEventListener('dragenter', over); doc.addEventListener('dragover', over);
  doc.addEventListener('dragleave', (e) => { if (!e.relatedTarget) doc.body.classList.remove('over'); });
  doc.addEventListener('drop', (e) => { e.preventDefault(); doc.body.classList.remove('over'); const l = dropped(e.dataTransfer); miniPrint(l); });
  doc.body.onclick = (e) => {
    if (!e.target.closest('[data-m=add]')) return;
    const i = doc.createElement('input'); i.type = 'file'; i.multiple = true; i.accept = 'image/*,application/pdf'; i.onchange = () => miniPrint(Promise.resolve([...i.files])); i.click();
  };
  // Il tempo lo batte la finestrella: quello di una pagina nascosta rallenta.
  MINI.timer = w.setInterval(miniTick, 3000);
  miniDraw(); miniTick();
}
/** Si stampa da LanUSB: il server ha la sua coda (o la avrà quando qui si rilascia). */
const miniPrints = (d) => !!d && d.online && servicesOf(d).includes('print');
async function miniPrint(wait) {
  const d = S.devices.find((x) => x.key === MINI.key); if (!miniPrints(d)) return;
  const files = await wait; if (!files.length) return toast(L('Qui dentro non ci sono foto né PDF', 'There are no photos or PDFs in there'), true);
  printDrop(d, files).catch((e) => toast(e.message, true));
}
async function miniTick() {
  const w = MINI.win; if (!w || w.closed) return;
  try { const r = await srv('/devices', { fresh: true }); S.devices = r.devices || r; } catch (_) { /* il server non risponde: resta com'era */ }
  const d = S.devices.find((x) => x.key === MINI.key);
  if (d) refreshSupplies([d]);
  // Presa in USB fisico e poi rilasciata: la finestrella non serve più.
  if (MINI.auto && d) { if (holderOf(d)) MINI.held = true; else if (MINI.held) { MINI.held = false; w.close(); return; } }
  miniDraw();
}
async function miniImage(u) {
  if (u in MINI.img) return; MINI.img[u] = '';
  try { const b = await (await fetch(u.replace(/&amp;/g, '&'))).blob(); MINI.img[u] = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = no; r.readAsDataURL(b); }); miniDraw(); } catch (_) { delete MINI.img[u]; }
}
function miniDraw() {
  const w = MINI.win, d = S.devices.find((x) => x.key === MINI.key); if (!w || w.closed) return;
  let html = `<p class="meta">${L('Stampante non collegata', 'Printer not connected')}</p>`;
  if (d) {
    const r = (SUPPLIES[d.key] || {}).data || {}, who = holderOf(d), box = supplyBlock(d).replace(/^<button class="sup" type="button"[^>]*>/, '<div class="sup">').replace(/<\/button>$/, '</div>');
    const state = !d.online ? L('Scollegata', 'Disconnected') : { processing: L('In stampa', 'Printing'), stopped: L('Ferma', 'Stopped') }[r.state] || (who ? L('In uso', 'In use') : L('Pronta', 'Ready'));
    const where = !who ? L('sul server', 'on the server') : who === S.me.name ? L('USB fisico su questo PC', 'physical USB on this PC') : L(`USB fisico su ${esc(who)}`, `physical USB on ${esc(who)}`);
    const pills = supplyPills(d).join('');
    // Con più stampanti il nome è un menu.
    const all = miniPrinters(), name = all.length < 2 ? `<b>${esc(d.name)}</b>` : `<select data-m="pick" aria-label="${L('Stampante', 'Printer')}">${all.map((x) => `<option value="${esc(x.key)}" ${x.key === d.key ? 'selected' : ''}>${esc(x.name)}</option>`).join('')}</select>`;
    html = `<header><span class="mini-ic">${deviceIcon(d)}</span><div>${name}<small><i class="dot-s ${!d.online || r.state === 'stopped' ? 'bad' : r.state === 'processing' || who ? 'on' : 'ok'}"></i>${state} · ${where}</small></div></header>
      ${pills ? `<div class="mini-p">${pills}</div>` : ''}${box || `<p class="meta">${who ? L('Carta e inchiostri arrivano dal PC che la sta usando: un attimo…', 'Paper and inks come from the PC using it: one moment…') : L('Questa stampante non dice carta e inchiostri.', 'This printer does not report paper and inks.')}</p>`}${miniPrints(d) ? `<button type="button" class="mini-d" data-m="add"><b>${L('Stampa', 'Print')}</b><span>${L('trascina qui foto, cartelle o PDF', 'drop photos, folders or PDFs here')}</span></button>` : ''}`;
  }
  // Anche le immagini passano da qui: la finestrella non può chiederle da sola.
  html = html.replace(/(<img[^>]*? src=")(\/[^"]+)"/g, (m, a, u) => (MINI.img[u] ? `${a}${MINI.img[u]}"` : (miniImage(u), `${a}data:,"`)));
  // Mai mentre si sceglie dal menu: si chiuderebbe.
  const act = w.document.activeElement; if (html === MINI.last || (act && act.matches('[data-m=pick]'))) return;
  MINI.last = html; w.document.body.innerHTML = html;
  // Alta quanto quello che c'è dentro (il browser lo permette solo dopo un clic).
  const want = w.document.body.scrollHeight + (w.outerHeight - w.innerHeight); if (Math.abs(w.outerHeight - want) > 12) try { w.resizeTo(w.outerWidth, Math.min(520, want)); } catch (_) { /* resta così */ }
}
