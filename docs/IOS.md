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
- [x] 13. Compilare su macOS: SwiftUI su Linux si controlla solo nella sintassi
- [x] 14. Aprirla nel simulatore e guardare le schermate (41 pagine, 30/12/2026)
- [x] 15. Ritocchi chiesti dopo le schermate, qui sotto
- [ ] 16. Provarla su un iPhone vero

### Ritocchi del 30/12/2026

- [x] Prima configurazione completa come su Android (filo del coniglio, disegni), coi comandi in vetro; niente pulsanti sopra le scelte
- [x] Home: logo e saluto al centro e interi, icone in alto rifatte
- [x] Barra in basso centrata o lunga come quando c'è il mini lettore; quella della Cerca resta com'è
- [x] Mini lettore più alto e di vetro
- [x] Menu laterale attaccato a sinistra, in alto e in basso, tondo solo a destra; logo e account accanto alla faccia
- [x] Cerca: coi risultati spariscono titolo e cronologia, filtri subito in alto
- [x] Libreria: icone in alto sulla riga del titolo
- [x] Finestre dal basso attaccate al bordo, senza angoli tondi sotto
- [x] Lettore: testo in basso unito al bordo, come una finestra che spunta; onda di Material 3 nel cursore, copertina 3D
- [x] Forme di Material 3 per gli artisti
- [x] Icona vera di Spotify in Importa
- [ ] Schermata di blocco col Canvas, come Apple Music (scritta, si può provare solo su un iPhone vero)
- [x] Difetti visti: testo piccolo fermo sui puntini, titolo della coda tagliato, playlist ferma sul caricamento, nomi in inglese in libreria e podcast
- [x] Foto di ciò che mancava: copertina, copertina 3D, Canvas, coniglio che si muove, scanner, cronologia piena, riepilogo, tema chiaro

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
- **Vetro**: nella Cerca barra e campo sono quelli di iOS; altrove barra (`App/Bar.swift`), mini lettore e finestre dal basso (`Style/BottomSheet.swift`) sono nostri, perché quelli di iOS non si possono allargare né attaccare al bordo. I comandi di Kalulu usano `Style/Glass.swift`. Le liste restano piene: il vetro sta su ciò che galleggia.
- **Percorsi**: a partire dalla cartella dell'app, che iOS rinomina a ogni aggiornamento.
- **Testi**: in inglese dentro a `tr()` e `trf()`, meglio se gli stessi di Slint. Poi si lancia `strumenti/ios-lingue.py`; quelli solo di iPhone stanno in `ios/lingue/it.po`.
- **Icone e copertine**: le rifà `strumenti/ios-icone.py`.
- **Prova su Linux**: `cargo run --profile prove -p kalulu-ios --example finto_iphone` fa la parte di Swift: Home, ricerca, ascolto, testo, scaricamento.

## Limiti

- TV e casse che si trovano solo con SSDP (DLNA) non compaiono: per il multicast serve un permesso che Apple dà a mano. Google Cast, Sonos, Sendspin, FCast e gli altri Kalulu passano da Bonjour.
- Niente giro guidato coi filmati, che mostrano l'app di Android, e niente filo del coniglio nella prima configurazione.
- Aggiornarsi da sola non può: apre la pagina della versione nuova.
