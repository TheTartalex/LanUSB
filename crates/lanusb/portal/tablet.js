// LanUSB: tablet del negozio. Aspetta un lavoro dal PC, il cliente sceglie le
// foto, conferma, e il tablet torna libero. La scelta si salva sul server
// mentre si fa: se si spegne o cade la rete, riparte da dov'era. Più tablet
// possono stare sullo stesso ordine: ognuno manda solo le foto che tocca.
'use strict';

const $ = (s, r = document) => r.querySelector(s), app = $('#app');
const ID = location.pathname.split('/').pop(), API = '/api/v1/t/' + encodeURIComponent(ID);
const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
/** Cose del tablet, non del cliente: la lingua scelta e la grandezza della griglia. */
const keep = { get: (k) => { try { return localStorage.getItem('lanusb-t-' + k) || ''; } catch (_) { return ''; } }, set: (k, v) => { try { localStorage.setItem('lanusb-t-' + k, v); } catch (_) { /* navigazione privata */ } } };

// I testi arrivano prima di tutto il resto, nella lingua scelta sul tablet.
const words = document.createElement('script'); words.src = '/m/lang.js?l=' + encodeURIComponent(keep.get('lang')); words.onload = () => start(); words.onerror = () => setTimeout(() => location.reload(), 5000); document.head.append(words);
const T = (it, en) => (LINGUA === 'it' ? it : LX(en, it));

const ICON = { y: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 20s-7.5-4.6-7.5-10.2A4.3 4.3 0 0 1 12 7.2a4.3 4.3 0 0 1 7.5 2.6C19.500 15.400 12 20 12 20z"/></svg>', m: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8.800 9a3.300 3.300 0 1 1 5 2.800c-1.200.8-1.800 1.400-1.800 2.900M12 18.500v.01"/></svg>', next: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg>', back: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg>', grid: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 4h6.500v6.500H4zM13.500 4H20v6.500h-6.500zM4 13.500h6.500V20H4zM13.500 13.500H20V20h-6.500z"/></svg>', undo: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 7L4.500 11.500 9 16M5 11.500h9a5 5 0 0 1 0 10h-2"/></svg>', bw: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.500"/><path class="full" d="M12 3.500a8.500 8.500 0 0 1 0 17z"/></svg>', crop: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 2.500V17h14.500M2.500 7H17v14.500"/></svg>', note: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20l1-4L16.500 4.500l3 3L8 19zM14 7l3 3"/></svg>', copies: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 8h12v12H8zM16 8V4H4v12h4"/></svg>', cmp: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3.500 5h7v14h-7zM13.500 5h7v14h-7z"/></svg>' };

let J = null, key = '', where = '', name = '', sign = '';
/** Il giudizio di ogni foto ('y' sì, 'm' forse, 'n' vista e non scelta), le copie per formato, le richieste. */
let vote = new Map(), copies = new Map(), notes = new Map(), who = '', note = '';
/** Ritagli e bianco e nero; chi ha toccato ogni foto; i contatti. */
let looks = new Map(), by = new Map(), info = { phone: '', email: '', address: '' };
let filter = 'all', view = null, endTimer = 0;
/** Aspetto e regole decise dal negozio; `SHOP` sono quelle del tablet in attesa. */
let S = {}, LOGO = 0, IDLE = '', SHOP = {};
const may = (t) => !(S.off || []).includes(t), limit = () => S.max || 0;
const mark = (x = '') => `<img class="logo${LOGO ? ' own' : ''}" src="${LOGO ? `${API}/logo?v=${LOGO}` : '/m/icon.svg'}" alt=""${x}>`;
function wear() { const d = document.documentElement.dataset; d.accent = S.accent || ''; d.theme = S.theme || ''; app.classList.toggle('whole', !!S.whole); }
/** Una pagina nuova entra piano; se è la stessa di prima si aggiorna e basta. */
function page(n, html) { const fresh = where !== n; where = n; app.classList.toggle('enter', fresh); app.innerHTML = html; clearTimeout(page.t); if (fresh) page.t = setTimeout(() => app.classList.remove('enter'), 900); }
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const move = (el, frames, ms, more) => (el && el.animate && !calm.matches ? el.animate(frames, { duration: ms, easing: 'cubic-bezier(.2, .8, .3, 1)', ...more }) : null);
const pop = (el) => move(el, [{ transform: 'scale(.7)' }, { transform: 'scale(1.18)', offset: 0.55 }, { transform: 'none' }], 260);
/** Le foto compaiono sfumando, quando arrivano. */
const soft = (root) => root.querySelectorAll('.cell img, .strip img').forEach((i) => { if (!i.complete) i.addEventListener('load', () => move(i, [{ opacity: 0 }, {}], 220), { once: true }); });

/** L'ultimo tocco: dice se il cliente sta guardando o ha posato il tablet. */
let touched = 0; for (const e of ['pointerdown', 'keydown', 'wheel']) document.addEventListener(e, () => (touched = Date.now()), { passive: true, capture: true });
const PAUSE = 90e3, AWAY = 10 * 60e3, still = () => Date.now() - touched;
const busyNow = () => !!J && !document.hidden && (!!view || where === 'home' || where === 'review') && still() < PAUSE;

// «Annulla»: le ultime cose fatte su questo tablet, una alla volta.
let undone = [];
const snap = (n) => ({ n, v: vote.get(n), c: copies.has(n) ? new Map(copies.get(n)) : undefined, t: notes.get(n), l: looks.get(n), b: by.get(n) });
function remember(n) { undone.push(snap(n)); if (undone.length > 50) undone.shift(); steps(); }
const steps = () => document.querySelectorAll('.undo').forEach((b) => (b.disabled = !undone.length));
function back() {
  const o = undone.pop(); steps(); if (!o || !J || !J.files.some((f) => f.name === o.n)) return '';
  for (const [m, v] of [[vote, o.v], [copies, o.c], [notes, o.t], [looks, o.l], [by, o.b]]) if (v === undefined) m.delete(o.n); else m.set(o.n, v);
  passed.delete(o.n);
  changed(o.n); return o.n;
}
const undoButton = () => `<button class="ico undo" type="button" id="un" aria-label="${T('Annulla l’ultima cosa', 'Undo the last thing')}" ${undone.length ? '' : 'disabled'}>${ICON.undo}</button>`;

const hush = () => $('#toast').classList.remove('on');
function toast(t) { const b = $('#toast'); b.textContent = t; b.classList.add('on'); clearTimeout(toast.t); toast.t = setTimeout(() => b.classList.remove('on'), 3500); }
async function api(path, o = {}) {
  const r = await fetch(API + path, { method: o.method || 'GET', headers: { 'x-lanusb': '1', ...(o.json ? { 'content-type': 'application/json' } : {}) }, body: o.json ? JSON.stringify(o.json) : undefined, keepalive: !!o.last });
  if (!r.ok) { const e = new Error((await r.json().catch(() => ({}))).error || r.statusText); e.status = r.status; throw e; }
  return r.status === 204 ? null : r.json();
}
/** Le foto lette da una cartella hanno davanti il percorso: qui basta il nome. */
const leaf = (n) => n.split('/').pop();
const src = (f, big) => `${API}/file/${encodeURIComponent(f.name)}?thumb=${big ? 3 : 1}&v=${J.pics}.${f.size}`;

// Le foto si caricano tutte in anticipo, un paio per volta: prima le piccole,
// poi quelle a tutto schermo, cominciando da dove il cliente sta guardando.
// Restano nella memoria del browser: si sfogliano senza attese, anche se il
// Wi‑Fi cade. Quella che il cliente sta aspettando passa sempre davanti.
const ahead = { got: new Set(), since: Date.now(), bad: new Map(), run: 0, list: '', from: 0, urgent: 0 };
const nap = (ms) => new Promise((r) => setTimeout(r, ms));
/** Già qui, o rovinata: dopo qualche prova si lascia stare. */
const settled = (u) => ahead.got.has(u) || (ahead.bad.get(u) || {}).n > 4;
function nextAhead(busy) {
  const F = J.files, n = F.length, resting = (u) => Date.now() - (ahead.bad.get(u) || { at: 0 }).at < 30000;
  for (const big of [false, true]) for (let k = 0; k < n; k++) { const u = src(F[(ahead.from + k) % n], big); if (!settled(u) && !busy.has(u) && !resting(u)) return u; }
  return '';
}
function loadAhead() {
  const list = J.turn + J.pics + J.files.map((f) => f.name + f.size).join('|'); if (list === ahead.list) return; ahead.list = list; ahead.bad.clear();
  const my = ++ahead.run, busy = new Set(), on = () => J && ahead.run === my;
  const one = async () => {
    while (on()) {
      if (document.hidden || ahead.urgent > 0) { await nap(250); continue; }
      const u = nextAhead(busy); if (!u) { if (percent() === 100) return; await nap(2000); continue; } busy.add(u);
      try { const r = await fetch(u, { headers: { 'x-lanusb': '1', 'x-lanusb-ahead': '1' }, priority: 'low' }); await r.arrayBuffer(); if (r.ok) ahead.got.add(u); else ahead.bad.set(u, { at: Date.now(), n: ((ahead.bad.get(u) || {}).n || 0) + 1 }); } catch (_) { await nap(3000); }
      busy.delete(u);
    }
  };
  one(); one();
}
/** Quante foto su cento sono già qui: lo legge il negozio dal PC. */
const percent = () => { const all = J.files.length * 2; return all ? Math.floor((J.files.reduce((a, f) => a + settled(src(f)) + settled(src(f, true)), 0) * 100) / all) : 0; };
/** La foto grande, chiesta perché serve adesso. */
function bigNow(f, done) { const u = src(f, true), b = new Image(), wait = !ahead.got.has(u); let open = wait; const end = () => { if (open) { open = false; ahead.urgent--; } }; if (wait) ahead.urgent++; b.onload = () => { end(); ahead.got.add(u); done(b); }; b.onerror = end; b.src = u; }

// ------------------------------------------------------------ conti e scelta

