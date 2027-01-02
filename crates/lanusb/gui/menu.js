// LanUSB: il menu del tasto destro, la selezione con Ctrl e Maiusc e i tasti
// rapidi. Uno solo per tutte le pagine.
'use strict';

/** Il menu aperto. */
const CTX = { box: null, back: null };
/** Le righe e le schede che hanno un menu anche senza dirlo: i loro pulsanti. */
const CTX_ROWS = 'tr, li, figure, [data-card], .hook, .xfer, .gb-v, .pa, .lc-e, .vol';
const CTX_TEXT = 'input:not([type=button]):not([type=checkbox]):not([type=radio]):not([type=range]), textarea, [contenteditable]';
const shownEl = (b) => (b.checkVisibility ? b.checkVisibility() : b.getClientRects().length > 0);

/** Il pulsante, o quello uguale se intanto la pagina si è ridisegnata. */
function alike(b) {
  if (b.isConnected) return b;
  const d = Object.entries(b.dataset).filter(([k]) => k !== 'href' && k !== 'tab').map(([k, v]) => `[data-${k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase())}="${CSS.escape(v)}"]`).join('');
  return b.id ? document.getElementById(b.id) : d ? document.querySelector(b.tagName.toLowerCase() + d) : null;
}
/** Voci di menu dai pulsanti che si vedono in `el`: fanno la stessa cosa. */
function btnItems(el, { all = false } = {}) {
  const good = [], bad = [], seen = new Set();
  for (const b of el.querySelectorAll(all ? 'button, a.btn, label.btn' : '.btn')) {
    if (!shownEl(b) || b.closest(CTX_ROWS) !== el && el.matches(CTX_ROWS) || b.closest('.lc-d') && el.matches('.lc-e')) continue;
    const text = b.textContent.trim().replace(/\s+/g, ' '), t = text.length > 1 && !b.querySelector('input') || !b.title && !b.getAttribute('aria-label') ? text : b.getAttribute('aria-label') || b.title;
    if (t.length < 2 || seen.has(t)) continue; seen.add(t);
    const red = b.classList.contains('danger'); (red ? bad : good).push({ t, bad: red, off: b.disabled, run: () => { const x = alike(b); if (x) x.click(); } });
  }
  return good.length && bad.length ? [...good, null, ...bad] : [...good, ...bad];
}

/** Il nome del tasto come sta scritto sulla tastiera: «Strg» in tedesco, ⌘ sui Mac. */
const keyName = (t) => t.replace(/Ctrl|Strg/g, /^Mac/.test(navigator.platform) ? '⌘' : L('Ctrl', 'Ctrl'));
const copyText = (t) => navigator.clipboard.writeText(t).then(() => toast(L('Copiato', 'Copied')), () => toast(t));

