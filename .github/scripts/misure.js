// Spazi e angoli dell'interfaccia: solo le misure della scala. Senza, ogni
// aggiunta porta la sua (erano diventate 24 spazi e 24 angoli diversi).
const fs = require('fs'), path = require('path');
const ROOT = path.join(__dirname, '../../crates/lanusb');
const SPACE = [4, 8, 12, 16, 24, 32], ROUND = [4, 8];
let bad = 0;
for (const f of ['gui/style.css', 'portal/portal.css', 'portal/guest.css', 'portal/tablet.css']) {
  const css = fs.readFileSync(path.join(ROOT, f), 'utf8').replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ' '));
  for (const r of css.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
    // L'apertura del programma è un disegno, non una pagina.
    if (/splash|boot/.test(r[1])) continue;
    for (const d of r[2].matchAll(/(?<![\w-])((?:row-|column-)?gap|(?:padding|margin)(?:-\w+)*|border(?:-\w+)*-radius):([^;}]+)/g)) {
      if (/calc|env\(|clamp|min\(|max\(/.test(d[2])) continue;
      const round = d[1].includes('radius');
      for (const n of d[2].matchAll(/(?<![\w.])-?(\d*\.?\d+)px/g)) {
        const v = +n[1];
        // Fino a 3 sono ritocchi ottici; oltre 90 pillole; oltre 40 posti lasciati ad altro.
        if (v <= 3 || (round ? v >= 90 || ROUND.includes(v) : v > 40 || SPACE.includes(v))) continue;
        console.log(`${f}:${css.slice(0, r.index + r[1].length + 1 + d.index).split('\n').length}: ${d[1]}: ${v}px → usa ${(round ? ROUND : SPACE).join(', ')}`); bad++;
      }
    }
  }
}
console.log(bad ? `Misure: ${bad} fuori scala.` : 'Misure: OK.');
process.exit(bad ? 1 : 0);
