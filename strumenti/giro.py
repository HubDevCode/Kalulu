#!/usr/bin/env python3
"""Riprende Kalulu vero, in uno schermo finto, per i filmati del giro iniziale.

Lo usa `giro_riprese.py`; da solo apre l'app e ne legge i comandi da una fila di file di testo:
  giro.py CARTELLA    poi si scrivono i comandi in CARTELLA/ordini (una fifo) e si leggono in CARTELLA/risposte
Variabili: BINARIO, SCALA (punti per punto), LINGUA (en|it)
"""
import os, shutil, signal, subprocess, sys, time

QUI = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = os.environ.get("CARGO_TARGET_DIR", f"{QUI}/target")
BINARIO = os.environ.get("BINARIO", f"{TARGET}/debug/examples/giro")


def schermo(nome, ambiente, registro):
    """Un compositor senza schermo, su un bus tutto suo: non tocca la sessione di chi usa il computer."""
    puliti = {k: v for k, v in ambiente.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE")}
    p = subprocess.Popen(["dbus-run-session", "kwin_wayland", "--virtual", "--width", "3200", "--height", "2200", "--no-lockscreen", "--no-global-shortcuts", "--socket", nome],
                         env=puliti, stdout=registro, stderr=subprocess.STDOUT, start_new_session=True)
    for _ in range(100):
        if os.path.exists(f"{os.environ['XDG_RUNTIME_DIR']}/{nome}"):
            return p
        time.sleep(0.1)
    raise SystemExit("lo schermo finto non si apre")


class App:
    def __init__(self, casa, scala="2", lingua="en"):
        os.makedirs(casa, exist_ok=True)
        self.casa, self.nome = casa, f"wayland-giro-{os.getpid()}-{lingua}-{scala}"
        self.registro = open(f"{casa}/registro.txt", "w")
        ambiente = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE")}
        self.video = schermo(self.nome, ambiente, self.registro)
        ambiente |= {"WAYLAND_DISPLAY": self.nome, "SLINT_BACKEND": "winit-skia", "SLINT_SCALE_FACTOR": scala,
                     "XDG_CONFIG_HOME": f"{casa}/config", "XDG_DATA_HOME": f"{casa}/data", "XDG_CACHE_HOME": f"{casa}/cache",
                     "LANG": "en_US.UTF-8", "LC_ALL": "en_US.UTF-8", "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nessuno"}
        self.p = subprocess.Popen([BINARIO], env=ambiente, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.registro, text=True, bufsize=1)

    def __call__(self, ordine):
        """Manda un comando e ne aspetta la risposta."""
        self.p.stdin.write(ordine + "\n")
        chi = ordine.split()[0]
        for riga in self.p.stdout:
            pezzi = riga.rstrip("\n").split("\t")
            if pezzi[0] == "ripreso":
                self.ripreso = dict(x.split("=", 1) for x in pezzi[1:])
            if pezzi[0] == chi:
                return dict(x.split("=", 1) for x in pezzi[1:] if "=" in x)
        raise SystemExit(f"Kalulu si è chiuso: vedi {self.casa}/registro.txt")

    def aspetta(self, che, secondi=30):
        fine = time.time() + secondi
        while time.time() < fine:
            stato = self("stato")
            if che(stato):
                return stato
            time.sleep(0.2)
        raise SystemExit(f"troppo tempo: {stato}")

    def chiudi(self):
        try:
            self.p.stdin.write("esci\n")
            self.p.wait(8)
        except Exception:
            self.p.kill()
        subprocess.run(["pkill", "-f", f"socket {self.nome}$"])


if __name__ == "__main__":
    casa = os.path.abspath(sys.argv[1])
    app = App(casa, os.environ.get("SCALA", "2"), os.environ.get("LINGUA", "en"))
    fifo = f"{casa}/ordini"
    if os.path.exists(fifo):
        os.remove(fifo)
    os.mkfifo(fifo)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit())
    try:
        while True:
            with open(fifo) as f:
                for riga in map(str.strip, f):
                    if riga == "esci":
                        raise SystemExit
                    if riga.startswith("dormi"):
                        time.sleep(float(riga.split()[1]))
                    elif riga:
                        risposta = app(riga)
                        with open(f"{casa}/risposte", "a") as r:
                            r.write(f"{riga} -> {risposta}\n")
    finally:
        app.chiudi()
        os.remove(fifo)
