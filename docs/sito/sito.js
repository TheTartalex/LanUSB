'use strict';
const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)');
document.documentElement.classList.add('js');
/** Ogni parte per conto suo: se una non va (pagina vecchia in memoria, browser strano) le altre funzionano lo stesso. */
const part = (f) => { try { f(); } catch (e) { console.warn(e); } };

// Il pulsante grande segue il sistema di chi guarda.
part(() => {
const get = $('#get'), names = JSON.parse(get.dataset.labels);
function mine(os, file) {
  get.textContent = names[os];
  if (file) get.dataset.file = file; else delete get.dataset.file;
  const row = { win: 'win', arm: 'win', linux: 'deb', mac: 'mac' }[os];
  for (const d of $$('.dl > div')) d.classList.toggle('mine', d.dataset.os === row);
}
const ua = navigator.userAgent, touchMac = /Mac/.test(ua) && navigator.maxTouchPoints > 1;
if (/Android|iPhone|iPad/.test(ua) || touchMac) {
  mine('phone');
  get.href = '#scarica';
  get.addEventListener('click', async (e) => {
    e.preventDefault();
    const url = $('link[rel=canonical]').href;
    try {
      if (navigator.share) await navigator.share({ title: 'LanUSB', text: get.dataset.share, url });
      else { await navigator.clipboard.writeText(url); get.textContent = get.dataset.shared; }
    } catch (x) {
      if (x.name !== 'AbortError') location.hash = '#scarica';
    }
  });
} else if (/Mac/.test(ua)) mine('mac', '-macos.pkg');
else if (/Linux|X11/.test(ua)) { mine('linux'); get.href = '#scarica'; }
else {
  mine('win', '-x64.exe');
  navigator.userAgentData?.getHighEntropyValues(['architecture']).then((v) => { if (v.architecture === 'arm') { mine('arm', '-arm64.exe'); links(); } }).catch(() => {});
}

// Collegamenti diretti ai file dell'ultima versione. Senza risposta da
// GitHub restano quelli alla pagina della release, che funzionano sempre.
let rel = null;
function links() {
  if (!rel) return;
  for (const a of $$('a[data-file]')) {
    const f = rel.assets.find((x) => x.name.endsWith(a.dataset.file) && !x.name.includes('offline'));
    if (f && f.browser_download_url.startsWith('https://github.com/')) a.href = f.browser_download_url;
  }
}
fetch('https://api.github.com/repos/TheTartalex/USB_SHARE_ON_LAN/releases/latest')
  .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
  .then((r) => {
    rel = r; links();
    const v = r.tag_name.replace(/^v/, '');
    $('.ver').textContent = $('.ver').dataset.text.replace('%', v);
  })
  .catch(() => {});
});
// La scena: un dispositivo alla volta, da solo finché nessuno sceglie.
part(() => {
  const box = $('.scene'), picks = $$('.pick button'), say = $('#say');
  let at = 0, timer = 0, seen = true, chosen = false;
  const show = (k) => {
    at = picks.findIndex((b) => b.dataset.d === k);
    box.classList.add('live');
    for (const b of picks) b.setAttribute('aria-pressed', b.dataset.d === k);
    for (const g of $$('.s', box)) g.classList.toggle('is', g.dataset.s === k);
    for (const g of $$('.dv', box)) g.classList.toggle('is', g.dataset.d === k);
    for (const p of $$('.pu', box)) p.classList.toggle('go', !calm.matches && (p.dataset.d === k || p.dataset.d === '*'));
    say.textContent = picks[at].dataset.say;
  };
  const next = () => { clearTimeout(timer); if (!chosen && seen && !calm.matches && !document.hidden) timer = setTimeout(() => { show(picks[(at + 1) % picks.length].dataset.d); next(); }, 5200); };
  const choose = (k) => { chosen = true; clearTimeout(timer); say.setAttribute('aria-live', 'polite'); show(k); };
  for (const b of picks) b.addEventListener('click', () => choose(b.dataset.d));
  for (const g of $$('.dv', box)) g.addEventListener('click', () => choose(g.dataset.d));
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; next(); }).observe(box);
  document.addEventListener('visibilitychange', next);
  show('print');
});
part(() => {
const sleeper = new IntersectionObserver((es) => es.forEach((e) => e.target.classList.toggle('still', !e.isIntersecting)));
$$('.scene, .way').forEach((x) => sleeper.observe(x));
});

