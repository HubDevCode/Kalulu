//! Lettore, audio, coda e testi.

use super::look::shift;
use super::*;
use kalulu_lyrics::{Engine as Translates, Mode as Way, Options as Texts, PRESETS as SERVICES, Script, Source};
use kalulu_player::gain::Loudness;

const LEVELS: [Loudness; 4] = [Loudness::Quiet, Loudness::Balanced, Loudness::Loud, Loudness::Aggressive];
/// Le lingue in cui si traduce.
const LANGUAGES: [(&str, &str); 14] = [
    ("it", "Italiano"),
    ("en", "Inglese"),
    ("es", "Spagnolo"),
    ("fr", "Francese"),
    ("de", "Tedesco"),
    ("pt", "Portoghese"),
    ("nl", "Olandese"),
    ("pl", "Polacco"),
    ("ro", "Rumeno"),
    ("tr", "Turco"),
    ("ru", "Russo"),
    ("ja", "Giapponese"),
    ("ko", "Coreano"),
    ("zh", "Cinese"),
];
const FORMALITIES: [(&str, &str); 3] = [("default", "Predefinita"), ("more", "Più formale"), ("less", "Più informale")];

fn script_name(script: Script) -> &'static str {
    match script {
        Script::Japanese => "Giapponese",
        Script::Korean => "Coreano",
        Script::Chinese => "Cinese",
        Script::Arabic => "Arabo",
        Script::Hindi => "Hindi",
        Script::Punjabi => "Punjabi",
        Script::Russian => "Russo",
        Script::Ukrainian => "Ucraino",
        Script::Serbian => "Serbo",
        Script::Bulgarian => "Bulgaro",
        Script::Belarusian => "Bielorusso",
        Script::Kyrgyz => "Chirghiso",
        Script::Macedonian => "Macedone",
    }
}

/// Quelle accese in ordine, poi quelle spente.
fn sources(options: &Texts) -> Vec<Source> {
    let mut all = options.sources.clone();
    all.extend(Source::CHOICES.into_iter().filter(|s| !options.sources.contains(s)));
    all
}

fn comma(value: f32, digits: usize) -> String {
    format!("{value:.digits$}").replace('.', ",")
}

impl Engine {
    pub(super) fn listen_pages(&self) -> Vec<Page> {
        let mut pages = vec![self.player_page()];
        pages.extend(self.lyrics_pages());
        pages
    }

