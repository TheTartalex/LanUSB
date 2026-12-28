// LanUSB: finestrella di una stampante, sempre in primo piano: stato, chi la usa,
// carta, nastro e inchiostri. Si apre da «Tieni in vista» e da sola quando si
// prende una stampante in USB fisico.
'use strict';

const MINI = { img: {}, win: null, key: '', auto: false, last: '' };
const miniAuto = () => localStorage.getItem('lanusb-mini') !== 'no';
const miniPrinters = () => S.devices.filter((d) => d.kind === 'printer' && d.mode !== 'disabled');

/** `auto`: aperta da sola, si chiude quando la stampante torna libera. */
async function miniWindow(key, auto = false) {
  MINI.key = key; MINI.auto = auto; MINI.last = '';
  if (MINI.win && !MINI.win.closed) return miniDraw();
  const size = { width: 340, height: 236 }; let w = null;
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
  doc.body.onclick = (e) => {
    const b = e.target.closest('[data-m]'); if (!b) return;
    if (b.dataset.m === 'next') { const l = miniPrinters(), i = l.findIndex((d) => d.key === MINI.key); if (l.length) miniWindow(l[(i + 1) % l.length].key); }
    if (b.dataset.m === 'auto') localStorage.setItem('lanusb-mini', b.checked ? 'si' : 'no');
  };
  // Il tempo lo batte la finestrella: quello di una pagina nascosta rallenta.
  MINI.timer = w.setInterval(miniTick, 3000);
  miniDraw(); miniTick();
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
    const where = !who ? L('sul server', 'on the server') : who === S.me.name ? L('in USB fisico su questo PC', 'as physical USB on this PC') : L(`in USB fisico su ${esc(who)}`, `as physical USB on ${esc(who)}`);
    const pills = supplyPills(d).join('');
    html = `<header><span class="mini-ic">${deviceIcon(d)}</span><div><b>${esc(d.name)}</b><small><i class="dot-s ${!d.online || r.state === 'stopped' ? 'bad' : r.state === 'processing' || who ? 'on' : 'ok'}"></i>${state} · ${where}</small></div>${miniPrinters().length > 1 ? `<button class="btn ic" type="button" data-m="next" title="${L('Un’altra stampante', 'Another printer')}" aria-label="${L('Un’altra stampante', 'Another printer')}">›</button>` : ''}</header>
      ${pills ? `<div class="mini-p">${pills}</div>` : ''}${box || `<p class="meta">${who ? L('Carta e inchiostri arrivano dal PC che la sta usando: un attimo…', 'Paper and inks come from the PC using it: one moment…') : L('Questa stampante non dice carta e inchiostri.', 'This printer does not report paper and inks.')}</p>`}
      <label class="mini-a"><input type="checkbox" data-m="auto" ${miniAuto() ? 'checked' : ''}> ${L('Aprila da sola quando prendo una stampante', 'Open it by itself when I take a printer')}</label>`;
  }
  // Anche le immagini passano da qui: la finestrella non può chiederle da sola.
  html = html.replace(/(<img[^>]*? src=")(\/[^"]+)"/g, (m, a, u) => (MINI.img[u] ? `${a}${MINI.img[u]}"` : (miniImage(u), `${a}data:,"`)));
  if (html === MINI.last) return;
  MINI.last = html; w.document.body.innerHTML = html;
  // Alta quanto quello che c'è dentro (il browser lo permette solo dopo un clic).
  const want = w.document.body.scrollHeight + (w.outerHeight - w.innerHeight); if (Math.abs(w.outerHeight - want) > 12) try { w.resizeTo(w.outerWidth, Math.min(520, want)); } catch (_) { /* resta così */ }
}
