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
- [x] NetEase Cloud Music e QQ Music (`kalulu-cina`, `engine/china.rs`), spenti finché non si accendono in Servizi collegati: ricerca, album, artisti, playlist, classifiche, testi, «Solo …» per ognuno: se ne possono accendere più d'uno, Spotify compreso, e riempiono insieme Home e ricerca (provato con NetEase e QQ; con Spotify serve un account). L'audio viene da lì se il brano è libero o se l'account lo può ascoltare per intero, se no lo stesso brano si cerca su YouTube Music e poi sull'altro servizio. `tests/cina.rs` li prova dal vivo senza account
- [x] Home e libreria mescolata, anche in un ordine scelto a mano (`kalulu-home`)
- [x] Testi: 10 fonti, parola per parola, modifica, pronuncia, traduzione (anche DeepL senza chiave), elenco dei modelli AI (`kalulu-lyrics`)
- [x] Servizi: Last.fm, ListenBrainz, teal, Discord, SponsorBlock, riconoscimento (`kalulu-services`)
- [x] Download e file locali (`kalulu-files`), Insieme (`kalulu-together`)
- [x] Coda salvata ogni 30 secondi, voti, resoconti, preset, playlist qui e su YouTube con annulla, lista di Spotify in playlist (`kalulu-core`)
- [x] Lingue: nel codice i testi sono in inglese, le altre lingue in `lang/`; `strumenti/lingue.py` tiene pari i file e le percentuali del README. Si cambia senza riavviare
- [x] Aggiornamenti come in Meld (`updates.rs`, `engine/updating.rs`): controllo ogni ora, proposta, scaricamento verificato, installazione su Windows e Android, elenco delle versioni, novità alla prima apertura dopo un aggiornamento. Provati con versioni finte. Su Linux l'AppImage si mette da sola nella lista delle applicazioni (`links/register.rs`) e la versione nuova prende il posto del file, stesso nome e stessa cartella (`appimage.rs`). La configurazione iniziale chiede di installarla in `~/Applications`, e dagli aggiornamenti si disinstalla. Mancano l'installazione con root e Shizuku e le versioni notturne, che ancora non si pubblicano

### Mancava al confronto

