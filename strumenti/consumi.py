#!/usr/bin/env python3
"""Misura memoria e processore di Kalulu vero, in una finestra dentro a uno schermo finto.

consumi.py PROVA [PROVA…]     le prove sono in fondo al file
Variabili: BINARIO, LAVORO (cartella di prova), SERRATURA (file di lucchetto), GRAFICA (software|femtovg), MISURA (secondi)
"""
import collections, ctypes, fcntl, json, os, re, shutil, signal, struct, subprocess, sys, tempfile, threading, time

QUI = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BINARIO = os.environ.get("BINARIO", f"{QUI}/target/debug/examples/consumi")
LAVORO = os.environ.get("LAVORO", tempfile.gettempdir() + "/kalulu-consumi")
SECONDI = float(os.environ.get("MISURA", "8"))
TIC = os.sysconf("SC_CLK_TCK")
MESA = "/usr/share/glvnd/egl_vendor.d/50_mesa.json"
PAGINA = {n: i for i, n in enumerate("home cerca libreria dj raccolta coda equalizzatore podcast statistiche insieme scarichi cronologia".split())}


def leggi(file):
    try:
        with open(file) as f:
            return f.read()
    except OSError:
        return ""


def figli(pid):
    tutti = collections.defaultdict(list)
    for p in filter(str.isdigit, os.listdir("/proc")):
        stat = leggi(f"/proc/{p}/stat")
        if stat:
            tutti[int(stat.rsplit(")", 1)[1].split()[1])].append(int(p))
    fuori, da_fare = [], [pid]
    while da_fare:
        altri = tutti[da_fare.pop()]
        fuori += altri
        da_fare += altri
    return fuori


def memoria(pid):
    m = {k: int(v) / 1024 for k, v in re.findall(r"^(Rss|Pss|Pss_Anon|Pss_File|SwapPss):\s+(\d+)", leggi(f"/proc/{pid}/smaps_rollup"), re.M)}
    alto = re.search(r"VmHWM:\s+(\d+)", leggi(f"/proc/{pid}/status"))
    m["picco"] = int(alto[1]) / 1024 if alto else 0
    return m


def tempi(pid):
    """Secondi di processore di ogni thread, col suo nome; anche quelli finiti contano nel totale."""
    conto = lambda s: sum(map(int, s.rsplit(")", 1)[1].split()[11:13])) / TIC
    fili = {}
    try:
        for t in os.listdir(f"/proc/{pid}/task"):
            stat = leggi(f"/proc/{pid}/task/{t}/stat")
            if stat:
                fili[int(t)] = (stat[stat.index("(") + 1:stat.rindex(")")], conto(stat))
    except OSError:
        pass
    stat = leggi(f"/proc/{pid}/stat")
    return (conto(stat) if stat else 0), fili


def scheda(pid):
    """Nanosecondi di scheda grafica, da fdinfo."""
    visti = {}
    try:
        for fd in os.listdir(f"/proc/{pid}/fdinfo"):
            testo = leggi(f"/proc/{pid}/fdinfo/{fd}")
            chi = re.search(r"drm-client-id:\s+(\d+)", testo)
            uso = re.search(r"drm-engine-render:\s+(\d+)", testo)
            if chi and uso:
                visti[chi[1]] = int(uso[1])
    except OSError:
        pass
    return sum(visti.values())


def tessere(pid):
    """MB di immagini tenuti dalla scheda integrata nella memoria del computer: non si vedono in RSS."""
    visti = {}
    try:
        for fd in os.listdir(f"/proc/{pid}/fdinfo"):
            testo = leggi(f"/proc/{pid}/fdinfo/{fd}")
            chi = re.search(r"drm-client-id:\s+(\d+)", testo)
            uso = re.search(r"drm-resident-system0?:\s+(\d+)[ \t]*(\w*)", testo)
            if chi and uso:
                visti[chi[1]] = int(uso[1]) / {"": 1 << 20, "KiB": 1024, "MiB": 1}[uso[2]]
    except OSError:
        pass
    return sum(visti.values())


class Lucchetto:
    """Chi misura non vuole altri lavori pesanti intorno. Si tiene per più misure di fila, ma al massimo un paio di minuti."""
    file, da, dentro = None, 0, 0

    def __enter__(self):
        L = Lucchetto
        nome = os.environ.get("SERRATURA")
        if nome and not L.file:
            L.file = open(nome, "a")
            fcntl.flock(L.file, fcntl.LOCK_EX)
            L.da = time.time()
        L.dentro += 1

    def __exit__(self, *_):
        L = Lucchetto
        L.dentro -= 1
        if L.file and not L.dentro and time.time() - L.da > 75:
            L.file.close()
            L.file = None
            time.sleep(0.5)


