# DJ Mixer

Presente in tutta l'app, desktop e mobile. Tre modalità:

| Modalità | Cosa fa |
|---|---|
| Nessuna | Un brano dopo l'altro, senza pause |
| Dissolvenza | Uno sfuma nell'altro, durata a scelta |
| DJ Mixer | Mixa i due brani come un DJ |

## Base

`kalulu-dj` parte dal Kalulu in Go: analisi di tempo, battiti, tonalità ed energia; mix a tempo con scambio dei bassi, filtro, eco, dissolvenza; stili Smooth, Beat Match, Long Mix, Quick Mix e Manuale. È un punto di partenza: l'obiettivo è un DJ più potente di quello di Spotify.

## Impostazioni

- **Di base**, valgono con ogni stile: mixa anche a metà canzone, il DJ sceglie il prossimo (mai, in casuale e nei consigli, sempre), usa i finali, salta i silenzi, pareggia il volume, album senza mix.
- **Regolazioni**: tecnica, durata, messa a tempo, cambio di velocità massimo, tonalità, filtri ed eco, intensità. Gli stili pronti le impostano da soli; toccarne una passa a Manuale.

## Verso un DJ più potente

- [x] **Tempo affidabile** su canzoni vere: su 10 brani famosi 9 esatti e 1 a metà tempo (va bene per mixare). La versione Go ne sbagliava uno. Da riprovare su più generi
- [x] **Tonalità bloccata:** cambia la velocità senza cambiare l'intonazione (`stretch.rs`, WSOLA)
- [x] **Limitatore** a -1 dB mentre suonano due brani (`limit.rs`); un brano solo non viene toccato
- [x] **Struttura del brano:** parti vuote, strofe e ritornelli o drop, a gruppi di quattro battute (`cues.rs`)
- [x] **Voci riconosciute:** mai due cantanti insieme, con le parti separate accese
- [x] **Voce e base separate** sul computer: la voce di un brano sulla base dell'altro (vedi "Mix da vero DJ")
- [x] **Scelta tra più punti e tecniche:** ognuno prende un voto e vince il migliore, solo se è abbastanza alto
- [x] **Attacco sul drop** e **Mashup**
- [x] **Altre tecniche:** loop, rullata, stop del vinile, giro all'indietro, porta a tempo e vuoto prima del drop (`console.rs`)
- [x] **Scelta del prossimo:** ascolta i brani in arrivo e fa passare avanti il più affine per tempo, tonalità ed energia
- [x] **Curva della serata:** ordinare tutta la coda, in salita, a onde, in discesa o solo per affinità (`desk/dj.rs`)
- [x] **Modifica a mano:** spostare il punto di mix sull'onda, provarlo e salvarlo per quella coppia (vedi sotto)
- [ ] **Curve disegnate col dito**: punto per punto si scrivono già nei remix e nelle mosse, manca il disegno
- [ ] **Mix di una playlist intera:** transizioni visibili tra un brano e l'altro e modificabili anche lontano dall'ascolto
- [ ] **DJ che parla** tra i brani, facoltativo
- [ ] **Mobile:** stesse funzioni, con le parti pesanti ridotte in base al telefono

## Che cosa fa Spotify

Sono due funzioni diverse:

- **AI DJ:** una voce sintetica che parla e sceglie i brani. Non abbiamo trovato documenti ufficiali su come unisce l'audio.
- **Mix**, con l'editor "Edit transition": due onde una sopra l'altra colorate per frequenza, battute in comune e linee per volume (azzurra), equalizzatore (gialla) ed effetti (viola). Ha combinazioni pronte (Auto, Fade, Rise, Blend, Wave, Melt), durata in battute e salvataggio nella playlist.

Dalle fonti trovate le linee agiscono su **bande di frequenza** (bassi, medi, alti) e non risulta che voce e batteria vengano separate. Separarle davvero sarebbe un passo oltre Spotify.

