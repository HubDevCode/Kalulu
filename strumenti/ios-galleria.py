#!/usr/bin/env python3
"""La galleria delle prove: la clip intera coi minuti di ogni pagina, e sotto le foto.
Uso: ios-galleria.py <cartella con le foto e clip-intera.mp4> <minuti.txt>"""
import html, pathlib, sys

NAMES = {
    "inizio-0-hello": "Inizio: ciao", "inizio-1-backup": "Inizio: copie", "inizio-2-sources": "Inizio: fonti",
    "inizio-3-name": "Inizio: il nome", "inizio-4-follow": "Inizio: dispositivi", "inizio-5-language": "Inizio: lingua",
    "inizio-6-look": "Inizio: aspetto", "inizio-7-sound": "Inizio: suono", "inizio-8-accounts": "Inizio: account",
    "inizio-9-ready": "Inizio: pronto", "film-vinile": "Vinile che gira", "film-copertina-3d": "Copertina 3D che si muove",
    "film-copertina-grande": "Copertina ingrandita", "film-canvas": "Canvas vero", "interruttore-blocco": "Interruttore del blocco schermo", "film-coniglio-fermo": "Artisti trovati", "film-coniglio-ascolta": "Coniglio che ascolta", "dj": "DJ Mixer",
    "velocita": "Velocità", "insieme": "Ascolta insieme",
}
folder, minutes = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
# La registrazione parte tre secondi prima; ogni pagina si apre subito dopo la foto di quella prima.
pages, start = [], 0
for line in minutes.read_text().splitlines():
    second, name = line.split(" ", 1)
    pages.append((start, name))
    start = int(second) + 3
said = lambda name: html.escape(NAMES.get(name, name.replace("-", " ").capitalize()))
jumps = "".join(f'<button data-at="{at}"><b>{at // 60}:{at % 60:02}</b> {said(name)}</button>' for at, name in pages)
photos = ""
for number, (at, name) in enumerate(pages, 1):
    file = f"{number:02}-{name}.jpg"
    if (folder / file).exists():
        photos += (f'<figure><figcaption>{number}. {said(name)}</figcaption><a href="{file}"><img loading="lazy" src="{file}" alt="{said(name)}"></a>'
                   f'<button data-at="{at}">Guarda nella clip</button></figure>')
(folder / "index.html").write_text(f"""<!doctype html><html lang="it"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Kalulu per iPhone: clip e pagine</title><style>
body{{background:#141218;color:#eee;font:16px system-ui;margin:24px}}h2{{margin-top:40px}}
.clip{{display:flex;gap:24px;align-items:flex-start;flex-wrap:wrap}}video{{height:min(86vh,900px);border-radius:32px;background:#000}}
nav{{flex:1 1 320px;display:flex;flex-wrap:wrap;gap:8px;align-content:flex-start}}
button{{background:#2b2733;color:#eee;border:0;border-radius:99px;padding:9px 15px;font:inherit;cursor:pointer}}button:hover{{background:#4a3f6b}}b{{color:#b9a4ff}}
main{{display:grid;grid-template-columns:repeat(auto-fill,minmax(240px,1fr));gap:28px 20px}}img{{width:100%;border-radius:28px;display:block}}
figure{{margin:0}}figcaption{{margin:0 0 8px;font-weight:600}}figure button{{margin-top:10px}}</style>
<h1>Kalulu per iPhone</h1><h2>La clip intera</h2><p>Tocca un nome per saltare a quella pagina.</p>
<div class="clip"><video src="clip-intera.mp4" controls muted preload="metadata"></video><nav>{jumps}</nav></div>
<h2>Le pagine</h2><p>Tocca una foto per vederla grande.</p><main>{photos}</main>
<script>const film=document.querySelector("video");document.addEventListener("click",e=>{{const b=e.target.closest("[data-at]");if(!b)return;
film.currentTime=+b.dataset.at;film.play();film.scrollIntoView({{behavior:"smooth",block:"center"}})}})</script></html>""")
print(len(pages), "pagine")
