#!/usr/bin/env python3
"""Funzioni di Windows che un eseguibile chiede già all'avvio.

Se ne manca una, Windows non lo apre proprio («Impossibile trovare il punto di
ingresso…»), e Wine non se ne accorge: è successo alla 0.4.25. L'elenco di
quelle controllate è in importazioni.txt: una nuova va prima cercata nella
documentazione (da che Windows esiste, in quale libreria) e poi aggiunta con
    importazioni.py --aggiorna file.exe…
Con --base (in CI, dove il compilatore è un altro e l'elenco cambia) si guarda
solo quello che su un Windows appena installato non c'è.
"""
import struct
import sys
from pathlib import Path

LIST = Path(__file__).with_name("importazioni.txt")
# La comctl32 che si ha senza chiedere la 6 nel manifesto: di queste solo le storiche.
OLD_COMCTL = {"InitCommonControls", "InitCommonControlsEx", "ImageList_Create", "ImageList_Destroy", "ImageList_Add"}


def imports(path):
    b = Path(path).read_bytes()
    pe = struct.unpack_from("<I", b, 0x3C)[0]
    assert b[pe:pe + 4] == b"PE\0\0", f"{path}: non è un eseguibile"
    nsec, opt = struct.unpack_from("<H", b, pe + 6)[0], struct.unpack_from("<H", b, pe + 20)[0]
    o = pe + 24
    wide = struct.unpack_from("<H", b, o)[0] == 0x20B
    rva = struct.unpack_from("<I", b, o + (112 if wide else 96) + 8)[0]
    secs = [struct.unpack_from("<IIII", b, o + opt + 40 * i + 8) for i in range(nsec)]

    def at(r):
        for vs, va, rs, raw in secs:
            if va <= r < va + max(vs, rs):
                return raw + r - va
        raise ValueError(hex(r))

    def text(p):
        return b[p:b.index(b"\0", p)].decode("ascii", "replace")

    out, d, size = set(), at(rva), 8 if wide else 4
    while True:
        names, _, _, dll, first = struct.unpack_from("<IIIII", b, d)
        if not dll:
            return out
        lib, t = text(at(dll)).lower(), at(names or first)
        while v := int.from_bytes(b[t:t + size], "little"):
            out.add((lib, f"#{v & 0xFFFF}" if v >> (size * 8 - 1) else text(at(v & 0x7FFFFFFF) + 2)))
            t += size
        d += 20


def main(args):
    update, base = args[:1] == ["--aggiorna"], args[:1] == ["--base"]
    known = {tuple(x.split()) for x in LIST.read_text().splitlines() if x and x[0] != "#"} if LIST.exists() else set()
    found, bad = set(), 0
    for f in args[1 if update or base else 0:]:
        for lib, name in sorted(imports(f)):
            found.add((lib, name))
            if lib == "comctl32.dll" and name not in OLD_COMCTL:
                print(f"{f}: {name} c'è solo nella comctl32 6: senza manifesto il programma non parte")
                bad += 1
            elif lib.startswith(("vcruntime", "msvcp")):
                print(f"{f}: chiede {lib}, che su un Windows appena installato non c'è")
                bad += 1
            elif not update and not base and (lib, name) not in known:
                print(f"{f}: {lib} {name}: nuova, da controllare")
                bad += 1
    if bad:
        return print(f"Importazioni: {bad} problemi.") or 1
    if update:
        LIST.write_text("# Funzioni di Windows chieste all'avvio, già controllate (importazioni.py).\n" + "".join(f"{a} {b}\n" for a, b in sorted(known | found)))
    print("Importazioni: OK.")
    return 0


sys.exit(main(sys.argv[1:]))