    fn player_page(&self) -> Page {
        let saved = self.saved.borrow();
        let (c, p) = (&saved.choices, &saved.player);
        let level = p.loudness.and_then(|l| LEVELS.iter().position(|x| *x == l)).unwrap_or(1);
        let tone = (12.0 * p.pitch.log2()) as f32;
        let dj = p.transition.mode == Mode::Dj;
        let mut mix = vec![Row::widget("w:mix", "Passaggio tra i brani", "Dissolvenza, DJ Mixer, durata, album senza pause")];
        if dj {
            mix.push(Row::widget("w:tuning", "Regolazioni del DJ", "Tecnica, durata, tempo, tonalità, filtri ed eco"));
        }
        let mut groups = vec![
            group("Generale", vec![
                Row::choice("quality", "Qualità audio", "Una qualità superiore richiede più dati e spazio di archiviazione", &["Bassa", "Automatica", "Alta"], c.quality, |s, i| s.choices.quality = i),
                Row::toggle("sponsor", "SponsorBlock (podcast)", "Salta sponsor, autopromozione e inviti a interagire solo negli episodi dei podcast", c.sponsor, |s, on| s.choices.sponsor = on),
                Row::toggle("sponsor-music", "SponsorBlock anche sui brani", "Salta anche le parti non musicali dei video musicali. Richiede che SponsorBlock (podcast) sia attivo", c.sponsor_music, |s, on| s.choices.sponsor_music = on).when(c.sponsor),
                Row::toggle("skip-silence", "Salta i silenzi", "Avanza rapidamente attraverso le parti silenziose dei brani", p.skip_silence, |s, on| s.player.skip_silence = on),
                Row::toggle("skip-instant", "Salta immediatamente i silenzi", "", p.skip_silence_instant, |s, on| s.player.skip_silence_instant = on).when(p.skip_silence),
                Row::toggle("keep-paused", "Mantieni la pausa al cambio brano", "Mantiene la pausa quando salti o selezioni un altro brano dal dispositivo", p.keep_paused, |s, on| s.player.keep_paused = on),
                Row::toggle("skip-error", "Salta in caso di errore", "Continua la riproduzione quando non è possibile riprodurre un brano", p.skip_on_error, |s, on| s.player.skip_on_error = on),
                Row::slider("seek", "Intervallo di scorrimento", "Di quanto vanno avanti e indietro le frecce della tastiera", c.seek_seconds as f32, 5.0, (5.0, 30.0, 5.0), format!("{} s", c.seek_seconds), |s, v| s.choices.seek_seconds = v as i32),
                Row::toggle("podcast-skip", "Avanzamento rapido podcast al salto", "Negli episodi Avanti e Indietro spostano la riproduzione della durata impostata. Tieni premuto il tasto per cambiare episodio", c.podcast_skip, |s, on| s.choices.podcast_skip = on),
                Row::switch("varispeed", "Varispeed", "Collega la tonalità alla velocità per accelerare e rallentare come su un nastro", p.linked_pitch, |e, on| e.bend(|s| s.linked_pitch = on)),
                Row::knob("speed", "Velocità di riproduzione", "", p.speed as f32, 1.0, (0.5, 2.0, 0.05), format!("{}×", comma(p.speed as f32, 2)), |e, v| e.bend(|s| s.speed = f64::from(v))),
                Row::knob("pitch", "Tono (semitoni)", "", tone, 0.0, (-12.0, 12.0, 0.5), format!("{}{}", if tone > 0.01 { "+" } else { "" }, comma(tone, 1)), |e, v| {
                    e.bend(|s| s.pitch = 2f64.powf(f64::from(v) / 12.0))
                })
                .when(!p.linked_pitch),
            ]),
            group("Suono", vec![
                Row::toggle("loudness", "Normalizzazione audio", "Bilancia il volume tra i brani per evitare grandi differenze", p.loudness.is_some(), |s, on| s.player.loudness = on.then(Loudness::default)),
                Row::choice("level", "Livello volume", "Imposta l'intensità sonora di riferimento quando la normalizzazione audio è attiva", &["Basso", "Bilanciato", "Alto", "Aggressivo"], level as i32, |s, i| s.player.loudness = Some(LEVELS[(i as usize).min(3)]))
                    .when(p.loudness.is_some()),
                Row::action("equalizer", "MetroEQ", "Preimpostazioni audio, bande di frequenza e profili", |e| {
                    e.close_prefs();
                    e.ui(|app| app.global::<Nav>().invoke_go(crate::Page::Equalizer));
                }),
            ]),
            group("Passaggio tra i brani", mix),
            group("Coda", vec![
                Row::toggle("restore-queue", "Ripristina coda all'avvio", "Ripristina l'ultima coda all'avvio dell'app", c.restore_queue, |s, on| s.choices.restore_queue = on),
                Row::choice("resume", "Se la musica era in riproduzione alla chiusura", "Si applica solo se la riproduzione era attiva alla chiusura dell'app", &["Non fare nulla", "Riprendi", "Chiedi"], c.resume, |s, i| s.choices.resume = i).when(c.restore_queue),
                Row::toggle("keep-shuffle", "Riproduzione casuale persistente", "Mantieni la riproduzione casuale attiva all'avvio di nuovi brani o playlist", p.keep_shuffle, |s, on| s.player.keep_shuffle = on),
                Row::toggle("no-duplicates", "Evita brani duplicati nella coda", "Quando aggiungi un brano già presente nella coda, rimuovi la voce precedente", p.no_duplicates, |s, on| s.player.no_duplicates = on),
                Row::toggle("autoplay", "Aggiungi automaticamente brani simili", "Aggiungi automaticamente brani simili quando la coda sta per terminare", p.autoplay, |s, on| s.player.autoplay = on),
                Row::toggle("classic", "Consigli classici", "Radio e scelte rapide nascono dai tuoi ascolti su questo computer", c.classic_radio, |s, on| s.choices.classic_radio = on),
                Row::toggle("remember-order", "Ricorda riproduzione casuale e ripetizione", "Memorizza le impostazioni di riproduzione casuale e ripetizione quando riapri l'app", p.remember_order, |s, on| s.player.remember_order = on),
                Row::toggle("download-likes", "Scarica automaticamente quando metti Mi piace", "", saved.download_likes, |s, on| s.download_likes = on),
                Row::toggle("download-saved", "Scarica automaticamente album e playlist salvate", "", c.download_saved, |s, on| s.choices.download_saved = on),
            ]),
        ];
        // Chiudere la finestra e il tasto della notifica sul computer hanno già le loro voci.
        let phone = &c.phone;
        let mut habits = Vec::new();
        if cfg!(target_os = "android") {
            habits.extend([
                Row::toggle("stop-on-close", "Interrompi la riproduzione alla chiusura dell'app", "Interrompe la riproduzione quando Kalulu viene chiusa dalle app recenti. Se è spenta la musica continua, e la comandi dalla notifica", phone.stop_on_close, |s, on| s.choices.phone.stop_on_close = on),
                Row::toggle("like-first", "Sostituisci Precedente con Mi piace", "Mette Mi piace tra i controlli multimediali principali di Android. Il pulsante Precedente passa alle azioni extra e potrebbe essere nascosto su alcuni dispositivi", phone.like_first, |s, on| s.choices.phone.like_first = on),
            ]);
        }
        habits.extend([
            Row::toggle("bluetooth", "Riprendi alla connessione Bluetooth", "Riprende la riproduzione in pausa quando si connette un dispositivo audio Bluetooth mentre il lettore è attivo", phone.bluetooth, |s, on| s.choices.phone.bluetooth = on),
            Row::toggle("pause-on-mute", "Metti in pausa quando l'audio è disattivato", "Mette in pausa la riproduzione quando il volume è azzerato e la riprende quando torna", phone.pause_on_mute, |s, on| s.choices.phone.pause_on_mute = on),
            Row::choice("awake", "Mantieni lo schermo acceso", "Scegli se il lettore o i testi mantengono lo schermo attivo", &["Mai", "Lettore", "Testi", "Testi + Lettore"], phone.awake, |s, i| s.choices.phone.awake = i),
        ]);
        groups.push(group("Varie", habits));
        page("player", "Lettore e audio", "", groups)
    }

