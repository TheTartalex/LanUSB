// LanUSB: «Scopri le novità», un giro in pochi passi con una figura animata
// per ognuno. Lo apre la riga in «Dispositivi», la ricerca o F1.
'use strict';

/** Le figure. Solo disegno: chi non vede lo schermo ha il testo accanto. */
const TOUR = {
  hand: '<svg class="tu-h" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 3l14 8.2-6 1.5-3 5.8z"/></svg>',
  card: (m, cls = '', more = '') => { const [x, y] = M3.center[m] || [0, 0]; return `<span class="tu-c ${cls}"><img src="/m3/${m}.webp" alt="" style="--mx:${x}%;--my:${y}%"><i></i><i></i><u></u>${more}</span>`; },
  order: () => `${TOUR.card('webcam', 'a')}${TOUR.card('scanner', 'b')}${TOUR.card('surelab', 'c', TOUR.hand)}<kbd class="tu-k">${keyName('Ctrl')}</kbd>`,
  menu: () => `${TOUR.card('dnp', 'd')}<span class="tu-m">${[L('Stampa foto…', 'Print photo…'), L('Impostazioni…', 'Settings…'), L('Seleziona', 'Select'), L('Sposta', 'Move')].map((t) => `<span>${t}</span>`).join('')}</span>${TOUR.hand}`,
  pick: () => `${[1, 2, 3, 4, 5].map((n) => `<span class="tu-p p${n}"><i></i><b>15×20</b><b>10×15</b></span>`).join('')}<span class="tu-ks"><kbd>${keyName('Ctrl')}</kbd><kbd>${L('Maiusc', 'Shift')}</kbd></span>`,
  keys: () => `<dl>${[['Ctrl+K', L('cerca un dispositivo, una pagina, un’azione', 'search for a device, a page or an action')], ['Ctrl+1…9', L('le pagine a sinistra', 'the pages on the left')], ['Ctrl+A', L('tutti', 'all')], ['F2', L('cambia nome', 'rename')], [L('Canc', 'Del'), L('elimina o toglie', 'deletes or removes')], ['F1', L('tutti i tasti', 'all the shortcuts')]].map(([k, t]) => `<div><dt><kbd>${keyName(k)}</kbd></dt><dd>${t}</dd></div>`).join('')}</dl>`,
  tools: () => [['choice', 'LanChoice', 'lanchoice'], ['booth', L('Cabina foto', 'Photo booth'), 'cabina'], ['studio', L('Scatto in studio', 'Studio shoot'), 'scatto'], ['guests', L('Clienti con il telefono', 'Customers with a phone'), 'clienti'], ['labels', L('Etichette', 'Labels'), 'etichette'], ['clip', L('Appunti condivisi', 'Shared clipboard'), 'condivisi/appunti']].map(([i, t, h], k) => `<a class="tu-t kit ${k < 5 ? 'a' : 'b'}" href="#/${h}"><span class="kit-ic"><svg viewBox="0 0 24 24" aria-hidden="true">${KIT_IC[i]}</svg></span><b>${t}</b></a>`).join(''),
};
/** I passi: figura, titolo, testo. L'ordine delle schede serve un server che lo tenga. */
const tourSteps = (feats) => [
  feats.includes('order') && ['order', L('Metti i dispositivi nel tuo ordine', 'Arrange the devices your way'), L('Tieni premuto Ctrl e trascina una scheda. L’ordine è lo stesso su tutti i PC.', 'Hold Ctrl and drag a card. The order is the same on every PC.')],
  ['menu', L('Prova il tasto destro', 'Try right-clicking'), L('Su un dispositivo, un file, una foto o un evento apre quello che puoi fare.', 'On a device, a file, a photo or an event, it shows what you can do.')],
  ['pick', L('Scegline più di uno', 'Select more than one'), L('Ctrl+clic ne aggiunge uno, Maiusc+clic prende anche quelli in mezzo. In «Stampa foto» quello che cambi vale solo per le foto scelte.', 'Ctrl+click adds one, Shift+click also selects the ones in between. In “Print photos” your changes apply only to the selected photos.')],
  ['keys', L('Fai prima con la tastiera', 'Work faster with the keyboard'), L('Questi sono i tasti più utili.', 'These are the most useful shortcuts.')],
  ['tools', L('Gli strumenti', 'The tools'), L('Clicca quello che ti serve. Li trovi sempre in «Strumenti».', 'Click the one you need. You can always find them in “Tools”.')],
].filter(Boolean);

async function tour() {
  const steps = tourSteps(S.current ? await features().catch(() => []) : []); let at = 0;
  await dialog(`<div class="tu${fxCalm() ? ' calm' : ''}"><div class="tu-s"></div><div class="tu-x" aria-live="polite"><h3></h3><p></p></div><div class="tu-n"><button class="btn" value="">${L('Chiudi', 'Close')}</button><span class="tu-d">${steps.map((s, i) => `<button type="button" data-i="${i}" aria-label="${esc(s[1])}"></button>`).join('')}</span><button class="btn" type="button" data-to="-1">${L('Indietro', 'Back')}</button><button class="btn p" type="button" data-to="1"></button></div></div>`, { cls: 'dlg-tu', onOpen: (d) => {
    const box = d.querySelector('.tu'), fig = box.querySelector('.tu-s'), back = box.querySelector('[data-to="-1"]'), next = box.querySelector('[data-to="1"]');
    const show = (i) => {
      if (i >= steps.length) return closeDialog('ok'); at = Math.max(0, i); const [k, t, x] = steps[at];
      fig.className = 'tu-s tu-' + k; if (k === 'keys' || k === 'tools') fig.removeAttribute('aria-hidden'); else fig.setAttribute('aria-hidden', 'true');
      fig.innerHTML = TOUR[k](); box.querySelector('h3').textContent = t; box.querySelector('p').textContent = keyName(x);
      box.querySelectorAll('.tu-d button').forEach((b, n) => { if (n === at) b.setAttribute('aria-current', 'step'); else b.removeAttribute('aria-current'); });
      back.style.visibility = at ? '' : 'hidden'; next.textContent = at === steps.length - 1 ? L('Fine', 'Done') : L('Avanti', 'Next');
    };
    box.onclick = (e) => { const b = e.target.closest('[data-to], [data-i]'); if (b) show(b.dataset.i ? +b.dataset.i : at + +b.dataset.to); else if (e.target.closest('.tu-t')) closeDialog('go'); };
    box.onkeydown = (e) => { const s = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!s || (s > 0 && at === steps.length - 1)) return; e.preventDefault(); show(at + s); };
    show(0); next.focus();
  } });
  newsSeen();
}
