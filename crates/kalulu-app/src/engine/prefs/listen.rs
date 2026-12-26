//! Lettore, audio, coda e testi.

use kalulu_lang::{mark, tr, trf};
use super::look::shift;
use super::*;
use kalulu_lyrics::{Engine as Translates, Mode as Way, Options as Texts, PRESETS as SERVICES, Script, Source};
use kalulu_player::gain::Loudness;

const LEVELS: [Loudness; 4] = [Loudness::Quiet, Loudness::Balanced, Loudness::Loud, Loudness::Aggressive];
/// Le lingue in cui si traduce.
const LANGUAGES: [(&str, &str); 14] = [
    ("it", mark("Italian")),
    ("en", mark("English")),
    ("es", mark("Spanish")),
    ("fr", mark("French")),
    ("de", mark("German")),
    ("pt", mark("Portuguese")),
    ("nl", mark("Dutch")),
    ("pl", mark("Polish")),
    ("ro", mark("Romanian")),
    ("tr", mark("Turkish")),
    ("ru", mark("Russian")),
    ("ja", mark("Japanese")),
    ("ko", mark("Korean")),
    ("zh", mark("Chinese")),
];
const FORMALITIES: [(&str, &str); 3] = [("default", mark("Default")), ("more", mark("More formal")), ("less", mark("Less formal"))];

fn script_name(script: Script) -> &'static str {
    match script {
        Script::Japanese => tr("Japanese"),
        Script::Korean => tr("Korean"),
        Script::Chinese => tr("Chinese"),
        Script::Arabic => tr("Arabic"),
        Script::Hindi => "Hindi",
        Script::Punjabi => "Punjabi",
        Script::Russian => tr("Russian"),
        Script::Ukrainian => tr("Ukrainian"),
        Script::Serbian => tr("Serbian"),
        Script::Bulgarian => tr("Bulgarian"),
        Script::Belarusian => tr("Belarusian"),
        Script::Kyrgyz => tr("Kyrgyz"),
        Script::Macedonian => tr("Macedonian"),
    }
}

/// Quelle accese in ordine, poi quelle spente.
fn sources(options: &Texts) -> Vec<Source> {
    let mut all = options.sources.clone();
    all.extend(Source::CHOICES.into_iter().filter(|s| !options.sources.contains(s)));
    all
}