    fn lyrics_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let (c, style, texts) = (&saved.choices, &saved.style, &saved.lyrics);
        let main = page("lyrics", "Testi", "", vec![
            group("", vec![Row::widget("w:lyrics", "Anteprima dei testi", "")]),
            group("Comportamento dei testi", vec![
                Row::switch("prefer-words", "Preferisci i testi sincronizzati parola per parola", "Cerca i tempi per parola nelle fonti abilitate prima di usare testi sincronizzati per riga o non sincronizzati", texts.prefer_words, |e, on| e.texts(|t| t.prefer_words = on)),
                Row::slider("offset", "Offset globale testi", "Si aggiunge alla regolazione di ogni brano. I valori positivi mostrano il testo in anticipo, quelli negativi in ritardo", style.offset as f32, 0.0, (-2000.0, 2000.0, 50.0), format!("{} ms", style.offset), |s, v| s.style.offset = v as i32),
                Row::toggle("tap-seek", "Tocca il testo per spostarti nel brano", "Quando è attiva, l'app si sposta all'inizio della riga che tocchi", style.tap_to_seek, |s, on| s.style.tap_to_seek = on),
                Row::toggle("auto-scroll", "Scorrimento automatico del testo", "Scorri automaticamente i testi sincronizzati durante la riproduzione", style.auto_scroll, |s, on| s.style.auto_scroll = on),
                Row::toggle("line-shown", "Riga attiva del testo", "Mostra il verso attuale del testo nel lettore", c.line_on_player, |s, on| s.choices.line_on_player = on),
                Row::toggle("line-above", "Testo sopra la copertina", "Mostra il verso attuale sopra la copertina dell'album anziché sotto", c.line_above, |s, on| s.choices.line_above = on).when(c.line_on_player),
                Row::toggle("hide-controls", "Nascondi controlli a schermo intero", "Nascondi il tasto delle impostazioni sopra al testo quando è a schermo intero", c.hide_controls, |s, on| s.choices.hide_controls = on),
            ]),
            group("Visualizzazione", vec![
                Row::choice("ink", "Colore testi", "", &["Colore del tema", "Neutro"], i32::from(style.neutral), |s, i| s.style.neutral = i == 1),
                Row::choice("effect", "Animazione testo per parola", "", &["Apple Music", "Braccato", "Espressiva", "Semplice", "Nessuna"], style.animation, |s, i| s.style.animation = i),
                Row::slider("size", "Dimensioni testo", "", style.text_size, 36.0, (16.0, 60.0, 1.0), format!("{:.0}", style.text_size), |s, v| s.style.text_size = v),
                Row::toggle("echo", "Mostra sempre le voci di sottofondo", "Mantieni le voci di sottofondo visibili quando la linea principale non è attiva", style.echo_always, |s, on| s.style.echo_always = on),
                Row::slider("spacing", "Spaziatura testo", "", style.spacing, 1.3, (1.0, 2.5, 0.1), format!("{}×", comma(style.spacing, 1)), |s, v| s.style.spacing = v),
            ]),
            group("Accessibilità", vec![
                Row::toggle("real-timing", "Evidenzia i testi in base agli indicatori temporali", "Evidenzia ciascuna riga solo per la sua durata, anche quando le righe si sovrappongono", style.real_timing, |s, on| s.style.real_timing = on),
                Row::toggle("blur", "Sfocatura progressiva del testo", "Sfoca gradualmente le righe verso i bordi mantenendo nitida la riga attiva", style.blur, |s, on| s.style.blur = on),
                Row::toggle("brighter", "Più chiaro", "Rendi più luminosi i testi", style.brighter, |s, on| s.style.brighter = on),
            ]),
            group("Allineamento", vec![
                Row::choice("align", "Allineamento dei testi", "", &["Sinistra", "Centro", "Destra"], style.align, |s, i| s.style.align = i),
                Row::toggle("sides", "Allinea i testi per cantante", "Usa i ruoli dei cantanti per allineare le righe del testo, inclusi i cori", style.singer_sides, |s, on| s.style.singer_sides = on),
            ]),
            group("Testi", vec![
                Row::link("lyrics-sources", "Fonti manuali dei testi", "Attiva le fonti dei testi e impostane la priorità"),
                Row::link("lyrics-ai", "Traduzione testi con IA", "Lingue di traduzione, servizi e modelli"),
                Row::link("lyrics-roman", "Romanizzazione", "Testi in alfabeto latino, posizione e rilevamento della lingua"),
            ]),
        ]);

