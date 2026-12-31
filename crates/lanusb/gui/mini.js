// LanUSB: finestrella di una stampante, sempre in primo piano: stato, chi la usa,
// carta, nastro e inchiostri. Si apre da «Tieni in vista» e da sola quando si
// prende una stampante in USB fisico. Le foto, le cartelle e i PDF lasciati qui sopra
// aprono «Stampa foto». È una finestra a sé (pagina «mini»), che resta anche
// chiudendo quella grande; dove il sistema non la sa tenere sopra alle altre
// (Mac) la apre il browser, che però ci scrive il suo indirizzo.
'use strict';

// `home`: dove la si è messa ([x, y], vuoto = in basso a destra); `put`: dove l'ha
// spostata il programma per farla stare nello schermo.
const MINI = { img: {}, win: null, root: null, own: false, n: 0, line: null, key: '', auto: false, last: '', menu: false, home: null, put: null, tries: 0, bare: false };
// Il titolo è solo «LanUSB»: il segno in fondo non si vede, e la distingue da quella grande.
const MINI_TITLE = () => 'LanUSB' + '\u2060'.repeat(MINI.n || 1);
const MINI_BC = new BroadcastChannel('lanusb-mini');
const miniAuto = () => localStorage.getItem('lanusb-mini') !== 'no';
const miniPrinters = () => S.devices.filter((d) => d.kind === 'printer' && d.mode !== 'disabled');

const MINI_W = 356, MINI_MAX = 480, MINI_H = 330;
/** Nella sua finestra: che numero ha e di quale stampante è. */
function miniWho() {
  const h = parseHash(); if (h.page !== 'mini' || MINI.n) return;
  MINI.n = +h.q.get('n') || 1; MINI.key = MINI.first = h.arg;
}
/** Ogni stampante si ricorda il posto della sua. */
const miniSpot = () => `lanusb-mini-pos:${MINI.first || ''}`;
/** Dove l'ultima volta, se è ancora dentro lo schermo; se no in basso a destra.
 * L'altezza dipende dalla stampante: è `miniFit` a farla stare tutta. */