const money = (c) => `${(c / 100).toLocaleString(LOC, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}\u00a0${J.currency || '€'}`;
const of = (v) => J.files.filter((f) => vote.get(f.name) === v);
/** Senza un numero di foto compreso ogni foto scelta è una stampa: la prima misura, una copia. */
const needs = () => !J.quota && J.formats.length > 0;
const lines = (n) => copies.get(n) || (needs() ? new Map([[J.formats[0].name, 1]]) : new Map());
/** I prodotti combinati di una foto (la stampa e il suo file): lo stesso conto di `combinati.rs`. */
function together(m) {
  const left = new Map(m), of = (n) => left.get(n) || 0, out = [];
  (J.pairs || []).forEach((p) => { const n = p.a === p.b ? Math.floor(of(p.a) / 2) : Math.min(of(p.a), of(p.b)); if (n) { left.set(p.a, of(p.a) - n); left.set(p.b, of(p.b) - n); out.push({ ...p, n }); } });
  return out;
}
const cost = (m) => J.formats.reduce((a, f) => a + (m.get(f.name) || 0) * (f.price || 0), 0) - together(m).reduce((a, p) => a + p.n * p.off, 0);
function sums() {
  const y = of('y'), over = J.quota ? Math.max(0, y.length - J.quota) : 0, by = J.formats.map((f) => ({ ...f, n: y.reduce((a, x) => a + (lines(x.name).get(f.name) || 0), 0) })).filter((f) => f.n);
  const both = new Map(); y.forEach((x) => together(lines(x.name)).forEach((p) => { const k = `${p.a} + ${p.b}`, b = both.get(k) || { name: k, n: 0, off: 0 }; b.n += p.n; b.off += p.n * p.off; both.set(k, b); }));
  return { n: y.length, over, by, both: [...both.values()], sum: over * (J.extra || 0) + y.reduce((a, x) => a + cost(lines(x.name)), 0) };
}
const digital = (n) => J.formats.some((f) => f.name === n && f.digital);
const tag = (n) => (vote.get(n) !== 'y' ? '' : [...lines(n)].filter(([, k]) => k).map(([f, k]) => (digital(f) ? f : `${f} ×${k}`)).join(', ')) + (notes.get(n) ? ' ✎' : '');
/** Com'è adesso una foto, per il server. */
const touch = (n) => ({ v: vote.get(n) === 'n' && passed.has(n) ? 's' : vote.get(n) || '', order: vote.get(n) === 'y' ? Object.fromEntries([...lines(n)].filter(([, k]) => k)) : {}, note: notes.get(n) || '', edit: looks.get(n) || null });
const FIELD = { name: () => who, note: () => note, phone: () => info.phone, email: () => info.email, address: () => info.address };

// Si salva poco dopo ogni tocco, solo quello che è cambiato; senza rete si
// riprova finché va. `step` è la versione dell'ordine che conosciamo.
const save = { timer: 0, busy: false, files: new Set(), fields: new Set(), sent: null, step: 0, reopen: false };
const dirty = () => save.files.size || save.fields.size;
function clean() { clearTimeout(save.timer); save.files.clear(); save.fields.clear(); save.sent = null; }
function changed(n, field) { if (n) save.files.add(n); if (field) save.fields.add(field); clearTimeout(save.timer); save.timer = setTimeout(flush, 400); }
function pack() { const b = { turn: J.turn, rev: J.rev, lang: LINGUA, reopen: save.reopen, set: Object.fromEntries([...save.files].map((n) => [n, touch(n)])) }; save.fields.forEach((f) => (b[f] = FIELD[f]())); save.sent = { files: new Set(save.files), fields: new Set(save.fields) }; save.files.clear(); save.fields.clear(); return b; }
function unsent() { if (save.sent) { save.sent.files.forEach((n) => save.files.add(n)); save.sent.fields.forEach((f) => save.fields.add(f)); } save.sent = null; }
async function flush() {
  clearTimeout(save.timer); if (!dirty() || save.busy || !J) return; save.busy = true; let wait = 400; const turn = J.turn;
  try { const r = await api('/draft', { method: 'PUT', json: pack() }); if (J && J.turn === turn) { save.step = Math.max(save.step, r.step); save.sent = null; } } catch (e) {
    if (!J || J.turn !== turn) save.sent = null; else if (e.status === 409) { clean(); key = ''; poll(); } else if (e.status === 410 || e.status === 404) save.sent = null; else { unsent(); wait = 2500; }
  } finally { save.busy = false; }
  if (dirty()) { clearTimeout(save.timer); save.timer = setTimeout(flush, wait); }
}
addEventListener('pagehide', () => { if (dirty() && J) api('/draft', { method: 'PUT', json: pack(), last: true }).catch(() => {}); });

/** `false`: ne ha già scelte quante ne può scegliere. */
function choose(n, v) {
  if (v === 'y' && full(n)) return false;
  remember(n); vote.set(n, vote.get(n) === v ? 'n' : v); passed.delete(n); by.set(n, name); changed(n); $('#toast').classList.remove('on'); return true;
}
/** È andato avanti senza sceglierla: vista. Non vale contro le scelte di un altro tablet. */
const passed = new Set();
function pass(n) { if (J && J.files.some((f) => f.name === n) && !vote.has(n)) { vote.set(n, 'n'); passed.add(n); changed(n); } }
function full(n) { const m = limit(); if (!m || vote.get(n) === 'y' || of('y').length < m) return false; toast(m === 1 ? T('Puoi sceglierne una sola: togli prima l’altra.', 'You can choose only one: remove the other one first.') : T(`Puoi sceglierne al massimo ${m}: togline una per cambiarla.`, `You can choose ${m} at most: remove one to swap it.`)); return true; }

// ------------------------------------------------------- ritaglio e colori

const cropOf = (n) => (looks.get(n) || {}).crop, bwOf = (n) => !!(looks.get(n) || {}).bw;
function setLook(n, x) { remember(n); const l = { ...looks.get(n), ...x }; if (!l.crop) { delete l.crop; delete l.tall; } if (!l.bw) delete l.bw; if (l.crop || l.bw) looks.set(n, l); else looks.delete(n); by.set(n, name); changed(n); }
/** La parte scelta di un'immagine, come indirizzo: si taglia qui, senza disturbare il server. */
const cuts = new Map();
function cutOf(url, c) {
  const k = url + '|' + c.join(); let p = cuts.get(k); if (p) return p;
  p = new Promise((ok, no) => { const i = new Image(); i.onerror = no; i.onload = () => { const W = i.naturalWidth, H = i.naturalHeight, v = document.createElement('canvas'); v.width = Math.max(1, Math.round(c[2] * W)); v.height = Math.max(1, Math.round(c[3] * H)); v.getContext('2d').drawImage(i, c[0] * W, c[1] * H, c[2] * W, c[3] * H, 0, 0, v.width, v.height); v.toBlob((b) => (b ? ok(URL.createObjectURL(b)) : no()), 'image/jpeg', 0.92); }; i.src = url; });
  p.catch(() => cuts.delete(k)); cuts.set(k, p); if (cuts.size > 150) drop(cuts.keys().next().value); return p;
}
function drop(k) { const p = cuts.get(k); cuts.delete(k); if (p) p.then((u) => setTimeout(() => URL.revokeObjectURL(u), 5000), () => {}); }
/** Mette in `im` la foto come la vuole il cliente. */
function show(im, f, big) {
  const c = cropOf(f.name), u = src(f, big), t = u + (c ? '|' + c.join() : ''); im.classList.toggle('bw', bwOf(f.name)); if (im.dataset.t === t) return; im.dataset.t = t;
  if (!c) im.src = u; else cutOf(u, c).then((x) => { if (im.dataset.t === t) im.src = x; }, () => {});
}
const lookKey = (f) => f.name + '|' + (cropOf(f.name) || '');
/** Le immagini scritte nell'HTML con `pic`: quelle ritagliate si fanno dopo. */
const pic = (f, x = '') => `<img ${x} data-n="${esc(f.name)}"${bwOf(f.name) ? ' class="bw"' : ''}${cropOf(f.name) ? '' : ` src="${esc(src(f))}"`} alt="">`;
function dress(root) { root.querySelectorAll('img[data-n]').forEach((i) => { const f = J.files.find((x) => x.name === i.dataset.n); if (f && cropOf(f.name)) show(i, f); }); }

// ------------------------------------------------------------- dal negozio

let misses = 0;
async function poll() {
  try {
    const r = await api('?key=' + encodeURIComponent(key) + (J ? '&got=' + percent() : '') + (busyNow() ? '&busy=1' : '')); misses = 0; net('');
    if (!r.same) { if (r.job && J && J.turn === r.job.turn && r.job.step < save.step) return; news(r); }
  } catch (e) {
    if (e.status === 404) { J = null; key = 'x'; closeAll(); S = SHOP = {}; LOGO = 0; wear(); if (where !== 'gone') page('gone', `<div class="stage idle"><div>${mark()}<h1>${T('Tablet scollegato', 'Tablet disconnected')}</h1><p>${esc(e.message)}</p></div></div>`); } else if (++misses > 2) net(e.status ? e.message : T('Senza rete: le scelte si salvano appena torna', 'No network: your choices are saved as soon as it is back'));
  }
}
function net(t) { const b = $('#net'); b.hidden = !t; b.textContent = t; }

function news(r) {
  key = r.key; name = r.name; sign = r.sign; const old = JSON.stringify([S, LOGO]); S = r.style || {}; LOGO = r.logo || 0;
  if (!r.job) { IDLE = r.idle || ''; SHOP = { style: S, logo: LOGO, idle: IDLE }; J = null; undone = []; ahead.list = ''; clean(); clearTimeout(endTimer); closeAll(); wear(); return tongue('') || idle(); }
  const same = J && J.turn === r.job.turn, had = J; J = r.job; J.restyled = same && old !== JSON.stringify([S, LOGO]); save.step = J.step; wear(); if (!same && tongue(J.turn)) return;
  if (!same) { ahead.from = 0; if (Date.now() - ahead.since > 6 * 3600e3) { ahead.got.clear(); ahead.since = Date.now(); } } loadAhead();
  if (same) return meet(had);
  clearTimeout(endTimer); closeAll(); clean(); save.reopen = false; asked = {}; hinted = false; undone = []; passed.clear(); touched = Date.now(); filter = 'all'; [...cuts.keys()].forEach(drop); learn();
  if (J.mine.done) end(J.mine.number); else hello();
}
/** Ogni cliente comincia dalla lingua del negozio, non da quella scelta da chi
 *  c'era prima. `true`: la pagina si ricarica. */
function tongue(turn) {
  if (turn && keep.get('lang-turn') === turn) return false; const l = S.lang || ''; if (keep.get('lang') === l) return false;
  keep.set('lang', l); if (keep.get('lang') !== l) return false; J = null; location.reload(); return true;
}
/** Prende l'ordine dal server, tranne quello che qui è appena cambiato. */
function learn() {
  const m = J.mine, mine = new Set([...save.files, ...(save.sent ? save.sent.files : [])]), old = { vote, copies, notes, looks, by }, fields = new Set([...save.fields, ...(save.sent ? save.sent.fields : [])]);
  vote = new Map([...m.picks.map((n) => [n, 'y']), ...m.maybe.map((n) => [n, 'm']), ...m.no.map((n) => [n, 'n'])]); notes = new Map(Object.entries(m.notes)); looks = new Map(Object.entries(m.edits)); by = new Map(Object.entries(m.by));
  copies = new Map(); m.order.forEach((o) => { if (!copies.has(o.file)) copies.set(o.file, new Map()); copies.get(o.file).set(o.format, o.copies); });
  mine.forEach((n) => { for (const [now, was] of [[vote, old.vote], [copies, old.copies], [notes, old.notes], [looks, old.looks], [by, old.by]]) if (was.has(n)) now.set(n, was.get(n)); else now.delete(n); });
  if (!fields.has('name')) who = m.name; if (!fields.has('note')) note = m.note; for (const k of ['phone', 'email', 'address']) if (!fields.has(k)) info[k] = m[k];
}
/** Lo stesso ordine, cambiato dal negozio o da un altro tablet. */
function meet(had) {
  learn();
  // Foto aggiunte o prezzi cambiati: la scelta resta com'è.
  const f = new Set(J.formats.map((x) => x.name)); copies.forEach((m, n) => { [...m.keys()].forEach((x) => { if (!f.has(x)) m.delete(x); }); if (!m.size && needs()) copies.delete(n); });
  if (J.mine.done && !save.reopen) { if (where !== 'end') { end(J.mine.number); toast(T('L’ordine è stato confermato', 'The order has been confirmed')); } return; }
  if (where === 'end') { if (J.mine.done) return; clearTimeout(endTimer); toast(T('Un altro tablet ha riaperto l’ordine', 'Another tablet reopened the order')); home(); return; }
  if (had.loading) { /* erano ancora in arrivo */ } else if (had.files.length !== J.files.length) toast(T('Il negozio ha aggiornato le foto', 'The shop has updated the photos')); else if (had.rev !== J.rev) toast(T('Il negozio ha aggiornato formati o prezzi', 'The shop has updated formats or prices')); else if (J.with.length > had.with.length) toast(T('Adesso scegliete insieme, su più tablet', 'You are now choosing together, on more tablets'));
  if (view) view.fresh(); else if (where === 'home' && !J.restyled && had.files.length === J.files.length) again(); else if (where === 'review' && $('.sum').contains(document.activeElement)) return; else ({ hello, home, review }[where] || (() => {}))();
}
/** Quello che si chiede una volta sola, e poi si lascia correre. */
let asked = {}, hinted = false, again = () => {};
function closeAll() { if (view) view.close(); document.querySelectorAll('.shade, .crp').forEach((x) => (x.gone ? x.gone() : x.remove())); }

