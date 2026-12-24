//! Contenuti, privacy, spazio, copie e informazioni.

use super::*;
use kalulu_home::filter;

/// Lingue e paesi dei contenuti di YouTube Music. Vuoto è quello del sistema.
const LANGUAGES: [(&str, &str); 14] = [
    ("", "Predefinita del sistema"),
    ("it", "Italiano"),
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("ro", "Română"),
    ("tr", "Türkçe"),
    ("ru", "Русский"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];
const COUNTRIES: [(&str, &str); 24] = [
    ("", "Predefinito del sistema"),
    ("IT", "Italia"),
    ("AR", "Argentina"),
    ("AU", "Australia"),
    ("AT", "Austria"),
    ("BE", "Belgio"),
    ("BR", "Brasile"),
    ("CA", "Canada"),
    ("KR", "Corea del Sud"),
    ("FR", "Francia"),
    ("DE", "Germania"),
    ("JP", "Giappone"),
    ("IN", "India"),
    ("IE", "Irlanda"),
    ("MX", "Messico"),
    ("NL", "Paesi Bassi"),
    ("PL", "Polonia"),
    ("PT", "Portogallo"),
    ("GB", "Regno Unito"),
    ("RO", "Romania"),
    ("ES", "Spagna"),
    ("US", "Stati Uniti"),
    ("CH", "Svizzera"),
    ("TR", "Turchia"),
];
/// Limiti in MB; l'ultimo vuol dire nessun limite.
const LIMITS: [u32; 8] = [0, 256, 512, 1024, 2048, 4096, 8192, u32::MAX];

fn limit_name(mb: u32) -> String {
    match mb {
        0 => "Disattivata".into(),
        u32::MAX => "Illimitata".into(),
        mb if mb >= 1024 => format!("{} GB", mb / 1024),
        mb => format!("{mb} MB"),
    }
}

fn weight(bytes: u64) -> String {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0).replace('.', ",") } else { format!("{mb:.0} MB") }
}

