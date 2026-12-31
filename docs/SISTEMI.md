# Windows, Debian e macOS: che cosa cambia

LanUSB si usa allo stesso modo ovunque. Sotto, ogni sistema fa le cose a modo
suo: qui c'è quello che serve sapere quando qualcosa non va. Le funzioni
disponibili per sistema sono in [AUTOSHARE.md](AUTOSHARE.md#piattaforme).

## Il server

| | Windows | Debian | macOS |
|---|---|---|---|
| Servizio | servizio di Windows | systemd | launchd |
| USB fisico | usbipd-win | modulo `usbip-host` | non possibile |
| Stampa | spooler di Windows | CUPS | CUPS |
| Lavori in coda | spooler | CUPS; se non risponde come previsto, `lpq` quando c'è | come Debian |
| Fermare la coda durante un prestito USB | pausa della stampante | `cupsdisable`: la coda accetta, non stampa | come Debian |
| Livelli di inchiostro e nastro | dal driver o dalla stampante (DNP, SureLab), in IPP per quelle di rete | da CUPS (`marker-*`) | come Debian |
| Orientamento e profilo colore delle foto | li applica Windows | li applica LanUSB prima di mandarle a CUPS | come Debian |

## Gli stati di una stampante

LanUSB traduce tutto negli stessi stati, che poi si vedono sulla scheda, in
«Attività e code» e negli avvisi.

| In LanUSB | Windows | CUPS (Debian e macOS) |
|---|---|---|
| Pronta | nessun problema segnalato | `printer-state` 3 (idle) |
| Stampa | *Printing*, *Processing*, *Busy* | `printer-state` 4 (processing) |
| Ferma | *Error*, *Paused*, *Offline*, carta, toner o sportello | `printer-state` 5 (stopped) |
| Coda in pausa | *Paused* | `paused` |
| Spenta o non raggiungibile | *Offline*, *Not available* | `offline` |
| Carta finita | *Paper out* | `media-empty` |
| Manca la carta | *Paper problem* | `media-needed` |
| Carta inceppata | *Paper jam* | `media-jam` |
| Consumabile finito / quasi finito | *No toner* / *Toner low* | `marker-supply-empty` / `marker-supply-low` |
| Sportello o coperchio aperto | *Door open* | `door-open`, `cover-open` |

Lo stato di un singolo lavoro in CUPS:

| `job-state` | Significa |
|---|---|
| 3 *pending* | in attesa |
| 4 *held* | trattenuto: parte solo se lo si riprende |
| 5 *processing* | in stampa |
| 6 *stopped* | fermo per un errore: «Sblocca» lo fa ripartire |
| 7, 8, 9 | annullato, interrotto, finito: non è più in coda |

## Gli errori

Dalla 0.4.30 lo stesso guasto ha la stessa frase su tutti i sistemi. Il numero
tra parentesi è quello del sistema e serve a chi dà assistenza; nel log resta il
testo originale, con il comando intero.

| In LanUSB | Windows | Debian | macOS |
|---|---|---|---|
| non risponde nessuno: il programma o il servizio è spento | 10061 | 111 | 61 |
| nessuna risposta in tempo | 10060 | 110 | 60 |
| non si raggiunge: PC spento o rete scollegata | 10065, 10051 | 113, 101 | 65, 51 |
| il collegamento si è interrotto | 10054, 10053 | 104, 32 | 54, 32 |
| la porta è già usata da un altro programma | 10048 | 98 | 48 |
| non c'è: spostato, eliminato o scollegato | 2, 3 | 2 | 2 |
| manca il permesso | 5 | 13, 1 | 13, 1 |
| il disco è pieno: libera un po' di spazio | 112 | 28 | 28 |
| è in uso da un altro programma | 32, 33 | 16 | 16 |
| il servizio di stampa è spento | 1722 (spooler) | CUPS fermo o assente | come Debian |

## Quando qualcosa si interrompe

| Succede | LanUSB |
|---|---|
| Il server si riavvia con stampe in attesa | le ritrova e le stampa, nello stesso ordine |
| Il server si ferma mentre una stampa esce | quella non si ripete da sola: resta in elenco come non riuscita, da controllare e rimandare |
| Una stampa resta in coda più di tre giorni a server spento | si elimina |
| La rete cade mentre si manda una stampa | il client riprova da solo tre volte; il server riconosce che è la stessa e ne fa una |
| La stampante viene staccata | le stampe aspettano e ripartono quando torna |
| Un client sparisce senza rilasciare | il dispositivo torna libero dopo 15 secondi, o passa a chi aspetta |
| Il server si riavvia durante un prestito USB | la coda di stampa messa in pausa riparte; quelle fermate da altri restano ferme |
| Il server sparisce senza dire niente (cavo staccato, PC spento) | dopo un minuto il client lascia il dispositivo, invece di restare «in uso» |
| Il server cambia indirizzo | i client lo ritrovano dal suo identificativo |
| Il disco del server è pieno | la stampa viene rifiutata per intero, con il motivo; client accettati e impostazioni restano salvi |

Tutti questi casi hanno una prova automatica (`crates/lanusb/tests/stability.rs`,
`handoff.rs`, `pairing.rs`). Quelle sulla sicurezza sono in `security.rs`.