// Modellini: la striscia col giro si scarica solo quando serve.
part(() => {
  const base = $('link[rel=icon]').href.replace(/[^/]+$/, 'm3/'), TURN = 30;
  for (const el of $$('.m3')) {
    const img = $('img', el);
    let strip = null, ctx = null, k = 0, raf = 0, drag = null, over = false, t0 = 0;
    const load = () => (strip = strip || new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => { strip = null; no(); }; i.src = `${base}${el.dataset.m}-giro.webp`; }));
    const draw = (i) => {
      if (!ctx) { const c = document.createElement('canvas'); c.width = c.height = i.height; el.append(c); ctx = c.getContext('2d'); el.classList.add('live'); }
      const h = i.height, f = ((Math.round(k) % TURN) + TURN) % TURN;
      ctx.clearRect(0, 0, h, h); ctx.drawImage(i, f * h, 0, h, h, 0, 0, h, h);
    };
    const spin = (i) => {
      cancelAnimationFrame(raf); t0 = 0;
      raf = requestAnimationFrame(function step(t) {
        if (drag) return;
        const dt = t0 ? Math.min(t - t0, 60) : 0; t0 = t;
        k += dt * 0.014;
        const f = ((k % TURN) + TURN) % TURN;
        if (!over && (f < 0.6 || f > TURN - 0.6)) { k = 0; draw(i); return; }      // finisce il giro e si ferma davanti
        draw(i); raf = requestAnimationFrame(step);
      });
    };
    const start = () => load().then(spin).catch(() => {});
    el.addEventListener('pointerenter', (e) => { if (e.pointerType === 'mouse' && !calm.matches) { over = true; start(); } });
    el.addEventListener('pointerleave', () => { over = false; });
    el.addEventListener('pointerdown', (e) => { drag = { x: e.clientX, k, moved: false }; el.setPointerCapture(e.pointerId); load().catch(() => {}); });
    el.addEventListener('pointermove', (e) => { if (!drag) return; const d = e.clientX - drag.x; if (Math.abs(d) > 3) drag.moved = true; const g = drag; load().then((i) => { if (drag === g) { k = g.k - d / 6; draw(i); } }).catch(() => {}); });
    const end = (e) => { if (!drag) return; const tap = !drag.moved && e.type === 'pointerup'; drag = null; if (calm.matches) return; if (tap) k += 1; start(); };
    el.addEventListener('pointerup', end); el.addEventListener('pointercancel', end);
    el.addEventListener('dragstart', (e) => e.preventDefault());
    img.draggable = false;
  }
});