fn comma(value: f32, digits: usize) -> String {
    kalulu_lang::decimal(format!("{value:.digits$}"))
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
        let mut mix = vec![Row::widget("w:mix", tr("Transitions between songs"), tr("Crossfade, DJ Mixer, length, gapless albums"))];
        if dj {
            mix.push(Row::widget("w:tuning", tr("DJ fine-tuning"), tr("Technique, length, tempo, key, filters and echo")));
        }
        let mut groups = vec![
            group(tr("General"), vec![
                Row::choice("quality", tr("Audio quality"), tr("Higher quality uses more data and storage"), &[tr("Low"), tr("Automatic"), tr("High")], c.quality, |s, i| s.choices.quality = i),
                Row::toggle("sponsor", "SponsorBlock (podcast)", tr("Skip sponsors, self-promotion and interaction reminders in podcast episodes only"), c.sponsor, |s, on| s.choices.sponsor = on),
                Row::toggle("sponsor-music", tr("SponsorBlock on songs too"), tr("Also skip the non-music parts of music videos. Requires SponsorBlock (podcast) to be on"), c.sponsor_music, |s, on| s.choices.sponsor_music = on).when(c.sponsor),
                Row::toggle("skip-silence", tr("Skip silence"), tr("Speeds through the silent parts of songs"), p.skip_silence, |s, on| s.player.skip_silence = on),
                Row::toggle("skip-instant", tr("Skip silence instantly"), "", p.skip_silence_instant, |s, on| s.player.skip_silence_instant = on).when(p.skip_silence),
                Row::toggle("keep-paused", tr("Stay paused when changing song"), tr("Stays paused when you skip or pick another song on this device"), p.keep_paused, |s, on| s.player.keep_paused = on),
                Row::toggle("skip-error", tr("Skip on error"), tr("Keep playing when a song can't be played"), p.skip_on_error, |s, on| s.player.skip_on_error = on),
                Row::slider("seek", tr("Seek interval"), tr("How far the keyboard arrows go forward and back"), c.seek_seconds as f32, 5.0, (5.0, 30.0, 5.0), format!("{} s", c.seek_seconds), |s, v| s.choices.seek_seconds = v as i32),
                Row::toggle("podcast-skip", tr("Seek in podcasts when skipping"), tr("In episodes, Next and Previous move playback by the chosen amount. Hold the button to change episode"), c.podcast_skip, |s, on| s.choices.podcast_skip = on),
                Row::switch("varispeed", "Varispeed", tr("Link pitch to speed, to speed up and slow down like tape"), p.linked_pitch, |e, on| e.bend(|s| s.linked_pitch = on)),
                Row::knob("speed", tr("Playback speed"), "", p.speed as f32, 1.0, (0.5, 2.0, 0.05), format!("{}×", comma(p.speed as f32, 2)), |e, v| e.bend(|s| s.speed = f64::from(v))),
                Row::knob("pitch", tr("Pitch (semitones)"), "", tone, 0.0, (-12.0, 12.0, 0.5), format!("{}{}", if tone > 0.01 { "+" } else { "" }, comma(tone, 1)), |e, v| {
                    e.bend(|s| s.pitch = 2f64.powf(f64::from(v) / 12.0))
                })
                .when(!p.linked_pitch),
            ]),
            group(tr("Sound"), vec![
                Row::toggle("loudness", tr("Audio normalization"), tr("Evens out the volume between songs to avoid big differences"), p.loudness.is_some(), |s, on| s.player.loudness = on.then(Loudness::default)),
                Row::choice("level", tr("Volume level"), tr("Sets the target loudness when audio normalization is on"), &[tr("Low"), tr("Balanced"), tr("High"), tr("Aggressive")], level as i32, |s, i| s.player.loudness = Some(LEVELS[(i as usize).min(3)]))
                    .when(p.loudness.is_some()),
                Row::action("equalizer", "MetroEQ", tr("Audio presets, frequency bands and profiles"), |e| {
                    e.close_prefs();
                    e.ui(|app| app.global::<Nav>().invoke_go(crate::Page::Equalizer));
                }),
            ]),
            group(tr("Transitions between songs"), mix),
            group(tr("Queue"), vec![
                Row::toggle("restore-queue", tr("Restore queue on launch"), tr("Restore the last queue when the app opens"), c.restore_queue, |s, on| s.choices.restore_queue = on),
                Row::choice("resume", tr("If music was playing on exit"), tr("Only applies if music was playing when the app closed"), &[tr("Do nothing"), tr("Resume"), tr("Ask")], c.resume, |s, i| s.choices.resume = i).when(c.restore_queue),
                Row::toggle("keep-shuffle", tr("Persistent shuffle"), tr("Keep shuffle on when starting new songs or playlists"), p.keep_shuffle, |s, on| s.player.keep_shuffle = on),
                Row::toggle("no-duplicates", tr("Avoid duplicate songs in the queue"), tr("When you add a song that's already queued, remove the earlier entry"), p.no_duplicates, |s, on| s.player.no_duplicates = on),
                Row::toggle("autoplay", tr("Add similar songs automatically"), tr("Add similar songs automatically when the queue is about to end"), p.autoplay, |s, on| s.player.autoplay = on),
                Row::toggle("classic", tr("Classic recommendations"), tr("Radio and quick picks come from your listening on this computer"), c.classic_radio, |s, on| s.choices.classic_radio = on),
                Row::toggle("remember-order", tr("Remember shuffle and repeat"), tr("Keep the shuffle and repeat settings when you reopen the app"), p.remember_order, |s, on| s.player.remember_order = on),
                Row::toggle("download-likes", tr("Download automatically when you like"), "", saved.download_likes, |s, on| s.download_likes = on),
                Row::toggle("download-saved", tr("Download saved albums and playlists automatically"), "", c.download_saved, |s, on| s.choices.download_saved = on),
            ]),
        ];
        // Chiudere la finestra e il tasto della notifica sul computer hanno già le loro voci.
        let phone = &c.phone;
        let mut habits = Vec::new();
        if cfg!(target_os = "android") {
            habits.extend([
                Row::toggle("stop-on-close", tr("Stop playback when the app closes"), tr("Stops playback when Kalulu is swiped away from recent apps. When off, the music continues and you control it from the notification"), phone.stop_on_close, |s, on| s.choices.phone.stop_on_close = on),
                Row::toggle("like-first", tr("Replace Previous with Like"), tr("Puts Like among Android's main media controls. The Previous button moves to the extra actions and may be hidden on some devices"), phone.like_first, |s, on| s.choices.phone.like_first = on),
            ]);
        }
        habits.extend([
            Row::toggle("bluetooth", tr("Resume on Bluetooth connection"), tr("Resumes paused playback when a Bluetooth audio device connects while the player is active"), phone.bluetooth, |s, on| s.choices.phone.bluetooth = on),
            Row::toggle("pause-on-mute", tr("Pause when muted"), tr("Pauses playback when the volume is at zero and resumes it when it comes back"), phone.pause_on_mute, |s, on| s.choices.phone.pause_on_mute = on),
            Row::choice("awake", tr("Keep the screen on"), tr("Choose whether the player or the lyrics keep the screen on"), &[tr("Never"), tr("Player"), tr("Lyrics"), tr("Lyrics + Player")], phone.awake, |s, i| s.choices.phone.awake = i),
        ]);
        groups.push(group(tr("Miscellaneous"), habits));
        page("player", tr("Player and audio"), "", groups)
    }

    fn lyrics_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let (c, style, texts) = (&saved.choices, &saved.style, &saved.lyrics);
        let main = page("lyrics", tr("Lyrics"), "", vec![
            group("", vec![Row::widget("w:lyrics", tr("Lyrics preview"), "")]),
            group(tr("Lyrics behavior"), vec![
                Row::switch("prefer-words", tr("Prefer word-by-word lyrics"), tr("Look for word timings in the enabled sources before using line-synced or unsynced lyrics"), texts.prefer_words, |e, on| e.texts(|t| t.prefer_words = on)),
                Row::slider("offset", tr("Global lyrics offset"), tr("Added to each song's own adjustment. Positive values show the lyrics earlier, negative ones later"), style.offset as f32, 0.0, (-2000.0, 2000.0, 50.0), format!("{} ms", style.offset), |s, v| s.style.offset = v as i32),
                Row::toggle("tap-seek", tr("Tap the lyrics to seek"), tr("When on, the app jumps to the start of the line you tap"), style.tap_to_seek, |s, on| s.style.tap_to_seek = on),
                Row::toggle("auto-scroll", tr("Auto-scroll lyrics"), tr("Scroll synced lyrics automatically during playback"), style.auto_scroll, |s, on| s.style.auto_scroll = on),
                Row::toggle("line-shown", tr("Current lyrics line"), tr("Show the current lyrics line in the player"), c.line_on_player, |s, on| s.choices.line_on_player = on),
                Row::toggle("line-above", tr("Lyrics above the cover"), tr("Show the current line above the album cover instead of below"), c.line_above, |s, on| s.choices.line_above = on).when(c.line_on_player),
                Row::toggle("lyrics-label", tr("\"Lyrics\" label in the player"), tr("Show the word above the line at the bottom of the player"), c.lyrics_label, |s, on| s.choices.lyrics_label = on),
                Row::toggle("hide-controls", tr("Hide controls in full screen"), tr("Hide the settings button over the lyrics in full screen"), c.hide_controls, |s, on| s.choices.hide_controls = on),
            ]),
            group(tr("Display"), vec![
                Row::choice("ink", tr("Lyrics color"), "", &[tr("Theme color"), tr("Neutral")], i32::from(style.neutral), |s, i| s.style.neutral = i == 1),
                Row::choice("effect", tr("Word-by-word animation"), "", &["Apple Music", tr("Tight"), tr("Expressive"), tr("Simple"), tr("None")], style.animation, |s, i| s.style.animation = i),
                Row::slider("size", tr("Text size"), "", style.text_size, 36.0, (16.0, 60.0, 1.0), format!("{:.0}", style.text_size), |s, v| s.style.text_size = v),
                Row::toggle("echo", tr("Always show background vocals"), tr("Keep background vocals visible when the main line isn't active"), style.echo_always, |s, on| s.style.echo_always = on),
                Row::slider("spacing", tr("Line spacing"), "", style.spacing, 1.3, (1.0, 2.5, 0.1), format!("{}×", comma(style.spacing, 1)), |s, v| s.style.spacing = v),
            ]),
            group(tr("Accessibility"), vec![
                Row::toggle("real-timing", tr("Highlight lyrics by their timestamps"), tr("Highlight each line only for its duration, even when lines overlap"), style.real_timing, |s, on| s.style.real_timing = on),
                Row::toggle("blur", tr("Progressive lyrics blur"), tr("Gradually blur the lines toward the edges and keep the current one sharp"), style.blur, |s, on| s.style.blur = on),
                Row::toggle("brighter", tr("Brighter"), tr("Make the lyrics brighter"), style.brighter, |s, on| s.style.brighter = on),
            ]),
            group(tr("Alignment"), vec![
                Row::choice("align", tr("Lyrics alignment"), "", &[tr("Left"), tr("Center"), tr("Right")], style.align, |s, i| s.style.align = i),
                Row::toggle("sides", tr("Align lyrics by singer"), tr("Use the singers' roles to align the lines, choirs included"), style.singer_sides, |s, on| s.style.singer_sides = on),
            ]),
            group(tr("Lyrics"), vec![
                Row::link("lyrics-sources", tr("Manual lyrics sources"), tr("Turn lyrics sources on and set their priority")),
                Row::link("lyrics-ai", tr("AI lyrics translation"), tr("Translation languages, services and models")),
                Row::link("lyrics-roman", tr("Romanization"), tr("Lyrics in the Latin alphabet, position and language detection")),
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
        rows.push(Row::switch("captions", tr("YouTube subtitles"), tr("Used when no source has the song"), texts.captions, |e, on| e.texts(|t| t.captions = on)));
        rows.push(Row::switch("retime", tr("Adapt timing to music videos"), tr("Shifts the lines when the video has a longer intro than the song"), texts.retime_videos, |e, on| e.texts(|t| t.retime_videos = on)));
        let sources = page("lyrics-sources", tr("Manual lyrics sources"), "lyrics", vec![
            group(tr("Sources"), rows),
            group(tr("Fetched lyrics"), vec![
                Row::action("forget-lyrics", tr("Delete fetched lyrics"), tr("Fetch the lyrics again from the current providers"), |e| {
                    let finder = e.finder.clone();
                    work(move || finder.forget_found(), |e, done| {
                        e.toast(if done.is_ok() { tr("Lyrics deleted") } else { tr("Couldn't delete the lyrics") });
                        e.find_lyrics(false);
                    });
                })
                .asks(tr("Your own lyrics, the ones you chose for a song and the offsets are kept.")),
            ]),
        ]);

        let engine = self.access.translator();
        let which = match &engine {
            Translates::Google => 0,
            Translates::DeepLFree => 1,
            Translates::DeepL { .. } => 2,
            Translates::Ai { .. } => 3,
        };
        let languages = LANGUAGES.map(|l| tr(l.1));
        let language = LANGUAGES.iter().position(|l| l.0 == texts.language).unwrap_or(0);
        let mode = match texts.mode {
            Way::Translate => 0,
            Way::Transcribe => 1,
            Way::Romanize => 2,
        };
        let mut provider = vec![Row::pick("engine", tr("Provider"), tr("Choose the service that translates the lyrics"), &[tr("Google Translate"), "DeepL", tr("DeepL with API key"), tr("AI model")], which, |e, i| {
            e.set_translator(|t| t.set_engine(i as i32));
        })];
        let mut prompt = Vec::new();
        if let Translates::Ai { url, prompt: text, .. } = &engine {
            let names: Vec<&str> = SERVICES.iter().map(|s| s.name).collect();
            let at = SERVICES.iter().position(|s| s.url == url).unwrap_or(0);
            provider.push(Row::pick("service", tr("Service"), "", &names, at as i32, |e, i| {
                e.set_translator(|t| {
                    t.set_service(i as i32);
                    t.set_model(SharedString::new());
                    t.set_models(ModelRc::default());
                })
            }));
            prompt.push(Row::field("prompt", tr("System prompt"), tr("Optional. Use {lineCount} to insert the exact number of lines"), text, |e, text| {
                if let Translates::Ai { protocol, url, key, model, .. } = e.access.translator() {
                    e.access.set_translator(Translates::Ai { protocol, url, key, model, prompt: text.into() });
                    e.use_translator();
                }
            }));
        }
        if let Translates::DeepL { formality, .. } = &engine {
            let at = FORMALITIES.iter().position(|f| f.0 == formality).unwrap_or(0);
            provider.push(Row::pick("formality", tr("Formality"), tr("Choose formal or informal language for DeepL translations"), &FORMALITIES.map(|f| tr(f.1)), at as i32, |e, i| {
                if let Translates::DeepL { key, .. } = e.access.translator() {
                    e.access.set_translator(Translates::DeepL { key, formality: FORMALITIES[i.min(2)].0.into() });
                    e.use_translator();
                }
            }));
        }
        if which >= 2 {
            provider.push(Row::widget("w:translator", tr("API key and model"), tr("Connection to the translation service")));
        }
        let ai = page("lyrics-ai", tr("AI lyrics translation"), "lyrics", vec![
            group("Runtime", vec![
                Row::switch("translate", tr("Translate lyrics"), tr("Show the lyrics in your language below the original words"), style.translate, |e, on| {
                    e.choose(|s| s.style.translate = on);
                    e.find_lyrics(false);
                }),
                Row::pick("translate-mode", tr("Mode"), tr("Translate the words or transcribe the pronunciation into the target alphabet"), &[tr("Translate"), tr("Transcribe"), tr("Romanize")], mode, |e, i| {
                    e.texts(|t| t.mode = [Way::Translate, Way::Transcribe, Way::Romanize][i.min(2)])
                })
                .when(which == 3),
                Row::pick("language", tr("Target language"), "", &languages, language as i32, |e, i| e.texts(|t| t.language = LANGUAGES[i.min(LANGUAGES.len() - 1)].0.into())),
            ]),
            group(tr("Provider"), provider),
            group(tr("Prompt"), prompt),
            group(tr("Connection test"), vec![Row::action("translate-test", tr("Connection test"), tr("Translates a test line"), |e| e.test_translator())]),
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
        let roman = page("lyrics-roman", tr("Romanization"), "lyrics", vec![
            group(tr("Display"), vec![
                Row::switch("romanize", tr("Romanization"), tr("Show the pronunciation in Latin letters below the original lines"), texts.romanize, |e, on| e.texts(|t| t.romanize = on)),
                Row::switch("syllables", tr("Romanized syllables below the words"), tr("Show the romanized text below each word in word-by-word lyrics"), style.syllables, |e, on| {
                    e.choose(|s| s.style.syllables = on);
                    e.find_lyrics(false);
                })
                .when(texts.romanize),
                Row::switch("cyrillic", tr("Detect Cyrillic per phrase"), tr("Useful for songs that mix several Cyrillic languages"), texts.cyrillic_by_line, |e, on| e.texts(|t| t.cyrillic_by_line = on)).when(texts.romanize),
            ]),
            noted(tr("Languages"), tr("Phrases with only hanzi characters need AI romanization for accurate pinyin."), scripts.collect()),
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
        self.toast(tr("Trying to translate…"));
        work(
            move || finder.translate(&kalulu_lyrics::parse("[00:01.00]Good morning, how are you?")),
            |e, done| match done {
                Ok(text) => {
                    let line = text.lines.first().and_then(|l| l.translation.clone()).unwrap_or_default();
                    e.toast(&if line.is_empty() { tr("The service answers, but without a translation").into() } else { trf!("It works: “{line}”", line = line) });
                }
                Err(why) => e.toast(&trf!("It doesn't work: {why}", why = why)),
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
    fn numbers_have_fixed_decimals() {
        assert_eq!((comma(1.25, 2), comma(-3.0, 1)), ("1.25".into(), "-3.0".into()));
    }
}
