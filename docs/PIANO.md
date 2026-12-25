# Piano e regole di lavoro

Kalulu riscrive Meld in Rust con le stesse funzioni e la stessa logica. L'originale è in `riferimenti/meld` e `riferimenti/innertubex`: si legge quello prima di scrivere, non si va a memoria.

## Chi fa cosa

| Parte | Cartelle | Ramo |
|---|---|---|
| Logica di Meld | tutti i crate tranne quelli sotto | `motore` |
| DJ Mixer | `crates/kalulu-dj` | `master` |
| Grafica | `crates/kalulu-app`, `docs/GRAFICA.md` | `master` |

La logica non dipende dalla grafica: espone stato, comandi ed eventi.

## Tappe della logica, in ordine

1. **YouTube:** scelta e salute dei client, firme e parametro `n`, token, SABR/UMP, ripieghi, ricerca, sfoglia, home, code e radio
2. **Player:** decodifica con le librerie FFmpeg, uscita PipeWire, coda, ripeti, casuale, precaricamento, gapless, dissolvenza, normalizzazione, ripresa dagli errori, cache; punto d'innesto per `kalulu_dj::Mixer`; MPRIS
3. **Dati:** SQLite, cronologia, libreria, impostazioni, backup
4. **Spotify:** accesso, libreria, ricerca, abbinamento con gli stessi punteggi, like, home
5. **Home e libreria:** ordine e regole di `HomeShelfBuilder`
6. **Testi:** fonti, sincronizzazione per parola, traduzione, romanizzazione
7. **Il resto:** download, file locali, podcast, equalizzatore, Insieme, Device Connect, riconoscimento, scrobbling, Discord, SponsorBlock, timer, statistiche

## Regole

- Test per ogni logica portata, usando i casi dei test di Meld quando esistono.
- Prove dal vivo solo senza account e poche alla volta. Niente credenziali nel codice, nei test o nei log.
- Un commit per ogni pezzo finito, in italiano. Niente push.
- Quello che non funziona o manca si scrive qui sotto, non si nasconde.

## Stato

Confronto tra le cartelle di Meld e i crate, fatto il 24/12/2026. Le voci si spuntano quando sono scritte e provate.

### Fatto

- [x] YouTube: client, firme, `n`, SABR, ripieghi, ricerca, sfoglia, home, code, radio, dirette, account, cronologia sul server, podcast, versione audio dei video (`kalulu-youtube`), token PO (`kalulu-token`)
- [x] Player: FFmpeg, PipeWire, coda, gapless, dissolvenza, mix DJ, normalizzazione, cache, MPRIS, equalizzatore, velocità e tono, spettro, timer, silenzi (`kalulu-player`)
- [x] Dati: libreria, playlist, cronologia, statistiche, impostazioni, backup, database di Meld (`kalulu-data`)
- [x] Spotify: accesso, libreria, ricerca, modifiche, abbinamento, coda, "mi piace", home, mix (`kalulu-spotify`)
- [x] Home e libreria mescolata, anche in un ordine scelto a mano (`kalulu-home`)
- [x] Testi: 10 fonti, parola per parola, modifica, pronuncia, traduzione (anche DeepL senza chiave), elenco dei modelli AI (`kalulu-lyrics`)
- [x] Servizi: Last.fm, ListenBrainz, teal, Discord, SponsorBlock, riconoscimento (`kalulu-services`)
- [x] Download e file locali (`kalulu-files`), Insieme (`kalulu-together`)
- [x] Coda salvata ogni 30 secondi, voti, resoconti, preset, playlist qui e su YouTube con annulla, lista di Spotify in playlist (`kalulu-core`)

### Mancava al confronto

