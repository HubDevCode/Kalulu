#!/usr/bin/env python3
"""Tiene i file delle lingue pari col codice, dove i testi sono in inglese.

  strumenti/lingue.py            aggiunge i testi nuovi (vuoti) e toglie quelli che non ci sono più
  strumenti/lingue.py --nuova fr prepara una lingua; poi va aggiunta in crates/kalulu-lang/src/lib.rs
  strumenti/lingue.py --prova    non tocca niente: errore se i file o le percentuali del README sono indietro
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LANG = ROOT / "lang"
TEXT = r'"((?:[^"\\]|\\.)*)"'
CODE = re.compile(r"(?:\btr\(|\btrf!\(|\bmark\(|@tr\()\s*" + TEXT)
NAMES = {"it": "Italian", "es": "Spanish", "fr": "French", "de": "German", "pt": "Portuguese", "nl": "Dutch", "pl": "Polish", "ro": "Romanian", "tr": "Turkish"}
START, END = "<!-- languages -->", "<!-- /languages -->"


def source():
    """I testi in ordine, col primo file in cui stanno."""
    found = {}
    files = sorted(ROOT.glob("crates/*/src/**/*.rs")) + sorted(ROOT.glob("crates/*/ui/*.slint"))
    for file in files:
        if "kalulu-lang" in file.parts:
            continue
        text = re.split(r"#\[cfg\(test\)\]\s*mod \w+ \{", file.read_text())[0]
        for english in CODE.findall(text):
            if english:
                found.setdefault(english, file.relative_to(ROOT))
    return found


def read(path):
    pairs = {}
    if path.exists():
        for entry in re.findall(r'^msgid ((?:"(?:[^"\\]|\\.)*"\s*)+)^msgstr ((?:"(?:[^"\\]|\\.)*"\s*)+)', path.read_text(), re.M):
            key, value = ("".join(re.findall(TEXT, part)) for part in entry)
            if key:
                pairs[key] = value
    return pairs


def write(code, texts, pairs):
    out = [f'# Kalulu, {NAMES.get(code, code)}\nmsgid ""\nmsgstr ""\n"Language: {code}\\n"\n"Content-Type: text/plain; charset=UTF-8\\n"\n']
    for english, file in texts.items():
        out.append(f'#: {file}\nmsgid "{english}"\nmsgstr "{pairs.get(english, "")}"\n')
    return "\n".join(out)


def main():
    texts, check = source(), "--prova" in sys.argv
    codes = sorted(p.name for p in LANG.iterdir() if p.is_dir())
    if "--nuova" in sys.argv:
        codes.append(sys.argv[sys.argv.index("--nuova") + 1])
    rows, behind = [("English", 100)], []

    def put(path, new):
        if not path.exists() or path.read_text() != new:
            behind.append(str(path.relative_to(ROOT)))
            if not check:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(new)

    for code in codes:
        path = LANG / code / "LC_MESSAGES" / "kalulu-app.po"
        pairs = read(path)
        missing = [t for t in texts if not pairs.get(t)]
        rows.append((NAMES.get(code, code), int(100 * (len(texts) - len(missing)) / len(texts))))
        for text in missing[:0 if check else 400]:
            print(f"{code}: manca «{text}»")
        put(path, write(code, texts, pairs))
    readme = ROOT / "README.md"
    if START in readme.read_text():
        table = "\n".join(["| Language | Translated |", "|---|---|"] + [f"| {name} | {'█' * (done // 10)}{'░' * (10 - done // 10)} {done}% |" for name, done in rows])
        before, rest = readme.read_text().split(START)
        put(readme, f"{before}{START}\n{table}\n{END}{rest.split(END)[1]}")
    print(f"{len(texts)} testi; " + ", ".join(f"{name} {done}%" for name, done in rows))
    if check and behind:
        sys.exit("da aggiornare con strumenti/lingue.py: " + ", ".join(behind))


main()