class Cicli:
    """Cicli del processore usati da tutti i thread, senza il sistema. A differenza della percentuale non dipende
    dalla velocità del momento: col risparmio energetico, chi lavora meno va più piano e la percentuale resta uguale."""
    libc = ctypes.CDLL(None, use_errno=True)

    def __init__(self, pid):
        self.fd = []
        pmu = [leggi(f"/sys/bus/event_source/devices/{p}/type").strip() for p in ("cpu_core", "cpu_atom")]
        for t in os.listdir(f"/proc/{pid}/task"):
            for tipo in [int(p) for p in pmu if p] or [0]:
                attr = struct.pack("IIQQQQQ", 0, 112, tipo << 32, 0, 0, 3, 1 << 5 | 1 << 6 | 1 << 1).ljust(112, b"\0")
                fd = self.libc.syscall(298, attr, int(t), -1, -1, 0)
                if fd >= 0:
                    self.fd.append(fd)

    def __call__(self):
        """Miliardi, già corretti se il contatore è stato acceso solo in parte."""
        totale = 0
        for fd in self.fd:
            v, acceso, attivo = struct.unpack("QQQ", os.read(fd, 24))
            totale += v * acceso / attivo if attivo else 0
        return totale / 1e9

    def chiudi(self):
        for fd in self.fd:
            os.close(fd)


class App:
    def __init__(self, casa=None, grafica=None, altro=None):
        self.grafica = grafica or os.environ.get("GRAFICA", "")
        self.nuova = casa is None
        self.casa = casa or tempfile.mkdtemp(prefix="casa.", dir=LAVORO)
        for d in ("Music", "config", "data", "cache/kalulu/modelli"):
            os.makedirs(f"{self.casa}/{d}", exist_ok=True)
        modello = os.path.expanduser("~/.cache/kalulu/modelli/htdemucs.onnx")
        if os.path.exists(modello) and not os.path.lexists(f"{self.casa}/cache/kalulu/modelli/htdemucs.onnx"):
            os.symlink(modello, f"{self.casa}/cache/kalulu/modelli/htdemucs.onnx")
        ambiente = {**os.environ, "HOME": self.casa, "XDG_CONFIG_HOME": f"{self.casa}/config", "XDG_DATA_HOME": f"{self.casa}/data",
                    "XDG_CACHE_HOME": f"{self.casa}/cache", **(altro or {})}
        ambiente.pop("DISPLAY", None)
        ambiente["SLINT_SCALE_FACTOR"] = os.environ.get("SCALA", "1.25")
        if self.grafica:
            ambiente["SLINT_BACKEND"] = "winit-" + self.grafica
        self.errori = open(f"{LAVORO}/errori.txt", "a")
        self.processo = subprocess.Popen([BINARIO], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.errori, text=True, env=ambiente)
        self.pid = self.processo.pid
        self.risposte = []
        self.nuove = threading.Condition()
        threading.Thread(target=self._ascolta, daemon=True).start()

    def _ascolta(self):
        for riga in self.processo.stdout:
            if riga.startswith(("scheda", "contatore")):
                print(" ", riga.strip(), flush=True)
            elif riga.startswith("ordine="):
                with self.nuove:
                    self.risposte.append(dict(p.split("=", 1) for p in riga.rstrip("\n").split("\t")))
                    self.nuove.notify_all()

    def di(self, ordine, attesa=60):
        with self.nuove:
            prima = len(self.risposte)
            self.processo.stdin.write(ordine + "\n")
            self.processo.stdin.flush()
            if not self.nuove.wait_for(lambda: len(self.risposte) > prima, attesa):
                raise TimeoutError(ordine)
            return self.risposte[-1]

    def aspetta(self, che, pronto, limite=60):
        da = time.time()
        while True:
            s = self.di("stato")
            if pronto(s):
                return s
            if time.time() - da > limite:
                print(f"  ! {che}: non arriva ({s})", flush=True)
                return s
            time.sleep(0.3)

    def suona(self, tipo, testo, quale=0):
        self.di("pagina 1")
        self.di("cerca " + str(tipo) + " " + testo)
        time.sleep(1)
        self.aspetta("ricerca", lambda s: int(s["risultati"]) > quale)
        self.di(f"suona {quale}")
        return self.aspetta("suona", lambda s: s["suona"] == "true" and float(s["a"]) > 0, 40)

    def misura(self, nome, secondi=None, riposo=2.0):
        """Una riga della tabella: due misure di fila per vedere quanto ballano."""
        time.sleep(riposo)
        secondi = secondi or SECONDI
        giri = []
        with Lucchetto():
            for _ in range(2):
                a, prima, t0, g0 = self.di("stato"), tempi(self.pid), time.time(), scheda(self.pid)
                f0 = {p: tempi(p)[0] for p in figli(self.pid)}
                cicli = Cicli(self.pid)
                c0 = cicli()
                time.sleep(secondi / 2)
                b, dopo, t1, g1 = self.di("stato"), tempi(self.pid), time.time(), scheda(self.pid)
                c1 = cicli()
                cicli.chiudi()
                fili = collections.Counter()
                for t, (n, v) in dopo[1].items():
                    fili["grafica" if t == self.pid else n] += v - prima[1].get(t, (n, 0))[1]
                dt = t1 - t0
                giri.append({
                    "cpu": 100 * (dopo[0] - prima[0]) / dt,
                    "figli": 100 * sum(max(0, tempi(p)[0] - v) for p, v in f0.items()) / dt,
                    "gpu": (g1 - g0) / 1e7 / dt,
                    "cicli": (c1 - c0) / dt,
                    "fps": (int(b["immagini"]) - int(a["immagini"])) / dt,
                    "fili": {n: round(100 * v / dt, 1) for n, v in fili.most_common(6) if v / dt > 0.004},
                })
        m = memoria(self.pid)
        per_figli = sum(memoria(p).get("Pss", 0) for p in figli(self.pid))
        riga = {
            "prova": nome, "grafica": self.grafica or "scelta da Slint", "rss": round(m["Rss"]), "pss": round(m["Pss"]), "swap": round(m["SwapPss"]),
            "anon": round(m["Pss_Anon"]), "picco": round(m["picco"]), "figli_mb": round(per_figli), "scheda_mb": round(tessere(self.pid)),
            "cpu": [round(g["cpu"], 1) for g in giri], "cpu_figli": [round(g["figli"], 1) for g in giri],
            "gpu": [round(g["gpu"], 1) for g in giri], "ghz": [round(g["cicli"], 2) for g in giri], "fps": [round(g["fps"]) for g in giri], "fili": giri[1]["fili"],
            "heap": b["heap"], "finestra": b["finestra"], "carico": round(os.getloadavg()[0], 1), "stato": {k: b[k] for k in ("titolo", "a", "canvas", "film", "testo", "scena", "nota")},
        }
        print(f"{nome:<44} RSS {riga['rss']:>5} PSS {riga['pss']:>5} (picco {riga['picco']:>5}, figli {riga['figli_mb']:>4}, scheda {riga['scheda_mb']:>4})  CPU {riga['cpu']} GHz {riga['ghz']} figli {riga['cpu_figli']} GPU {riga['gpu']} img/s {riga['fps']} heap {riga['heap']}  {riga['fili']}", flush=True)
        with open(f"{LAVORO}/righe.jsonl", "a") as f:
            f.write(json.dumps(riga, ensure_ascii=False) + "\n")
        return riga

    def segui(self, nome, secondi, passo=0.5):
        """Il massimo e la media su un periodo in cui succedono cose."""
        da, t0, ultimo, alti = time.time(), tempi(self.pid)[0], None, []
        prima, mem = (da, t0), []
        while time.time() - da < secondi:
            time.sleep(passo)
            ora, t = time.time(), tempi(self.pid)[0]
            alti.append(100 * (t - prima[1]) / (ora - prima[0]))
            prima = (ora, t)
            mem.append(int(re.search(r"VmRSS:\s+(\d+)", leggi(f"/proc/{self.pid}/status"))[1]) / 1024)
        media = 100 * (prima[1] - t0) / (prima[0] - da)
        riga = {"prova": nome, "grafica": self.grafica, "secondi": secondi, "cpu_media": round(media, 1), "cpu_max": round(max(alti)), "cpu_s": round(prima[1] - t0, 1), "rss_max": round(max(mem)), "rss_fine": round(mem[-1])}
        print(f"{nome:<44} RSS massimo {riga['rss_max']} fine {riga['rss_fine']}  CPU media {riga['cpu_media']} massima {riga['cpu_max']} ({riga['cpu_s']} s in {secondi})  {[round(a) for a in alti][:60]}", flush=True)
        with open(f"{LAVORO}/righe.jsonl", "a") as f:
            f.write(json.dumps(riga, ensure_ascii=False) + "\n")
        return riga

    def profilo(self, nome, secondi=6):
        with Lucchetto():
            self.di("campiona")
            time.sleep(secondi)
            self.di(f"campionato {LAVORO}/{nome}.campioni")

    def chiudi(self, tieni=False):
        try:
            self.di("esci", 5)
            self.processo.wait(10)
        except Exception:
            self.processo.kill()
        if self.nuova and not tieni:
            shutil.rmtree(self.casa, ignore_errors=True)