// ---------------------------------------------------------------- le pagine

function idle() {
  const app1 = navigator.standalone || matchMedia('(display-mode: standalone), (display-mode: fullscreen)').matches, ios = /iPad|iPhone|Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1, full = document.documentElement.requestFullscreen && !ios;
  page('idle', `<div class="stage idle"><div>${mark()}<h1>${esc(sign || T('Benvenuto', 'Welcome'))}</h1><p>${IDLE ? esc(IDLE) : T('Le tue foto si aprono qui tra un momento.', 'Your photos will open here in a moment.')}</p></div></div>
    <details class="prep"><summary>⚙ ${esc(name)}</summary><ol>${app1 ? '' : ios ? `<li>${T('Schermo intero: in Safari tocca Condividi, poi «Aggiungi alla schermata Home», e apri LanUSB da lì.', 'Full screen: in Safari tap Share, then “Add to Home Screen”, and open LanUSB from there.')}</li>` : ''}
    <li>${ios ? T('Sempre acceso: Impostazioni › Schermo e luminosità › Blocco automatico › Mai.', 'To keep the screen on: Settings › Display & Brightness › Auto-Lock › Never.') : T('Sempre acceso: nelle impostazioni dello schermo scegli il tempo di spegnimento più lungo.', 'To keep the screen on: in the display settings choose the longest screen timeout.')}</li>
    <li>${ios ? T('Il cliente non esce da qui: Impostazioni › Accessibilità › Accesso guidato. Poi apri questa pagina e premi tre volte il tasto laterale (o Home).', 'To keep customers on this page: Settings › Accessibility › Guided Access. Then open this page and triple-click the side (or Home) button.') : T('Il cliente non esce da qui: usa «Blocco su schermo» nelle impostazioni di sicurezza del tablet.', 'To keep customers on this page: use “App pinning” in the tablet’s security settings.')}</li></ol>${full && !app1 ? `<button class="btn" type="button" id="full">${T('Schermo intero', 'Full screen')}</button>` : ''}</details>`);
  if ($('#full')) $('#full').onclick = () => document.documentElement.requestFullscreen().then(idle, () => {});
}

const count = (n) => (n === 1 ? T('1 foto', '1 photo') : T(`${n} foto`, `${n} photos`));
function hello() {
  const first = who.split(' ')[0], some = [...J.files].filter((_, i, a) => a.length < 4 || i === 0 || i === a.length >> 1 || i === (a.length * 3) >> 2).slice(0, 3), begun = vote.size > 0, hi = S.hello ? `<p class="msg">${esc(S.hello)}</p>` : '', day = J.day ? new Date(J.day + 'T12:00').toLocaleDateString(LINGUA, { day: 'numeric', month: 'long', year: 'numeric' }) : '';
  const how = [['y', T('<b>Sì</b>, la voglio', '<b>Yes</b>, I want it')], ['m', T('<b>Forse</b>, la riguardo dopo', '<b>Maybe</b>, I’ll look again later')], ['next', T('Non ti interessa? <b>Vai avanti</b>', 'Not interested? <b>Move on</b>')]].filter(([k]) => k !== 'm' || may('maybe'));
  const most = limit() && limit() !== J.quota ? `<br>${limit() === 1 ? T('Ne puoi scegliere <b>1</b>', 'You can choose <b>1</b>') : T(`Ne puoi scegliere al massimo <b>${limit()}</b>`, `You can choose <b>${limit()}</b> at most`)}` : '';
  page('hello', `<div class="stage${J.cover ? ' withcov' : ''}">${J.cover ? `<div class="cov"><img src="${API}/cover?v=${J.cover}" alt="" style="object-position: ${J.focus[0]}% ${J.focus[1]}%"><div>${LOGO ? mark() : ''}<h2>${esc(J.title)}</h2>${day ? `<span>${esc(day)}</span>` : ''}</div></div>` : ''}<div class="hello">${J.cover ? '' : some.length === 3 ? `<div class="fan">${some.map((f) => pic(f)).join('')}</div>` : LOGO ? mark() : ''}<h1>${first ? T(`Ciao ${esc(first)}!`, `Hello ${esc(first)}!`) : T('Ciao!', 'Hello!')}</h1>${hi}
    <p class="sub">${J.cover ? '' : `${esc(J.title)} · `}${J.loading && !J.files.length ? T('le foto stanno arrivando…', 'the photos are on their way…') : count(J.files.length)}${J.quota ? `<br>${T(`Nel tuo servizio ne sono comprese <b>${J.quota}</b>`, `Your package includes <b>${J.quota}</b>`)}${limit() === J.quota ? '' : J.extra && J.show === 'always' ? T(`, ogni foto in più ${money(J.extra)}`, `, each extra photo ${money(J.extra)}`) : J.extra || J.show === 'never' ? T(', le altre sono in più', ', any others are extra') : ''}` : ''}${most}</p>${J.with.length ? `<p class="with">${T(`Scegliete insieme a ${esc(J.with.join(', '))}: vedete tutti le stesse scelte.`, `You are choosing together with ${esc(J.with.join(', '))}: everyone sees the same choices.`)}</p>` : ''}
    <div class="how${how.length < 3 ? ' two' : ''}">${how.map(([k, t]) => `<div><span class="bd ${k}">${ICON[k]}</span><span>${t}</span></div>`).join('')}</div>
    <button class="btn primary go" id="go" ${J.files.length ? '' : 'disabled'}>${begun ? T('Riprendi da dove eri', 'Continue where you left off') : T('Comincia', 'Start')}</button>
    ${may('langs') ? `<div class="langs">${LINGUE.map(([c, t]) => `<button type="button" lang="${c}" data-l="${c}" aria-pressed="${c === LINGUA}">${t}</button>`).join('')}</div>` : ''}</div></div>`);
  dress(app); app.querySelectorAll('.fan img').forEach((i) => (i.onerror = () => i.remove())); const cv = $('.cov img'); if (cv) cv.onerror = () => { J.cover = 0; if (where === 'hello') hello(); };
  app.querySelectorAll('[data-l]').forEach((b) => (b.onclick = async () => { keep.set('lang', b.dataset.l); keep.set('lang-turn', J.turn); await flush(); location.reload(); }));
  $('#go').onclick = () => { home(); const i = begun ? J.files.findIndex((f) => !vote.has(f.name)) : 0; if (i >= 0) open(J.files, i); };
}

/** Dov'era la griglia quando si è passati alla conferma. */
let gridAt = 0;
const FILTERS = () => [['all', T('Tutte', 'All'), J.files], ['new', T('Da vedere', 'To see'), J.files.filter((f) => !vote.has(f.name))], ['y', T('Sì', 'Yes'), of('y')], ['m', T('Forse', 'Maybe'), of('m')]].filter(([k, , l]) => k !== 'm' || l.length || may('maybe'));
const SIZES = [5, 7, 3];
const cell = (f, i) => `<div class="cell ${vote.get(f.name) || ''}" data-i="${i}"><button type="button" class="ph" data-open="${i}" aria-label="${esc(leaf(f.name))}">${esc(leaf(f.name))}${pic(f, 'loading="lazy" decoding="async"')}</button><span class="tg">${esc(tag(f.name))}</span><button type="button" class="bd ${vote.get(f.name) || ''}" data-y="${i}" aria-pressed="${vote.get(f.name) === 'y'}" aria-label="${T('Sì', 'Yes')}: ${esc(leaf(f.name))}">${ICON[vote.get(f.name)] || ICON.y}</button></div>`;
/** I gruppi del negozio («Chiesa», «Festa»): di chi è ogni foto. */
let GJ = null, GM = new Map(); const groupOf = (n) => { if (GJ !== J) { GJ = J; GM = new Map(); let at = 0; (J.groups || []).forEach((g, i) => { J.files.slice(at, at + g.n).forEach((f) => GM.set(f.name, i)); at += g.n; }); } return J.groups[GM.get(n)]; };
const groupName = (g) => g.name || T('Altre foto', 'Other photos');
/** Le caselle, con il titolo dove comincia un gruppo. */
const cells = (list) => { if (!(J.groups || []).length) return list.map(cell).join(''); const n = new Map(); list.forEach((f) => { const g = groupOf(f.name); n.set(g, (n.get(g) || 0) + 1); }); let was = null; return list.map((f, i) => { const g = groupOf(f.name), h = g !== was ? `<h2 class="gh" data-g="${J.groups.indexOf(g)}">${esc(groupName(g))} <span>${n.get(g)}</span></h2>` : ''; was = g; return h + cell(f, i); }).join(''); };
/** Aggiorna una casella senza rifare la griglia. */
function redo(c, f) { const v = vote.get(f.name) || '', b = c.querySelector('.bd'); c.className = 'cell ' + v; b.className = 'bd ' + v; b.innerHTML = ICON[v] || ICON.y; b.setAttribute('aria-pressed', v === 'y'); c.querySelector('.tg').textContent = tag(f.name); const i = c.querySelector('.ph img'); if (i) show(i, f); }

