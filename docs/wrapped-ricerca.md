# Il racconto dell'anno: che cosa fanno gli altri, che cosa prende Kalulu

Ricerca fatta a dicembre 2026 su pagine pubbliche. Le idee sono di tutti; nomi, testi e grafica degli altri
non sono stati copiati. Dove una cosa viene da un articolo e non dal servizio stesso, il link è all'articolo.

## I racconti degli altri

| Servizio | Che cosa ha di speciale | Che cosa ne prende Kalulu |
|---|---|---|
| Spotify 2025: [comunicato](https://newsroom.spotify.com/2025-12-03/2025-wrapped-user-experience/), [Axios](https://www.axios.com/2025/12/03/spotify-wrapped-2025-new-features) | Quiz sul brano, corsa dei cinque artisti mese per mese, età musicale, giorni memorabili, club | Il **quiz** prima della rivelazione, la **corsa** degli artisti, l'**età**, il **giorno record** |
| Spotify 2026: [9to5Google](https://9to5google.com/2026/12/02/spotify-wrapped-2026/), [Digital Trends](https://digitaltrends.com/home-theater/spotify-wrapped-2026-is-here-with-new-ways-to-explore-share-and-compare-your-music-taste) | Carte da collezione, macchina del tempo, stati dell'ascoltatore | La **carta** che si gira, il viaggio negli anni della scheda **età** |
| Spotify Party: [TechCrunch](https://techcrunch.com/2025/12/03/spotifys-2025-wrapped-becomes-a-multiplayer-experience) | Confronto tra amici | Niente: servirebbe un server coi dati di tutti |
| YouTube Music 2025: [9to5Google](https://9to5google.com/2025/11/24/youtube-music-2025-recap/), [Android Authority](https://www.androidauthority.com/youtube-music-2025-recap-3619117) | Calendario, tendenze nei mesi, passaporto | Il **calendario** che torna al primo ascolto, l'anno come **città** di 365 palazzi |
| YouTube 2026: [RouteNote](https://routenote.com/blog/youtube-recap-2026/), [AudFree](https://www.audfree.com/youtube-music/find-youtube-music-recap.html) | Domande e cose da scoprire col dito | Schede da toccare: quiz e carta |
| Apple Music Replay: [2025](https://techcrunch.com/2025/12/02/apple-musics-replay-2025-is-here), [2026](https://appleworld.today/2026/11/apple-music-replay-26-launches-a-redesigned-highlight-reel-and-a-new-all-time-view-of-users-listening/) | Scoperte, ritorni, serie più lunga, storia a tocchi, salvataggio dell'immagine | Le **scoperte**, il **ritorno**, i **giorni di fila**, un'immagine per ogni scheda |
| Deezer: [2025](https://techcrunch.com/2025/12/01/deezer-rolls-out-my-deezer-year-2025-its-spotify-wrapped-clone/), [panoramica 2026](https://techcrunch.com/2026/12/12/done-obsessing-over-spotify-wrapped-meet-the-copycats/) | Quiz, mattinieri e nottambuli | Il **momento del giorno**, le carte Luna e Alba |
| Amazon Music, stessa [panoramica](https://techcrunch.com/2026/12/12/done-obsessing-over-spotify-wrapped-meet-the-copycats/) | Manifesto da festival | Il **riepilogo** pensato come un manifesto da mandare |
| Tidal: [comunicato 2020](https://www.prnewswire.com/news-releases/tidal-releases-my-2020-rewind-for-members-to-look-back-at-their-year-in-music-301182905.html) | Mese per mese e carta per i social | La corsa per mesi, il formato 9:16 |
| SoundCloud: [Hypebot](https://www.hypebot.com/soundclouds-2026-playback-spotlights-discovery-and-music-communities/) | Mette al centro le scoperte | Il nuovo artista che ha conquistato di più |
| Last.fm: [rapporto annuale](https://last.fm/user/LAST.HQ/listening-report/year) | Orologio degli ascolti, giorno più attivo, serie | L'**orologio** a 24 barre |
| Duolingo: [Android Authority](https://www.androidauthority.com/duolingo-year-in-review-2025-3621782), [dietro le quinte](https://blog.duolingo.com/year-in-review-behind-the-scenes) | Stili d'apprendimento con la mascotte | Otto varianti del **coniglio** |
| Steam: [Engadget](https://www.engadget.com/gaming/pc/steam-replay-2025-is-here-to-recap-your-pc-gaming-habits-205430951.html), [PC Gamer](https://www.pcgamer.com/games/steam-replay-2025-is-live-i-spent-half-my-gaming-time-this-year-in-bongo-cat-and-i-regret-nothing) | Misure confrontate tra loro | Il **retro della carta** con cinque misure vere |
| PlayStation: [blog](https://blog.playstation.com/2025/12/09/playstation-2025-wrap-up-launches-starting-today-explore-your-personalized-gaming-recap-for-2025/) | Stile di gioco e carta finale | La personalità con la regola che l'ha decisa |

### Che cosa non c'è, e perché

- **"Sei nell'1% dei fan"**: Kalulu non sa niente degli altri. Un numero così sarebbe inventato.
- **Generi e umori**: gli ascolti salvati non li hanno. Se un giorno ci saranno, avranno la loro scheda.
- **Ogni scheda senza dati sparisce**, con pochissimi ascolti ne restano quattro o cinque.

## Gli effetti di Material 3

| Effetto | Fonte | Dove |
|---|---|---|
| Molle spaziali (0,6/800 · 0,8/380 · 0,8/200) e di effetto (1/3800 · 1/1600 · 1/800) | [ExpressiveMotionTokens](https://raw.githubusercontent.com/androidx/androidx/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/ExpressiveMotionTokens.kt) | Ogni oggetto arriva con una molla, ogni scritta si accende con quella di effetto |
| Curva *emphasized* e durate | [Motion, MDC Android](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md) | Passaggi tra schede, fogli del calendario, nastro |
| Libreria di forme e *shape morph* | [MaterialShapes](https://raw.githubusercontent.com/androidx/androidx/androidx-main/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/MaterialShapes.kt), [forme in Compose](https://developer.android.com/develop/ui/compose/graphics/draw/shapes) | Tunnel d'apertura, medaglia dell'artista, sfondi, coriandoli |
| *Container transform* | Motion, come sopra | Passaggio "forma": la scheda nuova si apre dentro a una forma che cambia |
| Asse condiviso Z | come sopra | Passaggio "vola": la scheda vecchia viene incontro a chi guarda |
| Asse condiviso X | come sopra | Passaggi "lame" e "porta" |
| *Fade through* | come sopra | Le scritte, mai due testi sovrapposti |
| *Loading indicator* | [LoadingIndicator](https://github.com/material-components/material-components-android/blob/master/docs/components/LoadingIndicator.md), [9to5Google](https://9to5google.com/2025/05/16/material-3-expressive-loading-indicator/) | La forma misteriosa prima del brano dell'anno |
| Avanzamento ondulato | [ProgressIndicator](https://github.com/material-components/material-components-android/blob/master/docs/components/ProgressIndicator.md) | Sotto al contachilometri dei minuti |
| Gruppo di pulsanti che si deforma | [ButtonGroup](https://github.com/material-components/material-components-android/blob/master/docs/components/ButtonGroup.md) | Le barrette in alto: quella in corso è più larga, le altre si stringono |
| Tipografia *emphasized* | [Typography](https://github.com/material-components/material-components-android/blob/master/docs/theming/Typography.md) | Titoli pesanti che si gonfiano, note leggere |
| Colori tonali | [Wear, applicare Material 3](https://developer.android.com/design/ui/wear/guides/get-started/apply) | Ogni scheda ha la tavolozza della sua copertina, in tre vesti: notte, piena, giorno |

## I suoni

Ogni movimento ha il suo effetto, con gli stessi tempi della scena: le ruote dei minuti scattano a ogni cifra che
passa, i fogli del calendario frusciano, le copertine si posano con un tonfo, la puntina scende sul vinile, i
coriandoli scoppiano piano, il quiz ticchetta quando il tempo stringe. Sono tutti generati da
`crates/kalulu-wrapped/src/sounds.rs` con rumore filtrato, **senza note**: non possono stonare con la canzone sotto
(c'è una prova che lo controlla). Seguono il volume della musica e tacciono con il tasto dei suoni.

Slint non ha la prospettiva: le scene sono calcolate da `crates/kalulu-wrapped` (matrici, profondità, luce,
spessori, ombre) e disegnate in un'immagine da un filo a parte; le scritte restano testi veri dell'app.