/** Apre il menu in `x, y`. Una voce: { t, run, k (tasto), on, bad, off, sub }; `null` è una riga. */
function ctxOpen(x, y, items, at) {
  ctxClose(); const host = (at && at.closest('dialog')) || document.body, b = document.createElement('div'); let list = [];
  b.className = 'ctx'; b.setAttribute('role', 'menu'); b.tabIndex = -1; CTX.box = b; CTX.back = document.activeElement;
  const draw = (l, up) => {
    list = l.filter((i, k) => i || (k && l[k - 1] && l.slice(k + 1).some(Boolean))); const ticks = list.some((i) => i && 'on' in i);
    b.innerHTML = (up ? `<button type="button" role="menuitem" class="ctx-b" data-up>${esc(up.t)}</button><hr>` : '') + list.map((i, k) => (!i ? '<hr>' : i.head ? `<b class="ctx-h">${esc(i.head)}</b>` : `<button type="button" role="${'on' in i ? 'menuitemcheckbox' : 'menuitem'}" data-i="${k}"${'on' in i ? ` aria-checked="${!!i.on}"` : ''}${i.sub ? ' aria-haspopup="menu"' : ''}${i.bad ? ' class="bad"' : ''}${i.off ? ' disabled' : ''}>${ticks ? '<i></i>' : ''}<span>${esc(i.t)}</span>${i.k ? `<kbd>${esc(keyName(i.k))}</kbd>` : ''}</button>`)).join('');
    b.onclick = (e) => { const c = e.target.closest('button'); if (!c) return; if ('up' in c.dataset) return draw(items), first(); const i = list[c.dataset.i]; if (i.sub) return draw(i.sub, i), first(); ctxClose(); i.run(); };
    place();
  };
  const place = () => { const r = b.getBoundingClientRect(); b.style.left = `${Math.max(8, x + r.width > innerWidth - 8 ? Math.min(x, innerWidth - 8) - r.width : x)}px`; b.style.top = `${Math.max(8, y + r.height > innerHeight - 8 ? (y - r.height > 8 ? y - r.height : innerHeight - 8 - r.height) : y)}px`; };
  const first = () => { const f = b.querySelector('button[data-i]:not(:disabled)'); if (f) f.focus(); };
  b.onkeydown = (e) => {
    const all = [...b.querySelectorAll('button:not(:disabled)')], i = all.indexOf(document.activeElement), on = all[i]; e.stopPropagation();
    const to = { ArrowDown: i + 1, ArrowUp: i < 0 ? all.length - 1 : i - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to !== undefined && all.length) { e.preventDefault(); all[(to + all.length) % all.length].focus(); }
    else if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); ctxClose(true); }
    else if (e.key === 'ArrowRight' && on && on.hasAttribute('aria-haspopup') || e.key === 'ArrowLeft' && b.querySelector('[data-up]')) { e.preventDefault(); (e.key === 'ArrowRight' ? on : b.querySelector('[data-up]')).click(); }
    else if (e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.metaKey) { const q = e.key.toLowerCase(), l = [...all.slice(i + 1), ...all.slice(0, i + 1)].find((c) => (c.querySelector('span') || c).textContent.trim().toLowerCase().startsWith(q)); if (l) l.focus(); }
  };
  // Il mouse porta con sé la voce accesa: mai due insieme.
  b.onpointermove = (e) => { const c = e.target.closest('button:not(:disabled)'); if (c && c !== document.activeElement) c.focus({ preventScroll: true }); };
  b.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); };
  host.append(b); if (b.showPopover) { b.popover = 'manual'; b.showPopover(); } draw(items); b.focus({ preventScroll: true });
}
function ctxClose(back) { const b = CTX.box; if (!b) return; CTX.box = null; b.remove(); if (back && CTX.back && CTX.back.isConnected) CTX.back.focus({ preventScroll: true }); CTX.back = null; }
document.addEventListener('pointerdown', (e) => { if (CTX.box && !CTX.box.contains(e.target)) ctxClose(); }, true);
for (const k of ['blur', 'resize', 'hashchange', 'wheel']) addEventListener(k, (e) => { if (!(CTX.box && e.target instanceof Node && CTX.box.contains(e.target))) ctxClose(); }, { passive: true });

/** Il menu della pagina: i suoi pulsanti in alto e le cose che servono ovunque. */
function pageItems() {
  const main = $('#view'), back = main.querySelector('a.back'), head = main.querySelector('.head .actions');
  return [back && { t: L('Indietro', 'Back'), run: () => { const a = alike(back) || main.querySelector('a.back'); if (a) a.click(); } }, ...(head ? btnItems(head) : []), null,
    { t: L('Aggiorna', 'Refresh'), k: 'F5', run: () => route() }, { t: L('Cerca…', 'Search…'), k: 'Ctrl+K', run: palette }, { t: L('Tasti rapidi', 'Keyboard shortcuts'), k: 'F1', run: keysHelp }].filter((i) => i !== undefined && i !== false).filter((i, k) => i || k);
}
/** Dentro un programma remoto, o in una finestra sua, i tasti e i clic sono suoi. */
const keysAway = () => !!(S.viewer && S.viewer.input) || document.body.classList.contains('float') || $('#view').classList.contains('mini');