/// Una scelta di spazio. Ridurla sotto a quanto è già occupato cancella: si fa solo dicendolo.
fn limit_row(id: &str, title: &str, now: u32, from: usize, used: u64, set: impl Fn(&Rc<Engine>, u32) + 'static) -> Row {
    let names: Vec<String> = LIMITS[from..].iter().map(|l| limit_name(*l)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = LIMITS[from..].iter().position(|l| *l == now).unwrap_or(0) as i32;
    let note = format!("In uso: {}. Se scegli meno dello spazio in uso si tolgono i file più vecchi", weight(used));
    Row::pick(id, title, &note, &names, at, move |e, i| set(e, LIMITS[(from + i).min(LIMITS.len() - 1)]))
}

impl Engine {
    pub(super) fn rest_pages(&self) -> Vec<Page> {
        let mut pages = vec![self.content_page()];
        pages.extend(self.privacy_pages());
        pages.extend(self.storage_pages());
        pages.push(self.about_page());
        pages
    }

    fn content_page(&self) -> Page {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let f = &c.filter;
        let place = |all: &[(&str, &str)], now: &str| all.iter().position(|l| l.0 == now).unwrap_or(0) as i32;
        // Due sezioni con lo stesso codice si accendono insieme.
        let mut seen = HashSet::new();
        let sections = self.home.rows().into_iter().filter(|r| seen.insert(r.key.clone())).map(|row| {
            let key = row.key.clone();
            Row::switch(&format!("home:{}", row.key), &row.title, "", row.shown, move |e, on| {
                e.choose(|s| {
                    s.choices.shown.0.insert(key.clone(), on);
                });
            })
        });
        let playlists = |e: &Rc<Engine>, change: fn(&mut Choices, bool), on: bool| {
            e.choose(|s| change(&mut s.choices, on));
            e.load_library();
        };
        page("content", "Contenuti", "", vec![
            group("Account", vec![Row::widget("w:accounts", "Account Spotify e YouTube Music", "Accedi, esci, cambia account")]),
            group("Lingua e area geografica", vec![
                Row::pick("content-language", "Lingua dei contenuti predefinita", "", &LANGUAGES.map(|l| l.1), place(&LANGUAGES, &c.language), |e, i| e.relocate(|c| c.language = LANGUAGES[i.min(LANGUAGES.len() - 1)].0.into())),
                Row::pick("content-country", "Paese predefinito", "", &COUNTRIES.map(|l| l.1), place(&COUNTRIES, &c.country), |e, i| e.relocate(|c| c.country = COUNTRIES[i.min(COUNTRIES.len() - 1)].0.into())),
            ]),
            group("Filtri dei contenuti", vec![
                Row::action("library-hidden", "Mostra di nuovo ciò che hai nascosto dalla libreria", "", |e| e.show_hidden_cells()),
                Row::toggle("hide-explicit", "Nascondi contenuti espliciti", "Nascondi i brani espliciti da navigazione, ricerca e riproduzione", f.hide_explicit, |s, on| s.choices.filter.hide_explicit = on).when(!f.explicit_only),
                Row::toggle("explicit-only", "Solo brani espliciti", "Nascondi i brani non contrassegnati come espliciti", f.explicit_only, |s, on| s.choices.filter.explicit_only = on).when(!f.hide_explicit),
                Row::toggle("hide-ai", "Nascondi la musica generata dall'IA", "Usa un elenco pubblico di artisti riconosciuti", f.hide_ai_music, |s, on| s.choices.filter.hide_ai_music = on),
                Row::toggle("hide-videos", "Nascondi brani video", "Nascondi la versione video dei brani nella ricerca e nelle playlist", f.hide_videos, |s, on| s.choices.filter.hide_videos = on),
                Row::toggle("hide-other", "Nascondi video non musicali", "Mantieni i video musicali ufficiali e nascondi gli altri contenuti video, come vlog e trailer", f.hide_other_videos, |s, on| s.choices.filter.hide_other_videos = on),
                Row::toggle("hide-short", "Nascondi i brani brevi", "Nascondi anteprime, audio degli Shorts e altri brani più brevi della durata impostata", f.hide_short_songs, |s, on| s.choices.filter.hide_short_songs = on),
                Row::slider("shortest", "Durata minima dei brani", "", f.shortest_song as f32, 30.0, (15.0, 180.0, 5.0), format!("{} s", f.shortest_song), |s, v| s.choices.filter.shortest_song = v as u32).when(f.hide_short_songs),
                Row::toggle("hide-podcasts", "Nascondi podcast", "Nascondi podcast ed episodi durante l'esplorazione, la ricerca e la riproduzione", f.hide_podcasts, |s, on| s.choices.filter.hide_podcasts = on),
            ]),
            group("Condividi", vec![Row::choice(
                "song-link",
                "Link brano",
                "song.link apre una pagina con il brano su altri servizi musicali. Gli episodi podcast usano sempre YouTube Music",
                &["YouTube Music", "song.link"],
                i32::from(c.song_link),
                |s, i| s.choices.song_link = i == 1,
            )]),
            noted("Playlist automatiche", "Le playlist che Kalulu mostra da solo nella libreria.", vec![
                Row::switch("show-liked", "Brani che ti piacciono", "", c.show_liked, move |e, on| playlists(e, |c, on| c.show_liked = on, on)),
                Row::switch("show-downloaded", "Brani scaricati", "", c.show_downloaded, move |e, on| playlists(e, |c, on| c.show_downloaded = on, on)),
                Row::switch("show-top", "La mia top 100", "", c.show_top, move |e, on| playlists(e, |c, on| c.show_top = on, on)),
                Row::switch("show-cached", "Cache", "I brani già sentiti, pronti da riascoltare", c.show_cached, move |e, on| playlists(e, |c, on| c.show_cached = on, on)),
                Row::switch("show-uploaded", "Caricati", "I brani che hai caricato su YouTube Music", c.show_uploaded, move |e, on| playlists(e, |c, on| c.show_uploaded = on, on)),
            ]),
            noted("Sezioni Home", "Scegli quali sezioni far apparire nella pagina iniziale.", sections.collect::<Vec<_>>()),
        ])
    }

    /// Cambia lingua o paese e ricarica ciò che ne dipende.
    fn relocate(self: &Rc<Self>, change: impl FnOnce(&mut Choices)) {
        self.choose(|s| change(&mut s.choices));
        self.forget_podcasts();
        self.load_home(true);
    }

    fn privacy_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let songs = filter::blocked_songs(&self.data).unwrap_or_default();
        let artists = filter::blocked_artists(&self.data).unwrap_or_default();
        let hidden = filter::hidden_items(&self.data).unwrap_or_default();
        let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        let main = page("privacy", "Privacy", "", vec![
            group("Cronologia di ascolto", vec![
                Row::toggle("pause-history", "Sospendi la cronologia di ascolto", "I brani non finiscono in cronologia e statistiche", c.pause_history, |s, on| s.choices.pause_history = on),
                Row::slider("history-seconds", "Durata cronologia", "Tempo di riproduzione minimo prima di salvare nella cronologia", c.history_seconds as f32, 30.0, (5.0, 60.0, 5.0), format!("{} secondi", c.history_seconds), |s, v| s.choices.history_seconds = v as u32),
                Row::toggle("report", "Racconta gli ascolti a YouTube Music", "Con l'account collegato i consigli seguono i tuoi gusti", c.report, |s, on| s.choices.report = on),
                Row::action("clear-history", "Cancella cronologia di ascolto", "", |e| {
                    let done = log("cronologia", e.data.clear_history()).is_some();
                    e.toast(if done { "Cronologia cancellata" } else { "Non riesco a cancellare la cronologia" });
                })
                .asks("Questa azione rimuove tutta la cronologia da questo computer e non può essere annullata."),
            ]),
            group("Cronologia ricerche", vec![
                Row::toggle("pause-searches", "Sospendi cronologia ricerche", "", c.pause_searches, |s, on| s.choices.pause_searches = on),
                Row::toggle("hide-searches", "Nascondi «Dalle ricerche recenti»", "", c.hide_searches, |s, on| s.choices.hide_searches = on),
                Row::action("clear-searches", "Cancella cronologia ricerche", "Rimuovi le ricerche salvate da questo dispositivo", |e| {
                    let done = log("ricerche", e.data.forget_search(None)).is_some();
                    e.ui(|app| app.global::<Catalog>().set_suggestions(ModelRc::default()));
                    e.toast(if done { "Ricerche cancellate" } else { "Non riesco a cancellare le ricerche" });
                })
                .asks("Questa azione rimuove tutte le ricerche salvate e non può essere annullata."),
            ]),
            group("Elenchi bloccati", vec![
                Row::link("blocked-songs", "Brani bloccati", "Ripristina i brani contrassegnati con «Non mi piace» o bloccati").shows(count(songs.len())),
                Row::link("blocked-artists", "Artisti bloccati", "Artisti esclusi da code, consigli e statistiche").shows(count(artists.len())),
                Row::link("hidden-home", "Nascosto dalla Home", "Mostra nuovamente artisti e podcast nascosti dalla Home").shows(count(hidden.len())),
            ]),
        ]);
        let back = |id: String, name: &str, note: &str, free: fn(&Data, &str) -> kalulu_data::Result<()>, done: &'static str| {
            Row::action(&format!("free:{id}"), name, note, move |e| {
                log("elenchi", free(&e.data, &id));
                e.blocks_changed();
                e.toast(done);
            })
        };
        let list = |rows: Vec<Row>| {
            let empty = rows.is_empty();
            vec![group("", if empty { vec![Row::info("Non c'è niente", "")] } else { rows })]
        };
        let songs = songs.into_iter().map(|s| back(s.id.clone(), &s.title, &format!("{} · tocca per sbloccare", s.artist_names()), filter::unblock_song, "Brano sbloccato"));
        let artists = artists.into_iter().map(|a| back(a.id, &a.name, "Tocca per sbloccare", filter::unblock_artist, "Artista sbloccato"));
        let hidden = hidden.into_iter().map(|h| back(h.id, &h.name, "Mostra nella Home", filter::show_in_home, "Torna nella Home"));
        vec![
            main,
            page("blocked-songs", "Brani bloccati", "privacy", list(songs.collect())),
            page("blocked-artists", "Artisti bloccati", "privacy", list(artists.collect())),
            page("hidden-home", "Nascosto dalla Home", "privacy", list(hidden.collect())),
        ]
    }

    fn storage_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let space = self.space.get();
        let total = space.downloads + space.songs + space.images + space.films;
        #[cfg(not(target_os = "android"))]
        let folder = self.download_folder();
        let films = u32::try_from(saved.motion.disk_bytes >> 20).unwrap_or(u32::MAX);
        let storage = page("storage", "Archiviazione", "", vec![
            group("", vec![Row::info("Spazio usato da Kalulu", "Download, cache dei brani, immagini e video").shows(weight(total))]),
            group("Download", vec![
                Row::info("Brani scaricati", "Si gestiscono dalla pagina Scaricati").shows(weight(space.downloads)),
                // Sul telefono la cartella è quella che Android dà a Kalulu.
                #[cfg(not(target_os = "android"))]
                Row::action("folder", "Posizione download", &folder.to_string_lossy(), |e| {
                    let now = e.download_folder();
                    work(
                        move || crate::FileDialog::new().set_title("Posizione download").set_directory(now).pick_folder(),
                        |e, folder| {
                            if let Some(folder) = folder {
                                e.move_downloads(folder.to_string_lossy().into());
                            }
                        },
                    );
                }),
                #[cfg(not(target_os = "android"))]
                Row::action("folder-reset", "Reimposta posizione", "I brani già scaricati restano dove sono", |e| e.move_downloads(String::new())).when(!c.folder.is_empty()),
            ]),
            group("Cache dei brani", vec![
                limit_row("audio-cache", "Dimensione massima", c.audio_cache, 0, space.songs, |e, mb| {
                    e.choose(|s| s.choices.audio_cache = mb);
                    let online = e.online.clone();
                    work(move || online.cache.trim(Some(u64::from(mb) << 20)), |e, ()| e.show_cache());
                }),
                Row::action("clear-audio", "Svuota cache dei brani", "", |e| {
                    let online = e.online.clone();
                    work(move || online.cache.clear(), |e, ()| e.freed());
                })
                .shows(weight(space.songs))
                .asks("I brani ascoltati di recente andranno scaricati di nuovo dalla rete. I download restano."),
            ]),
            group("Cache delle immagini", vec![
                limit_row("image-cache", "Dimensione massima", c.image_cache, 1, space.images, |e, mb| {
                    e.choose(|s| s.choices.image_cache = mb);
                    e.show_cache();
                }),
                Row::action("clear-images", "Svuota cache delle immagini", "", |e| {
                    let folder = e.covers.borrow().folder();
                    work(move || crate::covers::clear(&folder), |e, ()| e.freed());
                })
                .shows(weight(space.images))
                .asks("Le copertine si scaricheranno di nuovo quando servono."),
            ]),
            group("Copertine animate e video", vec![
                limit_row("film-cache", "Dimensione massima", films, 1, space.films, |e, mb| {
                    e.saved.borrow_mut().motion.disk_bytes = u64::from(mb) << 20;
                    e.visuals.set_settings(e.saved.borrow().motion.clone());
                    e.save_settings();
                    e.show_cache();
                }),
                Row::action("clear-films", "Svuota copertine animate e video", "", |e| {
                    let visuals = e.visuals.clone();
                    work(move || visuals.clear(), |e, ()| e.freed());
                })
                .shows(weight(space.films))
                .asks("I filmati si scaricheranno di nuovo quando servono."),
            ]),
        ]);
        let backup = page("backup", "Backup e ripristino", "", vec![
            group("Backup automatico", vec![Row::choice("auto-backup", "Frequenza", "Una copia nella cartella dei dati di Kalulu, senza gli accessi agli account", &["Mai", "Giornaliero", "Settimanale", "Mensile"], c.auto_backup, |s, i| s.choices.auto_backup = i)]),
            group("Backup manuale", vec![
                Row::action("backup-make", "Crea backup", "Libreria, playlist, cronologia e impostazioni in un solo file", |e| e.backup()),
                Row::action("backup-restore", "Ripristina backup", "Anche quelli fatti con Meld", |e| e.restore()).asks("La libreria e le impostazioni di adesso verranno sostituite con quelle della copia."),
            ]),
            group("Importa", vec![Row::action("import", "Importa playlist", "Da Spotify, YouTube e altri servizi, o da un file", |e| e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Import)))]),
        ]);
        vec![storage, backup]
    }

    fn freed(self: &Rc<Self>) {
        self.show_cache();
        self.toast("Spazio liberato");
    }

    #[cfg(not(target_os = "android"))]
    pub(in crate::engine) fn download_folder(&self) -> PathBuf {
        let own = &self.saved.borrow().choices.folder;
        if own.is_empty() { default_downloads() } else { PathBuf::from(own) }
    }

    #[cfg(not(target_os = "android"))]
    fn move_downloads(self: &Rc<Self>, folder: String) {
        self.choose(|s| s.choices.folder = folder);
        self.downloads.set_folder(self.download_folder());
        self.refresh_prefs();
    }

    fn about_page(&self) -> Page {
        page("about", "Informazioni", "", vec![
            group("", vec![Row::widget("w:brand", "Kalulu", &format!("Versione {} · gratis e open source\nRiscrittura in Rust di Meld", env!("CARGO_PKG_VERSION")))]),
            group("Aiuto", vec![
                Row::action("shortcuts", "Scorciatoie da tastiera", "", |e| e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Help))),
                Row::action("setup", "Rifai la configurazione iniziale", "Lingua, colori, lettore, Canvas, visualizer, testi, passaggi e account", |e| {
                    e.close_prefs();
                    e.begin_setup();
                }),
            ]),
            group("Diagnostica", vec![Row::action("report-errors", "Resoconto degli errori", "Resta su questo computer: decidi tu se mandarlo a qualcuno", |e| {
                e.show_report();
                e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Report));
            })]),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_in_words() {
        assert_eq!([0, 512, 2048, u32::MAX].map(limit_name), ["Disattivata", "512 MB", "2 GB", "Illimitata"]);
        assert_eq!([5 << 20, 3 << 29].map(weight), ["5 MB", "1,5 GB"]);
    }
}
