// Mette nelle pagine del sito la versione di sito.css e sito.js, presa dal contenuto:
// senza, il browser può unire la pagina nuova alla grafica vecchia che ha in memoria.
// Con --prova controlla soltanto.
const fs = require('fs'), path = require('path'), crypto = require('crypto');
const D = path.join(__dirname, '../../docs/'), only = process.argv.includes('--prova'); let bad = 0;
for (const page of ['index.html', 'en/index.html']) {
  const old = fs.readFileSync(D + page, 'utf8');
  const s = old.replace(/(sito\/(sito\.(?:css|js)))(?:\?v=\w+)?"/g, (_, url, f) => `${url}?v=${crypto.createHash('sha256').update(fs.readFileSync(`${D}sito/${f}`)).digest('hex').slice(0, 10)}"`);
  if (s === old) continue;
  if (only) { console.log(`docs/${page}: versione vecchia di sito.css o sito.js, lancia node .github/scripts/sito-versione.js`); bad = 1; } else fs.writeFileSync(D + page, s);
}
process.exit(bad);
