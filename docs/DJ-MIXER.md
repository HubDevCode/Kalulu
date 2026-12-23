# DJ Mixer

Presente in tutta l'app, desktop e mobile. Tre modalità:

| Modalità | Cosa fa |
|---|---|
| Nessuna | Un brano dopo l'altro, senza pause |
| Dissolvenza | Uno sfuma nell'altro, durata a scelta |
| DJ Mixer | Mixa i due brani come un DJ |

## Base

`kalulu-dj` parte dal Kalulu in Go: analisi di tempo, battiti, tonalità ed energia; mix a tempo con scambio dei bassi, filtro, eco, dissolvenza; stili Smooth, Beat Match, Long Mix, Quick Mix e Manuale. È un punto di partenza: l'obiettivo è un DJ più potente di quello di Spotify.

## Verso un DJ più potente

- [ ] **Tempo affidabile** su canzoni vere, non solo su suoni di prova. Su 10 brani famosi 7 sono giusti, 2 a metà tempo (va bene per mixare) e 1 sbagliato: "Never Gonna Give You Up", 151,5 invece di 113
- [ ] **Tonalità bloccata:** cambiare velocità senza cambiare l'intonazione
- [ ] **Limitatore** in uscita, contro le distorsioni quando i due brani si sommano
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
