# Sicurezza

In breve: LanUSB si raggiunge **solo dalla rete locale** (e dalle VPN che
indichi), ogni PC ha una **chiave sua**, e tra i PC dalla 0.5 passa tutto
**cifrato**. Qui c'è che cosa succede nei casi che preoccupano di più.

## Che cosa si apre sul server

| Porta | A che serve | Chi può entrare |
|---|---|---|
| 7340 TCP | comandi, stampe, file | client accettati e telefoni autorizzati; la pagina di accesso si vede dalla rete locale |
| 7343 TCP | dispositivi in USB fisico | client accettati, sempre cifrata |
| 7345 TCP | internet del server, se lo condividi | client accettati |
| 7346 TCP | pagina per i telefoni in HTTPS | telefoni autorizzati |
| 7341 UDP | «ci sei?» dei client che cercano il server | rete locale: risponde nome, identificativo e versione |
| 3240 TCP | USB/IP | **chiusa alla rete**: ci arriva solo il tunnel |

Un client non apre niente, tranne la 7342 UDP per le risposte alla ricerca.

Una porta aperta non lascia passare un virus da sola: passa solo quello che il
programma dall'altra parte accetta. LanUSB rifiuta chi non viene dalla rete
locale o dalla VPN, anche se non c'è un firewall, e poi chi non ha una chiave
accettata. **Non aprire queste porte sul router**: per collegarti da fuori usa
una VPN come Tailscale o WireGuard.

In «Diagnostica», sul server, «Porte aperte» dice com'è messo il tuo PC.

## Un altro PC si spaccia per il server

Prendere il nome o l'indirizzo del server non basta. Il client ricorda la
**chiave** del server dall'abbinamento e parla solo con chi la possiede. Se
all'indirizzo del server risponde un altro:

- il client non gli dice niente e cerca quello vero in rete;
- nella ricerca, un PC con il nome del tuo server ma un'altra chiave è segnato
  «Non è il tuo: ha solo lo stesso nome».

Il momento delicato è il **primo abbinamento**. Per questo sui due PC compare
un codice di sei cifre: se è uguale, in mezzo non c'è nessuno. Dalla 0.5 chi si
mette in mezzo può indovinarlo una volta su un milione.

## Due PC con lo stesso nome

- Se quello di prima è **acceso**, sono due PC diversi: restano tutti e due e
  il nuovo diventa «NOME 2». Non prende i permessi dell'altro.
- Se quello di prima non si vede da un po', di solito è lo stesso PC
  reinstallato: accettandolo prende il suo posto. La finestra lo dice prima.

## Due PC con lo stesso indirizzo IP

La rete va a singhiozzo, ma nessuno entra al posto dell'altro: l'accesso
dipende dalla chiave, non dall'indirizzo. Quando il server vede due PC che si
alternano sullo stesso indirizzo lo scrive in «Diagnostica» con il nome.
Rimedio: indirizzo automatico (DHCP) su almeno uno dei due.

## Un PC copiato da un altro (disco clonato)

La copia ha anche la chiave dell'originale. Il server se ne accorge quando sono
accesi insieme e avvisa. Sulla copia, da amministratore:

    lanusb identity --new

poi riavvia il PC e abbinalo di nuovo.

## Un client prende un virus o un ransomware

Un client infetto può fare quello che può fare chi lo usa. LanUSB limita i
danni così:

- I **programmi** da aprire sul server si scelgono solo dal server.
- I dischi condivisi si possono dare in **sola lettura**.
- Se un client comincia a **rovinare i file** di un disco condiviso (foto che
  non sono più foto, nomi con un'estensione strana), dopo otto file in dieci
  minuti il server gli toglie la scrittura, avvisa e aspetta che tu prema
  «Consenti» in «Diagnostica». Copiare file nuovi, anche tanti, non
  fa scattare niente: conta solo un file buono che diventa illeggibile.
- **Rifiuta** o **Rimuovi** nella pagina «Client» lo mettono fuori subito.

Quello che non può fermare:

- un disco dato in **USB fisico**: in quel momento è attaccato al client, come
  se il cavo fosse lì;
- le cartelle condivise di **Windows** e i NAS, che non passano da LanUSB.

Il blocco è un salvagente, non un antivirus. La vera difesa dai ransomware è
una **copia dei file su un disco che di solito è staccato**.

## È il LanUSB vero?

LanUSB si scarica solo da
[GitHub](https://github.com/TheTartalex/USB_SHARE_ON_LAN/releases/latest).
Non è ancora firmato, quindi Windows al primo avvio dice «autore sconosciuto»:
succede anche con quello vero. Per sapere se un file è il nostro:

- **Con LanUSB già installato su un PC:**

      lanusb verify LanUSB-Setup-0.5.0-x64.exe

- **Senza:** in PowerShell `Get-FileHash LanUSB-Setup-0.5.0-x64.exe`. Il numero
  deve essere quello di `SHA256SUMS.txt`, nella stessa pagina di GitHub.
- **Quello installato:** «Diagnostica» → «Programma originale».

Nome e icona si copiano, l'impronta no.

## Gli aggiornamenti

- Il server li prende da GitHub e controlla l'impronta.
- Il client li prende dal server, ma prima di installarli confronta l'impronta
  con quella pubblicata su GitHub.
- Se non può (versione di prova, PC senza internet) li installa solo se un
  amministratore ha detto di fidarsi di quel server. Lo si dice una volta, in
  «Impostazioni» → «Versione». I server abbinati prima della 0.5 sono già
  fidati.
- I pacchetti stanno in una cartella dove scrivono solo gli amministratori: un
  virus senza permessi non può metterci il suo.

## Limiti

- **Client prima della 0.5:** parlano ancora in chiaro. Aggiornali.
- **Telefoni in `http://`:** anche. Usa la pagina `https://` (porta 7346).
- **Tutti gli utenti di un PC valgono uguale:** la chiave è del PC, non della
  persona. Chi usa un client accettato usa LanUSB.
- **Tornare a una versione prima della 0.5:** con «Torna alla…» in
  «Aggiornamenti» il server avvisa i client accesi e tutto continua. I client
  spenti in quel momento, o se installi il vecchio setup a mano, lo rifiutano:
  toglilo dall'elenco dei server e abbinalo di nuovo.