Fonti: [assistenza](https://support.spotify.com/ng/article/mixed-playlists/), [annuncio](https://newsroom.spotify.com/2025-08-19/mix-your-favorite-playlists-seamlessly-by-adding-your-own-transitions/), [guida Engadget](https://www.engadget.com/2216279/how-to-use-spotify-mix-tool/), [voci dell'AI DJ](https://techcrunch.com/2026/11/10/spotifys-ai-dj-gets-new-voices-personalities-and-an-option-for-less-chatter/).

## L'editor di Kalulu

- `kalulu-dj/src/edit.rs`: sei curve per il volume, sei per l'equalizzatore, sei per l'effetto; sette combinazioni pronte. Slam ed Eco sono scelte nostre.
- `automation()` in `mix.rs` ricava le linee dagli stessi conti usati per il suono: quello che si vede è quello che si sente.
- `Analysis::wave` tiene bassi, medi e alti 45 volte al secondo. Le analisi fatte prima vanno rifatte: succede da solo.
- Durata da 1 a 32 battute. Trascinando un'onda ci si sposta di un battito alla volta.
- La modifica si salva subito per quella coppia di brani, in quell'ordine; "Automatica" la toglie.
- Mentre due brani si mescolano la pagina resta ferma sulla loro transizione. Un secondo dopo la fine il secondo brano sale al posto del primo e sotto compare il prossimo.
- Senza analisi, o con la modalità DJ spenta, la modifica non si applica.

## Mix da vero DJ

Misurati su mix pubblicati, separando le parti e cercandole negli originali.

**All I Want for Christmas Is You X FE!N** (tre versioni: [Swave](https://youtu.be/-akWvhjfTb0), [Marcyy](https://youtu.be/toVCTqQRnsY), [Juju](https://youtu.be/vVgVUNvmfi0)). Tutte e tre fanno lo stesso passaggio:

1. Mariah canta l'introduzione, senza batteria.
2. Dove partirebbe la sua batteria tutto si ferma per un attimo: resta al massimo la coda della voce.
3. Entra il riff di FE!N, che si riconosce subito, alla sua velocità vera: nessun ritmo sovrapposto.
4. Dopo circa 20 secondi arriva il drop di FE!N, con batteria e bassi.

Nella versione di Swave, più avanti, la voce di FE!N continua sulla batteria e sul basso di Mariah: è il mashup, con Mariah rallentata dell'1 % per andare a tempo.

In Kalulu:

- **Drop:** il passaggio qui sopra. Il DJ lo usa da solo quando i tempi sono lontani; prima sovrapponeva i due ritmi fuori tempo.
- **Mashup:** un quarto per portare dentro la base nuova, metà di voce vecchia sulla base nuova, un quarto per cambiare voce. Vuole tempi e tonalità vicini e le parti separate.
- **Stile Club:** cambia sul momento più forte, anche a metà brano. Gli altri lo fanno solo se i due brani si incastrano bene (vedi sotto).
- **Drop trovati dall'analisi** (`drops`): bassi quasi spariti per 5 secondi che tornano di colpo. In FE!N il primo è a 29,8 s, lo stesso punto usato dai mix veri. Servono anche a capire dove comincia la battuta.
- **Tempo con le terzine:** FE!N risultava 98,7 BPM; ora 74, la metà esatta di 148.

## A metà canzone

Il passaggio non è per forza sul finale. `sections()` divide i due brani nelle loro parti e `middle()` prova tutti i confini del primo con tutti i momenti forti del secondo:

- **Scambio di drop:** il primo sale verso il suo ritornello e al suo posto esplode quello del secondo. A metà salita si scambiano i bassi, un battito di vuoto prima del colpo.
- **Mashup:** la voce del primo sulla base del secondo, dal suo momento pieno.
- **Mix a tempo:** finito il ritornello il primo si svuota e il secondo cresce lì sotto.
- **Drop:** con tempi lontani si stacca a fine frase, senza ritmi sovrapposti.

Il voto conta tonalità, distanza dei tempi, forza dello stacco, momento e quanto si salta del secondo brano. Prima devono essere passati almeno 70 secondi e il 42 % del brano (45 secondi e un quarto in stile Club). Sotto la soglia si aspetta il finale. Provato sulle analisi di 116 brani veri: tra le coppie affini circa tre su quattro trovano un punto a metà, in tutte le altre una su sette; in stile Club molto più spesso. Il voto è una regola nostra: se suona bene lo dice solo l'orecchio.

Con le parti separate anche il mix a tempo le usa: una alla volta batteria, basso, strumenti e voce. Se le tonalità stonano insieme restano solo le batterie. Il punto scelto lascia sempre il tempo di separarle, e la pagina dice a che punto è il lavoro.

Le parti si separano con [HT-Demucs](https://huggingface.co/StemSplitio/htdemucs-onnx) (MIT, 166 MB, scaricato solo se si accende l'opzione). Si separa solo il pezzo che si mescola: 13 secondi di lavoro per un Drop, 23 per un Mashup lungo, con sei processori e circa 1 GB di memoria finché dura. Finché le parti non sono pronte si suona il mix che ne fa a meno.

Il mix deve sempre poter ripiegare: se manca l'analisi si usa la dissolvenza, se manca l'audio l'attacco diretto. La musica non si ferma mai per colpa del DJ.

## Console e remix

Tutto si comanda da fuori, con gli strumenti `dj` e `remix` dell'API remota. Chi comanda può essere un'AI: scrive un piano
una volta, e il motore lo esegue da solo sull'istante preciso. Le sue richieste non servono mai mentre la musica va.

- **Console** (`kalulu-dj/src/console.rs`): lavora sul brano che suona da solo. Una mossa comincia su un battito, una battuta,
  una frase o una battuta precisa. Il giro (`loop`) tiene fermo il brano; rullata, porta, stop e vuoto lo lasciano scorrere
  sotto, e alla fine è dove sarebbe stato. All'inizio di un passaggio la console rimette tutto a posto e comanda il mixer.
- **Parti**: quando una mossa le tocca si separa solo il pezzo che serve, al massimo due minuti e mezzo, e si tengono quelle di due brani.
- **Pilota automatico** (`direct`): sui brani senza mosse scritte fa quello che la loro forma chiede. Filtro e rullata sempre
  più fitta prima di un momento forte, un vuoto di mezzo battito, la batteria che sparisce a metà di un ritornello lungo.
- **Controllo di un passaggio** (`review.rs`): lo suona in silenzio e misura vuoti di volume, bassi che si sommano, tempi non
  allineati, tonalità che stonano e due voci insieme. Dà un voto e dice che cosa cambiare. Non sostituisce l'orecchio.
- **Remix** (`remix.rs`): uno spartito di pezzi su una griglia di battiti, con ripetizioni, parti scelte, curve punto per punto e
  mosse. Si suona in memoria, fino a 15 minuti, e si salva in WAV in «Kalulu Remixes» dentro alla cartella della musica.

Provato con `--example remix` su tre coppie di brani veri: riascoltando il risultato il tempo è quello chiesto entro 0,02 bpm,
il battito resta sicuro al 100% e non ci sono schiocchi. Un minuto di remix senza parti separate si prepara in 0,7 secondi.

## Da risolvere

- **Il mashup salta se il brano finisce di scaricarsi dopo** (trovato il 28/12/2026, non ancora corretto). Se l'analisi è già
  salvata ma l'audio non è più in cache, il passaggio si decide mentre il brano si sta ancora scaricando: `complete` è falso in
  `plan()` e resta la dissolvenza. A scaricamento finito `process_complete` (`kalulu-player/src/player.rs`) richiama `plan()`
  solo se ha fatto un'analisi nuova, quindi le parti non si separano mai e la console non mostra `mix_stems`.
  - Per rivederlo: DJ acceso con le parti, due brani già analizzati ma senza `.audio` in cache, passaggio impostato su mashup.
  - Correzione probabile: rifare il piano quando il brano diventa completo, anche con l'analisi già pronta.
  - Nel frattempo: risalvare il passaggio (`dj edit`) lo fa ripartire, oppure tenere offline i brani.

## Da aggiungere

- **Tasto del pilota automatico** (chiesto il 28/12/2026). Oggi si accende solo dallo strumento `dj` (`autopilot`, energia 0-1):
  serve un interruttore nell'app, vicino alle regole del mix, con il cursore dell'energia e lo stato sempre visibile.
  Il motore c'è già: `set_autopilot` in `kalulu-player/src/player/console.rs`.
