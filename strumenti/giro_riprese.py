#!/usr/bin/env python3
"""Riprende le scene dei filmati del giro iniziale: Kalulu vero, brani veri, Home americana.

  giro_riprese.py CASA USCITA telefono|computer en|it [CAPITOLO…]
CASA è una cartella di dati già usata (paese US e qualche brano ascoltato). Per la ricerca (capitolo 3) QUADRI è la cartella scritta da `giro_codice.py`. Per ogni scena scrive USCITA/<nome>.mkv
e in USCITA/scene.json dove e quando si è toccato, che serve a `giro_montaggio.py`.
"""
import json, os, sys, time
from giro import App

LISTE = " ".join("https://open.spotify.com/playlist/" + x for x in ("37i9dQZF1DXcBWIGoYBM5M", "37i9dQZF1DWXRqgorJj26U", "37i9dQZF1DX4UtSsGT1Sbe", "37i9dQZF1DX4o1oenSJRJd"))
# Dove stanno le cose, in punti della finestra.
POSTI = {
    "telefono": dict(misura=(412, 915), menu=(28, 68), foto=(60, 82), servizi=(170, 750), libreria=(338, 858), importa=(384, 68), link=(200, 198), avanti=(206, 721), vinile=(296, 262), canvas=(383, 207), copertina=(206, 330), cerca=(206, 853), coniglio=(206, 418), codice=(206, 624)),
    "computer": dict(misura=(1440, 900), foto=(100, 72), servizi=(660, 581), libreria=(130, 671), importa=(1050, 32), link=(500, 163), avanti=(700, 760), vinile=(570, 818), canvas=(468, 818), copertina=(720, 280), cerca=(130, 236), coniglio=(676, 305), codice=(828, 487)),
}


class Set:
    def __init__(self, casa, uscita, forma, lingua):
        self.uscita, self.forma, self.posti, self.scene = uscita, forma, POSTI[forma], {}
        file = f"{casa}/config/kalulu/impostazioni.json"
        with open(file) as f:
            d = json.load(f)
        d["choices"].update(app_language=lingua, country="US", language="en", report=False, check_updates=False, history_seconds=1)
        d["vinyl"], d["setup_done"], d["tour_seen"] = False, True, True
        with open(file, "w") as f:
            json.dump(d, f)
        self.a = App(casa, "2.5" if forma == "telefono" else "1.5", lingua)
        self.a("misura %d %d" % self.posti["misura"])
        if forma == "telefono":
            self.a("bordi 36 20")
            self.a("telefono 1")
        self.a.aspetta(lambda s: s["righe"].count(",") > 5, 40)

    def suona(self, cerca):
        self.a("cerca 1 " + cerca)
        parola = cerca.split()[0].lower()
        self.a.aspetta(lambda s: s["risultati"].lower().startswith(parola), 20)
        self.a("suona 0")
        self.a.aspetta(lambda s: s["titolo"].lower().startswith(parola) and s["suona"] == "true" and float(s["a"]) > 0 and s["copertina"] != "0", 30)

    def scena(self, nome, *passi):
        """Numeri: secondi d'attesa. ("tocca", posto): il dito. Il resto sono comandi."""
        self.a(f"riprendi {self.uscita}/{nome}.mkv")
        da, tocchi = time.time(), []
        for p in passi:
            if isinstance(p, (int, float)):
                time.sleep(p)
            elif isinstance(p, tuple):
                x, y = self.posti[p[1]]
                self.a(f"premi {x} {y}")
                tocchi.append((round(time.time() - da, 3), x, y))
                time.sleep(0.11)
                self.a(f"lascia {x} {y}")
            else:
                self.a(p)
        self.a("ferma")
        self.a("fuori")
        self.scene[nome] = tocchi
        print(self.forma, nome, tocchi, self.a.ripreso, flush=True)