// La finestra è un programma, non una pagina: il menu del browser («Esamina»,
// «Visualizza origine»…) non serve. Resta dove si scrive o c'è testo
// selezionato, per copia e incolla. Non è una protezione: i permessi li
// controlla sempre il server.
document.addEventListener('contextmenu', (e) => {
  const t = e.target; if (!t.closest || e.defaultPrevented) return;
  if (t.closest(CTX_TEXT) || (String(getSelection() || '').trim() && !t.closest('button, .lc-e, [data-card], figure'))) return;
  e.preventDefault();
  // Con il tasto «menu» della tastiera non c'è un punto: si apre sotto l'elemento.
  const r = t.getBoundingClientRect(), key = e.button !== 2 && !e.clientX && !e.clientY, x = key ? r.left + 8 : e.clientX, y = key ? Math.min(r.bottom, innerHeight - 40) : e.clientY;
  for (let n = t; n; n = n.parentElement) if (n.ctx) { const l = n.ctx(t, e); if (l && l.some(Boolean)) return ctxOpen(x, y, l, t); }
  if (keysAway()) return;
  const row = t.closest(CTX_ROWS), l = row ? btnItems(row, { all: row.matches('figure') }) : []; if (l.length) return ctxOpen(x, y, l, t);
  if (!t.closest('dialog')) ctxOpen(x, y, pageItems(), t);
});

// Ctrl o rotellina su una pagina nostra aprirebbero il browser: qui si va e basta.
const inner = (e) => { const a = e.target.closest && e.target.closest('a'), h = a && (a.getAttribute('href') || a.dataset.href || ''); return h && h.startsWith('#') ? h : ''; };
document.addEventListener('click', (e) => { if (e.defaultPrevented || !(e.ctrlKey || e.metaKey || e.shiftKey)) return; const h = inner(e); if (h) { e.preventDefault(); if (h.length > 1) location.hash = h; } });
document.addEventListener('auxclick', (e) => { const h = e.button === 1 && inner(e); if (h) { e.preventDefault(); if (h.length > 1) location.hash = h; } });

/**
 * Più elementi insieme, come in Esplora file: Ctrl ne aggiunge uno, Maiusc
 * prende quelli in mezzo, Ctrl+A tutti, Esc nessuno, Canc li toglie.
 * `o`: { box, row, id(el), sel, draw(), plain: 'one'|'toggle'|'', add, open(id), del(ids), ren(id), key(e, ids), arrows }
 */