- [x] Importazione di playlist: CSV, M3U, testo, Spotify, Apple Music, Deezer, Tidal, Amazon; esportazione CSV e M3U (`kalulu-import`; Amazon solo con pagina finta)
- [x] Librerie di altre app: InnerTune, ViMusic, Kreate, SimpMusic, Prism, BitChord; backup automatico (`kalulu-data`)
- [x] Device Connect (`kalulu-connect`): provato solo tra due copie di Kalulu su localhost, mai con un Meld vero. Le versioni di Meld senza codice di abbinamento non si collegano; il riporto della musica non passa lo scrobbling già iniziato
- [x] Google Cast, DLNA, Sonos, FCast (`kalulu-cast`): provati solo con apparecchi finti su localhost. Si trasmette solo l'audio; velocità, tono, equalizzatore e dissolvenze là non valgono
- [x] Copertine animate, immagini e filmati degli artisti, Canvas di Spotify, videoclip (`kalulu-visuals`, `YouTube::video`): Apple e YouTube provati dal vivo. Il videoclip usa solo i client con indirizzo diretto, non SABR; il Canvas con l'account è da provare
- [x] Riepilogo dell'anno (`Recap` in `kalulu-core`), statistiche con periodi, mappa e ascolti di Last.fm, alias degli artisti (`kalulu-data`). Provati con dati finti. Gli ascolti si contano nel fuso di adesso, non in quello in cui sono stati fatti
- [x] API remota (`kalulu-remote`): ricerca, playlist e riproduzione per script e assistenti, in JSON o come strumenti MCP; una chiave per programma, solo da questo computer se non si apre alla rete
- [x] Cose da programma del computer (`kalulu-desktop`): link di YouTube, Meld e `kalulu://`, scorciatoie, controllo delle versioni su GitHub, una sola copia aperta, colori di Matugen, resoconti degli errori. I pacchetti si scaricano dalla pagina: su Linux non li installa neanche Meld. I tasti si riconoscono dal carattere che scrivono, non dalla posizione; un arresto fuori da Rust (per esempio in FFmpeg) non lascia resoconto
- [x] Impostazioni nell'ordine di Meld, con ricerca e Servizi collegati. `tests/impostazioni.rs` apre ogni pagina e prova interruttori, scelte e cursori col motore vero
- [ ] Impostazioni di Meld senza ancora una funzione dietro, quindi assenti: icona dell'app, disposizioni Canvas e Stage, tipi di player vintage e classico, sfondo a gradiente animato, ricerca fluttuante, finestra con cornice di sistema, avanzamento nella barra delle applicazioni, mini player su tutte le aree di lavoro, fonte di immagini e banner degli artisti, lingua dell'app, aggiornamenti, casuale classico, dimensione dei sottotitoli video, quando far partire la traduzione, testo originale con la pronuncia, ritaglio delle copertine, font Maple Mono, cronologia della coda, tenere le playlist scaricate
- [ ] Testi: Lyprio (vuole una chiave privata di Metrolist), pronuncia del thai senza rete

Non si portano per ora: iOS e quello che esiste solo sui telefoni e non è scritto in «Android» (widget, Android Auto, Wear).

Limiti da sapere:

- «Ascolta su Kalulu» su Discord passa da `sito/ascolta/`, da pubblicare su GitHub Pages del repository Kalulu; la versione 2.5.4 (quella in Go) non apre i link `kalulu://`: serve pubblicare questa.
- Discord: con l'account collegato (OAuth ufficiale, con l'app Kalulu registrata su Discord) parla col server; senza, col programma aperto sul computer. L'accesso è provato fino alla pagina di Discord, mai con un account.
- Nelle stanze un server senza cifratura si avvisa con un messaggio, senza la finestra di conferma di Meld.
- Il sito di accesso si apre dentro Kalulu e vuole WebKitGTK; senza, resta il cookie incollato. Provato fino alla pagina di Google e Spotify, mai con un account. Le passkey non vanno: serve la password.
- I passaggi del DJ a metà canzone sono provati su analisi vere e su suoni finti, non a orecchio.
- Il controllo delle versioni nuove è scritto ma non collegato: serve il nome del progetto su GitHub.
- `assets/kalulu.desktop` apre i link `kalulu://`, ma va installato a mano finché non c'è un pacchetto.
- Comandando un altro dispositivo, una lista di Spotify si avvia tutta dal menu e non da un brano a scelta.
- Trasmissione e Device Connect non sono mai stati provati con dispositivi veri.
- L'importazione da Amazon e quella dei backup di altre app sono provate solo con dati costruiti a mano.
- `Conversion` e `send_likes` in `kalulu-core` non hanno una prova dedicata.

Da provare con un account vero, che qui non c'era: tutto l'accesso a Spotify e a Google.

## Computer e telefono alla pari

