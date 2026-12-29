#!/bin/sh
# Crea il pacchetto Debian: build-deb.sh <eseguibile lanusb> <versione> <amd64|arm64|armhf> <cartella di uscita> <programmi inclusi>
# L'ultimo è la cartella fatta da build-tools.sh per la stessa architettura.
set -eu
BIN="$1"; VERSION="$2"; ARCH="$3"; OUT="$4"; TOOLS="$5"
[ -x "$TOOLS/bin/ffmpeg" ] || { echo "Mancano i programmi inclusi in $TOOLS: prima build-tools.sh" >&2; exit 1; }
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT

install -Dm755 "$BIN" "$STAGE/usr/bin/lanusb"
install -Dm644 "$HERE/files/lanusb.service" "$STAGE/usr/lib/systemd/system/lanusb.service"
install -Dm644 "$HERE/files/lanusb-usbipd.service" "$STAGE/usr/lib/systemd/system/lanusb-usbipd.service"
install -Dm644 "$HERE/files/lanusb-agent.service" "$STAGE/usr/lib/systemd/user/lanusb-agent.service"
# Agente attivo per tutti gli utenti con sessione grafica (file del pacchetto: sparisce con lui).
mkdir -p "$STAGE/usr/lib/systemd/user/graphical-session.target.wants"
ln -s ../lanusb-agent.service "$STAGE/usr/lib/systemd/user/graphical-session.target.wants/lanusb-agent.service"
install -Dm644 "$ROOT/assets/icon/png/lanusb-256.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/lanusb.png"
install -Dm755 "$HERE/files/disinstalla.sh" "$STAGE/usr/share/lanusb/disinstalla.sh"
install -Dm755 "$ROOT/packaging/repair.sh" "$STAGE/usr/bin/lanusb-repair"
# LanUSB nell'elenco delle applicazioni (dalla 0.4.2: senza, su GNOME non
# c'era modo di aprirlo). Stesso nome del file che l'agente scrive per utente
# in ~/.local/share/applications, così le due voci non si doppiano. Icona sul
# desktop e «Stampa con LanUSB» si scelgono per utente in Impostazioni.
install -Dm644 "$HERE/files/lanusb-lanusb.desktop" "$STAGE/usr/share/applications/lanusb-lanusb.desktop"
install -Dm644 "$ROOT/packaging/windows/license.txt" "$STAGE/usr/share/doc/lanusb/copyright"
install -Dm644 "$ROOT/packaging/windows/third-party.txt" "$STAGE/usr/share/doc/lanusb/LICENZE-TERZE-PARTI.txt"

# Programmi inclusi (copia privata, con le loro librerie e licenze).
mkdir -p "$STAGE/usr/lib/lanusb"
cp -r "$TOOLS/." "$STAGE/usr/lib/lanusb/"
mv "$STAGE/usr/lib/lanusb/doc" "$STAGE/usr/lib/lanusb/VERSIONI.txt" "$STAGE/usr/share/doc/lanusb/"

mkdir -p "$STAGE/DEBIAN"
sed -e "s/@VERSION@/$VERSION/" -e "s/@ARCH@/$ARCH/" "$HERE/control.in" > "$STAGE/DEBIAN/control"
echo "Installed-Size: $(du -sk "$STAGE/usr" | cut -f1)" >> "$STAGE/DEBIAN/control"
install -m644 "$HERE/templates" "$STAGE/DEBIAN/templates"
for s in config postinst prerm postrm; do install -m755 "$HERE/$s" "$STAGE/DEBIAN/$s"; done

mkdir -p "$OUT"
dpkg-deb --root-owner-group -Zxz -z9 --build "$STAGE" "$OUT/lanusb_${VERSION}_${ARCH}.deb"