function home() {
  const at = $('.grid') ? $('.grid').scrollTop : where === 'review' ? gridAt : 0; let list = [], heads = '';
  page('home', `<header class="hbar">${mark()}<h1>${esc(J.title)}</h1><span class="mates"></span>${undoButton()}<button class="ico" type="button" id="sz" aria-label="${T('Grandezza delle foto', 'Photo size')}">${ICON.grid}</button></header><nav class="chips"></nav><nav class="chips jump" hidden></nav><div class="grid"><div class="gg"></div></div><footer class="foot"><div class="cnt"></div><button class="btn primary" type="button" id="rv">${T('Rivedi e conferma', 'Review and confirm')}</button></footer>`);
  const g = $('.gg'), size = () => g.style.setProperty('--c', +keep.get('size') || 5); size();
  const chips = () => { const F = FILTERS(); $('.chips').innerHTML = F.map(([k, t, l]) => `<button type="button" data-f="${k}" aria-pressed="${k === filter}">${t}<b>${l.length}</b></button>`).join(''); $('.chips').querySelectorAll('button').forEach((b) => (b.onclick = () => { filter = b.dataset.f; fill(); $('.grid').scrollTop = 0; })); return F.find((x) => x[0] === filter)[2]; };
  const mates = () => { const m = $('.mates'); m.textContent = J.with.length ? T(`Siete in ${J.with.length + 1}`, `${J.with.length + 1} of you`) : ''; m.title = J.with.join(', '); };
  // Dagli altri tablet: si aggiornano le caselle, senza far saltare la griglia.
  again = () => { mates(); const l = chips(); if (heads !== JSON.stringify(J.groups) || l.length !== list.length || l.some((f, i) => f.name !== list[i].name)) { const y = $('.grid').scrollTop; fill(); $('.grid').scrollTop = y; return; } list = l; foot(); g.querySelectorAll('.cell').forEach((c, i) => redo(c, list[i])); };
  const fill = () => { list = chips(); mates(); foot(); g.innerHTML = cells(list); heads = JSON.stringify(J.groups); dress(g); {
    // Con più gruppi si salta dall'uno all'altro.
    const j = $('.jump'), hs = [...g.querySelectorAll('.gh')]; j.hidden = hs.length < 2; j.innerHTML = hs.map((h) => `<button type="button" data-j="${h.dataset.g}">${esc(groupName(J.groups[h.dataset.g]))}</button>`).join(''); j.querySelectorAll('button').forEach((b) => (b.onclick = () => { const h = g.querySelector(`[data-g="${b.dataset.j}"]`), n = h.nextElementSibling; $('.grid').scrollTop += n.getBoundingClientRect().top - $('.grid').getBoundingClientRect().top - h.offsetHeight - 6; }));
  } const e = $('.nil'); if (e) e.remove(); if (!list.length) g.insertAdjacentHTML('afterend', `<p class="nil">${filter === 'new' ? T('Le hai viste tutte 🎉', 'You have seen them all 🎉') : T('Qui non c’è ancora niente', 'Nothing here yet')}</p>`); g.querySelectorAll('img').forEach((i) => (i.onerror = () => i.remove())); soft(g); g.querySelectorAll('.cell').forEach((c, i) => i < 30 && c.style.setProperty('--k', i)); };
  let last = null, lastAt = 0; g.onclick = (e) => { const y = e.target.closest('[data-y]'), o = e.target.closest('[data-open]'); if (y) {
    // Un doppio tocco sul cuore è un tocco solo.
    const f = list[y.dataset.y], two = last === f.name && e.timeStamp - lastAt < 400; last = f.name; lastAt = e.timeStamp; if (two || !choose(f.name, 'y')) return; redo(y.parentNode, f); pop(y); chips(); foot();
  } else if (o) open(list, +o.dataset.open, o); };
  $('#un').onclick = () => { const n = back(); if (!n) return; again(); const i = list.findIndex((f) => f.name === n), c = g.querySelectorAll('.cell')[i]; if (c) { c.scrollIntoView({ block: 'nearest' }); pop(c); } else toast(T('Annullato', 'Undone')); };
  $('#sz').onclick = () => { keep.set('size', SIZES[(SIZES.indexOf(+keep.get('size') || 5) + 1) % SIZES.length]); size(); };
  $('#rv').onclick = () => { gridAt = $('.grid').scrollTop; review(); }; hold($('.hbar .logo')); fill(); $('.grid').scrollTop = at;
}

/** «23 di 40», quante in più, quanto costa. */
function foot() {
  const c = $('.foot .cnt'); if (!c) return; const s = sums(), seen = J.files.filter((f) => vote.has(f.name)).length;
  const was = +c.dataset.n; c.dataset.n = s.n; const top = limit() && !J.quota;
  c.innerHTML = `<b>${top ? T(`${s.n} di ${limit()} scelte`, `${s.n} of ${limit()} chosen`) : J.quota && !s.over ? T(`${s.n} di ${J.quota} scelte`, `${s.n} of ${J.quota} chosen`) : s.n === 1 ? T('1 scelta', '1 chosen') : T(`${s.n} scelte`, `${s.n} chosen`)}</b>${s.over ? `, ${T(`${s.over} in più`, `${s.over} extra`)}` : ''}${s.sum && J.show === 'always' ? ` · <b>${money(s.sum)}</b>` : ''}${J.quota ? `<div class="meter ${s.over ? 'over' : ''}"><i></i></div>` : `<span>${seen === 1 ? T(`1 vista su ${J.files.length}`, `1 of ${J.files.length} seen`) : T(`${seen} viste su ${J.files.length}`, `${seen} of ${J.files.length} seen`)}</span>`}`;
  if (was >= 0 && was !== s.n) move(c.querySelector('b'), [{ transform: `translateY(${was < s.n ? 5 : -5}px)`, opacity: 0.3 }, {}], 200); const i = c.querySelector('i'); if (i) i.style.width = `${Math.min(100, s.n / J.quota * 100)}%`; const b = $('#rv'); if (b) b.disabled = !s.n;
}

/** Tenendo premuto il logo il negozio chiude il lavoro senza andare al PC. */
function hold(el) { let t; const off = () => clearTimeout(t); el.onpointerdown = () => { off(); t = setTimeout(leave, 1800); }; el.onpointerup = el.onpointerleave = el.onpointercancel = off; }
function leave() {
  const w = sheet(`<h2>${T('Chiudere questo lavoro?', 'Close this job?')}</h2><p class="muted">${T('La scelta fatta finora resta salvata: dal PC si può riprendere.', 'The choice made so far stays saved: it can be resumed from the PC.')}</p><div class="acts"><button class="btn" type="button" data-x>${T('Continua', 'Continue')}</button><button class="btn primary" type="button" data-ok>${T('Chiudi', 'Close')}</button></div>`);
  w.querySelector('[data-ok]').onclick = async () => { await flush(); free(); };
}
async function free() { const turn = J && J.turn; if (!turn) return; try { await api('/free', { method: 'POST', json: { turn } }); } catch (_) { /* si libera al prossimo giro */ return; } if (J && J.turn === turn) news({ key: '', name, sign, job: null }); }

function sheet(html) { hush(); const w = document.createElement('div'); w.className = 'shade'; w.innerHTML = `<div class="sheet" role="dialog" aria-modal="true">${html}</div>`; document.body.append(w); w.onclick = (e) => { if (e.target === w || e.target.closest('[data-x]')) shut(w); }; return w; }
/** Chiude un riquadro: scende e sparisce. */
function shut(w) { const a = move(w.firstElementChild, [{}, { transform: 'translateY(30px)', opacity: 0 }], 140); w.classList.add('bye'); if (a) a.onfinish = a.oncancel = () => w.remove(); else w.remove(); setTimeout(() => w.remove(), 400); }

/** Le copie di una foto, formato per formato. */
function options(f, then) {
  if (full(f.name)) return null; const m = new Map(vote.get(f.name) === 'y' || needs() ? lines(f.name) : copies.get(f.name) || []);
  const w = sheet(`<div class="hd">${pic(f)}<h2>${T('Quante copie?', 'How many copies?')}</h2></div>${J.formats.map((x, i) => `<div class="fr"><span>${esc(x.name)}${x.price && J.show === 'always' ? `<small>${money(x.price)}</small>` : ''}</span><div class="stp"><button type="button" data-k="${i}" data-n="-1" aria-label="${T('Una in meno', 'One less')}: ${esc(x.name)}">−</button><b aria-live="polite"></b><button type="button" data-k="${i}" data-n="1" aria-label="${T('Una in più', 'One more')}: ${esc(x.name)}">+</button></div></div>`).join('')}<div class="deal" aria-live="polite"></div><div class="acts"><button class="btn primary" type="button" data-ok>${T('Fatto', 'Done')}</button></div>`); dress(w);
  const draw = () => w.querySelectorAll('.stp').forEach((s, i) => { const n = m.get(J.formats[i].name) || 0; s.querySelector('b').textContent = n; s.classList.toggle('has', n > 0); s.querySelector('[data-n="-1"]').disabled = !n; s.querySelector('[data-n="1"]').disabled = n >= top(J.formats[i]); }), deal = () => {
    // Quello che adesso costerebbe meno, perché si aggiunge a ciò che ha già scelto.
    const now = cost(m), less = J.formats.map((f, i) => ({ f, i, more: (m.get(f.name) || 0) < top(f) ? cost(new Map(m).set(f.name, (m.get(f.name) || 0) + 1)) - now : f.price })).filter((x) => m.size && x.f.price && x.more < x.f.price).slice(0, 3);
    w.querySelector('.deal').innerHTML = J.show !== 'always' ? less.map((x) => `<button type="button" data-add="${x.i}">${T(`Aggiungi ${esc(x.f.name)}: <b>insieme conviene</b>`, `Add ${esc(x.f.name)}: <b>cheaper together</b>`)}</button>`).join('') : `${less.map((x) => `<button type="button" data-add="${x.i}">${T(`Aggiungi ${esc(x.f.name)}: <b>${money(x.more)}</b> invece di ${money(x.f.price)}`, `Add ${esc(x.f.name)}: <b>${money(x.more)}</b> instead of ${money(x.f.price)}`)}</button>`).join('')}${together(m).map((p) => `<p>${T(`Insieme: ${esc(p.a)} + ${esc(p.b)}`, `Together: ${esc(p.a)} + ${esc(p.b)}`)} <b>−${money(p.n * p.off)}</b></p>`).join('')}${now ? `<p class="all">${T('Questa foto', 'This photo')} <b>${money(now)}</b></p>` : ''}`;
    w.querySelectorAll('[data-add]').forEach((b) => (b.onclick = () => plus(+b.dataset.add, 1)));
  };
  const top = (f) => (f.digital ? 1 : 99), plus = (i, d) => { const x = J.formats[i]; if (!x) return; m.set(x.name, Math.max(0, Math.min(top(x), (m.get(x.name) || 0) + d))); if (!m.get(x.name)) m.delete(x.name); draw(); deal(); }; draw(); deal();
  w.querySelectorAll('[data-k]').forEach((b) => (b.onclick = () => plus(+b.dataset.k, +b.dataset.n)));
  w.querySelector('[data-ok]').onclick = () => { remember(f.name); if (m.size) { copies.set(f.name, m); vote.set(f.name, 'y'); } else { copies.delete(f.name); if (needs()) vote.set(f.name, 'n'); } passed.delete(f.name); by.set(f.name, name); changed(f.name); shut(w); then(); };
  return w;
}
/** Una nota del cliente su quella foto. */
function remark(f, then) {
  const w = sheet(`<div class="hd">${pic(f)}<h2>${T('Una nota per noi su questa foto', 'A note for us about this photo')}</h2></div><label class="f">${T('Cosa vorresti?', 'What would you like?')}<textarea rows="4" maxlength="300" placeholder="${T('Es. togliete il riflesso sugli occhiali, più chiara', 'E.g. remove the reflection on the glasses, brighter')}">${esc(notes.get(f.name) || '')}</textarea></label><div class="acts"><button class="btn" type="button" data-x>${T('Annulla', 'Cancel')}</button><button class="btn primary" type="button" data-ok>${T('Fatto', 'Done')}</button></div>`); dress(w); const a = w.querySelector('textarea'); a.focus();
  w.querySelector('[data-ok]').onclick = () => { const t = a.value.trim(); if (t === (notes.get(f.name) || '')) return shut(w); remember(f.name); if (t) notes.set(f.name, t); else notes.delete(f.name); by.set(f.name, name); changed(f.name); shut(w); then(); };
}

