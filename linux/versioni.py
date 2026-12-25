#!/usr/bin/env python3
"""Fa partire un programma compilato qui anche dove glibc è più vecchia.

Uso: versioni.py 2.38 file...

Chi compila su un sistema aggiornato si lega alle ultime versioni delle funzioni: `acosf` di glibc 2.43, per
esempio, anche se quella di sempre c'è ancora e fa lo stesso conto. Qui il file torna a chiedere quella di sempre.
Se una funzione prima non c'era si ferma con un errore: vuol dire che serve compilare su un sistema più vecchio.
"""
import struct
import subprocess
import sys

WEAK = 2


def number(version):
    return tuple(int(n) for n in version.removeprefix("GLIBC_").split("."))


def is_glibc(name):
    return name.startswith("GLIBC_") and name[6:].replace(".", "").isdigit()


def elf_hash(name):
    h = 0
    for c in name.encode():
        h = (h << 4) + c
        high = h & 0xF0000000
        h = (h ^ (high >> 24)) & ~high
    return h & 0xFFFFFFFF


class Elf:
    def __init__(self, path):
        with open(path, "rb") as file:
            self.data = bytearray(file.read())
        if self.data[:6] != b"\x7fELF\x02\x01":
            sys.exit(f"{path}: non è un ELF a 64 bit")
        at, = struct.unpack_from("<Q", self.data, 40)
        size, count, names = struct.unpack_from("<HHH", self.data, 58)
        heads = [struct.unpack_from("<IIQQQQIIQQ", self.data, at + i * size) for i in range(count)]
        text = heads[names][4]
        self.parts = {self.text(text + h[0]): (h[4], h[5], h[7]) for h in heads}

    def text(self, at):
        return self.data[at : self.data.index(0, at)].decode()

    def symbols(self):
        """Nome, se è debole, se è definito qui, e il numero della sua versione."""
        (table, size, _), (strings, _, _), (versions, _, _) = (self.parts[n] for n in (".dynsym", ".dynstr", ".gnu.version"))
        for i in range(size // 24):
            name, info, _, section = struct.unpack_from("<IBBH", self.data, table + i * 24)
            index, = struct.unpack_from("<H", self.data, versions + i * 2)
            yield self.text(strings + name), info >> 4 == 2, section != 0, index & 0x7FFF

    def needs(self):
        """Libreria, versione, il suo numero e dove sta scritta."""
        strings = self.parts[".dynstr"][0]
        at, _, count = self.parts.get(".gnu.version_r", (0, 0, 0))
        for _ in range(count):
            _, inside, library, first, step = struct.unpack_from("<HHIII", self.data, at)
            here = at + first
            for _ in range(inside):
                _, _, index, name, after = struct.unpack_from("<IHHII", self.data, here)
                yield self.text(strings + library), self.text(strings + name), index, here
                here += after
            at += step

    def offers(self):
        """Le versioni in cui questa libreria dà ogni funzione."""
        strings = self.parts[".dynstr"][0]
        at, _, count = self.parts[".gnu.version_d"]
        names, found = {}, {}
        for _ in range(count):
            _, _, index, _, _, first, step = struct.unpack_from("<HHHHIII", self.data, at)
            names[index] = self.text(strings + struct.unpack_from("<I", self.data, at + first)[0])
            at += step
        for name, _, here, index in self.symbols():
            if here and is_glibc(names.get(index, "")):
                found.setdefault(name, set()).add(names[index])
        return found


def lower(path, limit):
    elf = Elf(path)
    strings, size, _ = elf.parts[".dynstr"]
    for library, version, index, at in list(elf.needs()):
        if not is_glibc(version) or number(version) <= limit:
            continue
        wanted = [(name, weak) for name, weak, here, i in elf.symbols() if i == index and not here]
        if all(weak for _, weak in wanted):
            # Il programma se la cava senza: basta che non sia obbligatoria.
            struct.pack_into("<H", elf.data, at + 4, WEAK)
            continue
        ask = ["gcc", f"-print-file-name={library}"]
        offers = Elf(subprocess.run(ask, capture_output=True, text=True, check=True).stdout.strip()).offers()
        old = set.intersection(*({v for v in offers.get(name, ()) if number(v) <= limit} for name, _ in wanted))
        names = ", ".join(name for name, _ in wanted)
        if not old:
            sys.exit(f"{path}: non hanno tutte una versione più vecchia di {version}: {names}")
        best = max(old, key=number)
        place = elf.data.find(b"\0" + best.encode() + b"\0", strings, strings + size)
        if place < 0:
            sys.exit(f"{path}: manca il nome {best}")
        struct.pack_into("<I", elf.data, at, elf_hash(best))
        struct.pack_into("<I", elf.data, at + 8, place + 1 - strings)
        print(f"{path.rsplit('/', 1)[-1]}: {names}: {version} -> {best}")
    with open(path, "r+b") as file:
        file.write(elf.data)


if __name__ == "__main__":
    for one in sys.argv[2:]:
        lower(one, number(sys.argv[1]))