        let rows = sources(texts).into_iter().enumerate().map(|(i, source)| {
            let on = texts.sources.contains(&source);
            let row = Row::switch(&format!("source:{}", source.name()), source.name(), "", on, move |e, on| {
                e.texts(|t| {
                    t.sources.retain(|s| *s != source);
                    if on {
                        t.sources.push(source);
                    }
                })
            });
            // Quelle spente non hanno un posto.
            if on { row.shifts(move |e, by| e.texts(|t| shift(&mut t.sources, i, by))) } else { row }
        });
        let mut rows: Vec<Row> = rows.collect();
        rows.push(Row::switch("captions", "Sottotitoli di YouTube", "Li usa se nessuna fonte ha il brano", texts.captions, |e, on| e.texts(|t| t.captions = on)));
        rows.push(Row::switch("retime", "Adatta i tempi ai videoclip", "Sposta le righe quando il video ha un'introduzione più lunga del brano", texts.retime_videos, |e, on| e.texts(|t| t.retime_videos = on)));
        let sources = page("lyrics-sources", "Fonti manuali dei testi", "lyrics", vec![
            group("Fonti", rows),
            group("Testi recuperati", vec![
                Row::action("forget-lyrics", "Cancella testi recuperati", "Recupera di nuovo i testi dai provider attuali", |e| {
                    let finder = e.finder.clone();
                    work(move || finder.forget_found(), |e, done| {
                        e.toast(if done.is_ok() { "Testi cancellati" } else { "Non riesco a cancellare i testi" });
                        e.find_lyrics(false);
                    });
                })
                .asks("I tuoi testi personali, quelli che hai scelto per un brano e gli offset vengono mantenuti."),
            ]),
        ]);

