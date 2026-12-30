#!/usr/bin/env python3
"""Monta i filmati del giro iniziale dalle scene di `giro_riprese.py` e, per l'importazione, da `giro_sito.mjs`.

  giro_montaggio.py RIPRESE telefono|computer USCITA [CAPITOLO…]      serve numpy e opencv
La macchina da presa va verso ciò che si tocca, un punto luminoso ci arriva e il click si allarga. I filmati si richiudono.
"""
import json, math, os, subprocess, sys
import cv2, numpy as np

RITMO, STACCO = 30, 0.4
FORME = {"telefono": dict(punti=(412, 915), esce=(720, 1600), zoom=1.24, dito=17), "computer": dict(punti=(1440, 900), esce=(1600, 1000), zoom=1.3, dito=19)}
CAPITOLI = {
    "telefono": {"1": ["1a"], "2": ["2a", "2b", "2sito"], "3": ["3a", "3b"], "4": ["4a", "4b", "4c", "4d", "4e"], "5": ["5a"]},
    "computer": {"1": ["1a"], "2": ["2a", "2b", "2sito"], "3": ["3a", "3b"], "4": ["4a"], "5": ["5a"]},
}
VIOLA = np.array([255, 139, 168], np.float32)  # BGR del viola di Kalulu


def dolce(x):
    x = min(max(x, 0.0), 1.0)
    return x * x * x * (x * (x * 6 - 15) + 10)


def apri(fonte, misura):
    """Tutte le immagini di una scena, alla misura del filmato per quanto serve allo zoom."""
    w, h = misura
    ingresso = ["-framerate", str(RITMO), "-i", f"{fonte}/%04d.jpg"] if os.path.isdir(fonte) else ["-i", fonte]
    p = subprocess.Popen(["ffmpeg", "-v", "error", *ingresso, "-vf", f"scale={w}:{h}:flags=lanczos", "-f", "rawvideo", "-pix_fmt", "bgr24", "-"], stdout=subprocess.PIPE)
    fuori = []
    while len(dati := p.stdout.read(w * h * 3)) == w * h * 3:
        fuori.append(np.frombuffer(dati, np.uint8).reshape(h, w, 3))
    return fuori


def onda(quanto, giro, raggio, lobi=9):
    """La forma a biscotto di Material, come quella dei tasti di Kalulu."""
    a = np.linspace(0, math.tau, 180, endpoint=False)
    r = raggio * (1 + quanto * np.cos(a * lobi))
    return np.stack([np.cos(a + giro) * r, np.sin(a + giro) * r], 1)


def luce(tela, centro, raggio, forza, colore=VIOLA):
    """Un alone morbido, sommato."""
    x, y, r = centro[0], centro[1], raggio
    h, w = tela.shape[:2]
    x0, x1, y0, y1 = max(0, int(x - r)), min(w, int(x + r) + 1), max(0, int(y - r)), min(h, int(y + r) + 1)
    if x0 >= x1 or y0 >= y1 or forza <= 0:
        return
    yy, xx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
    m = np.clip(1 - np.hypot(xx - x, yy - y) / r, 0, 1) ** 2 * forza
    pezzo = tela[y0:y1, x0:x1].astype(np.float32)
    tela[y0:y1, x0:x1] = np.clip(pezzo + (255 - pezzo) * (m[..., None] * colore / 255), 0, 255).astype(np.uint8)


def velo(tela, disegna, forza, colore, margine):
    """Una forma trasparente coi bordi lisci."""
    if forza <= 0.003:
        return
    (x0, y0, x1, y1) = margine
    h, w = tela.shape[:2]
    x0, y0, x1, y1 = max(0, int(x0)), max(0, int(y0)), min(w, int(x1)), min(h, int(y1))
    if x0 >= x1 or y0 >= y1:
        return
    m = np.zeros((y1 - y0, x1 - x0), np.uint8)
    disegna(m, np.array([x0, y0], np.float32))
    m = m.astype(np.float32)[..., None] / 255 * forza
    pezzo = tela[y0:y1, x0:x1].astype(np.float32)
    tela[y0:y1, x0:x1] = (pezzo * (1 - m) + np.array(colore, np.float32) * m).astype(np.uint8)


def forma(punti, spesso=-1):
    def disegna(m, origine):
        p = np.round((punti - origine) * 16).astype(np.int32)
        if spesso < 0:
            cv2.fillPoly(m, [p], 255, cv2.LINE_AA, 4)
        else:
            cv2.polylines(m, [p], True, 255, max(1, round(spesso)), cv2.LINE_AA, 4)
    return disegna