def schermo(larga=2560, alta=1600):
    """Un compositor senza schermo, su un bus tutto suo: non tocca la sessione di chi usa il computer."""
    nome = f"wayland-consumi-{os.getpid()}"
    ambiente = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE")}
    # Come sullo schermo vero di un portatile: disegna la scheda integrata.
    if os.path.exists(MESA) and os.environ.get("MESA", "1") == "1":
        ambiente["__EGL_VENDOR_LIBRARY_FILENAMES"] = os.environ["__EGL_VENDOR_LIBRARY_FILENAMES"] = MESA
    ambiente["XDG_CONFIG_HOME"] = tempfile.mkdtemp(prefix="kwin.", dir=LAVORO)
    p = subprocess.Popen(["kwin_wayland", "--virtual", "--width", str(larga), "--height", str(alta), "--no-lockscreen", "--no-global-shortcuts", "--socket", nome],
                         env=ambiente, stdout=subprocess.DEVNULL, stderr=open(f"{LAVORO}/kwin.txt", "w"))
    for _ in range(100):
        if os.path.exists(f"{os.environ['XDG_RUNTIME_DIR']}/{nome}"):
            break
        time.sleep(0.1)
    os.environ["WAYLAND_DISPLAY"] = nome
    return p


def hyprland(hertz):
    """Hyprland dentro allo schermo finto, con un'uscita alla frequenza vera del portatile."""
    casa = f"{os.environ['XDG_RUNTIME_DIR']}/hypr"
    prima = set(os.listdir(casa)) if os.path.isdir(casa) else set()
    conf = f"{LAVORO}/hypr.lua"
    with open(conf, "w") as f:
        f.write(f'''hl.monitor({{ output = "WAYLAND-1", disabled = true }})
hl.monitor({{ output = "HEADLESS-2", mode = "2560x1600@{hertz}", position = "0x0", scale = "{os.environ.get('SCALA', '1.25')}" }})
hl.config({{ general = {{ gaps_in = 0, gaps_out = 0, border_size = 0 }}, animations = {{ enabled = false }}, xwayland = {{ enabled = false }},
  misc = {{ disable_hyprland_logo = true, disable_splash_rendering = true }}, ecosystem = {{ no_update_news = true, no_donation_nag = true }} }})
''')
    # Niente variabili né segnali al systemd di chi usa il computer.
    ambiente = {**os.environ, "HYPRLAND_CONFIG": conf, "HYPRLAND_NO_SD_VARS": "1", "HYPRLAND_NO_SD_NOTIFY": "1", "HYPRLAND_NO_SD_TARGET": "1", "HYPRLAND_NO_CRASHREPORTER": "1"}
    p = subprocess.Popen(["Hyprland", "--config", conf], env=ambiente, stdout=open(f"{LAVORO}/hypr.txt", "w"), stderr=subprocess.STDOUT)
    for _ in range(100):
        nuove = [d for d in (set(os.listdir(casa)) if os.path.isdir(casa) else set()) - prima if os.path.exists(f"{casa}/{d}/.socket.sock")]
        if nuove:
            break
        time.sleep(0.1)
    SPORCHE.append(f"{casa}/{nuove[0]}")
    time.sleep(1)
    chiedi = lambda *a: subprocess.run(["hyprctl", "-i", nuove[0], *a], capture_output=True, text=True).stdout
    blocco = open(f"{casa}/{nuove[0]}/hyprland.lock").read().split()
    os.environ["WAYLAND_DISPLAY"] = blocco[1]
    print("  hyprland:", chiedi("output", "create", "headless", "HEADLESS-2").strip(), flush=True)
    time.sleep(1)
    print("  schermi:", re.findall(r"Monitor (\S+).*\n\s+(\S+@\S+)", chiedi("monitors")), flush=True)
    return p