        let engine = self.access.translator();
        let which = match &engine {
            Translates::Google => 0,
            Translates::DeepLFree => 1,
            Translates::DeepL { .. } => 2,
            Translates::Ai { .. } => 3,
        };
        let languages = LANGUAGES.map(|l| l.1);
        let language = LANGUAGES.iter().position(|l| l.0 == texts.language).unwrap_or(0);
        let mode = match texts.mode {
            Way::Translate => 0,
            Way::Transcribe => 1,
            Way::Romanize => 2,
        };
        let mut provider = vec![Row::pick("engine", "Provider", "Scegli il servizio che traduce i testi", &["Google Traduttore", "DeepL", "DeepL con chiave API", "Modello di IA"], which, |e, i| {
            e.set_translator(|t| t.set_engine(i as i32));
        })];
        let mut prompt = Vec::new();
        if let Translates::Ai { url, prompt: text, .. } = &engine {
            let names: Vec<&str> = SERVICES.iter().map(|s| s.name).collect();
            let at = SERVICES.iter().position(|s| s.url == url).unwrap_or(0);
            provider.push(Row::pick("service", "Servizio", "", &names, at as i32, |e, i| {
                e.set_translator(|t| {
                    t.set_service(i as i32);
                    t.set_model(SharedString::new());
                    t.set_models(ModelRc::default());
                })
            }));
            prompt.push(Row::field("prompt", "Prompt del sistema", "Opzionale. Usa {lineCount} per inserire il numero esatto di righe", text, |e, text| {
                if let Translates::Ai { protocol, url, key, model, .. } = e.access.translator() {
                    e.access.set_translator(Translates::Ai { protocol, url, key, model, prompt: text.into() });
                    e.use_translator();
                }
            }));
        }
        if let Translates::DeepL { formality, .. } = &engine {
            let at = FORMALITIES.iter().position(|f| f.0 == formality).unwrap_or(0);
            provider.push(Row::pick("formality", "Formalità", "Scegli un linguaggio formale o informale per le traduzioni DeepL", &FORMALITIES.map(|f| f.1), at as i32, |e, i| {
                if let Translates::DeepL { key, .. } = e.access.translator() {
                    e.access.set_translator(Translates::DeepL { key, formality: FORMALITIES[i.min(2)].0.into() });
                    e.use_translator();
                }
            }));
        }
        if which >= 2 {
            provider.push(Row::widget("w:translator", "Chiave API e modello", "Connessione al servizio di traduzione"));
        }
        let ai = page("lyrics-ai", "Traduzione testi con IA", "lyrics", vec![
            group("Runtime", vec![
                Row::switch("translate", "Traduci testi", "Mostra i testi nella tua lingua sotto le parole originali", style.translate, |e, on| {
                    e.choose(|s| s.style.translate = on);
                    e.find_lyrics(false);
                }),
                Row::pick("translate-mode", "Modalità", "Traduci le parole o trascrivi la pronuncia nell'alfabeto di destinazione", &["Traduci", "Trascrivi", "Romanizza"], mode, |e, i| {
                    e.texts(|t| t.mode = [Way::Translate, Way::Transcribe, Way::Romanize][i.min(2)])
                })
                .when(which == 3),
                Row::pick("language", "Lingua di destinazione", "", &languages, language as i32, |e, i| e.texts(|t| t.language = LANGUAGES[i.min(LANGUAGES.len() - 1)].0.into())),
            ]),
            group("Provider", provider),
            group("Prompt", prompt),
            group("Test di connessione", vec![Row::action("translate-test", "Test di connessione", "Traduce una riga di prova", |e| e.test_translator())]),
        ]);

