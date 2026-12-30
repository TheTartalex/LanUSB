// LanUSB: quello che si trascina per stamparlo. Una cartella diventa le foto
// che contiene, un PDF le sue pagine. Vale per «Stampa foto» e per la
// finestrella della stampante, che apre la stampa con quello che ci si lascia sopra.
'use strict';

const DROP_PIC = /\.(jpe?g|jfif|png|webp|gif|bmp|avif|tiff?|hei[cf])$/i, DROP_DOC = /\.(docx?|dotx?|xlsx?|xlsm|csv|pptx?|od[tsp]|rtf|txt|pages|numbers|key|html?)$/i;
const isPdf = (f) => /\.pdf$/i.test(f.name || '') || f.type === 'application/pdf';
/** Oltre, una cartella intera o un libro finirebbero in memoria tutti insieme. */
const DROP_MAX = 500, PDF_MAX = 200;

/** I file lasciati, cartelle comprese. Da chiamare subito dentro l'evento:
 * dopo, il browser svuota la lista. */
function dropped(dt) {
  if (!dt) return Promise.resolve([]);
  const tops = [...(dt.items || [])].filter((i) => i.kind === 'file').map((i) => { let e = null; try { e = i.webkitGetAsEntry && i.webkitGetAsEntry(); } catch (_) { /* si usa il file */ } return e && e.isDirectory ? e : i.getAsFile(); }).filter(Boolean);
  const plain = [...(dt.files || [])];
  return (async () => {
    if (!tops.length) return plain;
    const out = []; for (const t of tops) if (t.isDirectory) await dropDir(t, out); else out.push(t);
    if (out.length >= DROP_MAX) toast(L(`Una cartella molto grande: prendo le prime ${DROP_MAX} foto.`, `A very large folder: the first ${DROP_MAX} photos are taken.`), true);
    return out;
  })();
}
/** Le foto e i PDF di una cartella e di quelle dentro, in ordine di nome. */
async function dropDir(dir, out) {
  const r = dir.createReader(), all = [];
  // Il browser ne dà un centinaio per volta.
  for (;;) { const some = await new Promise((ok) => r.readEntries(ok, () => ok([]))); if (!some.length) break; all.push(...some); }
  all.sort((a, b) => a.isDirectory - b.isDirectory || a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: 'base' }));
  for (const e of all) {
    if (out.length >= DROP_MAX) return;
    if (e.name.startsWith('.')) continue;
    if (e.isDirectory) await dropDir(e, out);
    else if (DROP_PIC.test(e.name) || /\.pdf$/i.test(e.name)) { const f = await new Promise((ok) => e.file(ok, () => ok(null))); if (f) out.push(f); }
  }
}

let pdfLib = null;
/** Le pagine di un PDF, una per volta, a 300 punti per pollice. Passano da
 * `each` come foto (`whole`: intere, senza riempire la carta tagliando i bordi). */
async function pdfPages(f, say, each) {
  pdfLib = pdfLib || import('/pdf/pdf.min.mjs').then((m) => { m.GlobalWorkerOptions.workerSrc = '/pdf/pdf.worker.min.mjs'; return m; }).catch((e) => { pdfLib = null; throw e; });
  const lib = await pdfLib, task = lib.getDocument({ data: new Uint8Array(await f.arrayBuffer()), isEvalSupported: false, enableXfa: false });
  task.onPassword = async (again, why) => { const p = await typed(why === 2 ? L(`Password sbagliata: riprova con quella di «${f.name}»`, `Wrong password: try again with the one of “${f.name}”`) : L(`Password di «${f.name}»`, `Password of “${f.name}”`)); if (p === null) task.destroy(); else again(p); };
  try {
    const doc = await task.promise, n = Math.min(doc.numPages, PDF_MAX), base = f.name.replace(/\.pdf$/i, '');
    if (doc.numPages > n) toast(L(`${f.name}: prendo le prime ${n} pagine di ${doc.numPages}.`, `${f.name}: the first ${n} pages of ${doc.numPages} are taken.`), true);
    for (let i = 1; i <= n; i++) {
      say(L(`${f.name}: pagina ${i} di ${n}…`, `${f.name}: page ${i} of ${n}…`));
      const page = await doc.getPage(i), one = page.getViewport({ scale: 1 }), scale = Math.min(300 / 72, 8000 / Math.max(one.width, one.height), Math.sqrt(40e6 / (one.width * one.height)));
      const viewport = page.getViewport({ scale }), c = document.createElement('canvas'); c.width = Math.round(viewport.width); c.height = Math.round(viewport.height);
      await page.render({ canvasContext: c.getContext('2d', { alpha: false }), viewport, intent: 'print', background: '#fff' }).promise;
      const b = await new Promise((ok, no) => c.toBlob((x) => (x ? ok(x) : no(new Error('canvas'))), 'image/jpeg', .96)); c.width = c.height = 0; page.cleanup();
      const out = new File([b], n > 1 ? `${base} · ${i}.jpg` : `${base}.jpg`, { type: 'image/jpeg' }); out.whole = true;
      if (await each(out) === false) return;
    }
  } finally { task.destroy().catch(() => {}); }
}