// Carta e inchiostri: gli stessi disegni del programma, che scendono con il cursore.
const hold = {
  /** Il rotolo di fianco: la carta è spessa quanto quella rimasta (`f` da 0 a 1). */
  roll(f, id = 'hr') {
    const R = 11 + 11.5 * Math.sqrt(f); let s = '';
    for (let r = 10.5; r < R - .6; r += 1.7) s += `<circle cx="24" cy="24" r="${r.toFixed(1)}" fill="none" stroke="#000" stroke-opacity=".1" stroke-width=".5"/>`;
    return `<svg viewBox="0 0 48 48" aria-hidden="true"><defs><radialGradient id="${id}" cx=".38" cy=".3" r=".9"><stop offset="0" stop-color="#fff"/><stop offset="1" stop-color="#cfe0f2"/></radialGradient></defs><circle cx="24" cy="24" r="22.5" fill="none" stroke="currentColor" stroke-opacity=".25" stroke-dasharray="2 2.4"/><path d="M24 ${(23.7 + R).toFixed(1)}H47v-2.2H30z" fill="#cfe0f2" stroke="#8fa9c4" stroke-width=".5"/><circle cx="24" cy="24" r="${R.toFixed(1)}" fill="url(#${id})" stroke="#8fa9c4" stroke-width=".7"/>${s}<circle cx="24" cy="24" r="8.6" fill="#b98b5a"/><circle cx="24" cy="24" r="6.3" fill="var(--bg)" stroke="#8a6238" stroke-width=".7"/></svg>`;
  },
  /** Il nastro passa da un rocchetto all'altro; i colori già usati sfumano nel grigio. */
  ribbon(u) {
    const W = 268, H = 78, t = 13, h = 52, pw = 25, n = (v) => v.toFixed(1), size = (v) => 13 + 57 * v ** .7, wl = size(u), wr = size(1 - u), x0 = 1 + wl, x1 = W - 1 - wr;
    const grad = (id, l, down) => `<linearGradient id="${id}"${down ? ' x2="0" y2="1"' : ''}>${l.map(([o, c, a]) => `<stop offset="${o}" stop-color="${c}"${a === undefined ? '' : ` stop-opacity="${a}"`}/>`).join('')}</linearGradient>`;
    const core = (x, w, g, top) => {
      let turns = ''; for (let v = 5; v < w - 3; v += 4.5) turns += `<rect x="${n(x + v)}" y="${t - 3}" width=".7" height="${h + 6}" fill="#000" fill-opacity=".13"/>`;
      return `<rect x="${n(x + w / 2 - 4)}" y="2" width="8" height="${H - 4}" rx="3" fill="#6b7482"/><rect x="${n(x)}" y="${t - 4}" width="${n(w)}" height="${h + 8}" rx="${n(Math.min(9, w / 3))}" fill="url(#${g})"/>${turns}<ellipse cx="${n(x + w / 2)}" cy="${t - 2}" rx="${n(w / 2 - 1.5)}" ry="3" fill="${top}"/>`;
    };
    const cols = ['#ffd21a', '#e4137f', '#00a4e4', '']; let s = '', k = 0;
    for (let x = x0 - pw + (1 - u) * 400 % pw; x < x1; x += pw, k++) s += `<rect x="${n(x)}" y="${t}" width="${pw}" height="${h}" fill="${cols[k % 4] || '#dde8f2'}"/><rect x="${n(x + pw - .6)}" y="${t}" width="1.2" height="${h}" fill="#1b2430" fill-opacity=".5"/>`;
    const band = `x="${n(x0)}" y="${t}" width="${n(x1 - x0)}" height="${h}"`;
    return `<svg viewBox="0 0 ${W} ${H}" aria-hidden="true"><defs><clipPath id="hc"><rect ${band}/></clipPath>${grad('ha', [[0, '#2b3350'], [.28, '#56629a'], [.45, '#8c98cf'], [.7, '#4b5688'], [1, '#262d48']])}${grad('hb', [[0, '#6e7681'], [.35, '#b4bcc6'], [1, '#666e79']])}${grad('hg', [[0, '#8d949e', 0], [.46, '#8d949e', 0], [.72, '#8d949e', .82], [1, '#7f868f', .97]])}${grad('hs', [[0, '#fff', .42], [.22, '#fff', .06], [.75, '#000', 0], [1, '#000', .2]], true)}</defs><g clip-path="url(#hc)">${s}<rect ${band} fill="url(#hg)"/><rect ${band} fill="url(#hs)"/></g>${core(1, wl, 'ha', '#a9b4e2')}${core(W - 1 - wr, wr, 'hb', '#d3d9e0')}</svg>`;
  },
};
part(() => {
  const box = $('.hold'), bar = $('input', box), num = new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: 1 });
  const put = (k, v) => { $(`[data-h=${k}]`, box).textContent = v; };
  const draw = () => {
    const used = bar.value / 100, left = 1 - used, m = 65 * left, shown = m < 10 ? Math.round(m * 10) / 10 : Math.round(m);
    $('.h-roll', box).innerHTML = hold.roll(left);
    $('.h-rib', box).innerHTML = hold.ribbon(left);
    put('m', `${num.format(shown)} m`);
    const n = Math.max(0, Math.floor((m * 100 - 10) / 10.6)); put('f', n >= 100 ? Math.floor(n / 10) * 10 : n);
    const r = Math.round(180 * left); put('r', r); put('d', r * 2);
    $('.h-m', box).classList.toggle('low', m <= 3); $('.h-r', box).classList.toggle('low', r <= 20);
    let low = '';
    for (const i of $$('.h-ink', box)) {
      const v = Math.max(0, Math.round(i.dataset.a - i.dataset.b * used)), bad = v <= 10;
      i.style.setProperty('--l', `${v}%`); i.classList.toggle('low', bad); $('b', i).textContent = `${v}%`;
      if (bad && !low) low = i.dataset.n;
    }
    const say = [low && box.dataset.ink.replace('%', low), m <= 3 && box.dataset.roll].filter(Boolean)[0] || '';
    $('.h-a', box).textContent = say || box.dataset.ok; $('.h-a', box).classList.toggle('low', !!say);
    $('.h-b', box).textContent = r <= 20 ? box.dataset.rib : box.dataset.ok; $('.h-b', box).classList.toggle('low', r <= 20);
    bar.setAttribute('aria-valuetext', `${num.format(shown)} m, ${r}`);
  };
  bar.addEventListener('input', draw); draw();
});