function miniPlace(w = MINI_W, h = MINI_H) {
  const s = screen, l = s.availLeft || 0, t = s.availTop || 0, right = l + s.availWidth, low = t + s.availHeight;
  if (!MINI.home) try { MINI.home = JSON.parse(localStorage.getItem(miniSpot()) || (MINI.n > 1 ? null : localStorage.getItem('lanusb-mini-pos'))); } catch (_) { /* la prima volta */ }
  const at = MINI.home, up = MINI.bare ? outerHeight - innerHeight : 8; // la barra tolta può stare fuori
  if (!at || !(at[0] >= l - 8 && at[1] >= t - up && at[0] + 80 <= right && at[1] + 60 <= low)) { const k = Math.max(0, MINI.n - 1), rows = Math.max(1, Math.floor(s.availHeight / 340)); return [Math.max(l, right - (w + 16) * (1 + Math.floor(k / rows))), Math.max(t, low - h - 16 - 340 * (k % rows))].map(Math.round); }
  return [Math.max(l - 8, Math.min(at[0], right - w + 8)), Math.max(at[1] < t ? t - up : t, Math.min(at[1], low - h))].map(Math.round);
}
/** Ogni stampante ha la sua finestrella. `auto`: aperta da sola, si chiude quando la stampante torna libera. */
async function miniWindow(key, auto = false) {
  if (MINI.win && !MINI.win.closed) { MINI.key = key; MINI.auto = auto; MINI.last = ''; return miniDraw(); }
  MINI.first = key; MINI.home = null; const at = miniPlace();
  const own = await call('/api/mini', { method: 'POST', json: { key, auto, w: MINI_W, h: MINI_H, x: at[0], y: at[1] } }).catch(() => null);
  if (own && own.own) return;
  MINI.key = key; MINI.auto = auto; MINI.last = '';
  const size = { width: 340, height: 288, preferInitialWindowPlacement: true }; let w = null;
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
  miniStart(w, doc.body);
}
/** La pagina «mini»: la finestrella nella sua finestra. */
async function pageMini(main, key) {
  main.classList.add('mini'); MINI.own = true; MINI.win = window; miniWho(); MINI.key = key; MINI.auto = parseHash().q.has('auto');
  document.title = MINI_TITLE();
  // Il browser può aprirla con la misura di un'altra finestra: qui si rimette
  // la sua, finché il sistema non l'ha accettata.
  let n = 0;
  const fit = () => { if (outerWidth <= MINI_MAX + 8 || n++ > 12) return true; try { resizeTo(MINI_W, Math.min(outerHeight, MINI_H)); miniMove(...miniPlace()); } catch (_) { /* resta così */ } return false; };
  if (!fit()) { const f = setInterval(() => { if (fit()) clearInterval(f); }, 200); }
  // Spostata a mano (e non da qui): il posto nuovo si ricorda.
  let was = ''; const keep = () => { const p = [screenX, screenY], t = JSON.stringify(p); if (was && t !== was && !(MINI.put && Math.abs(p[0] - MINI.put[0]) < 12 && Math.abs(p[1] - MINI.put[1]) < 48)) { MINI.home = p; MINI.put = null; localStorage.setItem(miniSpot(), t); } was = t; };
  setTimeout(() => { keep(); setInterval(keep, 1500); }, 3000);
  if (!(await ensureConnected())) return needServer(main);
  miniStart(window, main);
  // Via la barra del browser: ne resta una nostra, con l'icona e la chiusura.
  addEventListener('resize', () => { if (MINI.bare) miniBare(); });
  main.addEventListener('pointerdown', (e) => { if (e.button || !e.target.closest('.mini-t') || e.target.closest('button')) return; e.preventDefault(); call('/api/mini/drag', { method: 'POST', json: { n: MINI.n } }).catch(() => {}); });
  for (let i = 0; i < 12 && !(await miniBare()); i++) await new Promise((r) => setTimeout(r, 350));
}
/** Il sistema mostra solo la pagina. Da rifare a ogni misura nuova. */
async function miniBare() {
  const r = await call('/api/mini/bare', { method: 'POST', json: { n: MINI.n, outer: [outerWidth, outerHeight], inner: [innerWidth, innerHeight], scale: devicePixelRatio } }).catch(() => null), on = !!(r && r.bare);
  if (on && !MINI.bare) { MINI.bare = true; MINI.root.classList.add('bare'); miniDraw(true); }
  return on;
}
function miniStart(w, root) {
  const doc = w.document; MINI.root = root; MINI.last = '';
  const menu = (on) => {
    MINI.menu = on; miniDraw(true);
    // Come stanno anche le altre stampanti (chieste al massimo una volta al minuto).
    if (on) { refreshSupplies(miniPrinters()); w.setTimeout(() => MINI.menu && miniDraw(true), 700); }
    const b = root.querySelector(on ? '.mini-l [aria-selected=true]' : '[data-m=menu]'); if (b) b.focus(); };
  doc.addEventListener('keydown', (e) => {
    if (!MINI.menu) return;
    if (e.key === 'Escape') { e.preventDefault(); return menu(false); }
    const all = [...root.querySelectorAll('.mini-l button')], i = all.indexOf(doc.activeElement), to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to === undefined || !all.length) return;
    e.preventDefault(); all[(to + all.length) % all.length].focus();
  });
  w.addEventListener('blur', () => { if (MINI.menu) menu(false); });
  // Finito di cambiare misura si ricontrolla: durante, i bordi letti non sono veri.
  let calm = 0; w.addEventListener('resize', () => { w.clearTimeout(calm); calm = w.setTimeout(() => { miniFit(w, root); if (MINI.bare) miniBare(); }, 250); });
  // Quello che si lascia qui sopra va in «Stampa foto», nella finestra grande.
  const over = (e) => { const d = S.devices.find((x) => x.key === MINI.key); e.preventDefault(); if (e.dataTransfer) e.dataTransfer.dropEffect = miniPrints(d) ? 'copy' : 'none'; root.dataset.drop = miniPrints(d) ? L('Lascia qui per stampare', 'Drop here to print') : L('Da qui non si può stampare', 'You cannot print from here'); root.classList.add('over'); };
  doc.addEventListener('dragenter', over); doc.addEventListener('dragover', over);
  doc.addEventListener('dragleave', (e) => { if (!e.relatedTarget) root.classList.remove('over'); });
  doc.addEventListener('drop', (e) => { e.preventDefault(); root.classList.remove('over'); const l = dropped(e.dataTransfer); miniPrint(l); });
  root.onclick = (e) => {
    const to = e.target.closest('[data-m=to]');
    if (to) { MINI.key = to.dataset.k; if (MINI.line && MINI.line.readyState === 1) MINI.line.send('mini:' + MINI.key); MINI.auto = false; MINI.last = ''; menu(false); return void miniTick(); }
    if (e.target.closest('[data-m=x]')) return void w.close();
    if (e.target.closest('[data-m=menu]')) return menu(!MINI.menu);
    if (MINI.menu) return menu(false);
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
  (MINI.own ? miniHand(d, files) : printDrop(d, files)).catch((e) => toast(e.message, true));
}
/** Dalla finestrella a quella grande, dove si stampa. Se è chiusa la si apre, e
 * le foto si ridanno quando dice di essere pronta. */