/** Passa a `each` ogni foto da stampare: i PDF diventano pagine, i documenti
 * che qui non si possono aprire dicono come fare. */
async function eachPicture(list, say, each) {
  for (const f of [...list]) {
    if (isPdf(f)) {
      let on = true;
      try { await pdfPages(f, say, async (p) => { if (f.copies) p.copies = f.copies; on = await each(p) !== false; return on; }); } catch (e) { console.warn('pdf', e); if (!/destroyed|abort/i.test(e.message || '')) toast(L(`${f.name}: PDF non leggibile`, `${f.name}: unreadable PDF`), true); }
      if (!on) return;
    } else if (DROP_DOC.test(f.name || '')) toast(L(`${f.name}: salvalo in PDF dal suo programma e trascina quello.`, `${f.name}: save it as PDF from its program and drop that.`), true);
    else if (await each(f) === false) return;
  }
}

/** La stampa aperta adesso: chi trascina altre foto le aggiunge a quella. */
let PRINT_NOW = null;
/** Porta davanti la finestra di LanUSB, anche se ridotta a icona. */
/** Dopo la stampa LanUSB torna a icona da sola (Impostazioni → Stampa foto). */
const tuckOn = () => localStorage.getItem('lanusb-tuck') !== 'no';
/** Non in una scheda del browser, e non dove ridurrebbe anche la finestrella
 * aperta dal browser. L'avviso «in coda» si fa in tempo a leggere; se intanto
 * si è aperto altro la finestra resta. */
function tuckAway() {
  if (!tuckOn() || !matchMedia('(display-mode: standalone)').matches || (MINI.win && !MINI.win.closed)) return;
  setTimeout(() => { if (!$('#dlg').open) call('/api/minimize', { method: 'POST' }).catch(() => {}); }, 1300);
}
const toFront = () => { try { window.focus(); } catch (_) { /* ci pensa il programma */ } return call('/api/front', { method: 'POST' }).catch(() => {}); };

/** Apre «Stampa foto» con questi file, come se fossero trascinati lì. */
async function printDrop(d, files) {
  toFront();
  if (PRINT_NOW && PRINT_NOW.key === d.key && PRINT_NOW.add(files)) return;
  const dlg = $('#dlg');
  // Un'altra finestra aperta non si chiude da sola: potrebbe avere un lavoro a metà.
  if (dlg.open) { toast(L('Chiudi la finestra aperta: poi si apre la stampa con quello che hai trascinato.', 'Close the open window: printing then opens with what you dropped.')); await new Promise((ok) => dlg.addEventListener('close', ok, { once: true })); await new Promise((r) => setTimeout(r, 50)); }
  const now = S.devices.find((x) => x.key === d.key) || d, who = holderOf(now);
  if (who === S.me.name) {
    if (!(await sure(L(`Rilasciare ${now.name} e stampare da qui? È collegata a questo PC in USB fisico: per «Stampa foto» deve tornare al server.`, `Release ${now.name} and print from here? It is attached to this PC as physical USB: for “Print photos” it must go back to the server.`), { ok: L('Rilascia e continua', 'Release and continue') }))) return;
    MINI.auto = false; MINI_BC.postMessage({ t: 'keep' }); await call(`/api/use/${enc(d.key)}`, { method: 'DELETE' });
  } else if (who) toast(L(`${now.name} è in uso da ${who}: la stampa parte quando la rilascia.`, `${now.name} is in use by ${who}: printing starts when they release it.`));
  await printStudio(now, files);
}