// Le foto trascinate sulla finestrella: da sola finché nessuno ci mette le mani.
part(() => {
  const desk = $('.desk'), T = JSON.parse(desk.dataset.t), mini = $('.d-mini', desk), sheet = $('.d-sheet', desk), cur = $('.d-cur', desk), toast = $('.d-toast', desk), items = $$('.d-f', desk), hint = $('.d-try');
  const num = new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: 1 }), EACH = 0.106, wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const count = (l, n) => (n === 1 ? l[0] : l[1].replace('%', n));
  let metres = 54, mine = false, seen = false, playing = false, ready = 0, busy = 0;
  if (matchMedia('(pointer: coarse)').matches) hint.textContent = hint.dataset.tap;
  const paper = () => {
    if (metres < 6) metres = 54;
    const f = Math.floor((metres * 100 - 10) / 10.6);
    $('.h-roll', desk).innerHTML = hold.roll(metres / 65, 'dr');
    $('[data-d=m]', desk).textContent = `${num.format(metres)} m`; $('[data-d=f]', desk).textContent = f >= 100 ? Math.floor(f / 10) * 10 : f;
  };
  const at = (el) => { const a = el.getBoundingClientRect(), b = desk.getBoundingClientRect(); return { x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height }; };
  const ghostOf = (el) => { const g = document.createElement('span'), p = at($('span', el)); g.className = 'd-ghost'; g.append($('span svg', el).cloneNode(true)); Object.assign(g.style, { left: `${p.x}px`, top: `${p.y}px`, width: `${p.w}px`, height: `${p.h}px` }); if (el.dataset.n > 1) g.dataset.n = el.dataset.n; desk.append(g); return g; };
  /** Lasciate sulla finestrella: si apre «Stampa foto» con le foto dentro. */
  const open = (el, focus) => {
    ready = +el.dataset.n; mini.classList.remove('over');
    const box = $('.d-pics', sheet), pics = ready > 1 ? items.filter((x) => x.dataset.n === '1') : [el];
    box.replaceChildren(...pics.map((x) => $('span svg', x).cloneNode(true))); box.classList.toggle('many', ready > 1);
    if (ready > 1) { const m = document.createElement('b'); m.textContent = `+${ready - pics.length}`; box.append(m); }
    $('.d-use', sheet).textContent = T.use.replace('%', num.format(ready * EACH)); $('.d-go', sheet).textContent = count(T.go, ready);
    sheet.hidden = false; if (focus) $('.d-go', sheet).focus({ preventScroll: true });
  };
  const shut = () => { sheet.hidden = true; };
  const print = async () => {
    const n = ready; if (!n) return; ready = 0;
    const out = $('.d-pics svg', sheet).cloneNode(true); shut(); busy += 1;
    mini.classList.add('busy'); $('.d-st', mini).textContent = T.busy; toast.textContent = count(T.done, n); toast.classList.add('is');
    const slot = document.createElement('span'); slot.className = 'd-out'; slot.append(out); $('.d-pr', mini).append(slot);
    metres -= n * EACH; paper(); await wait(2200); slot.remove(); busy -= 1;
    if (!busy) { mini.classList.remove('busy'); $('.d-st', mini).textContent = T.ready; toast.classList.remove('is'); }
  };
  const take = () => { if (mine) return; mine = true; cur.classList.remove('is'); $$('.d-ghost', desk).forEach((g) => g.remove()); mini.classList.remove('over'); shut(); };
  $('.d-go', sheet).addEventListener('click', () => { mine = true; cur.classList.remove('is'); print(); });
  $('.d-no', sheet).addEventListener('click', () => { take(); ready = 0; shut(); });
  desk.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !sheet.hidden) { take(); ready = 0; shut(); } });

  // Con le dita o con il mouse.
  for (const el of items) {
    let g = null, from = null, moved = false;
    const inside = (e) => { const r = mini.getBoundingClientRect(); return e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom; };
    el.addEventListener('pointerdown', (e) => { if (e.button) return; take(); from = [e.clientX, e.clientY]; moved = false; });
    el.addEventListener('pointermove', (e) => {
      if (!from) return; const dx = e.clientX - from[0], dy = e.clientY - from[1];
      if (!g) { if (Math.hypot(dx, dy) < 6) return; moved = true; g = ghostOf(el); g.classList.add('up'); el.setPointerCapture(e.pointerId); }
      g.style.transform = `translate(${dx}px, ${dy}px) rotate(-3deg)`; mini.classList.toggle('over', inside(e));
    });
    const end = (e) => {
      if (!from) return; from = null; if (!g) return; const x = g; g = null; mini.classList.remove('over');
      if (e.type === 'pointerup' && inside(e)) { x.remove(); open(el, true); } else { x.classList.add('back'); x.style.transform = ''; setTimeout(() => x.remove(), 300); }
    };
    el.addEventListener('pointerup', end); el.addEventListener('pointercancel', end);
    el.addEventListener('click', () => { if (moved) { moved = false; return; } take(); open(el, true); });
  }

  // Da sola: prende una foto, la porta sulla finestrella, stampa; poi la cartella.
  const go = async (el, x, y, ms) => { if (mine) throw 0; const a = el.animate([{}, { left: `${x}px`, top: `${y}px` }], { duration: ms, easing: 'cubic-bezier(.45, 0, .2, 1)', fill: 'forwards' }); await a.finished; a.commitStyles(); a.cancel(); if (mine) throw 0; };
  const play = async () => {
    if (playing || mine || calm.matches) return; playing = true;
    try {
      for (let k = 0; seen && !mine && !document.hidden; k++) {
        const el = items[[2, 0, 5, 3][k % 4]], a = at($('span', el));
        cur.style.left = `${a.x + a.w + 60}px`; cur.style.top = `${a.y + a.h + 50}px`; cur.classList.add('is');
        await wait(500); await go(cur, a.x + a.w * .55, a.y + a.h * .55, 700); await wait(200); if (mine) break;
        const g = ghostOf(el), z = at($('.d-zone', mini)); g.classList.add('up');
        const tx = z.x + z.w / 2 - a.w * .55, ty = z.y - a.h * .8;
        setTimeout(() => { if (!mine) mini.classList.add('over'); }, 750);
        await Promise.all([go(g, tx, ty, 1200), go(cur, tx + a.w * .55, ty + a.h * .55, 1200)]);
        await wait(450); g.remove(); if (mine) break; open(el);
        await wait(700); const b = at($('.d-go', sheet)); await go(cur, b.x + b.w * .6, b.y + b.h * .6, 700);
        $('.d-go', sheet).classList.add('press'); await wait(220); $('.d-go', sheet).classList.remove('press'); if (mine) break;
        cur.classList.remove('is'); await print(); await wait(1600);
      }
    } catch (_) { /* ci ha messo le mani qualcuno */ }
    cur.classList.remove('is'); $$('.d-ghost:not(.up)', desk).forEach((g) => g.remove()); if (!mine) { $$('.d-ghost', desk).forEach((g) => g.remove()); mini.classList.remove('over'); shut(); } playing = false;
  };
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) play(); }, { threshold: .35 }).observe(desk);
  document.addEventListener('visibilitychange', () => { if (seen) play(); });
});

