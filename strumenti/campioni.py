#!/usr/bin/env python3
"""Legge i campioni di `consumi`: chi usa il processore, thread per thread.  campioni.py FILE… [-n RIGHE]"""
import bisect, collections, re, subprocess, sys


def simboli(file, dinamici):
    fuori = subprocess.run(["nm", "-C", "--defined-only", "-n", *(["-D"] if dinamici else []), file], capture_output=True, text=True).stdout
    righe = [r.split(" ", 2) for r in fuori.splitlines()]
    return [(int(r[0], 16), r[2]) for r in righe if len(r) == 3 and r[1] in "tTwWiuV"]


def carica(file):
    mappe, campioni = open(file).read().split("---\n")
    pezzi = []
    for r in mappe.splitlines():
        p = r.split(None, 5)
        if "x" in p[1]:
            a, b = (int(x, 16) for x in p[0].split("-"))
            pezzi.append((a, b, int(p[2], 16), p[5] if len(p) > 5 else "?"))
    return pezzi, [[int(x, 16) for x in r.split()] for r in campioni.splitlines()]


TAVOLE, SPOSTI = {}, {}


def sposto(file):
    """Differenza tra posto nel file e indirizzo del simbolo, dal pezzo eseguibile."""
    if file not in SPOSTI:
        t = subprocess.run(["readelf", "-lW", file], capture_output=True, text=True).stdout
        SPOSTI[file] = [(int(o, 16), int(v, 16), int(s, 16)) for o, v, s in re.findall(r"LOAD\s+(0x\w+)\s+(0x\w+)\s+0x\w+\s+(0x\w+)\s+0x\w+\s+R E", t)]
    return SPOSTI[file]


def nome(pezzi, indirizzo):
    for a, b, o, file in pezzi:
        if a <= indirizzo < b:
            corto = file.rsplit("/", 1)[-1]
            if not file.startswith("/"):
                return corto
            posto = indirizzo - a + o
            for fo, va, n in sposto(file):
                if fo <= posto < fo + n:
                    posto += va - fo
                    break
            if file not in TAVOLE:
                TAVOLE[file] = simboli(file, False) or simboli(file, True)
            t = TAVOLE[file]
            i = bisect.bisect_right(t, (posto, "\uffff")) - 1
            return (t[i][1] if i >= 0 and corto.startswith(("consumi", "kalulu")) else f"{corto}: {t[i][1] if i >= 0 else hex(posto)}")
    return "?"


def pulito(n):
    n = re.sub(r"::h[0-9a-f]{16}$", "", n)
    return n if len(n) < 150 else n[:150] + "…"


def di_chi(campioni, noto, righe):
    """La memoria ancora occupata, per funzione di Kalulu o di Slint più vicina."""
    totale, vicini = sum(c[0] for c in campioni), collections.Counter()
    for c in campioni:
        pila = [n for n in (noto(x - 1) for x in c[4:]) if not re.search(r"keeper|alloc::|__rust|raw_vec|hashbrown|^core::|^std::|clone_from|Vec<", n)]
        vicini[" < ".join(n[:70] for n in pila[:4])] += c[0]
    print(f"   {totale / 1024:.0f} MB campionati")
    for n, v in vicini.most_common(righe):
        print(f"   {v / 1024:6.1f} MB  {n}")


def main():
    righe = 14
    files = sys.argv[1:]
    if "-n" in files:
        i = files.index("-n")
        righe = int(files[i + 1])
        del files[i:i + 2]
    for file in files:
        pezzi, campioni = carica(file)
        print(f"=== {file.rsplit('/', 1)[-1]}: {len(campioni)} campioni (2 ms di processore l'uno)")
        memo = {}
        noto = lambda x: memo.setdefault(x, pulito(nome(pezzi, x)))
        if file.endswith(".memoria"):
            di_chi(campioni, noto, righe)
            continue
        fili = collections.defaultdict(list)
        for c in campioni:
            fili[c[0]].append([noto(x - 1) for x in c[3:]])
        for filo, pile in sorted(fili.items(), key=lambda f: -len(f[1]))[:7]:
            quota = len(pile) / max(1, len(campioni))
            if quota < 0.02:
                continue
            soli = collections.Counter(p[0] for p in pile if p)
            dentro = collections.Counter(n for p in pile for n in set(p))
            print(f"--- thread {filo}: {quota:.0%}")
            print("   lavora in:")
            for n, v in soli.most_common(righe):
                print(f"   {v / len(campioni):6.1%}  {n}")
            print("   chiamato da (compresi i figli):")
            for n, v in [x for x in dentro.most_common(400) if re.search(r"kalulu|slint|femtovg|resvg|tiny_skia|decode|analy|ort|ureq", x[0]) and not re.search(r"core::ops|main|lang_start", x[0])][:righe]:
                print(f"   {v / len(campioni):6.1%}  {n}")


main()
