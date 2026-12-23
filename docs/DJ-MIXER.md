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

- **Di base**, valgono con ogni stile: usa i finali, salta i silenzi, pareggia il volume, album senza mix.
- **Regolazioni**: tecnica, durata, messa a tempo, cambio di velocità massimo, tonalità, filtri ed eco, intensità. Gli stili pronti le impostano da soli; toccarne una passa a Manuale.

## Verso un DJ più potente

- [x] **Tempo affidabile** su canzoni vere: su 10 brani famosi 9 esatti e 1 a metà tempo (va bene per mixare). La versione Go ne sbagliava uno. Da riprovare su più generi
- [x] **Tonalità bloccata:** cambia la velocità senza cambiare l'intonazione (`stretch.rs`, WSOLA)
- [x] **Limitatore** a -1 dB mentre suonano due brani (`limit.rs`); un brano solo non viene toccato
- [ ] **Struttura del brano:** strofa, ritornello, stacco e drop, per entrare ed uscire nel punto giusto
- [x] **Voci riconosciute:** mai due cantanti insieme, con le parti separate accese
- [x] **Voce e base separate** sul computer: la voce di un brano sulla base dell'altro (vedi "Mix da vero DJ")
- [ ] **Scelta tra più mix:** prepararne diversi, dare un voto e suonare il migliore
- [x] **Attacco sul drop** e **Mashup**
- [ ] **Altre tecniche:** loop, rullata, stop del vinile
- [ ] **Coda da DJ:** ordinare i brani per tempo, tonalità ed energia, con una curva della serata
- [x] **Modifica a mano:** spostare il punto di mix sull'onda, provarlo e salvarlo per quella coppia (vedi sotto)
- [ ] **Curve disegnate col dito**, punto per punto, oltre a quelle pronte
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
- **Stile Club:** cambia sul momento più forte, anche a metà brano. Gli altri stili aspettano la fine.
- **Drop trovati dall'analisi** (`drops`): bassi quasi spariti per 5 secondi che tornano di colpo. In FE!N il primo è a 29,8 s, lo stesso punto usato dai mix veri. Servono anche a capire dove comincia la battuta.
- **Tempo con le terzine:** FE!N risultava 98,7 BPM; ora 74, la metà esatta di 148.

Le parti si separano con [HT-Demucs](https://huggingface.co/StemSplitio/htdemucs-onnx) (MIT, 166 MB, scaricato solo se si accende l'opzione). Si separa solo il pezzo che si mescola: 13 secondi di lavoro per un Drop, 23 per un Mashup lungo, con sei processori e circa 1 GB di memoria finché dura. Finché le parti non sono pronte si suona il mix che ne fa a meno.

Il mix deve sempre poter ripiegare: se manca l'analisi si usa la dissolvenza, se manca l'audio l'attacco diretto. La musica non si ferma mai per colpa del DJ.
