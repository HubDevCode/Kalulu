#!/usr/bin/env python3
"""Scrive i testi dell'app per iPhone: nel codice Swift sono in inglese dentro a tr() e trf(), le traduzioni vengono
da lang/ e, per quelli che ha solo iPhone, da ios/lingue/.

  strumenti/ios-lingue.py           riscrive ios/Kalulu/Resources/*.lproj
  strumenti/ios-lingue.py --prova   non tocca niente: errore se manca qualcosa
"""
import ast
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = ROOT / "ios/Kalulu"
CODE = re.compile(r'(?<![\w.])trf?\(\s*"((?:[^"\\]|\\.)*)"')
ENTRY = re.compile(r'^msgid ((?:".*"\n?)+)msgstr ((?:".*"\n?)+)', re.M)


def unquote(text):
    return "".join(ast.literal_eval(line) for line in text.strip().splitlines())


def plain(text):
    """I pezzi da riempire si chiamano {} o {nome} in Rust e %@ qui."""
    return re.sub(r"\{\w*\}", "%@", text).strip()


def read(file):
    pairs = ((unquote(a), unquote(b)) for a, b in ENTRY.findall(file.read_text()))
    return {plain(a): plain(b) for a, b in pairs if a and b}


def strings(texts):
    quote = lambda t: '"' + t.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'
    return "/* Scritto da strumenti/ios-lingue.py */\n" + "".join(f"{quote(a)} = {quote(b)};\n" for a, b in sorted(texts.items()))


def main():
    used = set()
    for file in APP.rglob("*.swift"):
        used |= {re.sub(r"\\(.)", r"\1", t) for t in CODE.findall(file.read_text())}
    wanted, bad = {"en": {t: t for t in used}}, False
    for folder in sorted((ROOT / "lang").iterdir()):
        known = {}
        for file in sorted(folder.glob("LC_MESSAGES/*.po")):
            known |= read(file)
        own = ROOT / f"ios/lingue/{folder.name}.po"
        if own.exists():
            known |= read(own)
        missing = sorted(used - known.keys())
        if missing:
            bad = True
            print(f"{folder.name}: mancano {len(missing)} testi", *missing, sep="\n  ")
        wanted[folder.name] = {t: known[t] for t in used if t in known}
    for name, texts in wanted.items():
        file = APP / f"Resources/{name}.lproj/Localizable.strings"
        new = strings(texts)
        if "--prova" in sys.argv:
            bad |= not file.exists() or file.read_text() != new
        else:
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(new)
    sys.exit(bad)


main()