PROVE, SPORCHE = {}, []


def prova(f):
    PROVE[f.__name__] = f
    return f


def pronta(**k):
    a = App(**k)
    a.di("massima 1")
    a.aspetta("home", lambda s: int(s["righe"]) > 3)
    # Con la casa di prova vuota il riquadro del riepilogo ha il coniglio che si muove: chi ha già ascoltato non ce l'ha.
    a.di("riepilogo 0")
    return a


@prova
def avvio():
    """Partenza, home ferma, finestra nascosta."""
    da = time.time()
    a = App()
    a.di("massima 1")
    a.segui("avvio, primi 15 s", 15)
    a.misura("home ferma, niente in ascolto", riposo=10)
    a.profilo("ferma")
    a.di("riepilogo 0")
    a.misura("home ferma, senza il coniglio del riepilogo")
    a.di("pagina 1")
    a.misura("pagina Cerca ferma (coniglio)")
    a.di("pagina 0")
    a.di("libera")
    a.misura("home ferma, dopo malloc_trim")
    a.di("nascondi")
    a.misura("finestra nascosta, niente in ascolto")
    a.chiudi()


@prova
def animazioni():
    """In poco più di un minuto, tutto ciò che si muove con la musica."""
    a = pronta()
    a.di("passaggio 0")
    a.di("vinile 1")
    a.suona(1, "daft punk get lucky")
    a.aspetta("testo", lambda s: s["testo"].startswith("true"), 40)
    a.di("pagina 0")
    a.di("salta 0.25")
    a.misura("home, visualizer e testo", riposo=6)
    a.di("scenaccesa 0")
    a.misura("home, senza visualizer")
    a.profilo("casa", 4)
    a.di("grande 1")
    a.misura("grande, vinile e testo", riposo=4)
    a.profilo("grande", 4)
    a.di("solo 1")
    a.misura("grande, solo vinile")
    a.di("solo 0")
    a.di("grande 0")
    a.di("pagina 6")
    a.misura("equalizzatore")
    a.profilo("equalizza", 3)
    a.di("pagina 0")
    a.di("scenaccesa 1")
    a.di("scenapiena 1")
    a.misura("visualizer a tutto schermo")
    a.chiudi()


