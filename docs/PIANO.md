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

- [x] Audio diretto da YouTube senza account (`kalulu-youtube`)
- [x] Analisi, piano e mix di base (`kalulu-dj`)