- [x] Importazione di playlist: CSV, M3U, testo, Spotify, Apple Music, Deezer, Tidal, Amazon; esportazione CSV e M3U (`kalulu-import`; Amazon solo con pagina finta)
- [x] Librerie di altre app: InnerTune, ViMusic, Kreate, SimpMusic, Prism, BitChord; backup automatico (`kalulu-data`)
- [x] Device Connect (`kalulu-connect`): provato fra un telefono vero e un computer (account diversi, musica avanti e indietro), mai con un Meld vero. Le versioni di Meld senza codice di abbinamento non si collegano; il riporto della musica non passa lo scrobbling già iniziato
- [x] Google Cast, DLNA, Sonos, FCast (`kalulu-cast`): provati solo con apparecchi finti su localhost. Si trasmette solo l'audio; velocità, tono, equalizzatore e dissolvenze là non valgono
- [x] Casse Sendspin e Music Assistant (`kalulu-cast/src/sendspin`, da Meld 1.1.0): provati contro la libreria di riferimento, non ancora con apparecchi veri. Qui il suono parte già decodificato da Kalulu
- [x] Copertine animate, immagini e filmati degli artisti, Canvas di Spotify, videoclip (`kalulu-visuals`, `YouTube::video`): Apple e YouTube provati dal vivo. Il videoclip usa solo i client con indirizzo diretto, non SABR; il Canvas con l'account è da provare
- [x] Riepilogo dell'anno (`Recap` in `kalulu-core`), statistiche con periodi, mappa e ascolti di Last.fm, alias degli artisti (`kalulu-data`). Provati con dati finti. Gli ascolti si contano nel fuso di adesso, non in quello in cui sono stati fatti
- [x] API remota (`kalulu-remote`): ricerca, playlist e riproduzione per script e assistenti, in JSON o come strumenti MCP; una chiave per programma, solo da questo computer se non si apre alla rete
- [x] Codici a barre di Spotify: li legge `kalulu-codes` (23 barre, 37 bit più controllo e correzione, niente rete), le immagini arrivano da `kalulu-camera` (Camera2, V4L2) o da un file. A che cosa porta il numero lo dice Spotify (`scannable-id`), anche senza account; il brano si cerca poi su YouTube Music. Su Windows niente webcam, solo immagini
- [x] Un coniglio solo per la musica attorno e per chi canticchia: `kalulu-ear` ascolta una volta e chiede all'impronta (a 4, 8 e 12 secondi) e alla melodia insieme. L'impronta vince e ferma tutto; la melodia è sicura dal 25%, o dal 12% se i primi due hanno lo stesso titolo, altrimenti si lascia scegliere. Senza percentuale ha riconosciuto la registrazione
- [x] Cose da programma del computer (`kalulu-desktop`): link di YouTube, Meld e `kalulu://`, scorciatoie, controllo delle versioni su GitHub, una sola copia aperta, colori di Matugen, resoconti degli errori. I pacchetti si scaricano dalla pagina: su Linux non li installa neanche Meld. I tasti si riconoscono dal carattere che scrivono, non dalla posizione; un arresto fuori da Rust (per esempio in FFmpeg) non lascia resoconto
- [x] Impostazioni nell'ordine di Meld, con ricerca e Servizi collegati. `tests/impostazioni.rs` apre ogni pagina e prova interruttori, scelte e cursori col motore vero
- [ ] Impostazioni di Meld senza ancora una funzione dietro, quindi assenti: disposizioni Canvas e Stage, tipi di player vintage e classico, sfondo a gradiente animato, ricerca fluttuante, finestra con cornice di sistema, avanzamento nella barra delle applicazioni, mini player su tutte le aree di lavoro, fonte di immagini e banner degli artisti, lingua dell'app, aggiornamenti, casuale classico, dimensione dei sottotitoli video, quando far partire la traduzione, testo originale con la pronuncia, ritaglio delle copertine, font Maple Mono, cronologia della coda, tenere le playlist scaricate
- [ ] Testi: Lyprio (vuole una chiave privata di Metrolist), pronuncia del thai senza rete

Non si portano per ora: iOS e quello che esiste solo sui telefoni e non è scritto in «Android» (widget, Android Auto, Wear).

Limiti da sapere:

- «Ascolta su Kalulu» su Discord passa da `sito/ascolta/`, da pubblicare su GitHub Pages del repository Kalulu; la versione 2.5.4 (quella in Go) non apre i link `kalulu://`: serve pubblicare questa.
- Discord: con l'account collegato (OAuth ufficiale, con l'app Kalulu registrata su Discord) parla col server; senza, col programma aperto sul computer. L'accesso è provato fino alla pagina di Discord, mai con un account.
- Nelle stanze un server senza cifratura si avvisa con un messaggio, senza la finestra di conferma di Meld.
- Il sito di accesso si apre dentro Kalulu e vuole WebKitGTK; senza, resta il cookie incollato. Provato fino alla pagina di Google e Spotify, mai con un account. Le passkey non vanno: serve la password.
- NetEase e QQ Music: provati dall'Italia e senza account. Accesso, playlist personali, brani del giorno e audio per gli abbonati non sono mai stati provati, e neanche l'uso dalla Cina, dove YouTube Music non si raggiunge: lì suona solo ciò che danno i due servizi. Circa 1 brano su 25 delle classifiche non si trova da nessuna parte.
- Dal telefono QQ Music si apre col modulo di QQ (password o codice): chi entra con WeChat deve incollare il cookie. NetEase chiede il numero, con prefisso a scelta. Nell'emulatore (Android 14) provati moduli, Home, classifica, ascolto, brano dopo e testi.
- QQ Music risponde «nessun artista» se se ne chiedono più di 40 per volta; NetEase blocca alcune pagine se il dispositivo non ha un numero fisso.
- I titoli in cinese vogliono un font cinese nel sistema: dove manca, i caratteri restano vuoti.
- I passaggi del DJ a metà canzone sono provati su analisi vere e su suoni finti, non a orecchio.
- Il controllo delle versioni nuove (`updates.rs`) è scritto ma l'app non lo chiama ancora: le versioni nuove si cercano a mano.
- I pacchetti li costruisce GitHub (`.github/workflows/pacchetti.yml`). Quella ricetta non è ancora mai girata; gli stessi script sul computer di casa sì.
- Windows è stato provato solo con Wine: l'installatore, la finestra e l'icona accanto all'orologio. Mai su un PC vero.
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