        let scripts = Script::ALL.into_iter().map(|script| {
            Row::switch(&format!("script:{}", script_name(script)), script_name(script), "", texts.scripts.contains(&script), move |e, on| {
                e.texts(|t| {
                    t.scripts.retain(|s| *s != script);
                    if on {
                        t.scripts.push(script);
                    }
                })
            })
            .when(texts.romanize)
        });
        let roman = page("lyrics-roman", "Romanizzazione", "lyrics", vec![
            group("Visualizzazione", vec![
                Row::switch("romanize", "Romanizzazione", "Mostra la pronuncia in lettere latine sotto i versi originali", texts.romanize, |e, on| e.texts(|t| t.romanize = on)),
                Row::switch("syllables", "Sillabe romanizzate sotto le parole", "Mostra il testo romanizzato sotto ogni parola nei testi sincronizzati per parola", style.syllables, |e, on| {
                    e.choose(|s| s.style.syllables = on);
                    e.find_lyrics(false);
                })
                .when(texts.romanize),
                Row::switch("cyrillic", "Rileva il cirillico per frase", "Utile per brani che mischiano diverse lingue cirilliche", texts.cyrillic_by_line, |e, on| e.texts(|t| t.cyrillic_by_line = on)).when(texts.romanize),
            ]),
            noted("Lingue", "Le frasi con solo caratteri hanzi necessitano della romanizzazione con IA per un pinyin accurato.", scripts.collect()),
        ]);
        vec![main, sources, ai, roman]
    }

    /// Cambia come si cercano i testi e li cerca di nuovo.
    fn texts(self: &Rc<Self>, change: impl FnOnce(&mut Texts)) {
        change(&mut self.saved.borrow_mut().lyrics);
        self.use_translator();
        self.ui(|app| self.fill_words(app));
        self.save_settings();
        self.find_lyrics(false);
    }

    fn set_translator(&self, change: impl FnOnce(&Translator)) {
        self.ui(|app| change(&app.global::<Translator>()));
        self.translator_changed();
    }

    fn test_translator(&self) {
        let finder = self.finder.clone();
        self.toast("Provo a tradurre…");
        work(
            move || finder.translate(&kalulu_lyrics::parse("[00:01.00]Good morning, how are you?")),
            |e, done| match done {
                Ok(text) => {
                    let line = text.lines.first().and_then(|l| l.translation.clone()).unwrap_or_default();
                    e.toast(&if line.is_empty() { "Il servizio risponde, ma senza una traduzione".into() } else { format!("Funziona: «{line}»") });
                }
                Err(why) => e.toast(&format!("Non funziona: {why}")),
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_switched_off_stay_in_the_list() {
        let options = Texts { sources: vec![Source::LrcLib], ..Default::default() };
        let all = sources(&options);
        assert_eq!((all.len(), all[0]), (Source::CHOICES.len(), Source::LrcLib));
    }

    #[test]
    fn numbers_use_the_comma() {
        assert_eq!((comma(1.25, 2), comma(-3.0, 1)), ("1,25".into(), "-3,0".into()));
    }
}
