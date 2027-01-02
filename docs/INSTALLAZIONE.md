# Installazione, disinstallazione e aggiornamenti

## Quale pacchetto scaricare

| Sistema | PC | Pacchetto |
|---|---|---|
| Windows 10/11 | Intel/AMD a 64 bit | `LanUSB-Setup-<versione>-x64.exe` |
| Windows 11 | ARM (Snapdragon e simili) | `LanUSB-Setup-<versione>-arm64.exe` |
| Debian 13 | Intel/AMD a 64 bit | `lanusb_<versione>_amd64.deb` |
| Debian 13 | ARM a 64 bit (Raspberry Pi 4/5 con sistema a 64 bit, server ARM) | `lanusb_<versione>_arm64.deb` |
| Debian 13 | ARM a 32 bit (Raspberry Pi con sistema a 32 bit) | `lanusb_<versione>_armhf.deb` |

Ogni pacchetto contiene programmi e driver della sua architettura.
L'installer Windows sbagliato si ferma subito e dice quale scaricare.
Gli aggiornamenti scelgono da soli il pacchetto giusto, guardando
l'architettura vera del PC (anche quando un programma x64 gira in
emulazione su Windows ARM). Un client che si aggiorna dal server prende il
pacchetto dal server solo se è della sua architettura; altrimenti lo
scarica da GitHub, quindi gli serve Internet. **Dalla 0.3.10** il client
scarica da GitHub la stessa versione del server anche quando lo
scaricamento dal server non riesce (pacchetto mancante, rete lenta,
impronta diversa): i client si portano sempre alla versione del server,
verificata con SHA256SUMS.txt della release.

**Limiti su Windows ARM**: la webcam virtuale "LanUSB Webcam" è un filtro
DirectShow che esiste solo per x64 e x86. Su Windows ARM la vedono i
programmi x64 e x86 (che girano in emulazione), non quelli compilati per
ARM. Tutto il resto (USB fisico, AutoShare, App remota, schermo virtuale)
usa programmi e driver ARM64.

## Windows 10 / 11

**Installare**: `LanUSB-Setup-<versione>-x64.exe` (o `-arm64.exe` sui PC
ARM), come amministratore.
L'installer chiede:

1. **Ruolo**: Client, server o Entrambi;
2. nome del **server** (per i client);
3. "non andare in sospensione con l'alimentazione collegata" (server,
   attivo di base);
4. cartella (predefinita `C:\Program Files\LanUSB`).

Senza finestre (per installarlo su molti PC):
`LanUSB-Setup-x.y.z-x64.exe /S /ROLE=client /SERVER=pc-lab`.

**Senza Internet**: l'installer contiene già tutto quello che serve
(usbipd-win, usbip-win2, ffmpeg in versione LGPL, il filtro della webcam
virtuale e il driver dello schermo virtuale), preso dalle fonti ufficiali
quando si crea la versione. Anche le riparazioni della Diagnostica usano
questi file. winget si usa solo se un file manca (versioni di sviluppo).

Che cosa fa, **annotando ogni modifica con lo stato di prima**
(`lanusb system changes` le elenca):

| Modifica | Dove | Quando |
|---|---|---|
| File del programma | `C:\Program Files\LanUSB` | sempre |
| Voce "LanUSB" in Impostazioni › App / Programmi e funzionalità | registro `HKLM\…\Uninstall\LanUSB` | sempre |
| Regola del firewall "LanUSB" (in entrata, tutti i tipi di rete ma solo dalla rete locale, da Tailscale e dalle reti VPN indicate con `--vpn-network`, solo per i programmi di LanUSB) | Windows Defender Firewall | sempre |
| Eccezione di Microsoft Defender per `lanusb.exe` e `lanusbw.exe` (mai cartelle, mai disattivazioni) | Defender | sempre (se c'era già, resta com'era) |
| Attività pianificate `\LanUSB\Servizio` (all'avvio, come sistema) e `\LanUSB\Agente` (all'accesso di ogni utente) | Utilità di pianificazione | sempre |
| usbipd-win (server) / usbip-win2 (client), dagli installer inclusi | programmi | solo se non c'erano già |
| ffmpeg (`C:\Program Files\LanUSB\ffmpeg.exe`) | file del programma | server e client (dalla 0.3.11: sui client decodifica il video della webcam col chip video) |
| Webcam virtuale «LanUSB Webcam» (filtro DirectShow, 64 e 32 bit) | registro dei componenti | client |
| Sospensione selettiva USB spenta; "consenti al computer di spegnere il dispositivo" tolto su hub USB e schede di rete | risparmio energetico | server |
| Niente sospensione né ibernazione con l'alimentazione collegata | risparmio energetico | server, se scelto |
| Driver dello schermo virtuale (firmato) | driver | solo attivando "Nascosto" per un'App remota |
| «Stampa con LanUSB» nel menu breve di Windows 11: certificato del pacchetto (creato con la versione, chiave privata buttata) tra le «Persone attendibili» del computer (il pacchetto `LanUSB.Menu` lo registra per sé ogni utente che sceglie la voce) | certificati | client su Windows 11 |