def gira(casa, uscita, forma, lingua, capitoli):
    os.makedirs(uscita, exist_ok=True)
    s = Set(casa, uscita, forma, lingua)
    a, telefono = s.a, forma == "telefono"
    try:
        a("canvas 0")
        a("vinile 0")
        s.suona("feelslikeimfallinginlove Coldplay") if {"1", "2"} & set(capitoli) else None
        if "1" in capitoli:
            a("pulisci")
            time.sleep(1.5)
            apre = [1.2, ("tocca", "menu"), 1.45] if telefono else [1.3]
            s.scena("1a", *apre, ("tocca", "foto"), 1.6, ("tocca", "servizi"), 3.0)
        if "2" in capitoli:
            a("pulisci")
            time.sleep(1.2)
            s.scena("2a", 1.1, ("tocca", "libreria"), 1.3, ("tocca", "importa"), 1.3, ("tocca", "link"), 0.6, "collegamenti " + LISTE, 1.0, ("tocca", "avanti"), 0.5)
            a.aspetta(lambda x: x["passo"] == "Pick" and x["scelti"] == "4", 30)
            time.sleep(0.5)
            s.scena("2b", 1.2, ("tocca", "avanti"), 0.7)
            a("pulisci")
        if "3" in capitoli:
            # Il coniglio e la fotocamera sono quelli dell'app; ciò che sentono e vedono è preparato, sempre uguale.
            a("pulisci")
            # La Home tenuta da parte può essere quella di un altro paese.
            a("ricarica")
            time.sleep(5)
            for i, brano in enumerate(("Viva La Vida Coldplay", "Shape of You Ed Sheeran")):
                a(f"prepara {i} {brano}")
                a.aspetta(lambda x: x["pronti"] == str(i + 1), 30)
            a(f"inquadra {os.environ['QUADRI']}")
            time.sleep(1.5)
            s.scena("3a", 0.9, ("tocca", "cerca"), 1.3, ("tocca", "coniglio"), 6.2)
            a("chiudi")
            time.sleep(1.5)
            s.scena("3b", 1.0, ("tocca", "codice"), 5.6)
            a("chiudi")
        if {"4", "5"} & set(capitoli):
            a("solo 1")
            s.suona("As It Was Harry Styles")
            a("canvas 1")
            a("grande 1")
            a.aspetta(lambda x: x["canvas"].startswith("true/") and not x["canvas"].endswith("/0"), 30)
            time.sleep(1)
        if "4" in capitoli and telefono:
            a("canvas 0")
            time.sleep(1.2)
            s.scena("4a", 1.7)
            a("mostra player-style")
            time.sleep(1.2)
            s.scena("4b", 0.9, ("tocca", "vinile"), 0.7)
            a("impostazioni 0")
            time.sleep(0.8)
            s.scena("4c", 2.3)
            a("mostra artwork")
            time.sleep(1.2)
            s.scena("4d", 0.9, ("tocca", "canvas"), 0.7)
            a("impostazioni 0")
            a.aspetta(lambda x: x["canvas"].startswith("true/") and not x["canvas"].endswith("/0"), 30)
            time.sleep(0.6)
            s.scena("4e", 3.4)
        elif "4" in capitoli:
            a("canvas 0")
            time.sleep(1)
            # Il mouse fermo nasconde i tasti: lo si muove appena prima.
            a("sopra 700 400")
            a("sopra 760 460")
            time.sleep(0.4)
            s.scena("4a", 1.7, ("tocca", "vinile"), 1.2, "sopra 560 780", 1.1, ("tocca", "canvas"), 4.2)
        if "5" in capitoli:
            a("canvas 0")
            a("vinile 0")
            a("pulisci")
            s.suona("Espresso Sabrina Carpenter")
            a("grande 1")
            time.sleep(2)
            s.scena("5a", 1.2, ("tocca", "copertina"), 0.45, "dondola 4.5", 6.6)
            a("dondola 0")
    finally:
        s.a.chiudi()
        file = f"{uscita}/scene.json"
        vecchie = json.load(open(file)) if os.path.exists(file) else {}
        with open(file, "w") as f:
            json.dump(vecchie | s.scene, f, indent=1)


if __name__ == "__main__":
    casa, uscita, forma, lingua, *capitoli = sys.argv[1:]
    gira(os.path.abspath(casa), os.path.abspath(uscita), forma, lingua, capitoli or list("12345"))