function picks(o) {
  let from = null, at = null; const els = () => [...o.box.querySelectorAll(o.row)], ids = () => els().map(o.id), { sel } = o;
  const run = (a, z) => { const l = ids(), i = l.indexOf(a), j = l.indexOf(z); return i < 0 || j < 0 ? [z] : l.slice(Math.min(i, j), Math.max(i, j) + 1); };
  /** Ctrl e Maiusc su `id`. */
  const hit = (id, e) => {
    const more = e.ctrlKey || e.metaKey;
    if (e.shiftKey && from !== null && ids().includes(from)) { if (!more && !o.add) sel.clear(); run(from, id).forEach((x) => sel.add(x)); }
    else { if (!sel.delete(id)) sel.add(id); from = id; }
    at = id; o.draw();
  };
  const row = (t) => { const r = t.closest && t.closest(o.row); return r && o.box.contains(r) ? r : null; };
  o.box.addEventListener('mousedown', (e) => { if (!e.button && (e.ctrlKey || e.metaKey || e.shiftKey) && row(e.target) && !e.target.closest('input, select, textarea')) e.preventDefault(); });
  o.box.addEventListener('click', (e) => {
    const r = row(e.target); if (!r) { if (o.plain === 'one' && sel.size && !e.target.closest('button, a, input, label')) { sel.clear(); o.draw(); } return; }
    const id = o.id(r), box = e.target.closest('input[type=checkbox]'); if (e.target.closest('select, textarea, input') && !box) return;
    if (box) { if (e.shiftKey && from !== null && from !== id) { e.stopPropagation(); setTimeout(() => hit(id, e)); } else from = at = id; return; }
    if (e.ctrlKey || e.metaKey || e.shiftKey) { e.preventDefault(); e.stopPropagation(); return hit(id, e); }
    if (!o.plain) from = at = id;
    if (!o.plain || e.target.closest('a, label') || (e.target.closest('button') && e.target.closest('button') !== r)) return;
    if (o.plain === 'toggle') { if (!sel.delete(id)) sel.add(id); } else { const only = sel.size === 1 && sel.has(id) && e.detail < 2; sel.clear(); if (!only) sel.add(id); }
    from = at = id; o.draw();
  }, true);
  if (o.open) o.box.addEventListener('dblclick', (e) => { const r = row(e.target); if (r && !e.ctrlKey && !e.shiftKey && !e.target.closest('a, button, input, label, select')) o.open(o.id(r)); });
  const keys = (e) => {
    if (!o.box.isConnected) return document.removeEventListener('keydown', keys, true);
    if (!els().length) return; const d = $('#dlg'), t = e.target, more = e.ctrlKey || e.metaKey, stop = () => { e.preventDefault(); e.stopPropagation(); };
    if (CTX.box || SUGG.box || (d.open && !d.contains(o.box)) || document.querySelector('#ask[open], dialog[open]:not(#dlg)') || !shownEl(o.box) || keysAway() || (t.closest && t.closest('textarea, select, input:not([type=checkbox])'))) return;
    const own = o.key && o.key(e, [...sel]); if (own === 'no') return; if (own) return stop();
    if (more && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'a') { const l = ids(); if (!l.length) return; stop(); const full = l.every((x) => sel.has(x)); sel.clear(); if (!full) l.forEach((x) => sel.add(x)); return o.draw(); }
    if (!sel.size || e.altKey) return;
    if (e.key === 'Escape') { stop(); sel.clear(); o.draw(); } else if (e.key === 'Delete' && o.del) { stop(); o.del([...sel]); }
    else if (e.key === 'F2' && o.ren && sel.size === 1) { stop(); o.ren([...sel][0]); } else if (e.key === 'Enter' && o.open && sel.size === 1 && !t.closest('button, a')) { stop(); o.open([...sel][0]); }
    else if (o.arrows && /^Arrow/.test(e.key) && !more) {
      const l = els(), i = l.findIndex((x) => o.id(x) === at), cols = l.filter((x) => x.offsetTop === l[0].offsetTop).length, by = { ArrowUp: -cols, ArrowDown: cols, ArrowLeft: cols > 1 ? -1 : 0, ArrowRight: cols > 1 ? 1 : 0 }[e.key]; if (i < 0 || !by) return; stop();
      const n = l[i + by]; if (!n) return; at = o.id(n); sel.clear(); if (e.shiftKey && from !== null) run(from, at).forEach((x) => sel.add(x)); else { sel.add(at); from = at; } o.draw(); const v = els().find((x) => o.id(x) === at); if (v) v.scrollIntoView({ block: 'nearest' });
    }
  };
  document.addEventListener('keydown', keys, true);
  return {
    /** Il tasto destro su una riga non scelta sceglie quella. Dà le righe scelte, `null` fuori. */
    right(t) { const r = row(t); if (!r) return null; const id = o.id(r); if (!sel.has(id)) { sel.clear(); sel.add(id); from = at = id; o.draw(); } return [...sel]; },
    all: () => { ids().forEach((x) => sel.add(x)); o.draw(); },
  };
}
/**
 * Le schede si spostano tenendo Ctrl e trascinando: le altre fanno posto.
 * `o`: { box, row, same(a, b), save(), on() }. `box.moving` è acceso intanto che
 * una è in mano, così la pagina non si ridisegna. Esc la rimette dov'era.
 */
