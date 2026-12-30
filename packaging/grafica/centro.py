#!/usr/bin/env python3
"""Centra i modellini: misura dove cade ogni immagine ferma di gui/m3 (senza
l'ombra) e scrive in gui/models.js di quanto spostarla, in percentuale.
Da rilanciare dopo modelli.py:  python3 packaging/grafica/centro.py
"""
import pathlib
import re

from PIL import Image

GUI = pathlib.Path(__file__).parents[2] / "crates/lanusb/gui"
rows = []
for f in sorted((GUI / "m3").glob("*.webp")):
    if f.stem.endswith("-giro"):
        continue
    im = Image.open(f).convert("RGBA")
    a, b, c, d = im.getchannel("A").point(lambda v: 255 if v >= 200 else 0).getbbox()
    w, h = im.size
    x, y = (round((0.5 - (p + q) / 2 / s) * 100, 1) for p, q, s in ((a, c, w), (b, d, h)))
    rows.append(f"{f.stem} {x:g} {y:g}")
js = GUI / "models.js"
s, n = re.subn(r"(const CENTER = ')[^']*(')", lambda m: m[1] + ",".join(rows) + m[2], js.read_text(encoding="utf-8"))
assert n == 1, "CENTER non trovato in models.js"
js.write_text(s, encoding="utf-8")
print(len(rows), "modellini centrati")
