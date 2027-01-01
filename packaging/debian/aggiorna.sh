#!/bin/sh
# Aggiornamento automatico su Debian: lo avvia LanUSB con systemd-run, fuori
# dal suo servizio (che qui viene riavviato).
#   aggiorna.sh <pacchetto nuovo> [pacchetto della versione di prima]
# Il pacchetto ha già tutto dentro: niente rete e niente programmi in più. Se
# apt si rifiuta (un altro pacchetto del PC è rimasto a metà), lo installa
# dpkg da solo. Se poi il servizio non risponde si rimette quello di prima.
export DEBIAN_FRONTEND=noninteractive
put() {
    apt-get install -y --allow-downgrades --no-install-recommends -o DPkg::Lock::Timeout=300 "$1" || dpkg -i "$1"
}

systemctl -q is-active lanusb.service && up=1 || up=0
put "$1" || {
    # Rimasto a metà: si finisce, o si torna a quello di prima.
    dpkg --configure -a || true
    if [ "$(dpkg-query -W -f '${Version}' lanusb 2>/dev/null)" != "$(dpkg-deb -f "$1" Version)" ] && [ -f "$2" ]; then put "$2"; fi
    exit 1
}
# Un LanUSB più vecchio della 0.5.1 non sa dire se risponde: ci si ferma qui.
[ "$up" = 1 ] && lanusb system health --help >/dev/null 2>&1 || exit 0
lanusb system health --wait 90 && exit 0
echo "LanUSB $(dpkg-deb -f "$1" Version) non risponde" >&2
[ -f "$2" ] || { systemctl restart lanusb.service; exit 1; }
# Scritto prima di tornare indietro: lo fa il programma nuovo, che sa come.
lanusb system attempt --failed start || true
put "$2"
systemctl reset-failed lanusb.service 2>/dev/null || true
systemctl restart lanusb.service
exit 1