function cardDrag(o) {
  const { box } = o, all = () => [...box.querySelectorAll(o.row)];
  /** Sposta la scheda nel documento e fa scivolare le altre al loro posto. */
  const put = (c, ref, skip) => {
    const l = all(), old = new Map(l.map((x) => [x, x.getBoundingClientRect()])); ref(); if (fxCalm()) return;
    for (const x of l) { if (x === skip) continue; const a = old.get(x), b = x.getBoundingClientRect(), dx = a.left - b.left, dy = a.top - b.top; if (dx || dy) x.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration: 220, easing: 'cubic-bezier(.2,.8,.2,1)' }); }
  };
  box.addEventListener('pointermove', (e) => box.classList.toggle('mv-ok', (e.ctrlKey || e.metaKey) && o.on()));
  box.addEventListener('pointerdown', (e) => {
    const c = e.target.closest(o.row); if (!c || e.button || !(e.ctrlKey || e.metaKey) || !o.on() || e.target.closest('input, select, textarea')) return;
    const x0 = e.clientX, y0 = e.clientY, next = c.nextElementSibling, roll = scroller(box); let x = x0, y = y0, px = 0, py = 0, live = false, loop = 0, hot = 0;
    /** Dov'è la scheda senza lo spostamento della mano. */
    const home = () => { const t = c.style.transform; c.style.transform = ''; const q = c.getBoundingClientRect(); c.style.transform = t; return q; };
    const follow = () => { const h = home(); c.style.transform = `translate(${x - px - h.left}px, ${y - py - h.top}px) scale(1.02)`; };
    const step = () => {
      if (!live) return; loop = requestAnimationFrame(step);
      const v = roll.getBoundingClientRect(), by = y < v.top + 48 ? -12 : y > v.bottom - 48 ? 12 : 0; if (by) roll.scrollBy(0, by); follow();
      // Mentre le altre scivolano non si ricalcola: se no ballano.
      if (performance.now() < hot) return; const at = document.elementFromPoint(x, y), to = at && at.closest(o.row); if (!to || to === c || !box.contains(to) || !o.same(c, to)) return;
      const l = all(); hot = performance.now() + 240; put(c, () => (l.indexOf(c) < l.indexOf(to) ? to.after(c) : to.before(c)), c); follow();
    };
    const move = (m) => {
      x = m.clientX; y = m.clientY; if (live || Math.hypot(x - x0, y - y0) < 6) return;
      live = box.moving = true; const q = c.getBoundingClientRect(); px = x0 - q.left; py = y0 - q.top; c.classList.add('mv'); document.body.classList.add('mv-on'); step();
    };
    const end = (keep) => {
      for (const [n, h] of on) window.removeEventListener(n, h, true); if (!live) return; live = box.moving = false; cancelAnimationFrame(loop);
      const from = c.getBoundingClientRect(); if (!keep) put(c, () => (next && next !== c ? next.before(c) : box.append(c)), c);
      c.style.transform = ''; c.classList.remove('mv'); document.body.classList.remove('mv-on'); const q = c.getBoundingClientRect(); if (!fxCalm()) c.animate([{ transform: `translate(${from.left - q.left}px, ${from.top - q.top}px)` }, { transform: 'none' }], { duration: 200, easing: 'ease-out' });
      // Il clic che chiude il trascinamento non sceglie e non preme niente.
      const eat = (k) => { k.preventDefault(); k.stopPropagation(); }; window.addEventListener('click', eat, { capture: true, once: true }); setTimeout(() => window.removeEventListener('click', eat, true), 50); if (keep) o.save();
    };
    const on = [['pointermove', move], ['pointerup', () => end(true)], ['pointercancel', () => end(false)], ['blur', () => end(false)], ['keydown', (k) => { if (live && k.key === 'Escape') { k.preventDefault(); k.stopPropagation(); end(false); } }], ['contextmenu', (k) => { if (live) { k.preventDefault(); k.stopPropagation(); } }]]; for (const [n, h] of on) window.addEventListener(n, h, true);
  });
  box.addEventListener('dragstart', (e) => { if (e.ctrlKey || e.metaKey) e.preventDefault(); });
  /** Dal menu: un posto prima o dopo, in cima, in fondo. */
  return (c, where) => { const l = all().filter((x) => x === c || o.same(c, x)), i = l.indexOf(c), to = { up: l[i - 1], down: l[i + 1], top: l[0], end: l[l.length - 1] }[where]; if (!to || to === c) return; put(c, () => (where === 'up' || where === 'top' ? to.before(c) : to.after(c))); o.save(); };
}
const scroller = (el) => { for (let n = el; n; n = n.parentElement) if (n.scrollHeight > n.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(n).overflowY)) return n; return document.scrollingElement; };
/** La barra in basso con quanti elementi sono scelti e che cosa si può fare. */
function pickBar(n, items, none) {
  const main = $('#view'); let b = main.querySelector('.pk-bar'); if (!n) { if (b) b.remove(); return; }
  if (!b) { b = document.createElement('div'); b.className = 'lc-sel pk-bar'; main.append(b); }
  b.innerHTML = `<b>${n === 1 ? L('1 selezionato', '1 selected') : L(`${n} selezionati`, `${n} selected`)}</b><span class="grow"></span>${items.map((i, k) => `<button class="btn${i.bad ? ' danger' : i.p ? ' p' : ''}" type="button" data-k="${k}">${esc(i.t)}</button>`).join('')}<button class="btn" type="button" data-none>${L('Deseleziona', 'Clear selection')}</button>`;
  b.onclick = (e) => { const c = e.target.closest('button'); if (!c) return; if ('none' in c.dataset) none(); else items[c.dataset.k].run(); };
}