def monta(riprese, tipo, capitolo, uscita):
    f = FORME[tipo]
    (pw, ph), (w, h) = f["punti"], f["esce"]
    k = w / pw
    scene = json.load(open(f"{riprese}/scene.json"))
    # Un po' più grandi del filmato, così lo zoom resta nitido.
    piu = 1.25
    pezzi, tocchi, quando = [], [], 0.0
    for nome in CAPITOLI[tipo][capitolo]:
        fonte = f"{riprese}/{nome}.mkv" if os.path.exists(f"{riprese}/{nome}.mkv") else f"{riprese}/{nome}"
        immagini = apri(fonte, (round(w * piu / 2) * 2, round(h * piu / 2) * 2))
        assert immagini, fonte
        pezzi.append((quando, immagini))
        tocchi += [(quando + t, x * k, y * k) for t, x, y in scene.get(nome, [])]
        quando += len(immagini) / RITMO - STACCO
    lungo = quando  # l'ultimo stacco torna all'inizio
    raggio, zoom = f["dito"] * k, f["zoom"]

    def quadro(t):
        """L'app com'è in quel momento, con gli stacchi già sfumati."""
        fuori = None
        for da, immagini in pezzi:
            i = (t - da) * RITMO
            if 0 <= i < len(immagini) - 0.5:
                adesso = immagini[int(i + 0.01)]
                fuori = adesso if fuori is None else cv2.addWeighted(fuori, 1 - dolce((t - da) / STACCO), adesso, dolce((t - da) / STACCO), 0)
        return fuori if fuori is not None else pezzi[-1][1][-1]

    def camera(t):
        """Centro e ingrandimento: verso il tocco prima che arrivi, poi si riapre."""
        z, sx, sy, peso = 1.0, 0.0, 0.0, 0.0
        for n, (q, x, y) in enumerate(tocchi):
            dopo = tocchi[n + 1][0] - q if n + 1 < len(tocchi) else 9
            v = dolce((t - q + 0.85) / 0.75) * (1 - dolce((t - q - 0.22) / min(0.8, max(0.4, dopo - 0.3))))
            if v <= 0:
                continue
            # Ciò che si tocca finisce nella parte alta, dove non c'è il testo.
            meta_x, meta_y = x + (w / 2 - x) * 0.35, min(y + (h / 2 - y) * 0.2, h * (0.43 if tipo == "telefono" else 0.56))
            sx += v * (meta_x - x * zoom)
            sy += v * (meta_y - y * zoom)
            z += v * (zoom - 1)
            peso += v
        if peso > 1:
            z, sx, sy = 1 + (z - 1) / peso, sx / peso, sy / peso
        # Di lato e in alto non si esce dall'app; in basso sì, lì è tutto sfumato.
        return z, min(0, max(w - w * z, sx)), min(0, sy)

    def immagine(t):
        z, sx, sy = camera(t)
        m = np.float32([[z / piu, 0, sx], [0, z / piu, sy]])
        tela = cv2.warpAffine(quadro(t), m, (w, h), flags=cv2.INTER_AREA if z < 1.05 else cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        qui = lambda x, y: np.array([x * z + sx, y * z + sy], np.float32)
        for n, (q, x, y) in enumerate(tocchi):
            d = t - q
            if not -0.95 < d < 0.95:
                continue
            c = qui(x, y)
            # Tutto il resto si abbassa un poco: si guarda lì.
            buio = dolce((d + 0.7) / 0.5) * (1 - dolce((d - 0.12) / 0.4))
            if buio > 0:
                yy, xx = np.ogrid[0:h, 0:w]
                lontano = np.clip((np.hypot(xx - c[0], yy - c[1]) - raggio * 2.2) / (raggio * 6), 0, 1).astype(np.float32)
                tela = (tela * (1 - 0.42 * buio * lontano[..., None])).astype(np.uint8)
            # Il punto arriva da sotto con una curva, si schiaccia al tocco e se ne va.
            va = dolce((d + 0.85) / 0.7)
            prima = tocchi[n - 1] if n and q - tocchi[n - 1][0] < 1.8 else None
            parte = qui(*prima[1:]) if prima else c + np.array([w * 0.16 if c[0] < w / 2 else -w * 0.16, h * 0.13])
            piega = math.sin(va * math.pi) * raggio * 1.6
            p = parte + (c - parte) * va + np.array([piega, 0])
            vivo = dolce((d + 0.9) / 0.25) * (1 - dolce((d - 0.16) / 0.25))
            premuto = dolce((d + 0.1) / 0.1) * (1 - dolce((d - 0.08) / 0.22))
            r = raggio * (1 - 0.3 * premuto)
            for i in range(6, 0, -1):
                va_i = dolce((d + 0.85 - i * 0.022) / 0.7)
                s = parte + (c - parte) * va_i + np.array([math.sin(va_i * math.pi) * raggio * 1.6, 0])
                if np.hypot(*(s - p)) > 2:
                    luce(tela, s, r * (1.5 - i * 0.13), vivo * 0.16)
            luce(tela, p, r * 3.4, vivo * (0.4 + 0.45 * premuto))
            # Il click: una forma che ruota e si apre, due anelli e delle scintille.
            if d > 0:
                giu = d / 0.85
                for ritardo, quanto in ((0, 4.6), (0.12, 3.2)):
                    e = min(max((d - ritardo) / 0.7, 0), 1)
                    e = 1 - (1 - e) ** 3
                    if 0 < e < 1:
                        g = r * (0.9 + quanto * e)
                        lato = g * 1.2 + 12
                        velo(tela, forma(c + onda(0.075, d * 1.7 + ritardo * 8, g), 5.5 * (1 - e) * k / 1.6 + 1), (1 - e) * 0.95, (255, 214, 226), (c[0] - lato, c[1] - lato, c[0] + lato, c[1] + lato))
                        if not ritardo:
                            velo(tela, forma(c + onda(0.075, d * 1.7, g)), (1 - e) ** 2 * 0.34, VIOLA, (c[0] - lato, c[1] - lato, c[0] + lato, c[1] + lato))
                e = 1 - (1 - min(giu, 1)) ** 3
                for i in range(10):
                    a = i / 10 * math.tau + 0.3
                    s = c + np.array([math.cos(a), math.sin(a)]) * r * (1.6 + (3.6 if i % 2 else 2.7) * e)
                    g = r * 0.17 * (1 - giu) * (1.25 if i % 2 else 0.85)
                    if g > 0.4:
                        velo(tela, forma(s + onda(0, 0, g)), (1 - giu) * 0.95, (255, 236, 242) if i % 2 else VIOLA, (s[0] - g - 3, s[1] - g - 3, s[0] + g + 3, s[1] + g + 3))
            lato = r * 1.5 + 8
            riquadro = (p[0] - lato, p[1] - lato, p[0] + lato, p[1] + lato)
            velo(tela, forma(p + onda(0, 0, r)), vivo * 0.42, (255, 232, 240), riquadro)
            velo(tela, forma(p + onda(0, 0, r), 2.2 * k / 1.6), vivo * 0.95, (255, 255, 255), riquadro)
            velo(tela, forma(p + onda(0, 0, r * 0.4)), vivo * 0.95, (255, 255, 255), riquadro)
        return tela

    os.makedirs(os.path.dirname(uscita), exist_ok=True)
    # Forti: sono schermate ferme per lunghi tratti, ogni byte finisce dentro all'app.
    crf = {"telefono": "29", "computer": "30"}[tipo]
    out = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "bgr24", "-s", f"{w}x{h}", "-r", str(RITMO), "-i", "-", "-an",
                            "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-c:v", "libx264", "-preset", "veryslow", "-crf", crf, "-pix_fmt", "yuv420p", "-profile:v", "high",
                            "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-bf", "3", "-g", "300", "-movflags", "+faststart", uscita], stdin=subprocess.PIPE)
    n = round(lungo * RITMO)
    for i in range(n):
        t = i / RITMO
        tela = immagine(t)
        if t < STACCO:
            tela = cv2.addWeighted(immagine(lungo + t), 1 - dolce(t / STACCO), tela, dolce(t / STACCO), 0)
        out.stdin.write(tela.tobytes())
    out.stdin.close()
    out.wait()
    print(f"{uscita}: {n / RITMO:.1f} s, {os.path.getsize(uscita) / 1024:.0f} KB, tocchi {[round(t[0], 1) for t in tocchi]}", flush=True)


if __name__ == "__main__":
    riprese, tipo, uscita, *capitoli = sys.argv[1:]
    for c in capitoli or "12345":
        monta(riprese, tipo, c, f"{uscita}/{c}.mp4")
