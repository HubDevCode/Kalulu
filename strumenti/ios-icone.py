#!/usr/bin/env python3
"""Prepara le immagini dell'app per iPhone da quelle di Kalulu. Servono rsvg-convert e ImageMagick.

  strumenti/ios-icone.py    riscrive ios/Kalulu/Assets.xcassets
"""
import json
import pathlib
import re
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as xml

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "ios/Kalulu/Assets.xcassets"
RES = ROOT / "android/res"
ASSETS = ROOT / "crates/kalulu-app/assets"
NAMES = ["natale", "ritratto", "fedele", "cuffie", "equalizzatore", "biscotto", "kappa", "nota", "primopiano", "classica"]
# I posti di `ui/spots.slint`, con lo stesso disegno.
SPOTS = {
    "home": "home", "search": "search", "radio": "radio", "podcasts": "podcast", "queue": "queue", "dj": "dj", "equalizer": "equalizer",
    "history": "history", "together": "group", "stats": "visualizer", "library": "library", "downloads": "download", "local": "phone",
    "sleep": "sleep", "devices": "cast", "visualizer": "video", "import": "import", "services": "link", "settings": "settings", "menu": "menu",
}
INFO = {"author": "xcode", "version": 1}
A = "{http://schemas.android.com/apk/res/android}"
# Le icone di Android sono larghe 108 e se ne vedono 72: su iPhone si prende quel riquadro.
SEEN = "18 18 72 72"


def write(folder, contents):
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "Contents.json").write_text(json.dumps({**contents, "info": INFO}, indent=2) + "\n")


def color(name):
    for file in RES.glob("values/*.xml"):
        found = re.search(rf'name="{name}">(#\w+)<', file.read_text())
        if found:
            return found[1]
    raise SystemExit(f"manca il colore {name}")


def paint(value):
    """Da #AARRGGBB a quello di SVG."""
    return "#" + value[-6:] if value else "none"


def drawn(name):
    """Il disegno vettoriale di Android come SVG."""
    paths = []
    for path in xml.parse(RES / f"drawable/icona_{name}.xml").getroot().iter("path"):
        get = lambda key, other="": path.get(A + key, other)
        paths.append(
            f'<path d="{get("pathData")}" fill="{paint(get("fillColor"))}" fill-rule="{get("fillType", "nonZero").lower()}" '
            f'stroke="{paint(get("strokeColor"))}" stroke-width="{get("strokeWidth", "0")}" '
            f'stroke-linecap="{get("strokeLineCap", "butt")}" stroke-linejoin="{get("strokeLineJoin", "miter")}"/>'
        )
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{SEEN}"><rect width="108" height="108" fill="{color("icona_" + name)}"/>{"".join(paths)}</svg>'


def icon(name, to):
    if (RES / f"drawable/icona_{name}.xml").exists():
        with tempfile.NamedTemporaryFile("w", suffix=".svg") as svg:
            svg.write(drawn(name))
            svg.flush()
            subprocess.run(["rsvg-convert", "-w", "1024", "-h", "1024", "-o", to, svg.name], check=True)
        back = []
    else:
        back = [str(RES / f"mipmap-xxxhdpi/icona_{name}_disegno.png"), "-background", color("crema" if name == "classica" else "icona_natale"),
                "-flatten", "-gravity", "center", "-crop", "66.6667%x66.6667%+0+0", "+repage", "-filter", "Lanczos", "-resize", "1024x1024!"]
    # Apple non vuole la trasparenza.
    subprocess.run(["magick", *(back or [to]), "-alpha", "off", "-strip", f"PNG24:{to}"], check=True)


def symbol(name, source):
    """Un disegno di un colore solo, che prende quello di chi lo usa."""
    folder = OUT / f"{name}.imageset"
    if folder.exists():
        shutil.rmtree(folder)
    write(folder, {"images": [{"filename": source.name, "idiom": "universal"}], "properties": {"preserves-vector-representation": True, "template-rendering-intent": "template"}})
    shutil.copy(source, folder)


def main():
    write(OUT, {})
    for name in NAMES:
        folder = OUT / ("AppIcon.appiconset" if name == "natale" else f"icona-{name}.appiconset")
        write(folder, {"images": [{"filename": "icona.png", "idiom": "universal", "platform": "ios", "size": "1024x1024"}]})
        icon(name, folder / "icona.png")
        shown = OUT / f"anteprima-{name}.imageset"
        write(shown, {"images": [{"filename": "icona.png", "idiom": "universal"}]})
        subprocess.run(["magick", folder / "icona.png", "-resize", "180x180", "-strip", shown / "icona.png"], check=True)
    for file in sorted((ASSETS / "covers").glob("*.webp")):
        folder = OUT / f"{file.stem}.imageset"
        write(folder, {"images": [{"filename": "copertina.png", "idiom": "universal"}]})
        subprocess.run(["magick", file, "-strip", folder / "copertina.png"], check=True)
    symbol("logo", ASSETS / "logo.svg")
    for name, drawing in SPOTS.items():
        symbol(f"posto-{name}", ASSETS / f"icons/{drawing}.svg")
    accent = {"color-space": "srgb", "components": {"red": "0x7A", "green": "0x5A", "blue": "0xF0", "alpha": "1.000"}}
    write(OUT / "AccentColor.colorset", {"colors": [{"idiom": "universal", "color": accent}]})


main()