**Icona di sistema** (`engine/corner.rs`, `kalulu_desktop::tray`, `ui/tray.slint`), in Impostazioni › Aspetto › Finestra e icona di sistema:

- «Icona di sistema» (`tray_icon`, accesa) e «Quando chiudi la finestra» (`tray`): «Chiudi Kalulu», che è il valore di partenza, o «Resta accanto all'orologio». L'icona c'è sempre finché Kalulu è aperto, qualunque cosa faccia la chiusura; sparisce solo spegnendola. Chi viene da prima ritrova la chiusura che aveva scelto.
- Kalulu resta aperto solo se c'è l'icona e qualcuno la mostra. Se la barra sparisce per più di 10 secondi la finestra torna; se si riavvia prima, no
- Clic: mostra la finestra, o la nasconde se è già davanti. Su Linux una finestra coperta non può passare davanti da sola: si richiude e si riapre
- Provato su Linux con KWin senza schermo e un ospite delle icone fatto apposta, più Quickshell vero per l'icona: registrazione anche se la barra arriva dopo, menu, clic, doppio clic, barra che si riavvia o sparisce, secondo avvio, link, MPRIS, avviso, uscita. Nascosto e in ascolto usa l'1-2% del processore invece del 37%
- Slint (`vendor/i-slint-core/items/system_tray`) è ritoccato: icona a più misure, attesa della barra che parte dopo, nome proprio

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
- [ ] Telefono vero (arm64): l'app si installa e la Home si carica; da provare suono, consumi, cuffie staccate, chiamate in arrivo, Bluetooth
- [ ] Codici di Spotify inquadrati con un telefono vero: provati su immagini di Spotify e foto rovinate apposta
- [ ] Riconoscimento dal microfono (si è visto solo che chiede il permesso e ascolta), copertine animate, ripristino di una copia, importazione da file, Device Connect e trasmissione dal telefono

Manca:

- [ ] Voce e base separate nel DJ: il modello è troppo pesante, l'interruttore non c'è
- [ ] Riconoscere ciò che suonano le altre app: Android non lo permette così
- [ ] Discord senza account (vuole il programma del computer), widget, Android Auto
- [x] Chiave definitiva di firma, fuori dal repository: in `android/firma.txt` c'è solo la sua impronta, e `android/apk.sh` rifiuta le altre. Su GitHub sta nei segreti `FIRMA_KEYSTORE` e `FIRMA_PASSWORD`

## Condivisione

La protagonista è la frase: se c'è un testo si apre lì, con uno stile di sole parole; senza testo si parte dalla copertina.

- [x] 36 stili per le immagini: solo frase, copertina con la frase, solo copertina. I cinque della prima cartolina sono tornati com'erano (i «classici»)
- [x] 16 stili per i video; le parole ci sono in tutti, con dieci effetti a scelta. Senza tempi si dividono lungo il video
- [x] Copertina, foglio, frase, titolo e artista, firma, codice e barra si trascinano nell'anteprima, o vanno in nove posti pronti; di ognuno si sceglie la grandezza. Anteprima, miniature e file finito usano lo stesso disegno
- [x] Pagina per il telefono con Salva e Condividi. Su Android il tasto apre Kalulu, che chiede e poi porta il file alle storie di Instagram; senza l'app passa da `sito/condividi/`, che legge dal computer con il permesso «rete locale» di Chrome 142 e successivi
- [x] La pagina del sito provata con un Chromium vero senza finestra: permesso dato, permesso negato, browser che non sa condividere, indirizzo di internet rifiutato

Mai provato su un telefono vero:

