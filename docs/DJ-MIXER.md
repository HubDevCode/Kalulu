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
- [ ] **Modifica a mano:** spostare il punto di mix sull'onda, provarlo e salvarlo per quella coppia
- [ ] **DJ che parla** tra i brani, facoltativo
- [ ] **Mobile:** stesse funzioni, con le parti pesanti ridotte in base al telefono

Il mix deve sempre poter ripiegare: se manca l'analisi si usa la dissolvenza, se manca l'audio l'attacco diretto. La musica non si ferma mai per colpa del DJ.