// ---------------------------------------------------------------- ritaglio

/** Il cliente sceglie l'inquadratura: in orizzontale o in verticale, sempre
 *  con le proporzioni della foto. */
function cropper(f, then) {
  hush(); const w = document.createElement('div'); w.className = 'crp shade0'; w.setAttribute('role', 'dialog'); w.setAttribute('aria-modal', 'true'); w.setAttribute('aria-label', T('Ritaglia', 'Crop'));
  w.innerHTML = `<div class="top2"><button class="pill2" type="button" data-x>${T('Annulla', 'Cancel')}</button><div class="t"><b>${T('Ritaglia', 'Crop')}</b><small>${T('Sposta il riquadro, tira gli angoli', 'Move the frame, pull the corners')}</small></div><button class="pill2 go" type="button" data-ok disabled>${T('Fatto', 'Done')}</button></div><div class="cs"><div class="cb"><img alt=""${bwOf(f.name) ? ' class="bw"' : ''}><div class="cf" tabindex="0">${['nw', 'ne', 'sw', 'se'].map((c) => `<i class="${c}" data-c="${c}"></i>`).join('')}</div></div></div>
    <div class="tools"><button type="button" data-o="h"><span class="sh h"></span>${T('Orizzontale', 'Landscape')}</button><button type="button" data-o="v"><span class="sh v"></span>${T('Verticale', 'Portrait')}</button><button type="button" data-all><span class="sh a"></span>${T('Foto intera', 'Whole photo')}</button></div>`;
  document.body.append(w); const im = w.querySelector('img'), cs = w.querySelector('.cs'), cb = w.querySelector('.cb'), cf = w.querySelector('.cf'); let W = 0, H = 0, k = 1, c = null, tall = false;
  const ratio = () => (tall ? Math.min(W / H, H / W) : Math.max(W / H, H / W)), most = () => Math.min(W, H * ratio());
  /** `c` in pixel della foto: centro e larghezza, il resto viene da sé. */
  const fix = () => { c.w = Math.max(most() * 0.2, Math.min(most(), c.w)); const h = c.w / ratio(); c.x = Math.max(c.w / 2, Math.min(W - c.w / 2, c.x)); c.y = Math.max(h / 2, Math.min(H - h / 2, c.y)); };
  const paint = () => { fix(); const h = c.w / ratio(); Object.assign(cf.style, { left: `${(c.x - c.w / 2) * k}px`, top: `${(c.y - h / 2) * k}px`, width: `${c.w * k}px`, height: `${h * k}px` }); w.querySelectorAll('[data-o]').forEach((b) => b.setAttribute('aria-pressed', (b.dataset.o === 'v') === tall)); };
  const size = () => { if (!W) return; k = Math.min((cs.clientWidth - 40) / W, (cs.clientHeight - 40) / H); cb.style.width = `${W * k}px`; cb.style.height = `${H * k}px`; paint(); };
  const turn = (t) => { tall = t; c = { x: c.x, y: c.y, w: most() }; paint(); }, whole = () => { tall = H > W; c = { x: W / 2, y: H / 2, w: W }; paint(); };
  im.onload = () => { const first = !W, o = cropOf(f.name); W = im.naturalWidth; H = im.naturalHeight; if (first) { if (o) { tall = o[3] * H > o[2] * W; c = { x: (o[0] + o[2] / 2) * W, y: (o[1] + o[3] / 2) * H, w: o[2] * W }; } else { tall = H > W; c = { x: W / 2, y: H / 2, w: W }; } if (Math.abs(W / H - 1) < 0.01) w.querySelectorAll('[data-o]').forEach((b) => (b.hidden = true)); } w.querySelector('[data-ok]').disabled = false; size(); };
  // La piccola ha le stesse proporzioni: si parte subito, la grande arriva dopo.
  im.src = src(f); const b = new Image(); b.onload = () => { if (!w.isConnected) return; const n = W ? b.naturalWidth / W : 1; if (c) { c.x *= n; c.y *= n; c.w *= n; } im.src = b.src; }; b.src = src(f, true);
  const P = new Map(); let grab = '', d0 = 0, w0 = 0;
  const gap = () => { const [a, b2] = [...P.values()]; return Math.hypot(a.x - b2.x, a.y - b2.y) || 1; };
  cs.onpointerdown = (e) => { if (!c) return; try { cs.setPointerCapture(e.pointerId); } catch (_) { /* puntatore già finito */ } P.set(e.pointerId, { x: e.clientX, y: e.clientY }); if (P.size === 1) { const i = e.target.closest('[data-c]'); grab = i ? i.dataset.c : 'move'; } else if (P.size === 2) { grab = 'two'; d0 = gap(); w0 = c.w; } };
  cs.onpointermove = (e) => {
    const p = P.get(e.pointerId); if (!p || !c) return; const dx = (e.clientX - p.x) / k, dy = (e.clientY - p.y) / k; p.x = e.clientX; p.y = e.clientY;
    if (grab === 'two' && P.size === 2) c.w = w0 * gap() / d0; else if (grab === 'move') { c.x += dx; c.y += dy; } else if (P.size === 1 && grab.length === 2) {
      // L'angolo segue il dito, quello opposto resta fermo.
      const sx = grab[1] === 'e' ? 1 : -1, sy = grab[0] === 's' ? 1 : -1, r = cb.getBoundingClientRect(), h = c.w / ratio(), ax = c.x - sx * c.w / 2, ay = c.y - sy * h / 2, px = (e.clientX - r.left) / k, py = (e.clientY - r.top) / k;
      const room = Math.min(sx > 0 ? W - ax : ax, (sy > 0 ? H - ay : ay) * ratio()); c.w = Math.max(most() * 0.2, Math.min(room, Math.max(sx * (px - ax), sy * (py - ay) * ratio()))); c.x = ax + sx * c.w / 2; c.y = ay + sy * c.w / ratio() / 2;
    } paint();
  };
  cs.onpointerup = cs.onpointercancel = (e) => { P.delete(e.pointerId); if (P.size === 1) grab = 'move'; };
  cs.onwheel = (e) => { e.preventDefault(); if (c) { c.w *= e.deltaY < 0 ? 1.06 : 1 / 1.06; paint(); } };
  const keys = (e) => { const s = most() / 60, a = { ArrowLeft: () => (c.x -= s), ArrowRight: () => (c.x += s), ArrowUp: () => (c.y -= s), ArrowDown: () => (c.y += s), '+': () => (c.w *= 1.05), '-': () => (c.w /= 1.05), Escape: close }[e.key]; if (!a || !c) return; e.preventDefault(); e.stopPropagation(); a(); if (w.isConnected) paint(); };
  const close = () => { w.remove(); removeEventListener('keydown', keys, true); removeEventListener('resize', size); }; addEventListener('keydown', keys, true); addEventListener('resize', size); w.gone = close;
  w.querySelectorAll('[data-o]').forEach((x) => (x.onclick = () => { if (c) turn(x.dataset.o === 'v'); })); w.querySelector('[data-all]').onclick = () => { if (c) whole(); }; w.querySelector('[data-x]').onclick = close;
  w.querySelector('[data-ok]').onclick = () => { fix(); const h = c.w / ratio(), R = (v) => Math.round(v * 1e5) / 1e5, box = [R((c.x - c.w / 2) / W), R((c.y - h / 2) / H), R(c.w / W), R(h / H)]; setLook(f.name, box[2] > 0.997 && box[3] > 0.997 ? { crop: null } : { crop: box, tall }); close(); then(); };
}

// ------------------------------------------------------------- foto grande

/** Due dita, doppio tocco e trascinamento sulle immagini di `imgs()`. */
function gestures(box, imgs, on) {
  const z = { s: 1, x: 0, y: 0 }, P = new Map(); let start = null, tap = 0, tx = 0, ty = 0, moved = false;
  const pane = () => { const i = imgs()[0]; return i ? i.parentNode.getBoundingClientRect() : box.getBoundingClientRect(); };
  const paint = () => { const r = pane(); z.s = Math.max(1, Math.min(6, z.s)); z.x = Math.min(0, Math.max(r.width * (1 - z.s), z.x)); z.y = Math.min(0, Math.max(r.height * (1 - z.s), z.y)); imgs().forEach((i) => (i.style.transform = z.s === 1 ? '' : `translate(${z.x}px, ${z.y}px) scale(${z.s})`)); };
  /** Il punto dentro il riquadro toccato: nel confronto sono due. */
  const local = (x, y) => { const e = imgs().map((i) => i.parentNode.getBoundingClientRect()).find((r) => x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) || pane(); return [x - e.left, y - e.top]; };
  const zoom = (x, y, s) => { const k = Math.max(1, Math.min(6, s)) / z.s; z.x = x - (x - z.x) * k; z.y = y - (y - z.y) * k; z.s *= k; paint(); };
  const mid = () => { const [a, b] = [...P.values()]; return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.hypot(a.x - b.x, a.y - b.y) || 1 }; };
  box.onpointerdown = (e) => { if (e.target.closest('button')) return; try { box.setPointerCapture(e.pointerId); } catch (_) { /* puntatore già finito */ } P.set(e.pointerId, { x: e.clientX, y: e.clientY }); moved = P.size > 1; start = P.size === 2 ? { two: mid() } : { x: e.clientX, y: e.clientY, t: e.timeStamp }; if (P.size === 2) on.drag(0, true); };
  box.onpointermove = (e) => {
    const p = P.get(e.pointerId); if (!p) return; const dx = e.clientX - p.x, dy = e.clientY - p.y; p.x = e.clientX; p.y = e.clientY;
    if (P.size === 2) { const m = mid(), o = start.two || m, [x, y] = local(m.x, m.y); z.x += m.x - o.x; z.y += m.y - o.y; zoom(x, y, z.s * m.d / o.d); start = { two: m }; moved = true; return; }
    if (P.size !== 1 || start.x === undefined) return; if (Math.hypot(p.x - start.x, p.y - start.y) > 8) moved = true;
    if (z.s > 1) { z.x += dx; z.y += dy; paint(); } else if (moved) on.drag(p.x - start.x);
  };
  const up = (e) => {
    if (!P.delete(e.pointerId)) return; const s = start;
    if (P.size) { const p = [...P.values()][0]; start = z.s > 1 ? { x: p.x, y: p.y, t: e.timeStamp } : {}; return; }
    if (s.x === undefined) return; const dx = e.clientX - s.x;
    if (moved) { if (z.s === 1) on.drop(e.type === 'pointercancel' ? 0 : dx, e.timeStamp - s.t); return; }
    if (e.timeStamp - tap < 320 && Math.hypot(e.clientX - tx, e.clientY - ty) < 40) { tap = 0; const [x, y] = local(e.clientX, e.clientY); if (z.s > 1) { z.s = 1; paint(); } else zoom(x, y, 2.6); } else { tap = e.timeStamp; tx = e.clientX; ty = e.clientY; if (on.tap) on.tap(e); }
  };
  box.onpointerup = box.onpointercancel = up;
  box.onwheel = (e) => { e.preventDefault(); const [x, y] = local(e.clientX, e.clientY); zoom(x, y, z.s * (e.deltaY < 0 ? 1.2 : 1 / 1.2)); };
  return { reset() { z.s = 1; z.x = z.y = 0; paint(); }, paint, get zoomed() { return z.s > 1; } };
}

