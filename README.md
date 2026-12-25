<div align="center">

<img src="docs/immagini/icona.png" width="120" alt="Il coniglio di Kalulu con le cuffie">

# Kalulu

**Spotify e YouTube Music, un player solo.**

La tua libreria di Spotify e l'audio di YouTube Music in un'app veloce, scritta in Rust,<br>
che prende i colori da quello che ascolti.

![Linux](https://img.shields.io/badge/Linux-x64-f28d6e?style=flat-square)
![Windows](https://img.shields.io/badge/Windows-10_e_11-6e8df2?style=flat-square)
![Android](https://img.shields.io/badge/Android-8%2B-7ac77a?style=flat-square)
![Rust](https://img.shields.io/badge/Rust-2024-b7410e?style=flat-square)
[![Licenza GPL-3.0](https://img.shields.io/badge/licenza-GPL--3.0-a78bfa?style=flat-square)](LICENSE)

**Italiano** · [English](README.en.md)

[Scarica](#scarica) · [Che cosa fa](#che-cosa-fa) · [Sul telefono](#sul-telefono) · [Scorciatoie](#scorciatoie) · [Compilare](#compilare) · [Domande](#domande)

<img src="docs/immagini/home.webp" alt="La Home di Kalulu sul computer: accesso rapido, vinile che gira, testo e coda">

</div>

> Le immagini usano brani, artisti e copertine inventati.

## Scarica

Tutti i file sono nell'[ultima versione](https://github.com/HubDevCode/Kalulu/releases/latest).

| Sistema | File | Note |
|---|---|---|
| **Linux** | `Kalulu-<versione>-linux-x64.AppImage` | Ubuntu 24.04, Debian 13, Fedora 39 o più recenti, con PipeWire |
| **Windows** | `Kalulu-<versione>-windows-x64.exe` | Windows 10 e 11 a 64 bit, si installa senza amministratore |
| **Android** | `Kalulu-<versione>-android-universal.apk` | Android 8 o più recente, va bene per tutti |
| Android, più leggero | `…-android-arm64-v8a.apk` | Quasi tutti i telefoni |
| Android, x86 | `…-android-x86_64.apk` | Emulatori e pochi tablet |

<details>
<summary><b>Come si installa</b></summary>

**Linux.** Rendi eseguibile il file e aprilo:

```sh
chmod +x Kalulu-*-linux-x64.AppImage
./Kalulu-*-linux-x64.AppImage
```

Per accedere agli account dentro l'app serve WebKitGTK (`webkit2gtk-4.1`), che molte distribuzioni hanno già.

**Windows.** Apri l'installatore. Il programma non è firmato, quindi SmartScreen può avvisare: «Ulteriori informazioni», poi «Esegui comunque». Serve WebView2, già presente su Windows 11 e su quasi tutti i Windows 10.

**Android.** Apri l'APK e permetti l'installazione da questa origine quando il telefono lo chiede.

Accanto ai file c'è `SHA256SUMS`, per controllare che siano arrivati interi.

</details>

## Che cosa fa

### Un player che cambia faccia

Vinile che gira, copertina, Canvas a tutto sfondo o videoclip: scegli tu. I colori di tutta l'app seguono il brano. Se stai fermo tre secondi i comandi svaniscono e restano la musica e le parole; muovi il mouse e tornano.

| Vinile e testo | Canvas a tutto sfondo |
|---|---|
| <img src="docs/immagini/player-vinile.webp" alt="Player con il vinile a sinistra e il testo a destra"> | <img src="docs/immagini/player-canvas.webp" alt="Canvas a tutto sfondo con il testo al centro"> |

### Testi, parola per parola

Si accendono mentre vengono cantati e arrivano da dieci fonti. Puoi tradurli, leggerne la pronuncia, correggerli, spostarli a tempo e farne una cartolina da condividere, ferma o in video.

<img src="docs/immagini/condividi.webp" alt="La finestra per creare una cartolina con le parole di una canzone">

### DJ Mixer

Kalulu ascolta i brani, ne trova tempo, tonalità, strofe e ritornelli, poi li unisce come un DJ: a tempo, scambiando i bassi, con filtri ed eco. Può scegliere da solo il brano che lega meglio. Sul computer separa anche voce e base. Se preferisci, c'è la dissolvenza semplice, o niente.

<img src="docs/immagini/dj-mixer.webp" alt="DJ Mixer con le forme d'onda dei due brani e il punto di passaggio">

I dettagli sono in [docs/DJ-MIXER.md](docs/DJ-MIXER.md).

### Visualizer

Sei stili (NCS, Corona, Barre, Onda, Stelle, Montagne) e sei tavolozze, nel pannello o a tutto schermo.

<img src="docs/immagini/visualizer.webp" alt="Visualizer a corona attorno alla copertina">

### La tua musica, tutta insieme

Playlist, album, artisti, podcast, brani scaricati e file che hai già sul dispositivo, in un'unica libreria.

| Libreria | Podcast |
|---|---|
| <img src="docs/immagini/libreria.webp" alt="Libreria a griglia"> | <img src="docs/immagini/podcast.webp" alt="Pagina dei podcast"> |

### Statistiche e Wrapped

Quanto ascolti, chi, quando, e a fine anno un racconto animato da guardare e condividere.

| I tuoi ascolti | Kalulu Wrapped |
|---|---|
| <img src="docs/immagini/ascolti.webp" alt="Statistiche di ascolto giorno per giorno"> | <img src="docs/immagini/wrapped.webp" alt="La corsa degli artisti nel riepilogo dell'anno"> |

### Suono su misura, e in compagnia

| Equalizzatore | Ascolta insieme |
|---|---|
| <img src="docs/immagini/equalizzatore.webp" alt="Equalizzatore con curva e profili pronti"> | <img src="docs/immagini/insieme.webp" alt="Una stanza con codice, partecipanti e proposte"> |

<details>
<summary><b>Tutte le funzioni</b></summary>

**Ascolto**
- Passaggi senza pause, dissolvenza e DJ Mixer
- Equalizzatore con profili, velocità e tonalità, volume pareggiato, silenzi saltati
- Timer di spegnimento, radio da un brano, coda che si ritrova alla riapertura
- Download per ascoltare senza rete e file già sul dispositivo
- SponsorBlock per saltare le parti non musicali

**Spotify e YouTube Music**
- Libreria, playlist, «Mi piace» e mix di Spotify, abbinati ai brani di YouTube Music
- Ricerca, Home, classifiche, novità, podcast e videoclip
- Funziona anche senza accedere a niente

**Importare ed esportare**
- Playlist da Spotify, Apple Music, Deezer, Tidal, Amazon Music, CSV, M3U o testo
- Librerie e copie di sicurezza di Meld, InnerTune, ViMusic, Kreate, SimpMusic e altre app
- Esportazione in CSV e M3U, copia di sicurezza automatica

**Con gli altri e altrove**
- Stanze per ascoltare insieme, con proposte da approvare
- Musica su Google Cast, DLNA, Sonos e FCast, o su un altro dispositivo con Kalulu
- Discord, Last.fm e ListenBrainz
- Riconosce la canzone che stai sentendo

**Sul computer**
- Icona accanto all'orologio con i comandi; chiudendo la finestra scegli se uscire o restare in ascolto
- Finestra piccola, tasti multimediali, scorciatoie, link `kalulu://`
- Comandi per script e assistenti, in JSON o con MCP, spenti finché non li accendi

**Aspetto**
- Material You dai colori della copertina, o un colore tuo; chiaro, scuro e nero puro
- Tre mini lettori, icona a scelta e una configurazione iniziale che ti fa vedere le scelte prima di farle

<img src="docs/immagini/impostazioni.webp" alt="Le impostazioni dell'aspetto">

</details>

## Sul telefono

La stessa app, ripensata per le dita: mini lettore da trascinare, notifica con i comandi, musica a schermo spento.

<img src="docs/immagini/telefono.webp" alt="Kalulu sul telefono: Home, player, testo e Canvas">

Sui telefoni piccoli e quadrati, con la tastiera sotto allo schermo, l'app cambia disposizione da sola. Inizi a scrivere da qualunque pagina e parte la ricerca.

<img src="docs/immagini/quadrato.webp" alt="Kalulu su uno schermo quadrato: Home, player e testo">

## Scorciatoie

| Tasto | Che cosa fa | Tasto | Che cosa fa |
|---|---|---|---|
| `Spazio` | Suona o pausa | `T` | Player grande |
| `N` · `Ctrl →` | Brano dopo | `F` | Schermo intero |
| `P` · `Ctrl ←` | Brano prima | `L` | Testo |
| `←` `→` | Indietro e avanti di qualche secondo | `Q` | Coda |
| `0`–`9` | Vai a un decimo del brano | `V` | Video |
| `↑` `↓` · `M` | Volume, muto | `D` | Dispositivi |
| `S` · `R` | Casuale, ripeti | `Ctrl K` | Cerca |
| `Ctrl ,` | Impostazioni | `Ctrl /` | Tutte le scorciatoie |

## A che punto è

La 3.0 è la riscrittura completa di Kalulu, che prima era in Go. Che cosa è provato, che cosa no e che cosa manca è scritto, voce per voce, in [docs/PIANO.md](docs/PIANO.md). In breve:

- **Linux** è la versione più provata.
- **Windows** finora è stato provato solo con Wine, non su un PC vero.
- **Android** gira su telefono ed emulatore; mancano widget, Android Auto e voce e base separate nel DJ.
- L'interfaccia per ora è solo in italiano.

Hai trovato un problema? [Apri una segnalazione](https://github.com/HubDevCode/Kalulu/issues) dicendo sistema, versione e che cosa stavi facendo.

## Compilare

```sh
git clone https://github.com/HubDevCode/Kalulu
cd Kalulu
cargo run --release -p kalulu-app
```

Su Linux servono Rust, clang, pkg-config, FFmpeg 9 e i file di sviluppo di PipeWire e fontconfig. La prima volta ci mette parecchio.

<details>
<summary><b>Prove</b></summary>

```sh
cargo test -p kalulu-app               # disegna le schermate in target/schermate e prova i gesti
cargo run --release -p kalulu-prova    # audio da YouTube, analisi e mix da terminale
```

</details>

<details>
<summary><b>Pacchetti per Linux, Windows e Android</b></summary>

**Linux.** Servono gcc, make, perl e meson. La FFmpeg nel pacchetto è la 9.1, come quella con cui si compila: se cambia versione maggiore, va cambiata anche in `linux/ffmpeg.sh`.

```sh
cargo build --release --locked -p kalulu-app
linux/appimage.sh                      # target/linux/
```

**Windows, da Linux.** Servono mingw-w64, il target `x86_64-pc-windows-gnu` di Rust, meson, 7z, zip e wine, usato solo per fare l'installatore.

```sh
windows/pacchetto.sh                   # target/windows/: cartella, zip e installatore
```

**Android.** Servono l'SDK con l'NDK e `cargo-ndk`.

```sh
android/apk.sh arm64-v8a x86_64 universale   # target/android/
```

Senza altro, l'APK è firmata con una chiave di prova fatta sul momento. Quella vera si passa con `KALULU_KEYSTORE` e `KALULU_KEYSTORE_PASSWORD`, e la sua impronta deve essere quella in `android/firma.txt`.

</details>

<details>
<summary><b>Pubblicare una versione</b></summary>

Fa tutto GitHub, con `.github/workflows/pacchetti.yml`:

1. aggiorna `version` in `Cargo.toml`;
2. manda un'etichetta con lo stesso numero, per esempio `v3.0.0`;
3. GitHub costruisce e firma i pacchetti e prepara la versione **in bozza**;
4. prova i file e pubblicala: il sito accende da solo i pulsanti per scaricare.

Per firmare l'APK servono i segreti `FIRMA_KEYSTORE` (il file della chiave in base64) e `FIRMA_PASSWORD`.

</details>

<details>
<summary><b>Com'è fatto</b></summary>

| Cartella | Contenuto |
|---|---|
| `crates/kalulu-app` | L'app e l'interfaccia, in [Slint](https://slint.dev) |
| `crates/kalulu-core` | Coda, playlist, resoconti: unisce tutte le parti |
| `crates/kalulu-player`, `kalulu-dj`, `kalulu-stems` | Suono, mix, voce e base separate |
| `crates/kalulu-youtube`, `kalulu-token`, `kalulu-spotify` | I servizi musicali |
| `crates/kalulu-lyrics`, `kalulu-visuals`, `kalulu-wrapped` | Testi, copertine animate e Canvas, riepilogo |
| `crates/kalulu-data`, `kalulu-files`, `kalulu-import` | Dati, file e importazioni |
| `crates/kalulu-together`, `kalulu-connect`, `kalulu-cast`, `kalulu-remote` | Stanze, altri dispositivi, TV e casse, comandi |
| `crates/kalulu-desktop`, `kalulu-windows`, `kalulu-android`, `kalulu-phone` | Ciò che cambia da un sistema all'altro |
| `linux`, `windows`, `android` | Script dei pacchetti |
| `vendor` | Slint con qualche correzione |
| `sito` | Il sito |
| `docs` | [Piano e stato](docs/PIANO.md), [grafica](docs/GRAFICA.md), [DJ](docs/DJ-MIXER.md) |

</details>

## Domande

<details>
<summary><b>Serve un account?</b></summary>

No. Senza account cerchi, ascolti e salvi musica. Collegando Spotify ritrovi la tua libreria, collegando Google quella di YouTube Music.
</details>

<details>
<summary><b>L'audio viene da Spotify?</b></summary>

No. Da Spotify arrivano libreria, playlist e Canvas; l'audio viene da YouTube Music.
</details>

<details>
<summary><b>Quanto costa? Ci sono pubblicità?</b></summary>

È gratis, è software libero e Kalulu non aggiunge pubblicità.
</details>

<details>
<summary><b>Può smettere di funzionare?</b></summary>

Sì: dipende da servizi che non controlliamo. Quando cambiano qualcosa, può servire una versione nuova.
</details>

## Grazie a

- [Meld](https://github.com/FrancescoGrazioso/Meld), da cui vengono funzioni e logica, e [InnerTubeX](https://github.com/MetrolistGroup/innertubex)
- [Slint](https://slint.dev), [FFmpeg](https://ffmpeg.org), [PipeWire](https://pipewire.org) e [ONNX Runtime](https://onnxruntime.ai)

## Licenza

[GPL-3.0](LICENSE). Kalulu è un progetto indipendente: non è fatto, approvato o sostenuto da Spotify, Google, YouTube, Apple o Discord. I marchi sono dei rispettivi proprietari.
