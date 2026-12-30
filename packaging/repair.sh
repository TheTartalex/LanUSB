#!/bin/sh
# Ripara LanUSB: scarica da GitHub l'ultima versione pubblicata, ne controlla
# l'impronta SHA-256 e la installa sopra. Ruolo e impostazioni restano.
#   Debian e derivati:  lanusb-repair
#   Mac:                doppio clic su repair.command, dentro LanUSB.app
set -eu
FROM="https://github.com/TheTartalex/USB_SHARE_ON_LAN/releases/latest/download"

say() { case "${LANGUAGE:-${LC_ALL:-${LANG:-}}}" in it*) echo "$1" ;; *) echo "$2" ;; esac; }
die() { say "$1" "$2" >&2; exit 1; }

# Riprende da dove era arrivato: GitHub ogni tanto chiude la connessione a metà.
fetch() {
    n=1
    while :; do
        if command -v curl >/dev/null 2>&1; then curl -fL --connect-timeout 20 -C - --progress-bar -o "$2" "$1" && return
        elif command -v wget >/dev/null 2>&1; then wget -q -c -T 20 -O "$2" "$1" && return
        else die "Serve curl o wget." "curl or wget is needed."; fi
        [ "$n" -lt 5 ] || die "Non riesco a scaricare da GitHub: controlla Internet e riprova." "Cannot download from GitHub: check the Internet connection and try again."
        sleep $((n * 3)); n=$((n + 1))
    done
}

# Tutto dentro una funzione: l'installazione riscrive anche questo file.
main() {
    MAC=""; [ "$(uname -s)" != Darwin ] || MAC=1
    if [ "$(id -u)" -ne 0 ]; then
        # La password la chiede il sistema: installare vuole l'amministratore.
        if [ -z "$MAC" ] && [ ! -t 0 ] && command -v pkexec >/dev/null 2>&1; then exec pkexec env "LANG=${LANG:-}" /bin/sh "$0"; fi
        exec sudo LANG="${LANG:-}" /bin/sh "$0"
    fi
    if [ -n "$MAC" ]; then
        PATTERN='LanUSB-[0-9][0-9.]*-macos\.pkg'
    else
        command -v dpkg >/dev/null 2>&1 || die "Serve un sistema Debian o derivato." "A Debian-based system is needed."
        PATTERN="lanusb_[0-9][0-9.]*_$(dpkg --print-architecture)\\.deb"
    fi
    TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
    say "Cerco l'ultima versione di LanUSB…" "Looking for the latest LanUSB…"
    fetch "$FROM/SHA256SUMS.txt" "$TMP/SHA256SUMS.txt"
    LINE="$(grep -E "^[0-9a-fA-F]{64} [ *]$PATTERN\$" "$TMP/SHA256SUMS.txt" | head -n1 || true)"
    [ -n "$LINE" ] || die "Nell'ultima versione non c'è un pacchetto per questo sistema." "The latest version has no package for this system."
    FILE="$(echo "$LINE" | cut -c67-)"
    say "Scarico $FILE…" "Downloading $FILE…"
    fetch "$FROM/$FILE" "$TMP/$FILE"
    if [ -n "$MAC" ]; then HAVE="$(shasum -a 256 "$TMP/$FILE" | cut -c1-64)"; else HAVE="$(sha256sum "$TMP/$FILE" | cut -c1-64)"; fi
    [ "$HAVE" = "$(echo "$LINE" | cut -c1-64 | tr 'A-F' 'a-f')" ] || die "Il file scaricato non è quello pubblicato: non lo installo." "The downloaded file is not the published one: not installing it."
    say "Installo: le impostazioni restano…" "Installing: your settings are kept…"
    if [ -n "$MAC" ]; then
        installer -pkg "$TMP/$FILE" -target /
    else
        # Il pacchetto si legge anche dall'utente «_apt», senza avvisi.
        chmod 755 "$TMP"; chmod 644 "$TMP/$FILE"
        export DEBIAN_FRONTEND=noninteractive
        # Un'installazione lasciata a metà si completa prima.
        dpkg --configure -a >/dev/null 2>&1 || true
        apt-get install -y --reinstall --allow-downgrades -o Dpkg::Options::=--force-confold "$TMP/$FILE"
    fi
    say "Fatto: LanUSB è di nuovo a posto." "Done: LanUSB is back in order."
}
main "$@"; exit