Ciò che era nato sul telefono e adesso c'è anche nella finestra grande (`tests/computer.rs` lo prova col mouse):

- Mini lettore di Meld (Espressivo, Moderno, Vintage, sfondi e tasti) nella barra e nella finestra piccola; trascinandolo di lato cambia brano, in su apre il player, in giù chiude la musica
- Aggiornare la pagina aperta col tasto in fondo al menu o con F5; icone a scelta in cima alla Home; «Suona dopo» e «Metti in coda» passando sopra a una riga
- Player: dispositivi, timer e riga del testo; copertina lucida che segue il mouse; davanti al solo Canvas e nel videoclip i comandi spariscono da fermi
- Esc chiude ciò che sta più in alto, nello stesso ordine del tasto Indietro (`engine/back.rs`)
- Icona a scelta e «Varie» (`engine/habits.rs`): schermo acceso, pausa a volume zero, ripresa con le cuffie Bluetooth. Le ultime due sono scritte ma provate solo in parte: mai con cuffie vere, e lo schermo acceso solo chiedendolo al desktop

Restano solo del telefono: vibrazione, sensori, «Mi piace» nella notifica, fermarsi quando si toglie dalle app recenti.

## Android

Stessa app e stessa interfaccia (la vista stretta), da Android 8 in su. `android/apk.sh` fa l'APK con i soli strumenti dell'SDK; prima serve `android/ffmpeg.sh`. Java sta in `android/java`, il ponte in `kalulu-phone`, ciò che cambia nell'app in `phone.rs` ed `engine/pocket.rs`.

Provato nell'emulatore (Android 14, x86_64), senza account:

- [x] Configurazione iniziale, Home, ricerca con la tastiera, artista, impostazioni, menu, tasto indietro, telefono girato
- [x] Musica: riproduzione, salto, brano dopo, passaggio del DJ, testo sincronizzato, musica in sottofondo e a schermo spento
- [x] Notifica e comandi di Android (pausa, avanti, copertina), link di YouTube Music aperti con Kalulu
- [x] Musica che è già sul telefono, copia di sicurezza salvata con la scelta dei file, cartolina condivisa e copiata
- [x] Videoclip, anche saltando avanti: su Android la rete la legge Kalulu (`web.rs`), non FFmpeg
- [x] Pagina di accesso di Google aperta dentro l'app e richiusa

Scritto ma mai provato:

- [ ] Accesso completo a Google, Spotify e Discord: serve un account vero
- [ ] Telefono vero (arm64): suono, consumi, cuffie staccate, chiamate in arrivo, Bluetooth
- [ ] Riconoscimento dal microfono (si è visto solo che chiede il permesso e ascolta), copertine animate, ripristino di una copia, importazione da file, Device Connect e trasmissione dal telefono

Manca:

- [ ] Voce e base separate nel DJ: il modello è troppo pesante, l'interruttore non c'è
- [ ] Riconoscere ciò che suonano le altre app: Android non lo permette così
- [ ] Discord senza account (vuole il programma del computer), widget, Android Auto, aggiornamento da dentro l'app
- [ ] Chiave definitiva di firma: per ora è una chiave di prova, tenuta fuori dal repository

## Schermi quadrati piccoli (telefoni con la tastiera sotto)

`Look.square` si accende da solo quando la finestra è stretta e quasi quadrata (Unihertz Titan, Clicks/Q25…). Le voci
della barra passano in una colonna a sinistra, le testate si abbassano, il mini player è più basso, il player ha la
copertina a sinistra con titolo e tasti di fianco, finestre e configurazione iniziale scorrono. Con una tastiera vera
si comincia a scrivere da qualunque pagina e si apre Cerca. Prova: `tests/quadrato.rs` (`QUADRATO=480` per quelli
grandi) e un emulatore con `wm size 720x720`, `wm density 320`.

## Player grande del computer

- Solo Canvas a tutto sfondo, col testo aperto: tutto in mezzo, testo sopra e comandi sotto. Col Canvas stretto, che fa
  da copertina, il testo resta di fianco.
- Fermi tre secondi mentre suona, tasti e icone svaniscono (`Nav.resting`): restano Canvas, copertina, titolo, testo e
  barra. Il mouse li riporta; il primo clic senza muoversi li riporta soltanto.
