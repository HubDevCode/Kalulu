# Grafica

Regola generale: **la logica e l'ordine dei contenuti sono di Meld, l'aspetto è dei concept, i dettagli mancanti sono di Material 3.** I concept sono stati fatti in fretta: danno lo stile, non l'elenco esatto di cosa c'è in ogni schermata.

## Stile preso dai concept

- Fondo quasi nero (`#121212`), con spartito e note appena visibili nelle schermate d'ingresso e nella libreria.
- Logo KALULU e coniglio con le cuffie. Colore di base viola; durante l'ascolto i colori vengono dalla copertina, con i ruoli di Material 3.
- Superfici sfumate dal colore della copertina al nero in player, album, mini player e barra di navigazione.
- **Avvio:** il coniglio dorme sulla forma di Material che cambia, una nota lo sveglia, si guarda attorno, strizza l'occhio e salta con la linguaccia. Se la home non è ancora pronta balla a tempo e ogni tanto fa una faccia; poi salta via e la forma si allarga fino a diventare l'app. Dura almeno 2,7 secondi e al massimo 9 più l'uscita.
- **Pannello a destra (computer):** tre righe di testo con lo stesso disegno e gli stessi effetti del testo grande, e la coda nel gruppo di righe di Material 3.
- **Condivisione:** ogni servizio ha il suo logo e il suo colore (loghi da Simple Icons, CC0; i marchi restano dei proprietari).
- Pannelli che salgono dal basso con angoli molto arrotondati (testi, menu, radio, condivisione, sessione).
- Riquadri dei generi colorati con la copertina inclinata nell'angolo.
- Pulsante play tondo e pieno, più grande degli altri.

## Copertina: due stili

Impostazione `Stile copertina`, scelta anche nella configurazione iniziale con un'anteprima di entrambi:

| Stile | Aspetto |
|---|---|
| Copertina | Quadrata con angoli arrotondati |
| Vinile | Disco con la copertina al centro: gira durante l'ascolto, il braccio si appoggia in play e si alza in pausa |

Lo stile vale per player, album, menu, condivisione e libreria. Nelle righe degli elenchi e nel mini player resta sempre la copertina arrotondata, come nei concept. Se il sistema chiede meno animazioni, il disco sta fermo.

## Material 3 Expressive

Come Meld (`CommonTheme.kt`, `Shapes.kt`):

- **Colori:** dalla copertina, specifica 2025. Variante `Neutral`, `TonalSpot` o `Vibrant` secondo quanto è acceso il colore. Gli sfondi usano sempre `TonalSpot`, per restare scuri come nei concept. Al cambio brano sfumano in 300 ms.
- **Angoli:** 16, 20, 24, 28, 32; copertine piccole 8 e 12.
- **Pulsanti:** tondi, si squadrano quando li premi o sono attivi. Play è tondo in pausa e squadrato in ascolto. Le scelte sono gruppi di pulsanti collegati.
- **Barra del brano:** ondulata in ascolto, dritta in pausa.
- **Viola di Kalulu:** solo attorno al logo.

## Braccio del vinile

In pausa sta fuori dal disco. In ascolto segue il minutaggio: bordo del disco a inizio brano, bordo della copertina alla fine. A schermo intero il vinile è alto il 32% della finestra.

## Forme nelle schede

La forma dice subito che cos'è, senza leggere:

| Contenuto | Forma |
|---|---|
| Album, singolo, EP | Copertina con il vinile che spunta a destra; al passaggio del mouse esce un po' di più |
| Artista | Cerchio, testo centrato |
| Playlist, mix | Copertina quadrata intera |
| Brano | Copertina arrotondata, piccola nelle righe |

Vale ovunque ci siano schede: home, ricerca, libreria, pagina artista. Non dipende dallo `Stile copertina`.

## Pagina artista

Foto tonda e sfumatura dal suo colore; Riproduci, Casuale, Avvia radio; poi brani più ascoltati, album, singoli ed EP, e le altre sezioni di Meld.

## Desktop