function miniHand(d, files) {
  const m = { t: 'print', id: Math.random().toString(36).slice(2), key: d.key, files }, ch = new BroadcastChannel('lanusb-mini');
  return new Promise((ok, no) => {
    const open = setTimeout(() => call('/api/mini/main', { method: 'POST' }).catch(() => {}), 800);
    const late = setTimeout(() => end(no, new Error(L('LanUSB non risponde: aprilo e riprova.', 'LanUSB is not responding: open it and try again.'))), 40000);
    const end = (how, v) => { clearTimeout(open); clearTimeout(late); ch.close(); how(v); };
    ch.onmessage = (e) => { if (e.data.t === 'got' && e.data.id === m.id) end(ok); else if (e.data.t === 'ready') ch.postMessage(m); };
    ch.postMessage(m);
  });
}
MINI_BC.onmessage = ({ data: m }) => {
  if (m.t === 'keep') { MINI.auto = false; return; }
  if (m.t !== 'print' || document.documentElement.classList.contains('float') || document.body.classList.contains('float')) return;
  // Con due finestre grandi aperte la stampa si apre in una sola.
  navigator.locks.request(`lanusb-print-${m.id}`, { ifAvailable: true }, async (mine) => {
    if (!mine) return;
    MINI_BC.postMessage({ t: 'got', id: m.id });
    try {
      let d = S.devices.find((x) => x.key === m.key);
      if (!d) { const r = await srv('/devices'); S.devices = r.devices || r; d = S.devices.find((x) => x.key === m.key); }
      if (d) printDrop(d, m.files).catch((e) => toast(e.message, true));
    } catch (e) { toast(e.message, true); }
    await new Promise((r) => setTimeout(r, 3000));
  });
};
async function miniTick() {
  const w = MINI.win; if (!w || w.closed) return;
  try { const r = await srv('/devices', { fresh: true }); S.devices = r.devices || r; } catch (_) { /* il server non risponde: resta com'era */ }
  const d = S.devices.find((x) => x.key === MINI.key);
  if (d) refreshSupplies([d]);
  // Presa in USB fisico e poi rilasciata: la finestrella non serve più.
  if (MINI.auto && d) { if (holderOf(d)) MINI.held = true; else if (MINI.held) { MINI.held = false; w.close(); return; } }
  miniDraw();
  // Se il browser l'ha rimessa (tema cambiato, altro schermo), la si toglie di nuovo.
  if (MINI.bare) miniBare();
}
async function miniImage(u) {
  if (u in MINI.img) return; MINI.img[u] = '';
  try { const b = await (await fetch(u.replace(/&amp;/g, '&'))).blob(); MINI.img[u] = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = no; r.readAsDataURL(b); }); miniDraw(); } catch (_) { delete MINI.img[u]; }
}
/** Com'è la stampante, in una riga. */
function miniState(d) {
  const r = (SUPPLIES[d.key] || {}).data || {}, who = holderOf(d);
  const state = !d.online ? L('Scollegata', 'Disconnected') : { processing: L('In stampa', 'Printing'), stopped: L('Ferma', 'Stopped') }[r.state] || (who ? L('In uso', 'In use') : L('Pronta', 'Ready'));
  const where = !who ? L('sul server', 'on the server') : who === S.me.name ? L('USB fisico su questo PC', 'physical USB on this PC') : L(`USB fisico su ${esc(who)}`, `physical USB on ${esc(who)}`);
  return `<small><i class="dot-s ${!d.online || r.state === 'stopped' ? 'bad' : r.state === 'processing' || who ? 'on' : 'ok'}"></i>${state} · ${where}</small>`;
}
function miniDraw(now = false) {
  const w = MINI.win, root = MINI.root, d = S.devices.find((x) => x.key === MINI.key); if (!w || w.closed || !root) return;
  let html = `<p class="meta">${L('Stampante non collegata', 'Printer not connected')}</p>`;
  if (d) {
    const who = holderOf(d), box = supplyBlock(d).replace(/^<button class="sup" type="button"[^>]*>/, '<div class="sup">').replace(/<\/button>$/, '</div>');
    const pills = supplyPills(d).join('');
    // Con più stampanti il nome è un menu.
    const all = miniPrinters(), name = all.length < 2 ? `<b>${esc(d.name)}</b>` : `<button type="button" class="mini-n" data-m="menu" aria-haspopup="listbox" aria-expanded="${MINI.menu}" title="${L('Cambia stampante', 'Change printer')}"><b>${esc(d.name)}</b><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg></button>`;
    const list = MINI.menu && all.length > 1 ? `<div class="mini-l" role="listbox" aria-label="${L('Stampante', 'Printer')}">${all.map((x) => `<button type="button" role="option" data-m="to" data-k="${esc(x.key)}" aria-selected="${x.key === d.key}"><span class="mini-ic">${deviceIcon(x)}</span><span><b>${esc(x.name)}</b>${miniState(x)}</span></button>`).join('')}</div>` : '';
    html = `<header><span class="mini-ic">${deviceIcon(d)}</span><div>${name}${miniState(d)}</div></header>${list}
      ${pills ? `<div class="mini-p">${pills}</div>` : ''}${box || (pills ? '' : `<p class="meta">${who ? L('Carta e inchiostri arrivano dal PC che la sta usando: un attimo…', 'Paper and inks come from the PC using it: one moment…') : L('Questa stampante non dice carta e inchiostri.', 'This printer does not report paper and inks.')}</p>`)}${miniPrints(d) ? `<button type="button" class="mini-d" data-m="add"><b>${L('Stampa', 'Print')}</b><span>${L('trascina qui foto, cartelle o PDF', 'drop photos, folders or PDFs here')}</span></button>` : ''}`;
  }
  if (MINI.bare) html = `<div class="mini-t"><img src="/icon.svg" alt=""><b>LanUSB</b><button type="button" data-m="x" aria-label="${L('Chiudi', 'Close')}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18"/></svg></button></div>${html}`;
  // Anche le immagini passano da qui: la finestrella non può chiederle da sola.
  if (!MINI.own) html = html.replace(/(<img[^>]*? src=")(\/[^"]+)"/g, (m, a, u) => (MINI.img[u] ? `${a}${MINI.img[u]}"` : (miniImage(u), `${a}data:,"`)));
  // Mentre si sceglie dal menu l'elenco sta fermo.
  if (html === MINI.last || (MINI.menu && !now)) return;
  const on = w.document.activeElement, back = on && root.contains(on) && (on.dataset.k ? `[data-k="${CSS.escape(on.dataset.k)}"]` : on.dataset.m ? `[data-m=${on.dataset.m}]` : '');
  MINI.last = html; root.innerHTML = html; MINI.tries = 0;
  if (back) { const b = root.querySelector(back); if (b) b.focus({ preventScroll: true }); }
  // Appena aperta il sistema la sta ancora mettendo a posto, e le misure lette
  // adesso possono non essere quelle: si ricontrolla poco dopo.
  const fit = () => miniFit(w, root); fit(); for (const t of [400, 1200, 2800]) w.setTimeout(fit, t);
  // E quando cambia da sé quello che c'è dentro (un'immagine, i caratteri).
  if (MINI.eye) MINI.eye.disconnect(); MINI.eye = new w.ResizeObserver(() => w.requestAnimationFrame(fit)); for (const x of root.children) MINI.eye.observe(x);
}
function miniMove(x, y) { MINI.put = [x, y]; moveTo(x, y); }
/** Quanto basta a quello che c'è dentro, che cambia da stampante a stampante:
 * alta quanto serve, più larga se un nome o gli inchiostri non ci stanno, e
 * sempre tutta nello schermo (il browser lo permette solo dopo un clic). */
