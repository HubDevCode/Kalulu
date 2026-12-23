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

Fatto e provato dal vivo (senza account):

- [x] Analisi, piano e mix di base (`kalulu-dj`)
- [x] YouTube: client, firme, parametro `n`, SABR, ripieghi, ricerca, sfoglia, home, code, radio; l'audio parte mentre si scarica (`kalulu-youtube`)
- [x] Player: FFmpeg, PipeWire, coda, precaricamento, gapless, dissolvenza, mix DJ, normalizzazione, cache, MPRIS (`kalulu-player`)

Fatto e provato solo con dati finti:

- [x] Dati: libreria, playlist, cronologia, statistiche, impostazioni, backup, lettura del database di Meld (`kalulu-data`)
- [x] Spotify: accesso, libreria, ricerca, modifiche alle playlist, abbinamento, coda, "mi piace", home, mix da quello che si ascolta (`kalulu-spotify`)

- [x] Home unita con le regole di Meld (provata dal vivo senza account) e libreria mescolata (`kalulu-home`)
- [x] Testi: 10 fonti, tempi per parola, videoclip riadattati, modifica a mano, pronuncia, traduzione (`kalulu-lyrics`; dal vivo rispondono tutte tranne SimpMusic, che dà 403)

Manca:

- [ ] YouTube: token PO, azioni con l'account (mi piace, iscrizioni, playlist, cronologia), podcast, versione audio dei video, dirette
- [ ] Player: tempo e tono, equalizzatore, salvataggio della coda ogni tanto (oggi lo fa chi chiama `session()`)
- [ ] Spotify: conversione di una lista in playlist locale, liste tenute scaricate
- [ ] Testi: Lyprio (vuole una chiave privata di Metrolist), DeepL senza chiave, pronuncia del thai senza rete, scelta dei modelli AI dal loro elenco
- [ ] Tutta la tappa 7

Da provare con un account vero, che qui non c'era: tutto l'accesso a Spotify e a Google.
