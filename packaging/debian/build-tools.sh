#!/bin/sh
# I programmi che LanUSB usa su Debian (ffmpeg, usbip, Xvfb, xdotool…), in
# una copia privata con le loro librerie: il .deb si installa senza Internet
# e un aggiornamento del sistema non li cambia. Presi da Debian 13.
#   build-tools.sh <cartella di uscita>   (serve docker)
# PLATFORM=linux/arm/v7 per un'architettura diversa da quella del PC (con
# qemu); DOCKER_ARGS per opzioni in più (per esempio «--network host»).
#
# Cosa c'è, dentro /usr/lib/lanusb:
#   bin/    usati sempre al posto di quelli del sistema
#   extra/  usati solo se il sistema non ha i suoi (scanner e stampanti: i
#           driver dei produttori si agganciano a quelli del sistema)
#   lib/    librerie; la libc resta quella del sistema (compatibile in avanti)
set -eu
OUT=$(realpath -m "$1")
rm -rf "$OUT"; mkdir -p "$OUT"
# shellcheck disable=SC2086
docker run --rm -i ${PLATFORM:+--platform "$PLATFORM"} ${DOCKER_ARGS:-} -v "$OUT:/out" -e UID_GID="$(id -u):$(id -g)" debian:trixie sh -eu <<'INNER'
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends patchelf ffmpeg usbip xdotool xvfb x11-xkb-utils xkb-data \
    sane-utils sane-airscan cups-client libnotify-bin xdg-user-dirs cifs-utils gphoto2 > /tmp/apt.log 2>&1 || { tail -20 /tmp/apt.log; exit 1; }
mkdir -p /out/bin /out/extra /out/lib /out/sane /out/doc
USED=/tmp/used; : > "$USED"
SYSLIB=/usr/lib/$(dpkg-architecture -qDEB_HOST_MULTIARCH 2>/dev/null || (. /etc/os-release; dirname "$(ls -d /usr/lib/*/libc.so.6)" | xargs basename))

# Librerie di un programma, escluse quelle della libc (devono essere quelle
# del sistema, insieme al suo ld.so).
libs() {
    ldd "$1" 2>/dev/null | awk '$2 == "=>" && $3 ~ /^\// { print $3 }' |
        grep -Ev '/(libc|libm|libdl|libpthread|librt|libresolv|libutil|libnsl|libanl|libmvec|ld-linux[^/]*)\.so'
}
bring() { # <file> <cartella>: il programma e le sue librerie
    install -m755 "$(readlink -f "$1")" "$2/$(basename "$1")"
    echo "$1" >> "$USED"
    libs "$1" | while read -r l; do
        [ -e "/out/lib/$(basename "$l")" ] || { install -m644 "$(readlink -f "$l")" "/out/lib/$(basename "$l")"; echo "$l" >> "$USED"; }
    done
}
for p in ffmpeg usbip usbipd xdotool Xvfb xkbcomp; do bring "$(command -v $p || echo /usr/sbin/$p)" /out/bin; done
for p in scanimage lp lpstat lpoptions cancel cupsenable cupsdisable notify-send mount.cifs; do bring "$(command -v $p || echo /usr/sbin/$p)" /out/extra; done
install -m755 /usr/bin/xdg-user-dir /out/extra/; echo /usr/bin/xdg-user-dir >> "$USED"

# Xvfb: tastiere nella copia privata.
mkdir -p /out/xkb; cp -rL /usr/share/X11/xkb/. /out/xkb/; echo /usr/share/X11/xkb/rules/evdev >> "$USED"
mv /out/bin/Xvfb /out/bin/Xvfb.bin
printf '#!/bin/sh\nexec /usr/lib/lanusb/bin/Xvfb.bin -xkbdir /usr/lib/lanusb/xkb "$@"\n' > /out/bin/Xvfb

# Scanner: i driver di SANE con le loro impostazioni.
for b in "$SYSLIB"/sane/libsane-*.so.1; do bring "$b" /out/sane; done
mkdir -p /out/sane.d; cp -rL /etc/sane.d/. /out/sane.d/
mv /out/extra/scanimage /out/extra/scanimage.bin
# SNMP (scanner di rete): niente avvisi sulle MIB e niente file fuori dalla
# cartella di LanUSB.
printf '#!/bin/sh\nexport LD_LIBRARY_PATH=/usr/lib/lanusb/sane SANE_CONFIG_DIR=/usr/lib/lanusb/sane.d: MIBS= SNMP_PERSISTENT_DIR=/var/lib/lanusb/snmp\nexec /usr/lib/lanusb/extra/scanimage.bin "$@"\n' > /out/extra/scanimage
chmod 755 /out/bin/Xvfb /out/extra/scanimage

# Fotocamere: gphoto2 con i suoi driver.
bring /usr/bin/gphoto2 /out/bin
mkdir -p /out/gphoto2/camera /out/gphoto2/port
for b in "$SYSLIB"/libgphoto2/*/*.so; do bring "$b" /out/gphoto2/camera; done
for b in "$SYSLIB"/libgphoto2_port/*/*.so; do bring "$b" /out/gphoto2/port; done
mv /out/bin/gphoto2 /out/bin/gphoto2.bin
printf '#!/bin/sh\nexport CAMLIBS=/usr/lib/lanusb/gphoto2/camera IOLIBS=/usr/lib/lanusb/gphoto2/port\nexec /usr/lib/lanusb/bin/gphoto2.bin "$@"\n' > /out/bin/gphoto2
chmod 755 /out/bin/gphoto2

# Ognuno cerca le librerie accanto a sé, mai in quelle del sistema.
for f in /out/bin/* /out/extra/* /out/sane/*.so*; do
    case "$(head -c4 "$f" | od -An -tx1 | tr -d ' ')" in 7f454c46) patchelf --set-rpath '$ORIGIN/../lib' "$f" ;; esac
done
for f in /out/gphoto2/*/*.so; do patchelf --set-rpath '$ORIGIN/../../lib' "$f"; done
for f in /out/lib/*; do patchelf --set-rpath '$ORIGIN' "$f"; done

# Versioni, licenze e dove trovare i sorgenti di ogni pacchetto.
{
    echo "Programmi inclusi in LanUSB, presi senza modifiche al codice da Debian 13."
    echo "Sorgenti: https://snapshot.debian.org/package/<sorgente>/<versione>/"
    echo
    printf '%-28s %-34s %s\n' "PACCHETTO" "VERSIONE" "SORGENTE"
    while read -r f; do dpkg -S "$f" 2>/dev/null || dpkg -S "$(readlink -f "$f")" 2>/dev/null || dpkg -S "$(readlink -f "$f" | sed 's#^/usr/lib#/lib#')" 2>/dev/null || echo "SENZA PACCHETTO $f" >&2
    done < "$USED" | grep -v '^diversion' | sed 's/:.*//' | tr -d ' ' | tr ',' '\n' | sort -u | while read -r p; do
        dpkg-query -W -f='${binary:Package}|${Version}|${source:Package} ${source:Version}\n' "$p" | head -1 | awk -F'|' '{ sub(/:.*/, "", $1); printf "%-28s %-34s %s\n", $1, $2, $3 }'
        [ -e "/usr/share/doc/$p/copyright" ] && cp -L "/usr/share/doc/$p/copyright" "/out/doc/$p.txt"
    done
} > /out/VERSIONI.txt
mkdir -p /out/doc/testi; cp -L /usr/share/common-licenses/* /out/doc/testi/
chown -R "$UID_GID" /out
INNER
echo "$(find "$OUT/lib" -type f | wc -l) librerie, $(du -sh "$OUT" | cut -f1)"