function miniFit(w, root) {
  if (w.closed || !root.lastElementChild) return;
  const fw = w.outerWidth - w.innerWidth, fh = w.outerHeight - w.innerHeight, was = root.style.cssText, base = MINI_W - fw, at = (x) => { root.style.cssText = `flex: none; justify-self: start; width: ${x}px; max-width: none`; };
  // Le misure si prendono alla larghezza normale, poi a quella che serve.
  const over = () => Math.max(0, ...[root, ...root.querySelectorAll('header b, header small, .mini-p, .sup, .sup *, .mini-l b, .mini-l small')].map((x) => (x instanceof w.SVGElement ? 0 : x.scrollWidth - x.clientWidth)).filter((x) => x > 1));
  at(base); const more = over(), wide = Math.min(MINI_MAX - fw, base + (more ? more + 4 : 0)); at(wide);
  // Col menu aperto si allunga quanto basta a mostrare tutte le stampanti.
  const l = root.querySelector('.mini-l'), end = Math.max(l ? l.offsetTop + l.scrollHeight + 2 : 0, root.lastElementChild.getBoundingClientRect().bottom - root.getBoundingClientRect().top + root.scrollTop) + 12;
  root.style.cssText = was;
  const W = wide + fw, H = Math.min(Math.round(w.screen.availHeight * .9), Math.ceil(end) + fh);
  try {
    // Un sistema che non accetta la misura non va inseguito all'infinito.
    if (Math.abs(w.outerWidth - W) > 8 || Math.abs(w.outerHeight - H) > 12) { if (MINI.tries++ > 8) return; w.resizeTo(W, H); }
    if (!MINI.own) return;
    const [x, y] = miniPlace(W, H); if (w.screenX === x && w.screenY === y) MINI.put = [x, y]; else if (!MINI.put || MINI.put[0] !== x || MINI.put[1] !== y) miniMove(x, y);
  } catch (_) { /* resta così */ }
}