// ------------------------------------------------------------ tasti ovunque
function keysHelp() {
  const K = [
    [L('Ovunque', 'Everywhere'), [['Ctrl+K', L('cerca un dispositivo, una pagina, un’azione', 'search for a device, a page or an action')], ['Ctrl+F', L('cerca in questa pagina', 'search in this page')], ['Ctrl+1…9', L('le pagine a sinistra', 'the pages on the left')], ['Ctrl+,', L('impostazioni', 'settings')], ['Alt+←', L('indietro', 'back')], ['F5', L('aggiorna', 'refresh')], ['F1', L('questo elenco', 'this list')]]],
    [L('Negli elenchi e tra le foto', 'In lists and photos'), [[L('Tasto destro', 'Right-click'), L('tutto quello che si può fare', 'everything you can do')], [L('Ctrl+clic', 'Ctrl+click'), L('ne aggiunge o toglie uno', 'adds or removes one')], [L('Maiusc+clic', 'Shift+click'), L('prende quelli in mezzo', 'selects the ones in between')], ['Ctrl+A', L('tutti', 'all')], ['Esc', L('nessuno', 'none')], [L('Canc', 'Del'), L('elimina o toglie', 'deletes or removes')], ['F2', L('cambia nome', 'rename')], [L('Invio', 'Enter'), L('apre', 'opens')], [L('Ctrl+trascina', 'Ctrl+drag'), L('sposta le schede dei dispositivi', 'moves the device cards')]]],
    [L('Stampa foto', 'Print photos'), [['+ −', L('copie', 'copies')], ['R', L('gira', 'rotate')], ['Ctrl+V', L('incolla una foto', 'paste a photo')], ['Ctrl+P', L('stampa', 'print')]]]];
  const col = ([t, l]) => `<section><h4>${t}</h4><dl>${l.map(([k, d]) => `<div><dt>${k.split(' ').length > 1 && k.length < 5 ? k.split(' ').map((x) => `<kbd>${x}</kbd>`).join(' ') : `<kbd>${keyName(k)}</kbd>`}</dt><dd>${d}</dd></div>`).join('')}</dl></section>`;
  return dialog(`<h3>${L('Tasti rapidi', 'Keyboard shortcuts')}</h3><div class="keys">${K.map(col).join('')}</div><div class="actions"><button class="btn p" value="ok">${L('Chiudi', 'Close')}</button><button class="btn" value="tour">${L('Guarda come si fa', 'See how it works')}</button></div>`, { wide: true }).then((v) => { if (v === 'tour') setTimeout(tour, 260); });
}
document.addEventListener('keydown', (e) => {
  if (keysAway() || CTX.box || e.altKey || e.shiftKey && e.key !== '?') return;
  const more = e.ctrlKey || e.metaKey, d = $('#dlg'), k = e.key.toLowerCase(), go = (f) => { e.preventDefault(); f(); };
  if (more && k === 'f') { const q = [...(d.open ? d : $('#view')).querySelectorAll('input[type=search]')].find(shownEl); go(() => { if (q) { q.focus(); q.select(); } else if (!d.open) palette(); }); return; }
  if (d.open || document.querySelector('dialog[open]')) return;
  if (k === 'f1' && !more || k === '?' && !more && !(e.target.closest && e.target.closest('input, textarea, select'))) go(keysHelp);
  else if (more && k === ',') go(() => { location.hash = '#/impostazioni'; });
  else if (more && /^[1-9]$/.test(k)) { const a = [...document.querySelectorAll('.nav a')].filter(shownEl)[k - 1]; if (a) go(() => { location.hash = '#/' + a.dataset.r; }); }
});