def peso(leggera, stretta):
    """Le stesse schermate con l'app intera e con quella minimale. Le altre scelte sono quelle di partenza, DJ compreso."""
    a = pronta()
    a.di(f"minimale {leggera}")
    # Come la trova chi l'ha già scelta: riaperta da capo.
    time.sleep(1)
    casa = a.casa
    a.chiudi(tieni=True)
    a = pronta(casa=casa)
    a.nuova = True
    if stretta:
        a.di("massima 0")
        a.di("misura 360 780")
    nome = ("minimale" if leggera else "completa") + (", telefono" if stretta else ", computer")
    a.misura(nome + ": home ferma", riposo=6)
    a.suona(1, "daft punk get lucky")
    a.aspetta("testo", lambda s: s["testo"].startswith("true"), 40)
    a.di("pagina 0")
    a.di("salta 0.25")
    a.misura(nome + ": home in ascolto", riposo=8)
    a.di("grande 1")
    a.misura(nome + ": player aperto", riposo=4)
    if not stretta:
        a.di("nascondi")
        a.misura(nome + ": finestra nascosta", riposo=4)
    a.chiudi()


@prova
def completa():
    peso(0, False)


@prova
def minimale():
    peso(1, False)


@prova
def completa_telefono():
    peso(0, True)


@prova
def minimale_telefono():
    peso(1, True)


def scorri_forte(a, nome, secondi=10, salto=240):
    """La home su e giù più in fretta che si può, come con la rotella lanciata: conta i cicli, la percentuale inganna."""
    x, y = (180, 500) if "telefono" in nome else (900, 700)
    prima, da, foto = tempi(a.pid), time.time(), int(a.di("stato")["immagini"])
    cicli = Cicli(a.pid)
    c0, g0, passi, verso = cicli(), scheda(a.pid), 0, -1
    while time.time() - da < secondi:
        a.di(f"scorri {x} {y} {verso * salto}")
        passi += 1
        if passi % 60 == 0:
            verso = -verso
        time.sleep(0.008)
    dt, dopo, c1, g1 = time.time() - da, tempi(a.pid), cicli(), scheda(a.pid)
    cicli.chiudi()
    fps = (int(a.di("stato")["immagini"]) - foto) / dt
    fili = collections.Counter()
    for t, (n, v) in dopo[1].items():
        fili["grafica" if t == a.pid else n] += v - prima[1].get(t, (n, 0))[1]
    m = memoria(a.pid)
    print(f"{nome:<44} RSS {m['Rss']:.0f} PSS {m['Pss']:.0f} (picco {m['picco']:.0f}, scheda {tessere(a.pid):.0f})  CPU {100 * (dopo[0] - prima[0]) / dt:.1f} GHz {(c1 - c0) / dt:.3f} GPU {(g1 - g0) / 1e7 / dt:.1f} img/s {fps:.0f}  "
          f"{ {n: round(100 * v / dt, 1) for n, v in fili.most_common(6) if v / dt > 0.004} }", flush=True)


def scorrimento(leggera, stretta):
    a = pronta()
    a.di(f"minimale {leggera}")
    time.sleep(1)
    casa = a.casa
    a.chiudi(tieni=True)
    a = pronta(casa=casa)
    a.nuova = True
    if stretta:
        a.di("massima 0")
        a.di("misura 360 780")
    nome = ("minimale" if leggera else "completa") + (", telefono" if stretta else ", computer")
    time.sleep(4)
    scorri_forte(a, nome + ": scorrere, prima volta")
    print("  righe:", a.di("stato")["righe"], flush=True)
    time.sleep(2)
    if os.environ.get("PROFILO"):
        a.di("campiona")
    scorri_forte(a, nome + ": scorrere, già vista", 8)
    if os.environ.get("PROFILO"):
        a.di(f"campionato {LAVORO}/scorri-{leggera}-{int(stretta)}.campioni")
    # Dopo quindici secondi le righe lontane si smontano.
    a.misura(nome + ": home ferma, dopo", 3, riposo=17)
    scorri_forte(a, nome + ": scorrere, dopo la sosta", 8)
    a.chiudi()


@prova
def scorri_minimale():
    scorrimento(1, False)


@prova
def scorri_completa():
    scorrimento(0, False)


@prova
def scorri_minimale_telefono():
    scorrimento(1, True)


@prova
def telefono():
    """La finestra stretta, come su un telefono."""
    a = pronta()
    a.di("misura 360 780")
    a.di("passaggio 0")
    a.di("vinile 1")
    a.suona(1, "daft punk get lucky")
    a.aspetta("testo", lambda s: s["testo"].startswith("true"), 40)
    a.di("pagina 0")
    a.di("salta 0.25")
    a.misura("telefono, home", riposo=6)
    a.profilo("tel-casa", 5)
    a.di("grande 1")
    a.misura("telefono, player col vinile", riposo=4)
    a.profilo("tel-grande", 5)
    a.di("testo 1")
    a.misura("telefono, testo", riposo=4)
    a.profilo("tel-testo", 5)
    a.chiudi()


