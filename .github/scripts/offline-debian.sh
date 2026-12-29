#!/bin/bash
# Debian 13 pulito e SENZA RETE: installa il solo .deb, prova davvero i
# programmi inclusi, lo aggiorna con il comando degli aggiornamenti
# automatici, lo disinstalla e controlla che il sistema sia come prima.
#   offline-debian.sh <lanusb_X_ARCH.deb>   (DOCKER_ARGS solo per preparare)
set -euo pipefail
deb=$(realpath "$1"); name="lanusb-prova-$$"
# Un Debian vero ha systemd: l'immagine minima no. Solo qui serve la rete.
# shellcheck disable=SC2086
docker run --name "$name" ${DOCKER_ARGS:-} debian:trixie sh -ec 'apt-get update -qq; apt-get install -y -qq --no-install-recommends systemd >/dev/null 2>&1; rm -rf /var/lib/apt/lists/*'
docker commit "$name" "$name" >/dev/null; docker rm "$name" >/dev/null
trap 'docker rmi -f "$name" >/dev/null' EXIT
docker run --rm -i --network none --tmpfs /tmp:exec -v "$deb:/lanusb.deb:ro" "$name" bash -eu <<'INNER'
export DEBIAN_FRONTEND=noninteractive
ok() { echo "ok   $1"; }
no() { echo "✗ $1"; exit 1; }
dpkg-query -W -f='${Package} ${Version}\n' | sort > /tmp/prima.txt
elenco() { find /etc /usr /var/lib -xdev \( -path /var/lib/dpkg -o -path /var/lib/apt -o -path /var/lib/systemd -o -path /usr/share/man \) -prune -o -print | sort; }
elenco > /tmp/file-prima.txt
cp /lanusb.deb /tmp/l.deb
apt-get install -y /tmp/l.deb >/tmp/i.txt 2>&1 || { tail -20 /tmp/i.txt; no "installazione"; }
[ "$(dpkg-query -W -f='${Package}\n' | sort | comm -13 <(cut -d' ' -f1 /tmp/prima.txt) -)" = lanusb ] || no "installati altri pacchetti"
ok "installato senza rete, nessun altro pacchetto"

# Tutte le librerie si trovano, e nessuna copia privata manca.
R=/usr/lib/lanusb
miss=$(for f in $R/bin/* $R/extra/* $R/lib/* $R/sane/*.so* $R/gphoto2/*/*.so; do ldd "$f" 2>/dev/null | grep 'not found' | sed "s#^#$f#"; done || true)
[ -z "$miss" ] || no "librerie mancanti: $miss"
ok "librerie complete"
export PATH="$R/bin:$PATH:$R/extra"
lanusb --version
$R/bin/usbip version 2>&1 | grep -q usbip || no usbip
$R/bin/usbipd --version 2>&1 | grep -q usbip || no usbipd
ok "usbip e usbipd"
for e in libx264 libx265 mjpeg h264_vaapi h264_nvenc; do ffmpeg -hide_banner -encoders 2>/dev/null | grep -q " $e " || no "ffmpeg senza $e"; done
for d in x11grab v4l2 pulse alsa; do ffmpeg -hide_banner -devices 2>/dev/null | grep -q "$d" || no "ffmpeg senza $d"; done
ffmpeg -loglevel error -f lavfi -i testsrc2=s=640x360:d=1 -c:v libx264 /tmp/v.mp4 && ffmpeg -loglevel error -i /tmp/v.mp4 -f null - || no "ffmpeg non codifica"
ok "ffmpeg codifica e decodifica"
Xvfb :90 -screen 0 640x480x24 -nolisten tcp -noreset 2>/tmp/x.txt & X=$!
for _ in $(seq 50); do [ -e /tmp/.X11-unix/X90 ] && break; sleep .1; done
DISPLAY=:90 xdotool mousemove 100 120; pos=$(DISPLAY=:90 xdotool getmouselocation); case "$pos" in x:100\ y:120*) ;; *) no "xdotool: $pos" ;; esac
DISPLAY=:90 xdotool key a || no "tastiera"
ffmpeg -loglevel error -f x11grab -video_size 640x480 -i :90 -frames:v 1 -y /tmp/s.png; [ -s /tmp/s.png ] || no x11grab
kill $X; ! grep -qi "could not invoke\|failed to compile" /tmp/x.txt || { cat /tmp/x.txt; no "tastiera di Xvfb"; }
ok "schermo nascosto con mouse, tastiera e cattura"
sed -i 's/^#test/test/' $R/sane.d/dll.conf; scanimage -L | grep -q "test:0" || no scanimage
scanimage -d test:0 --format=png > /tmp/scan.png 2>/dev/null; [ -s /tmp/scan.png ] || no "scansione"
[ "$(ls $R/sane | wc -l)" -gt 60 ] || no "driver degli scanner"
ok "scanner (dispositivo di prova)"
[ "$(gphoto2 --list-cameras | wc -l)" -gt 1000 ] || no gphoto2
gphoto2 --list-ports | grep -q usb || no "gphoto2 senza porte USB"
ok "gphoto2: $(gphoto2 --list-cameras | wc -l) fotocamere"
for c in lp lpstat notify-send mount.cifs xdg-user-dir; do command -v $c >/dev/null || no $c; done
[ -f /usr/share/doc/lanusb/VERSIONI.txt ] && [ -f /usr/share/doc/lanusb/doc/ffmpeg.txt ] || no "licenze"
lanusb doctor 2>/dev/null | grep -E "ffmpeg|Xvfb|xdotool|usbip |gphoto2" | head

# Aggiornamento automatico senza rete (stesso comando di update.rs).
sh -c 'apt-get install -y --reinstall --allow-downgrades --no-install-recommends -o DPkg::Lock::Timeout=300 "$1" || dpkg -i "$1"' sh /tmp/l.deb >/tmp/u.txt 2>&1 || { tail -20 /tmp/u.txt; no aggiornamento; }
ok "aggiornato senza rete"

sh /usr/share/lanusb/disinstalla.sh > /tmp/d.txt 2>&1 || { tail -20 /tmp/d.txt; no disinstallazione; }
dpkg-query -W -f='${Package} ${Version}\n' | sort | diff /tmp/prima.txt - || no "pacchetti cambiati"
elenco | diff /tmp/file-prima.txt - > /tmp/diff.txt || { cat /tmp/diff.txt; no "file rimasti o spariti"; }
ok "disinstallato: pacchetti e file come prima"
echo "TUTTO OK"
INNER