**Scorciatoie (dalla 0.3.11 nessuna di default).** L'installazione non crea
icone né voci di menu. Ogni utente di ogni client sceglie in **Impostazioni →
Scorciatoie** (o con `lanusb shortcuts`):

| Scorciatoia | Dove finisce |
|---|---|
| Combinazione di tasti per «Scollega tutto» (es. Ctrl+Alt+Maiusc+U) | icona vicino all'orologio (Windows) |
| LanUSB nel menu Start / applicazioni | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\LanUSB`, `~/.local/share/applications` |
| LanUSB sul desktop | desktop dell'utente |
| «Stampa con LanUSB» nel tasto destro delle immagini | `HKCU\Software\Classes\SystemFileAssociations` (+ menu breve di Windows 11), `~/.local/share/applications/lanusb-print.desktop` («Apri con») |
| Programmi remoti nel menu Start e/o sul desktop | come sopra |

Senza icone, LanUSB si apre dall'icona vicino all'orologio (compare entro un
minuto dall'installazione) o con `lanusbw gui`. Aggiornando da una versione
precedente le icone e le voci create prima si tolgono: si rimettono dalle
Impostazioni. La disinstallazione toglie tutto quello che è stato scelto.

**Non tocca mai**: SmartScreen, Controllo account utente, aggiornamenti di
Windows, impostazioni generali di firewall e antivirus.

Inoltre, **mentre almeno un dispositivo è condiviso**, il servizio del
server impedisce la sospensione del PC (blocco temporaneo che sparisce
da solo quando non serve più).

**Disinstallare**: Impostazioni › App › LanUSB › Disinstalla (o Pannello
di controllo › Programmi e funzionalità). Il disinstallatore è
`C:\Program Files\LanUSB\Disinstalla LanUSB.exe` (anche `/S` per farlo
senza finestre). Fa, in quest'ordine:

1. ferma servizio e agente;
2. **annulla tutte le modifiche annotate, in ordine inverso, rimettendo i
   valori di prima** (firewall, eccezioni, attività, risparmio energetico,
   registro, programmi e driver installati da LanUSB). Quello che c'era già
   prima di LanUSB resta com'era;
3. cancella icone delle App remote (desktop e menu Start) e dati di
   **tutti gli utenti** del PC, `C:\ProgramData\LanUSB` (impostazioni,
   registri, aggiornamenti scaricati), i file del programma e la voce in
   "App installate".

LanUSB non scrive file di log su disco: i messaggi vanno solo al
servizio in esecuzione.

### Chiudere LanUSB (dalla 0.4.10)

L'icona di LanUSB sta vicino all'orologio su Windows, nell'area di notifica su
Debian (KDE, XFCE, Cinnamon, MATE, LXQt; con GNOME serve l'estensione
«AppIndicator») e nella barra dei menu, in alto, sul Mac. Un clic apre LanUSB: se
la finestra c'è già torna davanti quella, senza aprirne un'altra. Il menu (tasto
destro; sul Mac un clic) ha le stesse voci su tutti e tre: i dispositivi con il loro
stato, Scollega tutto, Appunti condivisi, Diagnostica, Impostazioni e:

* **Chiudi LanUSB**: rilascia i dispositivi presi da questo PC e chiude
  finestra e icona. Su un server il servizio **resta acceso** e i client
  continuano a lavorare.
* **Chiudi LanUSB e ferma il server** (solo sui server): ferma anche il
  servizio, dopo una conferma. I client non possono più usare i dispositivi
  di questo PC.

Resta chiuso finché non riapri LanUSB, rientri in Windows o riaccendi il PC.

**Se la finestra resta aperta senza il programma** (aggiornamento, chiusura
improvvisa), al posto di «Failed to fetch» compare un avviso con «Riapri
LanUSB»: il pulsante fa ripartire il programma e si ricollega quella stessa
finestra, senza aprirne un'altra. Vale anche riaprendo LanUSB dalla sua icona.

## Riparare LanUSB

Se LanUSB non parte più, nella sua cartella c'è un file che rimette tutto a posto
(dalla 0.4.26): scarica da GitHub l'**ultima versione pubblicata**, ne controlla
l'impronta SHA-256 e la installa sopra. Ruolo, impostazioni e dispositivi restano.

| Sistema | Come |
|---|---|
| Windows | doppio clic su `C:\Program Files\LanUSB\repair.bat` |
| Debian | `lanusb-repair` in un terminale |
| Mac | `/Applications/LanUSB.app/Contents/Resources/repair.command` |

L'unica cosa chiesta è il permesso di amministratore. Con una versione di prova
installata torna all'ultima ufficiale, anche se è più vecchia. Da programma, senza
attese alla fine: `repair.bat /S`.

L'installer di Windows, prima di buttare il programma vecchio, controlla che quello
nuovo **si apra davvero** su quel PC. Se non parte rimette quello di prima, lo
riaccende e lo dice.

## Debian 13

```sh
sudo apt install ./lanusb_<versione>_amd64.deb      # o _arm64 / _armhf; chiede ruolo e server
sudo sh /usr/share/lanusb/disinstalla.sh            # rimozione completa
```

In una riga, con verifica dell'impronta (anche Ubuntu e Raspberry Pi OS):
vedi [HOMELAB](HOMELAB.md).

**Senza Internet**: lo stesso `.deb` (amd64, arm64 o armhf) basta da solo.
ffmpeg, usbip, xdotool, Xvfb, scanimage, gphoto2 e i comandi di stampa sono
inclusi in `/usr/lib/lanusb`, con le loro librerie: non si scarica niente e
non si aggiungono altri pacchetti. È una copia a parte, quindi un
aggiornamento di Debian non cambia le versioni con cui LanUSB è stato
provato, e i programmi già presenti sul PC non si toccano. Per scanner e
stampanti si usano prima quelli del sistema, se ci sono, perché i driver dei
produttori si agganciano a quelli. Versioni e licenze:
`/usr/share/doc/lanusb/VERSIONI.txt`.

Restano del sistema, perché sono servizi o driver del kernel e non programmi
da portare dietro: CUPS (stampanti in AutoShare; `cups-bsd` non serve), Bluetooth (`bluez`), Wi‑Fi
condiviso (`network-manager`) e la webcam virtuale (v4l2loopback, che si
compila per il kernel in uso). Un Debian con il desktop ha già i primi tre;
se manca qualcosa lo dice Diagnostica, e «Ripara» lo installa (qui serve
Internet).

**Disinstallare**: `disinstalla.sh` toglie LanUSB con tutto quello che
contiene. Se arrivi da una versione fino alla 0.4.21 toglie anche i
programmi che apt aveva installato *per LanUSB*, solo se nessun altro li
usa.

Installa il programma (`/usr/bin/lanusb`), i servizi systemd `lanusb`
(tutti i ruoli) e `lanusb-usbipd` (server), l'agente per le sessioni
grafiche e, se `ufw` o `firewalld` sono attivi, le porte 7340/tcp (e
7343/tcp e 7341/udp sul server, 7342/udp sul client: vedi
[RETE.md](RETE.md)). Un server attaccato alla corrente non va in sospensione
finché LanUSB è acceso (`systemd-inhibit`: lo si vede con `systemd-inhibit --list`);
un portatile a batteria solo mentre condivide qualcosa. Durante la condivisione niente sospensione automatica USB sui dispositivi
condivisi (valore di prima rimesso subito dopo).

La rimozione (`remove` o `purge`) annulla le modifiche annotate e cancella
`/etc/lanusb`, `/var/lib/lanusb`, icone e dati di tutti gli utenti, le
risposte di debconf. **Provato**: dopo `dpkg --purge` il confronto del file
system con quello di prima dell'installazione non mostra differenze.

### Debian senza desktop

Il server funziona anche senza schermo, desktop o browser: il pacchetto ha già
tutto. Si comanda da terminale (anche via SSH) o dalla finestra di LanUSB degli altri PC.

```
lanusb devices                 # dispositivi e chi li usa
lanusb clients                 # client in attesa e approvati
lanusb clients accept NOME     # approva un client
lanusb doctor                  # controlla che ci sia tutto
```

Mancano solo l'icona e le notifiche su quel PC. Per vedere la finestra da un altro
PC via SSH: `lanusb gui` scrive un indirizzo con una porta; sull'altro PC
`ssh -L PORTA:127.0.0.1:PORTA UTENTE@INDIRIZZO`, poi si apre quell'indirizzo nel browser.

## macOS (M3/M4, anche Intel)

`LanUSB-<versione>-macos.pkg` installa `LanUSB.app`, il servizio e
l'agente (launchd) e **"Disinstalla LanUSB.app"** in Applicazioni. Non ha
dipendenze esterne: si installa anche senza Internet. Il Mac è
un client (come server condivide solo in AutoShare: stampanti, scanner,
webcam e dischi, senza USB fisico): il server si indica dalla app o con
`sudo /Applications/LanUSB.app/Contents/MacOS/lanusb system setup --role client --server pc-lab`.
Durante la condivisione (Mac come server): `caffeinate`.

**Disinstallare**: aprire "Disinstalla LanUSB" (chiede la password
dell'amministratore). Rimette il sistema com'era e cancella app, servizi,
dati, impostazioni, icone e registri di tutti gli utenti, e la ricevuta del
pacchetto.

## Aggiornamenti automatici

![Pagina «Aggiornamenti»](img/pc-aggiornamenti.png)

* Le versioni nascono dal ramo **`main`** del repository GitHub: quando
  cambia il numero di versione in `Cargo.toml`, GitHub Actions crea i
  pacchetti dei tre sistemi, l'elenco delle impronte `SHA256SUMS.txt` e la
  release `v<versione>`.
* Il **server** controlla le release (di base ogni 6 ore; si spegne o
  cambia dalle impostazioni del server: `lanusb update settings`):
  * scarica i pacchetti di tutti i sistemi e **verifica le impronte**
    (pacchetto rovinato o manomesso = scartato);
  * modalità **automatica**: installa quando nessuno sta usando i
    dispositivi e si riavvia;
  * modalità **chiedi**: finestra "È disponibile LanUSB x.y.z ·
    Aggiornare adesso?", un clic e parte;
  * in **Aggiornamenti → Quando installare** si sceglie fra queste e «solo in
    certe ore», ad esempio di notte.
* Lo scaricamento va su disco a pezzi: se la rete cade **riprende da dov'era**.
  Se manca spazio lo dice, e i pacchetti vecchi si cancellano da soli.
* **Se la versione nuova non va, resta quella di prima.** Il programma nuovo si
  prova prima di fermare LanUSB; poi si guarda che il servizio risponda, e se
  entro un minuto e mezzo non lo fa si torna indietro da soli (Windows e
  Debian). La stessa versione si riprova dopo un'ora, poi dopo sei, poi ogni
  giorno; «Aggiorna ora» la riprova subito.
* Un client con qualcuno che **sta preparando una stampa** aspetta che finisca
  (al massimo mezz'ora).
* Le **client si allineano da sole** alla versione del server
  (anche all'indietro, conta che siano uguali). Non la chiedono di continuo:
  la confrontano all'accensione, quando apri e quando chiudi la finestra e
  quando il server torna dopo un aggiornamento (tengono aperta una richiesta
  sola, e il server li avvisa quando si riavvia); in **Impostazioni →
  Versione** c'è anche **Allinea adesso**. Se il server non ha il pacchetto per
  quel sistema e la sua versione non è su GitHub (una versione di prova), il
  client **propone l'ultima versione ufficiale**, solo se è più nuova della sua:
  un avviso, una riga in Dispositivi e il pulsante **Aggiorna** in Impostazioni.
  In alternativa si mette il setup sul server, in
  `/var/lib/lanusb/updates/VERSIONE/LanUSB-Setup-VERSIONE-x64.exe`, e si riavvia
  LanUSB (`sudo systemctl restart lanusb`): i client lo prendono da lì. Se è diversa scaricano il pacchetto **dal server** in rete locale (non
  serve internet), verificano l'impronta, lo installano senza finestre; il
  servizio si riavvia e l'agente aperto si rilancia da solo con la nuova
  versione entro pochi secondi.
* Su Windows l'installer avviato dall'aggiornamento si rilancia subito come
  attività pianificata temporanea (`LanUSB-Aggiornamento`, si cancella da
  sola): così non viene chiuso insieme al servizio che ferma. Fino alla
  0.3.3 succedeva proprio questo e l'aggiornamento non arrivava in fondo.
  La correzione sta nell'installer nuovo, quindi anche un PC con la 0.3.1 o
  la 0.3.3 passa da solo alla 0.3.4 (al prossimo controllo, o subito con
  «Controlla adesso» nella pagina Aggiornamenti).
* Una **versione di prova** può essere più avanti dell'ultima ufficiale: la pagina
  Aggiornamenti lo dice e offre «Torna alla … ufficiale». Prima salva un backup
  completo delle impostazioni (cartella `backups` nei dati del server), poi
  scarica e verifica il pacchetto ufficiale; i client seguono il server. Da sola
  LanUSB non torna mai indietro.
* Dopo ogni aggiornamento si rifà la configurazione del sistema con il
  ruolo salvato (`lanusb system setup` senza `--role`): firewall e
  programmi necessari introdotti dalla nuova versione arrivano anche a chi
  aggiorna.
* Repository **privato**: serve un token GitHub *fine-grained* in sola
  lettura ("Contents: Read-only" su questo repository), salvato solo sul
  server in un file leggibile solo dagli amministratori e mai mostrato
  dalle API: `lanusb update settings --token github_pat_…`. Con il
  repository **pubblico** il token non serve.

Comandi sul server: `lanusb update status`, `lanusb update check`,
`lanusb update install`, `lanusb update settings --enabled false`,
`--ask true`, `--every-hours 12`, `--anytime true`.