- [ ] Il link `intent://` che apre l'app, e le storie di Instagram: la pagina giusta si cerca tra quelle che Instagram offre (il nome contiene «Story»); se cambia nome si apre la scelta delle app
- [ ] La condivisione dal browser di Android; `sito/condividi/` va pubblicata, prima il tasto senza app porta a una pagina che non c'è
- Su iPhone una pagina non può leggere dalla rete di casa e condividere: resta Salva, e la pagina lo dice
- Tra telefono e computer il file viaggia in `http` nella rete di casa, con una parola segreta che vale dieci minuti. L'app accetta solo indirizzi di rete locale, al massimo 200 MB, solo PNG e MP4, e solo dopo un tocco

## Windows

Stessa app e stessa interfaccia del computer, per Windows 10 e 11 a 64 bit. Si costruisce tutto da Linux: `windows/pacchetto.sh` fa cartella, zip e installatore per il solo utente in `target/windows/`; prima lancia da sé `windows/ffmpeg.sh`. Il ponte col sistema è `kalulu-windows` (cartelle, registro, DPAPI, pipe, finestra, appunti). Al posto di ciò che c'è su Linux:

| Linux | Windows |
|---|---|
| PipeWire (suono, microfono, ciò che si sente) | WASAPI |
| MPRIS | comandi multimediali di Windows (SMTC) |
| WebKitGTK | WebView2, guidata col protocollo di Chromium |
| ONNX Runtime dentro al programma | `onnxruntime.dll` accanto |
| file leggibile solo da chi lo possiede | file cifrato con DPAPI |
| socket Unix | named pipe |
| `~/.config`, `~/.local/share`, `~/.cache` | `%APPDATA%\Kalulu`, `%LOCALAPPDATA%\Kalulu` |

**Nessuna prova è su Windows vero.** Tutto ciò che segue è in Wine 11, senza schermo e con un'uscita audio finta.
Per rifarle: driver `Graphics=null`, poi una volta `explorer /desktop=prova,1280x900` e `wineserver -k`; senza, Wine 11.23 divide per zero nei DPI e l'app non si apre.

Provato in Wine:

- [x] Le prove di tutte le librerie; `schermate`, `computer`, `telefono`; col motore vero e senza account `dal_vero`, `funzioni`, `impostazioni`, `ultime`, `condividi`
- [x] Suono, dissolvenza e DJ, voce e base separate, equalizzatore, testi, Canvas, filmati, video da condividere, riepilogo, scarichi, playlist, podcast, comandi da altri programmi
- [x] Il programma finito in una cartella con spazi e accenti: parte, registra i link, un secondo avvio passa il link al primo e la musica esce davvero
- [x] Icona di sistema, con la barra finta di Wine: compare, torna dopo `TaskbarCreated`, clic, voci del menu, chiusura che nasconde o chiude, finestra che torna se la barra sparisce, secondo avvio e link da nascosta, uscita senza resti
- [x] Installatore senza domande: installa, si ferma se Kalulu è aperto, disinstalla lasciando i dati
- [x] Senza WebView2 Runtime la pagina risponde che manca, e il resto va avanti

Scritto ma mai provato su un sistema che lo sappia fare:

- [ ] WebView2: accessi a Google, Spotify e Discord, e token di YouTube dalla pagina nascosta. La logica è provata con un Chromium vero su Linux; lo strato di WebView2 è solo compilato, perché il suo Runtime chiede di accettare una licenza
- [ ] Comandi multimediali: Wine accetta titolo e stato ma non ripetizione, ordine casuale e posizione, quindi i tasti non si sono visti funzionare
- [ ] Aspetto dell'icona vicino all'orologio, del suo menu e dell'avviso; la finestra coperta che passa davanti col clic
- [ ] Finestra, scelta dei file, schermo acceso, ripresa con le cuffie Bluetooth, cambio di uscita mentre suona
- [ ] Discord aperto sul computer (provato solo il canale, con un Discord finto), TV, casse e altri dispositivi veri

Manca o è diverso:

- [ ] Matugen: è di Linux, la voce non c'è
- [ ] Firma del programma: senza, SmartScreen avvisa al primo avvio
- [ ] Windows su ARM
- [ ] WebView2 Runtime e Visual C++ Redistributable (serve solo a separare le parti) non si possono mettere nel pacchetto: se mancano Kalulu dice quale serve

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