// Schede delle funzioni.
part(() => {
  const tabs = $$('.tabs button'), pans = $$('.panel');
  let cur = -1;
  const pick = (i, focus) => {
    if (i === cur) return;
    pans.forEach((p, n) => { p.style.setProperty('--d', n < i ? '-24px' : '24px'); p.classList.toggle('is', n === i); });
    tabs.forEach((b, n) => { b.setAttribute('aria-selected', n === i); b.tabIndex = n === i ? 0 : -1; });
    const b = tabs[i], row = b.parentElement;
    if (cur >= 0) row.scrollTo({ left: b.offsetLeft - (row.clientWidth - b.offsetWidth) / 2, behavior: calm.matches ? 'auto' : 'smooth' });
    if (focus) b.focus({ preventScroll: true });
    for (const n of [i, i + 1]) $('img', pans[n % pans.length]).loading = cur < 0 ? 'lazy' : 'eager';
    cur = i;
  };
  tabs.forEach((b, i) => {
    b.addEventListener('click', () => pick(i));
    b.addEventListener('keydown', (e) => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (d) { e.preventDefault(); pick((i + d + tabs.length) % tabs.length, true); } });
  });
  pick(0); $('.panels').classList.add('on');
  let x0 = null;
  const area = $('.panels');
  area.addEventListener('touchstart', (e) => { x0 = e.touches.length === 1 ? [e.touches[0].clientX, e.touches[0].clientY] : null; }, { passive: true });
  area.addEventListener('touchend', (e) => { if (!x0) return; const dx = e.changedTouches[0].clientX - x0[0], dy = e.changedTouches[0].clientY - x0[1]; x0 = null; if (Math.abs(dx) > 50 && Math.abs(dx) > 2 * Math.abs(dy)) pick(Math.min(tabs.length - 1, Math.max(0, cur - Math.sign(dx)))); }, { passive: true });
});

