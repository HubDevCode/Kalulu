# Kalulu per iPhone

La Kalulu vera, con lo stesso motore in Rust delle altre versioni e la grafica rifatta in SwiftUI col Liquid Glass di iOS 26. Sta sul ramo `ios` e non tocca l'app ufficiale.

## I passi

- [x] 1. Motore senza finestra: `kalulu-app` con la funzione `vetro` gira nel suo thread
- [x] 2. Ponte tipizzato: `K.swift` nasce dai `global` di Slint
- [x] 3. Le risposte del telefono: file, condivisione, fotocamera, microfono, siti di accesso, comandi nella schermata di blocco
- [x] 4. Audio con CoreAudio, FFmpeg ridotto con VideoToolbox
- [x] 5. Dispositivi in rete col Bonjour di sistema
- [x] 6. Colori, copertine, navigazione, menu, avvisi
- [x] 7. Home, ricerca, coniglio che riconosce, codici Spotify, libreria, raccolte
- [x] 8. Lettore, Canvas, video, testi parola per parola, visualizer
- [x] 9. Cronologia, scaricati, podcast, statistiche, riepilogo dell'anno, importazione
- [x] 10. Insieme, equalizzatore, mixer DJ, dispositivi, timer, velocità
- [x] 11. Account, condivisione, aggiornamenti, copie di riserva
- [x] 12. Tutte le impostazioni e la prima configurazione
- [ ] 13. Compilare su macOS: SwiftUI su Linux si controlla solo nella sintassi
- [ ] 14. Aprirla nel simulatore e guardare le schermate
- [ ] 15. Provarla su un iPhone vero

## Costruirla

Serve un Mac con Xcode 26.1 o più recente e Rust. Si apre `ios/Kalulu.xcodeproj` e si preme Play: FFmpeg e motore li compila Xcode da sé (`ios/ffmpeg.sh`, `ios/costruisci-rust.sh`).

Senza Mac c'è `.github/workflows/ios.yml`: quando il ramo `ios` arriva su GitHub costruisce un IPA **senza firma**, apre l'app nel simulatore e lascia schermate ed errori tra i file della prova. L'IPA va firmato, con AltStore o Sideloadly e il proprio Apple ID (dura 7 giorni) o con un account da sviluppatore.

La storia locale contiene file che online non devono finire (`concept/`, `docs/SISTEMAZIONI.md`): si carica da un clone di quella pubblica.

## Com'è fatta

| Cartella | Che cosa c'è |
| --- | --- |
| `crates/kalulu-app` con `vetro` | Il motore. `ui/vetro.slint` tiene solo lo stato, `src/glass.rs` lo traduce in JSON, `ponte_swift.rs` scrive `K.swift` |
| `crates/kalulu-ios` | Le funzioni C del ponte, colori, coniglio, forme |
| `crates/kalulu-bonjour` | La ricerca in rete: `mdns-sd`, o su iPhone il sistema |
| `ios/Kalulu/Engine` | `K.swift` (generato), `Bridge`, e le risposte del telefono |
| `ios/Kalulu/App` | Avvio, barra, menu laterale, dove si è |
| `ios/Kalulu/Style` | Tavolozza, vetro, copertine, righe, disegni |
| `ios/Kalulu/Pages`, `Player`, `Settings` | Le pagine |

- **Chi decide**: il motore. Swift mostra `K.*` e ne chiama i comandi; `Nav` tiene le pile di pagine e segue quella del motore.
- **Vetro**: barra, campo di ricerca, mini lettore, finestre e barre in alto sono quelli di iOS. I comandi di Kalulu usano `Style/Glass.swift`. Le liste restano piene: il vetro sta su ciò che galleggia.
- **Percorsi**: a partire dalla cartella dell'app, che iOS rinomina a ogni aggiornamento.
- **Testi**: in inglese dentro a `tr()` e `trf()`, meglio se gli stessi di Slint. Poi si lancia `strumenti/ios-lingue.py`; quelli solo di iPhone stanno in `ios/lingue/it.po`.
- **Icone e copertine**: le rifà `strumenti/ios-icone.py`.
- **Prova su Linux**: `cargo run --profile prove -p kalulu-ios --example finto_iphone` fa la parte di Swift: Home, ricerca, ascolto, testo, scaricamento.

## Limiti

- TV e casse che si trovano solo con SSDP (DLNA) non compaiono: per il multicast serve un permesso che Apple dà a mano. Google Cast, Sonos, Sendspin, FCast e gli altri Kalulu passano da Bonjour.
- Niente giro guidato coi filmati, che mostrano l'app di Android, e niente filo del coniglio nella prima configurazione.
- Aggiornarsi da sola non può: apre la pagina della versione nuova.