/** La foto a tutto schermo, dentro l'elenco `list` com'è adesso. */
function open(list, i, from) {
  list = [...list]; const v = document.createElement('div'), saw = new Map(); v.className = 'view'; v.setAttribute('role', 'dialog'); v.setAttribute('aria-modal', 'true');
  v.innerHTML = `<div class="top2"><button class="ico" type="button" id="vx" aria-label="${T('Torna alle foto', 'Back to the photos')}">${ICON.back}</button><div class="t"><b></b><small></small></div>${undoButton()}</div><div class="prog"><i></i></div><div class="pics"></div>
    <div class="tools">${[['vb', 'bw', T('Bianco e nero', 'Black and white')], ['vr', 'crop', T('Ritaglia', 'Crop')], ['vc', 'compare', T('Confronta', 'Compare')], ['vn', 'note', T('Nota', 'Note')]].filter((x) => may(x[1])).map(([k, t, l]) => `<button type="button" id="${k}" aria-pressed="false">${ICON[t === 'compare' ? 'cmp' : t]}<span>${l}</span></button>`).join('')}${J.formats.length && may('copies') ? `<button type="button" id="vo">${ICON.copies}<span></span></button>` : ''}</div>
    <div class="vote"><button type="button" class="go" id="vp" aria-label="${T('Foto prima', 'Previous photo')}">${ICON.back}</button>${[['m', T('Forse', 'Maybe')], ['y', T('Sì', 'Yes')]].filter(([k]) => k !== 'm' || may('maybe')).map(([k, t]) => `<button type="button" class="${k}" data-v="${k}">${ICON[k]}${t}</button>`).join('')}<button type="button" class="go" id="vx2" aria-label="${T('Avanti', 'Next')}">${ICON.next}</button></div><div class="strip">${list.map((f, k) => `<button type="button" data-s="${k}" aria-label="${esc(f.name)}">${pic(f, 'loading="lazy" decoding="async"')}</button>`).join('')}</div>`;
  document.body.append(v); dress(v); const box = $('.pics', v), W = () => box.clientWidth; let cmp = null, G = null, busy = false, shown = null, held = false; soft(v);
  /** Prima la piccola, che c'è già; poi la grande, quando arriva. */
  const load = (im, f) => { const k = im.dataset.k = lookKey(f); if (saw.has(f.name)) { show(im, f, true); return; } show(im, f); bigNow(f, () => { saw.set(f.name, 1); if (im.dataset.k === k) show(im, f, true); }); };
  const single = () => {
    box.innerHTML = '<div class="track"></div>'; const tr = $('.track', box);
    const put = () => { tr.className = 'track'; tr.style.transform = ''; tr.innerHTML = ''; for (const d of [-1, 0, 1]) { const f = list[i + d]; if (!f) continue; const s = document.createElement('div'); s.className = 'slide'; s.style.transform = `translateX(${d * 100}%)`; const im = new Image(); im.alt = ''; let bad = 0; im.addEventListener('load', () => { s.classList.add('ok'); s.querySelectorAll('.bad').forEach((x) => x.remove()); });
      // La rete può cadere un momento: si riprova da soli, il nome compare solo se insiste.
      im.onerror = () => { s.classList.remove('ok'); if (++bad === 3) s.insertAdjacentHTML('beforeend', `<span class="bad">${esc(leaf(f.name))}</span>`); setTimeout(() => { if (s.isConnected) { delete im.dataset.t; show(im, f); } }, Math.min(bad, 5) * 1500); }; s.append(im); tr.append(s); if (d) show(im, f, saw.has(f.name)); else load(im, f); if (!d) s.id = 'cur'; } G.reset(); [2, -1, 1].forEach((d) => { const f = list[i + d]; if (f && !saw.has(f.name)) { const b = new Image(); b.onload = () => saw.set(f.name, 1); b.src = src(f, true); } }); };
    G = gestures(box, () => [...box.querySelectorAll('#cur img')], {
      drag: (dx, off) => { if (busy) return; if (dx) learnt(); const edge = (dx > 0 && !i) || (dx < 0 && i === list.length - 1); tr.className = 'track'; tr.style.transform = off ? '' : `translateX(${edge ? dx / 3 : dx}px)`; },
      drop: (dx, ms) => slide(Math.abs(dx) > W() * 0.22 || (Math.abs(dx) > 40 && ms < 260) ? (dx < 0 ? 1 : -1) : 0),
    });
    const slide = (d) => { if (busy) return; if (!list[i + d]) d = 0; busy = true; G.reset(); tr.className = 'track ease'; void tr.offsetWidth; tr.style.transform = `translateX(${-d * 100}%)`; const fin = () => { if (!busy) return; busy = false; if (!v.isConnected || cmp) return; if (d) pass(list[i].name); i += d; if (d) put(); else { tr.className = 'track'; tr.style.transform = ''; } state(); }; tr.addEventListener('transitionend', fin, { once: true }); setTimeout(fin, 300); };
    v.at = (k) => { i = k; put(); state(); };
    v.go = slide; v.pair = put; put();
  };
  const both = () => {
    box.innerHTML = '<div class="cmp">' + [0, 1].map((k) => `<div class="pane" data-p="${k}"><span class="nn"></span><img alt=""><button type="button" class="bd" data-b="${k}"></button></div>`).join('') + '</div>'; const P = [...box.querySelectorAll('.pane')];
    v.go = (d) => { const n = cmp.at[cmp.on] + d; if (list[n]) { cmp.at[cmp.on] = n; pair(); state(); } };
    const pair = () => P.forEach((p, k) => { const f = list[cmp.at[k]], im = p.querySelector('img'); if (im.dataset.k !== lookKey(f)) load(im, f); else show(im, f, saw.has(f.name)); });
    G = gestures(box, () => P.map((p) => p.querySelector('img')), { drag: () => {}, drop: (dx) => { if (Math.abs(dx) > 60) v.go(dx < 0 ? 1 : -1); }, tap: (e) => { const p = document.elementsFromPoint(e.clientX, e.clientY).find((x) => x.classList.contains('pane')); if (p) { cmp.on = +p.dataset.p; i = cmp.at[cmp.on]; state(); } } });
    box.querySelectorAll('[data-b]').forEach((b) => (b.onclick = () => { cmp.on = +b.dataset.b; i = cmp.at[cmp.on]; choose(list[i].name, 'y'); state(); })); v.pair = pair; pair();
  };
  // Com'è disegnata adesso: una novità da un altro tablet non deve togliere l'ingrandimento.
  let drawn = ''; const face = () => (cmp ? cmp.at : [i]).map((k) => lookKey(list[k]) + bwOf(list[k].name)).join();
  const state = () => { drawn = face();
    if (cmp) i = cmp.at[cmp.on]; const f = list[i], n = f.name; ahead.from = Math.max(0, J.files.findIndex((x) => x.name === n));
    $('.t b', v).textContent = `${i + 1} / ${list.length}`; $('.t small', v).textContent = ((J.groups || []).length ? groupName(groupOf(n)) + ' · ' : '') + (may('names') ? leaf(n) : '') + (by.get(n) && by.get(n) !== name && vote.has(n) ? ` · ${by.get(n)}` : ''); if ($('#vo', v)) { const t = tag(n).replace(' ✎', ''); $('#vo span', v).textContent = t || T('Copie', 'Copies'); $('#vo', v).setAttribute('aria-pressed', !!t); } for (const [k, on] of [['#vb', bwOf(n)], ['#vr', !!cropOf(n)], ['#vn', notes.has(n)], ['#vc', !!cmp]]) { const b = $(k, v); if (b) b.setAttribute('aria-pressed', on); }
    $('.prog i', v).style.width = `${J.files.filter((x) => vote.has(x.name)).length / J.files.length * 100}%`;
    $('#vp', v).disabled = !(cmp ? cmp.at[cmp.on] : i); v.querySelectorAll('[data-v]').forEach((b) => { const on = vote.get(n) === b.dataset.v; b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); });
    v.querySelectorAll('.strip button').forEach((b, k) => { b.className = `${vote.get(list[k].name) || ''}${k === i || (cmp && cmp.at.includes(k)) ? ' cur' : ''}`; });
    if (cmp) box.querySelectorAll('.pane').forEach((p, k) => { const x = list[cmp.at[k]].name, b = p.querySelector('.bd'); p.classList.toggle('act', k === cmp.on); p.querySelector('.nn').textContent = `${cmp.at[k] + 1}`; b.className = 'bd ' + (vote.get(x) || ''); b.innerHTML = ICON[vote.get(x)] || ICON.y; b.setAttribute('aria-label', `${T('Sì', 'Yes')}: ${leaf(x)}`); });
    const s = $(`[data-s="${i}"]`, v), st = $('.strip', v); if (s && shown !== i) { st.scrollTo({ left: s.offsetLeft - st.clientWidth / 2 + 31, behavior: shown === null || Math.abs(shown - i) > 8 ? 'auto' : 'smooth' }); shown = i; }
  };
  v.querySelectorAll('[data-v]').forEach((b) => (b.onclick = () => {
    // Finché la foto non è cambiata un secondo tocco è uno sbaglio: toglierebbe il giudizio.
    if (busy || held) return; learnt(); const n = list[i].name, k = b.dataset.v; if (!choose(n, k)) return; state(); pop(b.querySelector('svg')); if (vote.get(n) !== k || cmp) return; held = true;
    const f = document.createElement('span'); f.className = `flash bd ${k}`; f.innerHTML = ICON[k]; box.append(f); setTimeout(() => f.remove(), 450);
    // Dopo il giudizio si passa da soli alla prossima.
    setTimeout(() => { held = false; if (!v.isConnected || cmp || list[i].name !== n || vote.get(n) !== k) return; if (list[i + 1]) v.go(1); else last(); }, 260);
  }));
  $('.strip', v).onclick = (e) => { const b = e.target.closest('[data-s]'); if (!b || busy) return; if (cmp) { cmp.at[cmp.on] = +b.dataset.s; v.pair(); } else { pass(list[i].name); i = +b.dataset.s; single(); } state(); };
  const last = () => { close(); toast(T('Erano tutte: ora rivedi le tue scelte', 'That was the last one: now review your choices')); };
  $('#vp', v).onclick = () => { if (!busy && !held) v.go(-1); }; $('#vx2', v).onclick = () => { if (busy || held) return; learnt(); if (cmp || list[i + 1]) v.go(1); else last(); };
  $('#un', v).onclick = () => {
    if (busy) return; const n = back(); if (!n) return; const k = list.findIndex((f) => f.name === n); held = false;
    if (k < 0) { state(); toast(T('Annullato', 'Undone')); return; }
    if (cmp) { if (!cmp.at.includes(k)) cmp.at[cmp.on] = k; v.pair(); state(); } else v.at(k); const t = $(`[data-s="${k}"] img`, v); if (t) show(t, list[k]);
  };
  // La prima volta si dice come si fa; al primo gesto sparisce.
  const learnt = () => { const h = $('.hint', v); if (h) { const a = move(h, [{}, { opacity: 0 }], 200); if (a) a.onfinish = () => h.remove(); else h.remove(); } };
  if (!hinted && list.length > 1) { hinted = true; const h = document.createElement('div'); h.className = 'hint'; h.textContent = T('Scorri per cambiare foto, allarga con due dita per ingrandire', 'Swipe to change photo, pinch to zoom'); $('.pics', v).after(h); setTimeout(learnt, 6000); }
  const on = (k, f) => { const b = $(k, v); if (b) b.onclick = f; };
  on('#vc', () => { if (list.length < 2 || busy) return; if (cmp) { i = cmp.at[cmp.on]; cmp = null; single(); } else { cmp = { at: list[i + 1] ? [i, i + 1] : [i - 1, i], on: list[i + 1] ? 0 : 1 }; both(); } state(); });
  // Dopo un ritocco si rifà solo quella foto: la grande e la sua miniatura.
  const redraw = () => { const f = list[i]; if (cmp) v.pair(); else { const im = $('#cur img', v); if (im) { G.reset(); load(im, f); } } const t = $(`[data-s="${i}"] img`, v); if (t) show(t, f); state(); };
  on('#vo', () => options(list[i], state)); on('#vn', () => remark(list[i], state));
  on('#vb', () => { if (busy) return; const n = list[i].name; setLook(n, { bw: !bwOf(n) }); redraw(); if (bwOf(n)) toast(T('La stampiamo così. Tocca di nuovo per rimetterla a colori.', 'We will print it like this. Tap again to go back to colour.')); });
  on('#vr', () => { if (busy) return; if (cmp) { i = cmp.at[cmp.on]; cmp = null; single(); state(); } cropper(list[i], redraw); });
  const keys = (e) => { if ($('.shade:not(.bye), .crp')) return; const k = { ArrowLeft: () => v.go(-1), ArrowRight: () => v.go(1), Escape: close }[e.key]; if (k) k(); }, turn = () => G.reset(); addEventListener('keydown', keys); addEventListener('resize', turn);
  const origin = where, close = () => { if (!v.isConnected) return; if (!cmp) pass(list[i].name); const im = cmp ? null : $('#cur img', v), box0 = im && im.naturalWidth && !G.zoomed ? fitted(im) : null, url = im && im.src, grey = im && im.classList.contains('bw'); v.remove(); view = null; removeEventListener('keydown', keys); removeEventListener('resize', turn); if (J) { if (origin === 'review') review(); else home(); const c = $(`.cell img[data-n="${CSS.escape(list[i].name)}"]`); if (c) { c.scrollIntoView({ block: 'nearest' }); if (box0) fly(url, box0, c.getBoundingClientRect(), grey); } } };
  $('#vx', v).onclick = close; view = { back: close, close: () => { const k = J; J = null; close(); J = k; }, fresh: () => { if (busy) { setTimeout(() => { if (view && v.isConnected) view.fresh(); }, 350); return; } if (face() === drawn) state(); else redraw(); v.querySelectorAll('.strip img').forEach((im) => { const f = list.find((x) => x.name === im.dataset.n); if (f) show(im, f); }); } }; single(); state(); $('#vx', v).focus({ preventScroll: true });
  // La foto si apre da dove il dito l'ha toccata.
  if (from) { const c = from.getBoundingClientRect(), b = box.getBoundingClientRect(), t = from.querySelector('img'), [w, h] = t && t.naturalWidth ? [t.naturalWidth, t.naturalHeight] : [3, 2], k = Math.min(b.width / w, b.height / h), z = Math.max(c.width / (w * k), c.height / (h * k)); move(v, [{ backgroundColor: 'transparent' }, {}], 220); move($('#cur', v), [{ transform: `translate(${c.left + c.width / 2 - b.left - b.width / 2}px, ${c.top + c.height / 2 - b.top - b.height / 2}px) scale(${z})`, opacity: 0.4 }, { transform: 'none', opacity: 1 }], 260); for (const q of ['.top2', '.tools', '.vote', '.strip']) move($(q, v), [{ opacity: 0 }, {}], 260); }
}
/** Dove sta davvero l'immagine dentro il suo spazio. */
function fitted(im) { const b = im.getBoundingClientRect(), k = Math.min(b.width / im.naturalWidth, b.height / im.naturalHeight), w = im.naturalWidth * k, h = im.naturalHeight * k; return { left: b.left + (b.width - w) / 2, top: b.top + (b.height - h) / 2, width: w, height: h }; }
/** Chiudendo, la foto torna nella sua casella. */
function fly(url, a, b, grey) {
  if (calm.matches || !app.animate || b.bottom < 0 || b.top > innerHeight) return; const g = new Image(); g.src = url; g.className = 'fly' + (grey ? ' bw' : ''); const at = (r) => ({ left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` }); Object.assign(g.style, at(b)); document.body.append(g);
  const m = move(g, [{ ...at(a), opacity: 1 }, { ...at(b), opacity: 1, offset: 0.85 }, { ...at(b), opacity: 0 }], 260); m.onfinish = m.oncancel = () => g.remove(); setTimeout(() => g.remove(), 600);
}

// ----------------------------------------------------------------- conferma

function review() {
  const s = sums(), y = of('y'), m = of('m').length; if (!y.length) return home();
  const less = J.quota - s.n, over = limit() ? s.n - limit() : 0, ask = S.contact !== 'none', must = S.contact === 'need';
  page('review', `<header class="hbar"><button class="ico" type="button" id="bk" aria-label="${T('Torna alle foto', 'Back to the photos')}">${ICON.back}</button><h1>${T('La tua scelta', 'Your choice')}</h1></header><div class="rev"><div>${over > 0 ? `<div class="tip">${T(`Se ne possono scegliere al massimo ${limit()}: togline ${over}.`, `You can choose ${limit()} at most: remove ${over}.`)}</div>` : ''}${m ? `<div class="tip">${m === 1 ? T('Hai ancora 1 foto in forse.', 'You still have 1 photo marked as maybe.') : T(`Hai ancora ${m} foto in forse.`, `You still have ${m} photos marked as maybe.`)}<br><button class="btn" type="button" id="mb">${m === 1 ? T('Riguardala', 'Look at it again') : T('Riguardale', 'Look at them again')}</button></div>` : ''}${J.quota && less > 0 ? `<div class="tip">${less === 1 ? T('Ne puoi scegliere ancora 1 senza spendere di più.', 'You can choose 1 more at no extra cost.') : T(`Ne puoi scegliere ancora ${less} senza spendere di più.`, `You can choose ${less} more at no extra cost.`)}</div>` : ''}<div class="gg">${y.map(cell).join('')}</div></div>
    <section class="sum"><div class="ln"><span>${T('Foto scelte', 'Photos chosen')}</span><b>${s.n}${J.quota ? ` / ${J.quota}` : ''}</b></div>${s.over ? `<div class="ln"><span>${T(`${s.over} in più`, `${s.over} extra`)}${J.extra ? ` × ${money(J.extra)}` : ''}</span><b>${J.extra ? money(s.over * J.extra) : ''}</b></div>` : ''}${s.by.map((f) => `<div class="ln"><span>${esc(f.name)} × ${f.n}</span><b>${f.price ? money(f.n * f.price) : ''}</b></div>`).join('')}${s.both.map((p) => `<div class="ln both"><span>${T(`Insieme: ${esc(p.name)} × ${p.n}`, `Together: ${esc(p.name)} × ${p.n}`)}</span><b>−${money(p.off)}</b></div>`).join('')}${J.show === 'never' ? `<p class="muted sm">${T('Il totale te lo diciamo noi al banco.', 'We will tell you the total at the counter.')}</p>` : ''}${s.sum ? `<div class="ln tot"><span>${J.quota ? T('Da aggiungere', 'To add') : T('Totale', 'Total')}</span><span>${money(s.sum)}</span></div>` : ''}
    <label class="f">${T('Note per noi (facoltativo)', 'Notes for us (optional)')}<textarea id="nt" rows="3" maxlength="1000" placeholder="${T('Scrivi qui tutto quello che dobbiamo sapere', 'Write here anything we should know')}">${esc(note)}</textarea></label>
    <h2 class="you">${T('I tuoi dati', 'Your details')}</h2><label class="f">${T('Nome e cognome', 'Full name')}<input type="text" id="nm" maxlength="60" autocomplete="off" autocorrect="off" value="${esc(who)}"></label>${ask ? `<div class="two"><label class="f">${T('Telefono', 'Phone')}<input type="tel" inputmode="tel" data-i="phone" maxlength="40" autocomplete="off" value="${esc(info.phone)}"></label><label class="f">${T('E‑mail', 'E‑mail')}<input type="email" data-i="email" maxlength="120" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" value="${esc(info.email)}"></label></div><button class="fixm" type="button" id="fm" hidden></button><label class="f">${T('Indirizzo (facoltativo)', 'Address (optional)')}<input type="text" data-i="address" maxlength="200" autocomplete="off" value="${esc(info.address)}"></label>` : ''}<p class="muted sm">${T('Restano in negozio, insieme a quest’ordine.', 'They stay at the shop, together with this order.')} <button class="lnk" type="button" id="pv">${T('Come usiamo i tuoi dati', 'How we use your details')}</button></p><button class="btn primary" type="button" id="ok">${T('Conferma la scelta', 'Confirm the choice')}</button></section></div>`);
  dress(app); app.querySelectorAll('.gg img').forEach((i) => (i.onerror = () => i.remove()));
  $('#bk').onclick = home; if ($('#mb')) $('#mb').onclick = () => { filter = 'm'; home(); open(of('m'), 0); };
  $('.rev .gg').onclick = (e) => { const b = e.target.closest('[data-y]'), o = e.target.closest('[data-open]'); if (b) { choose(y[b.dataset.y].name, 'y'); const t = $('.rev').scrollTop; review(); if ($('.rev')) $('.rev').scrollTop = t; } else if (o) open(y, +o.dataset.open); };
  $('#pv').onclick = () => sheet(`<h2>${T('Come usiamo i tuoi dati', 'How we use your details')}</h2><p class="priv">${esc(privacy())}</p><div class="acts"><button class="btn primary" type="button" data-x>${T('Chiudi', 'Close')}</button></div>`); $('#nm').oninput = (e) => { who = e.target.value.trim(); changed('', 'name'); }; $('#nt').oninput = (e) => { note = e.target.value.trim(); changed('', 'note'); }; app.querySelectorAll('[data-i]').forEach((x) => (x.oninput = () => { info[x.dataset.i] = x.value.trim(); changed('', x.dataset.i); if (x.dataset.i === 'email') guess(); }));
  const guess = () => { const b = $('#fm'), g = b && typo(info.email); if (!b) return; b.hidden = !g; b.innerHTML = g ? T(`Volevi scrivere <b>${esc(g)}</b>? Tocca per correggere`, `Did you mean <b>${esc(g)}</b>? Tap to correct it`) : ''; b.onclick = () => { info.email = g; $('[data-i=email]').value = g; changed('', 'email'); guess(); }; }; guess();
  $('#ok').onclick = () => {
    if (!who) { $('#nm').focus(); return toast(T('Scrivi il tuo nome: serve al banco per trovarti', 'Write your name so the shop can find you')); }
    if (over > 0) { $('.rev').scrollTop = 0; return toast(T(`Togline ${over}: se ne possono scegliere al massimo ${limit()}.`, `Remove ${over}: you can choose ${limit()} at most.`)); }
    if (info.email && !/^\S+@\S+\.\S+$/.test(info.email)) { $('[data-i=email]').focus(); return toast(T('Controlla l’e‑mail: manca qualcosa', 'Check the e‑mail: something is missing')); }
    if (info.phone && info.phone.replace(/\D/g, '').length < 6 && !asked.short) { asked.short = true; $('[data-i=phone]').focus(); return toast(T('Il numero di telefono sembra incompleto: controllalo.', 'The phone number looks incomplete: please check it.')); }
    if (must && !info.phone && !info.email) { $('[data-i=phone]').focus(); return toast(T('Serve un telefono o un’e‑mail, così possiamo avvisarti.', 'We need a phone number or an e‑mail so we can let you know.')); }
    if (ask && !info.phone && !info.email && !asked.contact) { asked.contact = true; $('[data-i=phone]').focus(); return toast(T('Lascia un telefono o un’e‑mail, così possiamo avvisarti. Se preferisci di no, conferma di nuovo.', 'Leave a phone number or an e‑mail so we can let you know. If you would rather not, confirm again.')); }
    // Le cose lasciate a metà si dicono una volta, prima di chiudere.
    const left = [m === 1 ? T('Hai ancora 1 foto in forse.', 'You still have 1 photo marked as maybe.') : m ? T(`Hai ancora ${m} foto in forse.`, `You still have ${m} photos marked as maybe.`) : '', J.quota && less > 0 ? (less === 1 ? T('Ne puoi scegliere ancora 1 senza spendere di più.', 'You can choose 1 more at no extra cost.') : T(`Ne puoi scegliere ancora ${less} senza spendere di più.`, `You can choose ${less} more at no extra cost.`)) : ''].filter(Boolean);
    if (!J.with.length && !left.length) return confirm();
    const w = sheet(`<h2>${J.with.length ? T('Confermate per tutti?', 'Confirm for everyone?') : T('Confermi così?', 'Confirm as it is?')}</h2>${J.with.length ? `<p class="muted">${T(`Anche ${esc(J.with.join(', '))} sta scegliendo su questo ordine: dopo la conferma si chiude per tutti.`, `${esc(J.with.join(', '))} is choosing on this order too: after you confirm, it closes for everyone.`)}</p>` : ''}${left.map((t) => `<p class="muted">${t}</p>`).join('')}<div class="acts"><button class="btn" type="button" data-x>${left.length ? T('Ci ripenso', 'Let me check') : T('Aspetta', 'Wait')}</button><button class="btn primary" type="button" data-ok>${T('Conferma', 'Confirm')}</button></div>`); w.querySelector('[data-ok]').onclick = () => { w.querySelector('[data-ok]').disabled = true; shut(w); confirm(); };
  };
  const confirm = async () => {
    const b = $('#ok'); if (b.disabled) return; b.disabled = true; clearTimeout(save.timer); while (save.busy) await new Promise((r) => setTimeout(r, 50)); clearTimeout(save.timer); save.busy = true;
    // Le foto scelte si rimandano tutte: la prima misura vale anche se nessuno ha toccato le copie.
    of('y').forEach((f) => { if (needs() && !copies.has(f.name)) save.files.add(f.name); }); ['name', 'note', 'phone', 'email', 'address'].forEach((f) => save.fields.add(f));
    try { const r = await api('/done', { method: 'POST', json: pack() }); clean(); save.reopen = false; J.mine.done = true; end(r.number); } catch (e) {
      if (b.isConnected) b.disabled = false; toast(e.status ? e.message : T('Senza rete: riprova tra un momento', 'No network: try again in a moment')); if (e.status === 409) { save.sent = null; key = ''; setTimeout(poll); } else { unsent(); save.timer = setTimeout(flush, 2500); }
    } finally { save.busy = false; }
  };
}

/** L'indirizzo giusto, se sembra scritto male («gmial.com»). */
function typo(e) {
  const m = /^(\S+)@(\S+)$/.exec(e); if (!m) return ''; const d = m[2].toLowerCase(), OK = ['gmail.com', 'hotmail.com', 'hotmail.it', 'libero.it', 'yahoo.com', 'yahoo.it', 'outlook.com', 'outlook.it', 'icloud.com', 'virgilio.it', 'tiscali.it', 'alice.it', 'live.com', 'live.it', 'tim.it', 'me.com', 'msn.com', 'gmx.de', 'gmx.net', 'web.de', 'orange.fr', 'free.fr', 'wp.pl', 'o2.pl', 'sapo.pt', 'ziggo.nl', 'kpnmail.nl', 'mail.com', 'email.it', 'email.com', 'ymail.com', 'fastmail.com'];
  if (OK.includes(d) || d.length < 7) return ''; const near = d === 'gmail.it' ? 'gmail.com' : OK.slice(0, 13).find((o) => slip(d, o)); return near ? `${m[1]}@${near}` : '';
}
/** Una lettera in più, in meno, diversa, o due scambiate. */
function slip(a, b) {
  if (Math.abs(a.length - b.length) > 1) return false; let i = 0; while (a[i] === b[i] && i < a.length) i++; const x = a.slice(i), y = b.slice(i);
  return x.slice(1) === y.slice(1) || x.slice(1) === y || x === y.slice(1) || (x[0] === y[1] && x[1] === y[0] && x.slice(2) === y.slice(2));
}

const privacy = () => J.privacy || [T(`I tuoi dati e le tue scelte, anche le foto che togli, servono solo per quest’ordine. Restano sul computer di ${sign || J.title} e si cancellano insieme all’ordine.`, `Your details and your choices, including the photos you remove, are used only for this order. They stay on the computer of ${sign || J.title} and are deleted together with the order.`), J.until ? T(`Al più tardi il ${new Date(J.until * 1000).toLocaleDateString(LINGUA)}.`, `On ${new Date(J.until * 1000).toLocaleDateString(LINGUA)} at the latest.`) : '', T('Puoi chiedere al negozio di vederli, correggerli o cancellarli prima.', 'You can ask the shop to show, correct or delete them earlier.')].filter(Boolean).join('\n');
function end(number) {
  closeAll(); $('#toast').classList.remove('on'); undone = []; const turn = J.turn, s = sums();
  page('end', `<div class="stage"><div class="end"><div class="ok"><svg viewBox="0 0 52 52" aria-hidden="true"><path pathLength="1" d="M14 27l8.500 8.500L38.500 18"/></svg></div><h1>${who ? T(`Grazie ${esc(who.split(' ')[0])}!`, `Thank you ${esc(who.split(' ')[0])}!`) : T('Grazie!', 'Thank you!')}</h1><p>${count(s.n)}${s.sum ? ` · ${money(s.sum)}` : ''}</p>${number ? `<div class="num"><span>${T('Il tuo numero', 'Your number')}</span><b>${number}</b></div>` : ''}${S.bye ? `<p class="msg">${esc(S.bye)}</p>` : ''}${J.printed ? `<p>${T('Il riepilogo si sta stampando.', 'Your summary is being printed.')}</p>` : ''}${J.take ? `<div class="take"><img src="${API}/qr?v=${J.turn}" alt="QR"><span>${T('Inquadra il codice per avere il riepilogo sul telefono', 'Scan the code to get the summary on your phone')}</span></div>` : ''}<p class="back">${T('Puoi ridare il tablet al banco.', 'You can hand the tablet back at the counter.')}</p><div class="stack"><button class="btn" type="button" id="again">${T('Voglio cambiare qualcosa', 'I want to change something')}</button></div></div></div>`);
  hold($('.end .ok')); $('#again').onclick = () => { clearTimeout(endTimer); save.reopen = true; home(); };
  // Poi torna libero per il prossimo cliente, senza le foto di questo.
  clearTimeout(endTimer); endTimer = setTimeout(() => { if (J && J.turn === turn && where === 'end') free(); }, (S.rest || 60) * 1000);
}

// «Indietro» del tablet o del browser: chiude quello che c'è davanti, non la pagina.
const guard = () => { try { history.pushState({ t: 1 }, ''); } catch (_) { /* troppi passi: pazienza */ } };
addEventListener('popstate', () => { guard(); const s = [...document.querySelectorAll('.shade:not(.bye)')].pop(), c = $('.crp'); if (s) shut(s); else if (c) c.gone(); else if (view) view.back(); else if (where === 'review') home(); else if (where === 'home') hello(); });
// Con la tastiera aperta si deve vedere quello che si scrive.
document.addEventListener('focusin', (e) => { if (/^(INPUT|TEXTAREA)$/.test(e.target.tagName)) setTimeout(() => e.target.isConnected && e.target.scrollIntoView({ block: 'center', behavior: 'smooth' }), 300); });
/** Posato e dimenticato: si torna al saluto, la scelta resta salvata. */
function rested() { if (J && where !== 'end' && where !== 'hello' && still() > AWAY && !dirty()) { closeAll(); hello(); } }

// Doppio tocco e pizzico li usa la foto, non la pagina.
for (const e of ['gesturestart', 'contextmenu', 'dragstart']) document.addEventListener(e, (x) => { if (!/^(INPUT|TEXTAREA)$/.test(x.target.tagName)) x.preventDefault(); }, { passive: false });
let lock = null; const wake = async () => { try { if (!lock || lock.released) lock = navigator.wakeLock && await navigator.wakeLock.request('screen'); } catch (_) { /* solo in HTTPS */ } };
document.addEventListener('visibilitychange', () => { if (!document.hidden) { wake(); poll(); } }); document.addEventListener('pointerdown', wake);
async function start() { document.documentElement.lang = LINGUA; wake(); guard(); for (;;) { if (!document.hidden) await poll(); rested(); await new Promise((r) => setTimeout(r, J && J.with.length ? 1000 : 2000)); } }