@prova
def veloce():
    """Le schermate che contano di più, da rifare a 165 Hz, con l'altro disegnatore o col programma ottimizzato."""
    a = pronta()
    a.misura("home ferma", riposo=10)
    a.di("passaggio 0")
    a.suona(1, "daft punk get lucky")
    a.aspetta("testo", lambda s: s["testo"].startswith("true"), 40)
    a.di("pagina 0")
    a.misura("ascolto, home", riposo=15)
    a.di("scenaccesa 0")
    a.misura("ascolto, home, visualizer spento")
    a.di("scenaccesa 1")
    a.di("salta 0.25")
    a.di("grande 1")
    a.misura("grande, vinile e testo a tempo", riposo=6)
    a.di("solo 1")
    a.misura("grande, solo vinile")
    a.di("nascondi")
    a.misura("ascolto, finestra nascosta")
    a.chiudi()


@prova
def ascolto():
    a = pronta()
    a.di("passaggio 0")
    a.suona(1, "daft punk get lucky")
    a.di("pagina 0")
    a.misura("ascolto, home", riposo=15)
    a.profilo("ascolto")
    a.di("scenaccesa 0")
    a.misura("ascolto, home, visualizer spento")
    a.profilo("ascolto-senza")
    a.di("nascondi")
    a.misura("ascolto, finestra nascosta")
    a.profilo("nascosta")
    a.di("mostra")
    a.di("massima 1")
    a.di("scenaccesa 1")
    a.di("impostazioni 1")
    a.misura("ascolto, impostazioni aperte")
    a.di("impostazioni 0")
    a.di("massima 0")
    a.di("misura 1440 900")
    a.misura("ascolto, home, 1440x900")
    a.di("misura 412 915")
    a.misura("ascolto, home, telefono 412x915")
    a.di("grande 1")
    a.misura("ascolto, player grande, telefono", riposo=4)
    a.di("pausa")
    a.di("grande 0")
    a.di("massima 1")
    a.misura("in pausa, home", riposo=8)
    a.chiudi()


@prova
def grande():
    a = pronta()
    a.di("passaggio 0")
    a.suona(1, "daft punk get lucky")
    a.aspetta("testo", lambda s: s["testo"].startswith("true"), 40)
    a.di("salta 0.25")
    a.di("grande 1")
    a.di("vinile 0")
    a.misura("grande, copertina e testo a tempo", riposo=6)
    a.profilo("testo")
    a.di("vinile 1")
    a.misura("grande, vinile e testo a tempo")
    a.di("solo 1")
    a.misura("grande, solo vinile")
    a.profilo("vinile")
    a.di("vinile 0")
    a.misura("grande, solo copertina")
    a.di("solo 0")
    a.di("canvas 1")
    a.aspetta("canvas", lambda s: s["canvas"] == "true", 40)
    a.misura("grande, Canvas e testo", riposo=4)
    a.profilo("canvas")
    a.di("canvas 0")
    a.di("video 1")
    a.aspetta("video", lambda s: not s["film"].endswith("/0"), 40)
    a.misura("grande, videoclip e testo", riposo=4)
    a.profilo("video")
    a.di("video 0")
    a.chiudi()


@prova
def scene():
    a = pronta()
    a.di("passaggio 0")
    a.suona(1, "daft punk get lucky")
    a.di("pagina 0")
    nomi = ["NCS", "Corona", "Barre", "Onda", "Stelle", "Montagne"]
    a.di("scenapiena 1")
    for i, n in enumerate(nomi):
        a.di(f"scena {i}")
        a.misura(f"visualizer a tutto schermo, {n}", 6, riposo=3)
    a.profilo("scena")
    a.di("scenapiena 0")
    a.di("massima 1")
    a.di("pagina 6")
    a.misura("equalizzatore aperto, con le frequenze")
    a.chiudi()


@prova
def pagine():
    """Si sfoglia tanto: la memoria cresce? torna indietro?"""
    a = pronta()
    a.misura("sfogliare: prima", 6, riposo=8)

    def scorri(volte=25):
        for _ in range(volte):
            a.di("scorri 900 700 -400")
            time.sleep(0.05)

    cpu = tempi(a.pid)[0], time.time()
    a.di("pagina 0")
    scorri(40)
    print("  scorrere la home: CPU %.0f%%" % (100 * (tempi(a.pid)[0] - cpu[0]) / (time.time() - cpu[1])), flush=True)
    a.misura("dopo aver scorso la home", 4)
    cercati = ["daft punk", "pink floyd", "lucio battisti", "radiohead", "madonna", "coldplay", "vasco rossi", "the beatles", "queen", "maneskin"]
    for giro in range(2):
        for n in cercati:
            for tipo in (4, 3):
                a.di("pagina 1")
                a.di(f"cerca {tipo} {n}")
                time.sleep(1.5)
                a.aspetta("ricerca", lambda s: int(s["risultati"]) > 0, 15)
                a.di("apri 0")
                time.sleep(2.0)
                scorri(8)
        a.misura(f"giro {giro + 1}: 10 artisti e 10 album", 4)
    a.di("podcast scienza")
    for p in ("podcast", "libreria", "coda", "statistiche", "insieme", "scarichi", "cronologia", "dj", "equalizzatore"):
        a.di(f"pagina {PAGINA[p]}")
        time.sleep(1.5)
        scorri(4)
    for g in range(4):
        a.di("pagina 1")
        a.di(f"genere {g}")
        time.sleep(2)
        scorri(8)
    a.misura("altre pagine e quattro generi", 4)
    a.di("pagina 0")
    a.misura("di nuovo sulla home", 6, riposo=20)
    a.di("libera")
    a.misura("dopo malloc_trim", 4)
    a.chiudi()