// Menu del telefono e voce della parte che si sta leggendo.
part(() => {
  const m = $('.menu');
  m.addEventListener('click', (e) => { if (e.target.closest('a')) m.open = false; });
  document.addEventListener('click', (e) => { if (!m.contains(e.target)) m.open = false; });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && m.open) { m.open = false; $('summary', m).focus(); } });
  const look = new IntersectionObserver((es) => es.forEach((e) => { const a = $(`header nav a[href="#${e.target.id}"]`); if (a) a.classList.toggle('at', e.isIntersecting); }), { rootMargin: '-45% 0px -50%' });
  $$('main section[id]').forEach((s) => look.observe(s));
});

part(() => {
const b = $('.cmd button');
b.addEventListener('click', async () => {
  const code = $('.cmd code');
  try {
    await navigator.clipboard.writeText(code.textContent);
    b.textContent = b.dataset.done;
    setTimeout(() => { b.textContent = b.dataset.copy; }, 2000);
  } catch (_) {
    getSelection().selectAllChildren(code);
  }
});
});

// «Il tuo dispositivo funziona?»: tutte le parole scritte, senza badare ad accenti e trattini.
part(() => {
  const box = $('#find'), q = $('#q'), all = $('.all', box), none = $('.none', box), flat = (t) => t.toLowerCase().normalize('NFD').replace(/[^a-z0-9 ]/g, '');
  const rows = [...box.querySelectorAll('li')].map((li) => [li, flat(li.textContent + ' ' + li.dataset.k)]);
  let open = false;
  const run = () => {
    const words = flat(q.value).split(' ').filter(Boolean); let n = 0;
    for (const [li, t] of rows) { const v = words.every((w) => t.includes(w)) && (words.length || open || n < 6); li.hidden = !v; if (v) n++; }
    none.hidden = n > 0; all.hidden = open || words.length > 0;
  };
  q.oninput = run; all.onclick = () => { open = true; run(); }; run();
});
