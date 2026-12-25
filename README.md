# Kalulu

Client musicale scritto in Rust: la libreria di Spotify e l'audio di YouTube Music in un'unica app.

È la riscrittura in Rust di [Meld](https://github.com/FrancescoGrazioso/Meld), con le stesse funzioni e la stessa logica, ma con una grafica propria.

> **Stato:** si usa, sul computer. Dentro c'è quasi tutto Meld: ascolto, home, ricerca, libreria, playlist, testi, equalizzatore, DJ Mixer, scarichi, importazione, statistiche, riepilogo dell'anno, copertine animate, TV e casse, altri dispositivi, comandi da altri programmi. Non sono ancora stati provati gli accessi con un account vero e gli apparecchi veri. Mancano la versione Android, i testi di Lyprio, la pronuncia del thai e il controllo delle versioni nuove: l'elenco è in [docs/PIANO.md](docs/PIANO.md).

## Obiettivi

- **Stessa logica di Meld:** abbinamento dei brani, coda, precaricamento, crossfade, cache, like e gestione degli errori.
- **Stessa velocità o migliore:** da misurare con Meld sugli stessi brani.
- **Tutto in Rust**, grafica compresa. FFmpeg, PipeWire (o WASAPI) e la WebView di sistema restano librerie native, come in Meld.
- **Mobile e desktop:** prima il desktop Linux, poi Android. Le altre piattaforme si valutano dopo.

## Grafica

La base è **Material 3**, come in Meld: ruoli di colore, tipografia, forme, stati e movimento. Serve a dare un formato coerente a tutta l'app.

Lo stile viene dai disegni in `concept/`; le regole complete sono in [docs/GRAFICA.md](docs/GRAFICA.md):

1. I concept danno la direzione creativa: disposizione, carattere e idee. Vanno migliorati, non copiati al pixel.
2. Material 3 dà le regole: dove il concept non dice niente, si segue Material 3.
3. Mobile e desktop condividono colori, forme e componenti, ma ognuno ha la sua disposizione.

Strumento: [Slint](https://slint.dev).

## Prove

```sh
cargo run --release -p kalulu-app      # apre Kalulu (la prima volta compila a lungo; senza --release è solo un po' più lento)
cargo test -p kalulu-app               # disegna le schermate in target/schermate
cargo run --release -p kalulu-prova    # audio da YouTube, analisi e mix da terminale
```

### Windows

Da Linux, con mingw-w64, il target `x86_64-pc-windows-gnu` di Rust, meson, 7z, zip e wine (che serve solo a fare l'installatore):

```sh
windows/pacchetto.sh                   # target/windows/: cartella, zip e installatore
```

Che cosa è provato e che cosa no è in [docs/PIANO.md](docs/PIANO.md#windows).

### Linux

Servono gcc, make, perl e meson; il resto si scarica da solo. La FFmpeg dentro al pacchetto è la 9.1, quella con cui si compila il programma: se quella di sistema cambia versione maggiore, va cambiata anche in `linux/ffmpeg.sh`.

```sh
cargo build --release --locked -p kalulu-app
linux/appimage.sh                      # target/linux/Kalulu-<versione>-linux-x64.AppImage
```

Gira da Ubuntu 24.04, Debian 13 e Fedora 39 in poi (glibc 2.38), con PipeWire.

### Android

Servono l'SDK con l'NDK e `cargo-ndk`. Ogni nome è un'APK; quella universale contiene le altre due.

```sh
android/apk.sh arm64-v8a x86_64 universale   # target/android/Kalulu-<versione>-android-<quale>.apk
```

La firma viene da `android/prova.keystore`, che non sta nel git: Android aggiorna l'app solo se la firma resta la stessa, quindi va conservata.

### Pubblicare

Il sito e il controllo delle versioni cercano questi nomi nell'ultima versione su GitHub (etichetta `v3.0.0`):

| File | Da |
|---|---|
| `Kalulu-3.0.0-linux-x64.AppImage` | `linux/appimage.sh` |
| `Kalulu-3.0.0-windows-x64.exe` | `windows/pacchetto.sh` |
| `Kalulu-3.0.0-android-universal.apk` | `android/apk.sh universale` |
| `Kalulu-3.0.0-android-arm64-v8a.apk` | `android/apk.sh arm64-v8a` |
| `Kalulu-3.0.0-android-x86_64.apk` | `android/apk.sh x86_64` |

## Cartelle

| Cartella | Contenuto |
|---|---|
| `concept/mobile` | Concept per telefono |
| `concept/desktop` | Concept per computer |
| `riferimenti/` | Codice originale da consultare, escluso da git |

## Tappe

Il lavoro è diviso come descritto in [docs/PIANO.md](docs/PIANO.md).

- [x] **1. Motore audio:** da un link YouTube al suono (InnerTube, SABR, token, FFmpeg, PipeWire)
- [x] **2. Coda, riproduzione e [DJ Mixer](docs/DJ-MIXER.md):** precaricamento, gapless, crossfade, cache, ripresa dopo gli errori
- [ ] **3. Spotify:** accesso, libreria, ricerca, abbinamento, like
- [x] **4. Sistema grafico:** Material 3 adattato ai concept, colori, componenti
- [x] **5. Schermate desktop**
- [ ] **6. Schermate mobile e Android**
- [ ] **7. Resto di Meld:** testi, download, radio, file locali, Listen Together, scrobbling e altro
- [ ] **8. Confronto con Meld:** velocità, memoria, funzioni mancanti

## Riferimenti

Versioni usate come base:

- Meld: `dd113f85303f34f25b5cad2918c52a96e500cbc1`
- [InnerTubeX](https://github.com/MetrolistGroup/innertubex): `e1909869d447f6bc8b570f61c03070e61ea974bc`

Per riscaricarle:

```sh
git clone https://github.com/FrancescoGrazioso/Meld riferimenti/meld
git clone https://github.com/MetrolistGroup/innertubex riferimenti/innertubex
git -C riferimenti/meld checkout dd113f85303f34f25b5cad2918c52a96e500cbc1
git -C riferimenti/innertubex checkout e1909869d447f6bc8b570f61c03070e61ea974bc
```

## Licenza e crediti

GPL-3.0, la stessa di Meld e InnerTubeX: vedi [LICENSE](LICENSE). Kalulu deriva dal lavoro di Meld, [Metrolist](https://github.com/MetrolistGroup/Metrolist) e InnerTubeX.

Non è affiliato a Spotify, YouTube o Google. Usa API non ufficiali, che possono smettere di funzionare.