- **Sinistra:** logo e saluto; *Scopri* (Home, Cerca, Radio, Podcast), *La tua musica* (Coda, DJ Mixer, Equalizzatore, Cronologia, Insieme), *Libreria*; in basso I tuoi ascolti, Impostazioni e Servizi collegati.
- **Centro:** la schermata aperta.
- **Destra, richiudibile:** copertina, brano, testo sincronizzato, coda, visualizzatore.
- **Sotto:** barra del player su tutta la larghezza.
- **Schermo intero:** copertina o vinile a sinistra, Testi / In coda a destra.

## Impostazioni

Un pannello sopra alla pagina aperta: a sinistra ricerca ed elenco nell'ordine di Meld, a destra la pagina scelta. Sotto gli 860 px si vede prima l'elenco, poi la pagina. Cercando, a sinistra (o al posto dell'elenco) ci sono i risultati divisi per pagina: toccandone uno si apre la sua pagina, con la riga accesa e portata in vista. *Servizi collegati* usa lo stesso pannello senza elenco.

Le pagine sono descritte in Rust (`src/engine/prefs`): ogni riga dice il suo tipo, il valore e che cosa cambia. `ui/prefs.slint` disegna qualsiasi riga, quindi per una scelta nuova basta aggiungerla in Rust.

## Mobile

Stessa finestra e stesso stato del desktop: sotto i 700 px di larghezza l'app prende la forma del telefono (`Look.compact`). Regge fino a 360x640.

- **In basso:** mini player (trascina su per aprirlo, di lato per cambiare brano) e barra con Home, Cerca, Libreria.
- **Menu laterale:** le stesse sezioni del desktop. Quali voci ci sono, e fino a tre icone in alto accanto al logo, si sceglie in Impostazioni › Menu laterale e icone in alto, o dalla matita in fondo al menu. La foto apre l'account, da cui si arriva sempre alle impostazioni.
- **Cerca:** il coniglio grande avvia il riconoscimento dei brani; i generi stanno in un pannello che sale.
- **Codici di Spotify:** il tasto «Codice Spotify» sta sotto al coniglio. Il cerchio del coniglio si allarga e diventa il riquadro del concept (barrette sotto, immagine dal telefono, ritorno al coniglio); chiudendolo torna cerchio, e trovato il codice il coniglio salta fuori col brano. Toccando il campo si torna a cercare.
- **Riconoscere:** un coniglio solo, senza scelta tra musica e canticchiato (sul computer resta «Dal computer»). Se nessuno è sicuro non c'è un brano in grande ma «Potrebbe essere una di queste», e si tocca quello giusto.
- **Libreria:** con lo stile vinile i dischi si alternano a destra e a sinistra.
- **Player:** testi, coda e menu del brano sono pannelli che salgono dal basso.

Il motore si collega solo ai `global` di Slint: `Player` (ciò che suona), `Catalog` (ciò che si sfoglia), `Nav` (dove si è), `Lists` e `Imports` (playlist e scarichi) in `state.slint`; `Lyrics`, `Sound`, `Stats`, `Together`, `Accounts` e `Prefs` nei loro file; `Devices`, `Motion`, `Recap`, `Outside`, `Translator` e `Help` in `extra.slint`. Ogni parte ha il suo modulo in `src/engine`.

## Tocchi presi da Meld

- **Testi:** parole che si accendono a tempo, duetti, cori, pallini nelle pause, traduzione e pronuncia; le righe scelte diventano un'immagine o un video da salvare o condividere, con stili, colori e formati (anche quello delle storie).
- **Sfondo del player:** sfumatura, copertina sfocata, liquido o tinta unita. Barre che seguono la musica.
- **Titoli lunghi:** scorrono tre volte, poi si fermano (`Marquee`). Le attese hanno la sagoma di ciò che arriva (`SkeletonRows`).
- **Liste:** ricerca, ordine e scelta di più brani. Sul telefono, un brano trascinato a destra suona dopo, a sinistra va in coda.
- **Coriandoli** quando si segue un artista. **Nero puro** per gli schermi OLED.
- **Copertine che si muovono:** copertine animate, videoclip e filmati degli artisti prendono il posto dell'immagine, anche al centro del vinile. Spente all'inizio, come in Meld.
- **Home e libreria:** caroselli con la prima scheda grande e le altre che si stringono, accesso rapido col dado, filtri e ordini come in Meld.
- **Visualizer:** sei stili (NCS, Corona, Barre, Onda, Stelle, Montagne) e sei palette, sotto la coda e a tutto schermo.
- **DJ Mixer:** sotto le onde si vedono le parti dei brani; le etichette dicono affinità, punto del passaggio e lavoro del modello.
- **Riepilogo dell'anno:** capitoli che vanno avanti da soli, con la loro musica; alla fine torna la coda di prima. Da dicembre c'è l'invito nella home.
- **Raccolte:** Brani che ti piacciono, Scaricati, La mia top 100, Cache, Caricati, Nuovi episodi ed Episodi per dopo hanno le copertine di Meld; Radio, Cronologia e Musica sul computer ne hanno di disegnate qui nello stesso stile (`assets/covers`). Si cambiano dal menu o da Aspetto → Copertine delle raccolte. Le playlist con almeno quattro copertine le mostrano insieme.
- **Brano e Video:** con «Video» si guarda il videoclip a tempo con la musica; se manca lo dice un avviso.
- **Canvas** (Aspetto › Copertina): acceso, il filmato di Spotify o quattro pezzi del videoclip riempiono lo sfondo del player aperto, anche in pausa, e la copertina diventa piccola accanto al titolo. La animata di Apple Music resta nella copertina. Sul telefono, toccandolo restano solo copertina piccola, titolo, barra e riga del testo, come in Meld; trascinandolo di lato si cambia brano e lo sfondo segue il dito. Sul computer il Canvas si accende e si spegne a parte e si combina con Copertina, Vinile e Video; ritoccando quello scelto resta solo il Canvas. Sul computer quello largo riempie la finestra, quello stretto sta intero al posto della copertina con una sua copia sfocata dietro.
- **Player grande:** tutti i tasti stanno sotto ai comandi; Testi e In coda scelgono la colonna a destra e, ritoccati, la chiudono. I comandi del testo si aprono dalla loro icona.
- **Schede dal basso** (telefono): staccate 10 px dai lati, si chiudono trascinando. La striscia Lyrics sale seguendo il dito.
- **Accessi:** il sito vero di Google, Spotify e degli altri servizi si apre dentro Kalulu (`site.slint`): a tutto schermo sul telefono, in un foglio sul computer. In alto si legge sempre su che sito si è.
- **Discord:** nelle impostazioni account con foto e stato, e l'anteprima di ciò che si vede sul profilo: con «Modifica» le righe si toccano per cambiarle.
- **Podcast:** pagina con raccolte, canali, episodi a metà e scaricati; la pagina di un podcast ha descrizione, ricerca, avanzamento e dettagli degli episodi. Gli episodi riprendono da dove erano.
- **Libreria a mano:** le caselle si trascinano dal tasto con le tre righe.
- **Finestra piccola:** sotto i 300 px di altezza restano solo i comandi.
- **Tasti:** gli stessi di Meld; l'elenco si apre con Ctrl+/.

## Ordine della home (da `HomeShelfBuilder.kt`)

1. Righe di Spotify, se collegato
2. Accesso rapido (`speed_dial`)
3. Continua ad ascoltare (`keep_listening`, da 5 elementi in su)
4. Scelte rapide (`quick_picks`)
5. Preferiti dimenticati (`forgotten_favorites`)
6. Nuove uscite (`new_releases`)
7. Classifiche (`trending`), poi album (`album_charts`)
8. Simili a… (`similar_*`)
9. Playlist della community (`community_playlists`)
10. Playlist riepilogo (`recap_playlists`), podcast (`podcasts`)
11. Altre sezioni di YouTube Music, umori e generi (`moods`)

Il codice di Meld decide i casi particolari: doppioni, sezioni nascoste, riordino, home solo Spotify.

## Dove i concept non coincidono con Meld

| Nei concept | In Kalulu |
|---|---|
| Registrazione con email e password Kalulu | Non c'è un server Kalulu: si accede a YouTube Music (Google) e Spotify, o si continua senza account |
| Amici con l'ascolto in tempo reale | Sessioni *Insieme* di Meld (Listen Together) |
| Dispositivi collegati | Device Connect di Meld |
| "Tap to Kazam" | Riconoscimento brani di Meld |
| Piano gratuito, 0 € | Riquadro con versione e "open source" |
| Follower, playlist pubbliche | Solo i dati che il servizio collegato fornisce davvero |

## Configurazione iniziale

Prima si racconta, poi si sceglie: benvenuto coi dischi che scorrono → (su Linux, l'installazione) → le fonti → com'è nato il nome → telefono e computer → lingua e paese → aspetto → passaggi e qualità → account (facoltativi) → fine.

- Il filo delle cuffie del coniglio attraversa tutte le pagine e si accende fin dove si è arrivati. In alto le barrette del racconto dell'anno.
- Chi racconta ha una tinta per pagina, sempre scura; dove si sceglie valgono i colori dell'app. «Salta» c'è solo lì.
- Tre forme: alta (scena sopra, parole sotto), larga (parole a sinistra, scena a destra, tutta la finestra), quadrata (scena a destra; dove si sceglie, niente scena).
- Nell'app minimale le pagine sono le stesse, ferme, e il DJ Mixer non c'è.

## Il giro

Arrivando nella Home la prima volta, sopra a tutto: cinque filmati dell'app vera che si ripetono, a tutto schermo e sempre più sfocati verso il basso, con titolo e testo in basso a sinistra. Account e servizi, importazione, ricerca con l'ascolto e coi codici di Spotify, stili della copertina, copertina da inclinare. Frecce avanti e indietro (o si scorre di lato, o i tasti freccia); all'ultimo passo la freccia diventa «Inizia ad ascoltare». Si rivede da Impostazioni, Aiuto.

- Una serie per il telefono e una per il computer, in inglese e in italiano: la scelgono forma della finestra e lingua. Chi chiude a metà lo ritrova alla prossima apertura. Chi aveva già Kalulu lo vede una volta, al primo avvio con una versione che ce l'ha, e poi mai più: conta il segno `tour_seen` nelle impostazioni, non il numero di versione. Le novità dell'aggiornamento si aprono dopo.
- La sfocatura è una copia piccola del fotogramma, fatta in `engine/tour.rs`: niente effetti sulla scheda grafica.
- I filmati si rifanno quando cambia l'interfaccia: `strumenti/giro_riprese.py` guida l'app vera, `giro_sito.mjs` riprende la scena dell'importazione dal sito, `giro_codice.py` disegna ciò che la fotocamera inquadra nella ricerca (lì microfono e fotocamera sono finti, il resto è l'app), `giro_montaggio.py` aggiunge inquadrature e tocchi. Escono in `crates/kalulu-app/assets/giro`.

## Leggerezza

Ogni fotogramma ridisegna tutta la finestra: contano quanti sono e che cosa c'è dentro.

- **Un orologio solo.** Ciò che si muove con la musica legge `Clock.ms` (33 ms quando c'è da vedere, 50 altrimenti) o `Clock.slow` (100 ms). Lo muove `engine/pulse.rs`, che consegna insieme anche scene, Canvas e video. Niente `Timer` né `animation-tick()` sparsi: sfasati, sommano i loro fotogrammi.
- **Niente `animate` su un valore che cambia di continuo**: non finisce mai e tiene lo schermo alla sua frequenza massima.
- **Niente `opacity`, né `clip` con angoli tondi, attorno a cose in movimento**: con più figli dentro diventano un foglio a parte rifatto a ogni fotogramma. La trasparenza va nei colori o nella singola immagine.
- **Ciò che è coperto non si disegna**: `covered` in `app.slint`, `visible` sulle righe del testo fuori vista.
- Al massimo 60 disegni al secondo, anche su schermi più veloci (`rest_between_frames`).

Si misura con `strumenti/consumi.py` (prova `animazioni`, circa un minuto). La colonna `GHz` conta i cicli veri: la percentuale inganna, perché il processore rallenta quando ha poco da fare.

Schermo a 165 Hz, percentuale di un core su venti, prima → dopo:

| | Prima | Dopo |
|---|---|---|
| Home con visualizer e testo | 59 | 32 |
| Home senza visualizer | 47 | 22 |
| Player grande, vinile e testo | 64 | 25 |
| Player grande, solo vinile | 43 | 8 |
| Equalizzatore | 44 | 27 |
| Visualizer a tutto schermo | 104 | 37 |

### L'app minimale

Un interruttore in Aspetto, e un passo della configurazione iniziale. Le scelte salvate non si toccano: `Saved::used` in
`engine/minimal.rs` dice quali valgono intanto, e chi applica una scelta legge da lì. Spento, torna tutto com'era.

- **Slint**: ogni `animate` arriva subito in fondo e le ombre non si disegnano (`animations::still`, nella copia in
  `vendor`). Un `Timer` o un `animation-tick()` nuovo va fermato con `Look.minimal`.
- **Spenti**: vinile, onda, sfondi sfocati, copertina che si inclina e sensori, Canvas, copertine animate, videoclip,
  immagini degli artisti, visualizer e analisi del suono, parole una a una, saluto iniziale, giro, immagini dei generi.
- **DJ Mixer**: diventa una dissolvenza, e le sue voci non si vedono. Scaricare e analizzare i brani dopo è ciò che pesa di più in ascolto.
- **Più lenti**: l'orologio della musica batte una volta al secondo, quattro se si legge un testo; su
  Android lo schermo resta a sessanta.
- **Restano**: lo scorrimento delle righe, che continua con lo slancio del dito, e il coniglio di Cerca, che respira e
  ascoltando alza le orecchie senza ballare.
- **Codici di Spotify**: si leggono come nell'app completa; barrette e spartito stanno fermi, il coniglio lascia il posto
  alla fotocamera senza passaggio, e l'immagine si aggiorna una dozzina di volte al secondo.
- **Home**: una riga già sullo schermo non richiede le sue copertine quando ne arrivano altre sotto, e il colore di
  ogni copertina si cerca una volta sola (`colori` accanto alle immagini, valgono anche per l'app completa). Ferma da
  quindici secondi, smonta le righe a più di 900 px dallo schermo con le loro copertine; tornano avvicinandosi. Mai
  mentre si scorre: rifarle costa più di quanto si risparmia.
- **Memoria**: copertine più piccole e meno in memoria, 32 MB invece di 256 per la scheda grafica, cinque righe di home
  all'avvio, e ogni minuto si restituisce quella libera.

Si misura con `consumi.py completa minimale completa_telefono minimale_telefono`. Percentuale di un core e memoria (PSS)
su un portatile, con le scelte di partenza; il telefono è la finestra stretta:

| | Completa | Minimale |
|---|---|---|
| Home ferma | 4%, 298 MB | 0%, 242 MB |
| Home in ascolto | 43-83%, 396 MB | 2%, 291 MB |
| Player aperto | 23%, 412 MB | 2%, 292 MB |
| Telefono, home in ascolto | 50-77%, 383 MB | 1%, 278 MB |
| Telefono, player aperto | 12%, 395 MB | 1,5%, 279 MB |

Nell'emulatore Android, player aperto: 14% e 240 MB la completa, 1,3% e 170 MB la minimale.

Scorrere la home più in fretta che si può (`scorri_minimale`, `scorri_minimale_telefono`, circa un minuto l'una), con
una quarantina di righe caricate:

| Minimale, computer | Prima | Dopo |
|---|---|---|
| Processore scorrendo righe già viste | 143% | 30-40% |
| Memoria dopo, a home ferma (RSS) | 390 MB | 264 MB |

Nell'app completa (`scorri_completa`, due giri) le copertine rifatte facevano salire il processore a 123-128% in un
passaggio per giro; ora ogni passaggio su righe già viste sta tra 52 e 60%. La memoria cambia poco.

La finestra stretta del telefono sta sul 10%, con meno righe caricate.

In ascolto la completa sta anche preparando i passaggi del DJ: finiti quelli, resta il ritmo del player aperto.
