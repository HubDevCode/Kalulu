# Kalulu per iPhone

La grafica di Kalulu rifatta in SwiftUI col Liquid Glass di iOS 26. È una copia a parte: sta sul ramo `ios` e non tocca l'app ufficiale.

**A che punto è.** C'è lo stile, coi dati inventati di `demo.rs`: si naviga dappertutto ma non esce musica. Il codice Swift è stato scritto su Linux e **non è mai stato compilato**: alla prima costruzione qualche errore da sistemare è da mettere in conto.

## Costruirla

Serve un Mac con Xcode 26.1 o più recente e Rust. Si apre `ios/Kalulu.xcodeproj` e si preme Play: la libreria in Rust la compila Xcode da sé (`ios/costruisci-rust.sh`).

Senza Mac c'è `.github/workflows/ios.yml`: quando il ramo `ios` arriva su GitHub, costruisce un IPA **senza firma** e lo lascia tra i file della prova. Per installarlo va firmato, con AltStore o Sideloadly e il proprio Apple ID (dura 7 giorni) o con un account da sviluppatore.

## Com'è fatta

| Cartella | Che cosa c'è |
| --- | --- |
| `crates/kalulu-ios` | Il ponte in Rust: colori, colore della copertina, coniglio, spartito e forme. Usa `bunny.rs` e `stave.rs` dell'app; `palette.rs` e `forms.rs` sono copie di `theme.rs` e `shapes.rs` senza Slint |
| `ios/Kalulu/App` | Avvio, barra, menu laterale, dove si è |
| `ios/Kalulu/Style` | Tavolozza, vetro, copertine, righe, disegni |
| `ios/Kalulu/Pages`, `Player`, `Settings` | Le pagine |
| `ios/Kalulu/Engine` | Lo stato e `Engine`, ciò che la grafica chiede al motore. Oggi risponde `DemoEngine` |

- **Vetro**: barra, campo di ricerca, mini lettore, finestre, menu e barre in alto sono quelli di iOS. I comandi di Kalulu usano `glassEffect` passando da `Style/Glass.swift`. Le liste restano piene: il vetro sta su ciò che galleggia.
- **Colori**: `Look` prende il colore dalla copertina e ne fa la stessa tavolozza di Android. Le viste la leggono da `@Environment(\.colors)`.
- **Testi**: in inglese dentro a `tr()` e `trf()`. Dopo averne aggiunti si lancia `strumenti/ios-lingue.py`; quelli solo di iPhone si traducono in `ios/lingue/it.po`.
- **Icone e copertine**: le rifà `strumenti/ios-icone.py`. Quella di Natale parte da un disegno di 288 punti ed è un po' morbida.

## Che cosa manca

1. Il motore: una classe `Engine` che chiami i crate di Kalulu, con l'audio su AVAudioEngine o CoreAudio, i comandi nella schermata di blocco e AirPlay.
2. FFmpeg e i crate che dipendono dal sistema (`kalulu-desktop`, `kalulu-phone`) per iOS.
3. Gli accessi agli account, i file del telefono, l'importazione, i dispositivi e le stanze vere.
4. Canvas, copertine animate e video: il player col Canvas c'è e aspetta solo l'indirizzo del filmato (`Song.film`); oggi il primo brano di prova mostra una foto ferma, da `ios/prove`.
5. Della grafica: caratteri da importare, densità, copertine delle raccolte, ordine delle fonti dei testi, giro iniziale coi filmati, editor completo della cartolina.