@prova
def suono():
    """Il costo di ogni effetto, con la finestra nascosta così si vede solo l'audio."""
    a = pronta()
    a.di("passaggio 0")
    a.di("silenzi 0")
    a.suona(1, "daft punk get lucky")
    time.sleep(12)
    a.di("nascondi")
    a.misura("nascosta, visualizer lasciato acceso", 14, riposo=5)
    a.profilo("nascosta-scena")
    a.di("mostra")
    a.di("scenaccesa 0")
    time.sleep(1)
    a.di("nascondi")
    a.misura("solo audio", 14, riposo=3)
    a.di("equalizzatore 1")
    a.misura("audio con equalizzatore", 14)
    a.di("equalizzatore 0")
    a.di("velocita 1.25")
    a.misura("audio a velocita 1,25", 14)
    a.di("velocita 1")
    a.di("silenzi 1")
    a.misura("audio, salta i silenzi", 14)
    a.di("passaggio 1")
    a.di("salta 0.9")
    a.segui("dissolvenza tra due brani", 45)
    a.chiudi()


def mescola(a, nome, giri=2):
    for g in range(giri):
        s = a.aspetta("piano del mix", lambda s: s["mix"] != "", 90)
        prima = s["titolo"]
        print(f"  mix {g + 1}: {s['mix']}", flush=True)
        a.di("campiona")
        a.di("salta %.3f" % max(0.0, 1 - 40 / max(60, durata(s))))
        a.segui(f"{nome}, mix {g + 1}", 50)
        a.di(f"campionato {LAVORO}/{nome.replace(' ', '-').replace(',', '')}-{g + 1}.campioni")
        dopo = a.di("stato")
        print(f"  da «{prima}» a «{dopo['titolo']}»", flush=True)


@prova
def schermi():
    """Solo per controllare lo schermo finto."""
    a = pronta()
    a.di("passaggio 0")
    a.suona(1, "daft punk get lucky")
    time.sleep(4)
    x = a.di("stato")
    time.sleep(4)
    y = a.di("stato")
    print("  img/s", (int(y["immagini"]) - int(x["immagini"])) / 4, y["finestra"], flush=True)
    a.chiudi()


@prova
def partenza():
    """Chi lavora nei primi quindici secondi."""
    a = App()
    a.di("campiona")
    a.di("massima 1")
    a.di("riepilogo 0")
    a.segui("partenza", 15)
    a.di(f"campionato {LAVORO}/partenza.campioni")
    a.chiudi()


@prova
def memorie():
    """Di chi è la memoria: all'avvio, dopo aver suonato, dopo aver sfogliato."""
    a = pronta(altro={"CONSUMI_MEMORIA": "1"})
    time.sleep(15)
    a.di(f"memoria {LAVORO}/avvio.memoria")
    print("  avvio", a.di("stato")["heap"], flush=True)
    a.di("passaggio 2")
    a.suona(1, "calvin harris summer")
    a.di("pagina 0")
    time.sleep(60)
    a.di(f"memoria {LAVORO}/dj.memoria")
    print("  dj", a.di("stato")["heap"], flush=True)
    a.di("pausa")
    for n in ("queen", "coldplay", "madonna", "radiohead"):
        a.di("pagina 1")
        a.di(f"cerca 4 {n}")
        time.sleep(3)
        a.di("apri 0")
        time.sleep(3)
    a.di("pagina 0")
    time.sleep(5)
    a.di(f"memoria {LAVORO}/pagine.memoria")
    print("  pagine", a.di("stato")["heap"], flush=True)
    a.chiudi()


def durata(s):
    return float(s["secondi"]) or 200


@prova
def dj():
    a = pronta()
    a.di("passaggio 2")
    # Col lucchetto già in mano: aspettandolo dopo, le analisi sarebbero già finite.
    with Lucchetto():
        a.suona(1, "calvin harris summer")
        a.di("pagina 0")
        a.di("campiona")
        a.segui("DJ: primo minuto, analisi dei prossimi brani", 60)
        a.di(f"campionato {LAVORO}/analisi.campioni")
    a.misura("DJ, dopo le analisi, home")
    a.di("pagina 3")
    a.misura("DJ, pagina del mixer")
    a.di("pagina 0")
    a.di("scenaccesa 0")
    time.sleep(1)
    a.di("nascondi")
    with Lucchetto():
        mescola(a, "DJ finestra nascosta")
    a.di("mostra")
    a.chiudi()


