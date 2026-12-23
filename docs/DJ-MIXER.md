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
- [ ] **Voci riconosciute:** mai due cantanti insieme
- [ ] **Voce e base separate** sul computer: la voce di un brano sulla base dell'altro. Da misurare peso e tempi prima di deciderlo
- [ ] **Scelta tra più mix:** prepararne diversi, dare un voto e suonare il migliore
- [ ] **Altre tecniche:** loop, rullata, stop del vinile, attacco sul drop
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

Il mix deve sempre poter ripiegare: se manca l'analisi si usa la dissolvenza, se manca l'audio l'attacco diretto. La musica non si ferma mai per colpa del DJ.