@prova
def parti():
    a = pronta()
    a.di("passaggio 2")
    a.di("parti 1")
    with Lucchetto():
        a.suona(1, "calvin harris summer")
        a.di("scenaccesa 0")
        a.di("nascondi")
        a.di("campiona")
        a.segui("voce e base separate: primi 100 s", 100, 1)
        a.di(f"campionato {LAVORO}/parti.campioni")
    a.misura("voce e base separate: 40 s dopo", 6, riposo=40)
    with Lucchetto():
        mescola(a, "DJ con le parti", 1)
    a.misura("dopo il mix con le parti", 6, riposo=45)
    a.di("libera")
    a.misura("dopo il mix con le parti e malloc_trim", 4)
    a.chiudi()


@prova
def altro():
    """Scarichi e pagina nascosta."""
    a = pronta()
    a.di("cerca 1 daft punk harder better")
    time.sleep(3)
    a.aspetta("ricerca", lambda s: int(s["risultati"]) > 4)
    a.di("nascondi")
    with Lucchetto():
        for i in range(4):
            a.di(f"scarica {i}")
        a.segui("quattro scarichi insieme", 30)
    print("  scaricati:", sum(len(f) for _, _, f in os.walk(f"{a.casa}/Music")), "file; figli:", [leggi(f"/proc/{p}/comm").strip() for p in figli(a.pid)], flush=True)
    a.chiudi()
    agente = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"
    p = subprocess.Popen([BINARIO, "--pagina-nascosta", agente], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    p.stdin.write(json.dumps("String(1+1)") + "\n")
    p.stdin.flush()
    print("  pagina nascosta risponde:", p.stdout.readline().strip(), flush=True)
    for attesa in (3, 10):
        time.sleep(attesa)
        tutti = [p.pid, *figli(p.pid)]
        a0 = sum(tempi(x)[0] for x in tutti)
        time.sleep(4)
        print("  pagina nascosta:", {leggi(f"/proc/{x}/comm").strip(): round(memoria(x).get("Pss", 0)) for x in tutti}, "MB PSS; CPU %.1f%%" % (100 * (sum(tempi(x)[0] for x in tutti) - a0) / 4), flush=True)
    p.kill()


@prova
def lunga():
    """Sette minuti con tanti cambi: la memoria sale sempre?"""
    a = pronta()
    a.di("passaggio 2")
    if os.environ.get("PARTI"):
        a.di("parti 1")
    a.suona(1, "dua lipa levitating")
    a.di("pagina 0")
    inizio, ultimo, cambi, titolo = time.time(), time.time(), 0, ""
    with open(f"{LAVORO}/lunga{os.environ.get('PARTI', '')}.tsv", "w") as f:
        t_prima, w_prima = tempi(a.pid)[0], time.time()
        while time.time() - inizio < float(os.environ.get("DURATA", "420")):
            time.sleep(5)
            s, m, t, w = a.di("stato"), memoria(a.pid), tempi(a.pid)[0], time.time()
            if s["titolo"] != titolo:
                titolo, cambi, ultimo = s["titolo"], cambi + 1, time.time()
            f.write("\t".join(map(str, (round(w - inizio), round(m["Rss"]), round(m["Pss"]), round(m["picco"]), round(100 * (t - t_prima) / (w - w_prima)), s["heap"], len(tempi(a.pid)[1]), cambi, s["a"], s["mix"], titolo))) + "\n")
            f.flush()
            t_prima, w_prima = t, w
            if time.time() - ultimo > 28 and float(s["a"]) < 0.7:
                a.di("salta %.3f" % max(0.0, 1 - 32 / durata(s)))
    a.misura("dopo la prova lunga")
    a.di("nascondi")
    a.di("libera")
    a.misura("dopo la prova lunga, nascosta e malloc_trim", 4)
    a.chiudi()


if __name__ == "__main__":
    os.makedirs(LAVORO, exist_ok=True)
    if "KALULU_BUS" not in os.environ:
        # Un bus vuoto: coi servizi di sistema partirebbe un secondo portale dei documenti, che butta giù quello di chi usa il computer.
        bus = f"{LAVORO}/bus.conf"
        with open(bus, "w") as f:
            f.write('<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth><policy context="default">'
                    '<allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>')
        ambiente = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY", "HYPRLAND_INSTANCE_SIGNATURE")}
        os.execvpe("dbus-run-session", ["dbus-run-session", f"--config-file={bus}", "--", sys.executable, *sys.argv], {**ambiente, "KALULU_BUS": "1"})
    compositor = [schermo()]
    if os.environ.get("HERTZ"):
        compositor.append(hyprland(os.environ["HERTZ"]))
    try:
        for nome in sys.argv[1:]:
            print(f"== {nome}", flush=True)
            PROVE[nome]()
    finally:
        for c in reversed(compositor):
            c.send_signal(signal.SIGTERM)
            c.wait(10)
        for d in SPORCHE:
            shutil.rmtree(d, ignore_errors=True)
