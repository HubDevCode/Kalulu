//! Contenuti, privacy, spazio, copie e informazioni.

use kalulu_lang::{mark, tr, trf};
use super::*;
use kalulu_home::filter;

/// Lingue e paesi dei contenuti di YouTube Music. Vuoto è quello del sistema.
const LANGUAGES: [(&str, &str); 14] = [
    ("", mark("System default")),
    ("it", mark("Italian")),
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
    ("", mark("System default")),
    ("IT", mark("Italy")),
    ("AR", "Argentina"),
    ("AU", "Australia"),
    ("AT", mark("Austria")),
    ("BE", mark("Belgium")),
    ("BR", mark("Brazil")),
    ("CA", mark("Canada")),
    ("KR", mark("South Korea")),
    ("FR", mark("France")),
    ("DE", mark("Germany")),
    ("JP", mark("Japan")),
    ("IN", "India"),
    ("IE", mark("Ireland")),
    ("MX", mark("Mexico")),
    ("NL", mark("Netherlands")),
    ("PL", mark("Poland")),
    ("PT", mark("Portugal")),
    ("GB", mark("United Kingdom")),
    ("RO", mark("Romania")),
    ("ES", mark("Spain")),
    ("US", mark("United States")),
    ("CH", mark("Switzerland")),
    ("TR", mark("Turkey")),
];
/// Limiti in MB; l'ultimo vuol dire nessun limite.
const LIMITS: [u32; 8] = [0, 256, 512, 1024, 2048, 4096, 8192, u32::MAX];

fn limit_name(mb: u32) -> String {
    match mb {
        0 => tr("Off").into(),
        u32::MAX => tr("Unlimited").into(),
        mb if mb >= 1024 => format!("{} GB", mb / 1024),
        mb => format!("{mb} MB"),
    }
}

pub(in crate::engine) fn weight(bytes: u64) -> String {
    let mb = bytes as f64 / f64::from(1 << 20);
    if mb >= 1024.0 { kalulu_lang::decimal(format!("{:.1} GB", mb / 1024.0)) } else { format!("{mb:.0} MB") }
}

/// Una scelta di spazio. Ridurla sotto a quanto è già occupato cancella: si fa solo dicendolo.
fn limit_row(id: &str, title: &str, now: u32, from: usize, used: u64, set: impl Fn(&Rc<Engine>, u32) + 'static) -> Row {
    let names: Vec<String> = LIMITS[from..].iter().map(|l| limit_name(*l)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let at = LIMITS[from..].iter().position(|l| *l == now).unwrap_or(0) as i32;
    let note = trf!("In use: {}. If you pick less than the space in use, the oldest files are removed", weight(used));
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
        page("content", tr("Content"), "", vec![
            group(tr("Account"), vec![Row::widget("w:accounts", tr("Spotify and YouTube Music accounts"), tr("Sign in, sign out, switch account"))]),
            group(tr("Language and region"), vec![
                Row::pick("app-language", tr("App language"), "", &kalulu_lang::all().map(|l| l.1).collect::<Vec<_>>(), kalulu_lang::all().position(|l| l.0 == kalulu_lang::chosen()).unwrap_or(0) as i32, |e, i| e.change_language(i)),
                Row::pick("content-language", tr("Default content language"), "", &LANGUAGES.map(|l| tr(l.1)), place(&LANGUAGES, &c.language), |e, i| e.relocate(|c| c.language = LANGUAGES[i.min(LANGUAGES.len() - 1)].0.into())),
                Row::pick("content-country", tr("Default country"), "", &COUNTRIES.map(|l| tr(l.1)), place(&COUNTRIES, &c.country), |e, i| e.relocate(|c| c.country = COUNTRIES[i.min(COUNTRIES.len() - 1)].0.into())),
            ]),
            group(tr("Content filters"), vec![
                Row::action("library-hidden", tr("Show what you hid from the library again"), "", |e| e.show_hidden_cells()),
                Row::toggle("hide-explicit", tr("Hide explicit content"), tr("Hide explicit songs from browsing, search and playback"), f.hide_explicit, |s, on| s.choices.filter.hide_explicit = on).when(!f.explicit_only),
                Row::toggle("explicit-only", tr("Explicit songs only"), tr("Hide songs not marked as explicit"), f.explicit_only, |s, on| s.choices.filter.explicit_only = on).when(!f.hide_explicit),
                Row::toggle("hide-ai", tr("Hide AI-generated music"), tr("Uses a public list of known artists"), f.hide_ai_music, |s, on| s.choices.filter.hide_ai_music = on),
                Row::toggle("hide-videos", tr("Hide video songs"), tr("Hide the video version of songs in search and playlists"), f.hide_videos, |s, on| s.choices.filter.hide_videos = on),
                Row::toggle("hide-other", tr("Hide non-music videos"), tr("Keep official music videos and hide other video content, such as vlogs and trailers"), f.hide_other_videos, |s, on| s.choices.filter.hide_other_videos = on),
                Row::toggle("hide-short", tr("Hide short songs"), tr("Hide previews, Shorts audio and other songs shorter than the chosen length"), f.hide_short_songs, |s, on| s.choices.filter.hide_short_songs = on),
                Row::slider("shortest", tr("Minimum song length"), "", f.shortest_song as f32, 30.0, (15.0, 180.0, 5.0), format!("{} s", f.shortest_song), |s, v| s.choices.filter.shortest_song = v as u32).when(f.hide_short_songs),
                Row::toggle("hide-podcasts", tr("Hide podcasts"), tr("Hide podcasts and episodes while browsing, searching and playing"), f.hide_podcasts, |s, on| s.choices.filter.hide_podcasts = on),
            ]),
            group(tr("Share"), vec![Row::choice(
                "song-link",
                tr("Song links"),
                tr("song.link opens a page with the song on other music services. Podcast episodes always use YouTube Music"),
                &["YouTube Music", "song.link"],
                i32::from(c.song_link),
                |s, i| s.choices.song_link = i == 1,
            )]),
            noted(tr("Automatic playlists"), tr("The playlists Kalulu shows in your library by itself."), vec![
                Row::switch("show-liked", tr("Liked songs"), "", c.show_liked, move |e, on| playlists(e, |c, on| c.show_liked = on, on)),
                Row::switch("show-downloaded", tr("Downloaded songs"), "", c.show_downloaded, move |e, on| playlists(e, |c, on| c.show_downloaded = on, on)),
                Row::switch("show-top", tr("My top 100"), "", c.show_top, move |e, on| playlists(e, |c, on| c.show_top = on, on)),
                Row::switch("show-cached", tr("Cache"), tr("Songs you've already heard, ready to play again"), c.show_cached, move |e, on| playlists(e, |c, on| c.show_cached = on, on)),
                Row::switch("show-uploaded", tr("Uploaded"), tr("Songs you uploaded to YouTube Music"), c.show_uploaded, move |e, on| playlists(e, |c, on| c.show_uploaded = on, on)),
            ]),
            noted(tr("Home sections"), tr("Choose which sections show on the home page."), sections.collect::<Vec<_>>()),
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
        let main = page("privacy", tr("Privacy"), "", vec![
            group(tr("Listening history"), vec![
                Row::toggle("pause-history", tr("Pause listening history"), tr("Songs don't go into history and statistics"), c.pause_history, |s, on| s.choices.pause_history = on),
                Row::slider("history-seconds", tr("History threshold"), tr("Minimum playback time before saving to history"), c.history_seconds as f32, 30.0, (5.0, 60.0, 5.0), trf!("{} seconds", c.history_seconds), |s, v| s.choices.history_seconds = v as u32),
                Row::toggle("report", tr("Report plays to YouTube Music"), tr("With your account connected, recommendations follow your taste"), c.report, |s, on| s.choices.report = on),
                Row::action("clear-history", tr("Clear listening history"), "", |e| {
                    let done = log("cronologia", e.data.clear_history()).is_some();
                    e.toast(if done { tr("History cleared") } else { tr("Couldn't clear the history") });
                })
                .asks(tr("This removes all history from this computer and can't be undone.")),
            ]),
            group(tr("Search history"), vec![
                Row::toggle("pause-searches", tr("Pause search history"), "", c.pause_searches, |s, on| s.choices.pause_searches = on),
                Row::toggle("hide-searches", tr("Hide “From recent searches”"), "", c.hide_searches, |s, on| s.choices.hide_searches = on),
                Row::action("clear-searches", tr("Clear search history"), tr("Remove saved searches from this device"), |e| {
                    let done = log("ricerche", e.data.forget_search(None)).is_some();
                    e.ui(|app| app.global::<Catalog>().set_suggestions(ModelRc::default()));
                    e.toast(if done { tr("Searches cleared") } else { tr("Couldn't clear the searches") });
                })
                .asks(tr("This removes all saved searches and can't be undone.")),
            ]),
            group(tr("Blocklists"), vec![
                Row::link("blocked-songs", tr("Blocked songs"), tr("Restore songs marked “Don't like” or blocked")).shows(count(songs.len())),
                Row::link("blocked-artists", tr("Blocked artists"), tr("Artists left out of queues, recommendations and statistics")).shows(count(artists.len())),
                Row::link("hidden-home", tr("Hidden from Home"), tr("Show artists and podcasts hidden from Home again")).shows(count(hidden.len())),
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
            vec![group("", if empty { vec![Row::info(tr("There's nothing here"), "")] } else { rows })]
        };
        let songs = songs.into_iter().map(|s| back(s.id.clone(), &s.title, &trf!("{} · tap to unblock", s.artist_names()), filter::unblock_song, tr("Song unblocked")));
        let artists = artists.into_iter().map(|a| back(a.id, &a.name, tr("Tap to unblock"), filter::unblock_artist, tr("Artist unblocked")));
        let hidden = hidden.into_iter().map(|h| back(h.id, &h.name, tr("Show on Home"), filter::show_in_home, tr("Back on Home")));
        vec![
            main,
            page("blocked-songs", tr("Blocked songs"), "privacy", list(songs.collect())),
            page("blocked-artists", tr("Blocked artists"), "privacy", list(artists.collect())),
            page("hidden-home", tr("Hidden from Home"), "privacy", list(hidden.collect())),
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
        let storage = page("storage", tr("Storage"), "", vec![
            group("", vec![Row::info(tr("Space used by Kalulu"), tr("Downloads, song cache, images and videos")).shows(weight(total))]),
            group(tr("Downloads"), vec![
                Row::info(tr("Downloaded songs"), tr("Managed from the Downloaded page")).shows(weight(space.downloads)),
                // Sul telefono la cartella è quella che Android dà a Kalulu.
                #[cfg(not(target_os = "android"))]
                Row::action("folder", tr("Download location"), &folder.to_string_lossy(), |e| {
                    let now = e.download_folder();
                    work(
                        move || crate::FileDialog::new().set_title(tr("Download location")).set_directory(now).pick_folder(),
                        |e, folder| {
                            if let Some(folder) = folder {
                                e.move_downloads(folder.to_string_lossy().into());
                            }
                        },
                    );
                }),
                #[cfg(not(target_os = "android"))]
                Row::action("folder-reset", tr("Reset location"), tr("Songs already downloaded stay where they are"), |e| e.move_downloads(String::new())).when(!c.folder.is_empty()),
            ]),
            group(tr("Song cache"), vec![
                limit_row("audio-cache", tr("Maximum size"), c.audio_cache, 0, space.songs, |e, mb| {
                    e.choose(|s| s.choices.audio_cache = mb);
                    let online = e.online.clone();
                    work(move || online.cache.trim(Some(u64::from(mb) << 20)), |e, ()| e.show_cache());
                }),
                Row::action("clear-audio", tr("Clear song cache"), "", |e| {
                    let online = e.online.clone();
                    work(move || online.cache.clear(), |e, ()| e.freed());
                })
                .shows(weight(space.songs))
                .asks(tr("Songs you played recently will have to be downloaded again. Your downloads stay.")),
            ]),
            group(tr("Image cache"), vec![
                limit_row("image-cache", tr("Maximum size"), c.image_cache, 1, space.images, |e, mb| {
                    e.choose(|s| s.choices.image_cache = mb);
                    e.show_cache();
                }),
                Row::action("clear-images", tr("Clear image cache"), "", |e| {
                    let folder = e.covers.borrow().folder();
                    work(move || crate::covers::clear(&folder), |e, ()| e.freed());
                })
                .shows(weight(space.images))
                .asks(tr("Covers will be downloaded again when needed.")),
            ]),
            group(tr("Animated covers and videos"), vec![
                limit_row("film-cache", tr("Maximum size"), films, 1, space.films, |e, mb| {
                    e.saved.borrow_mut().motion.disk_bytes = u64::from(mb) << 20;
                    e.visuals.set_settings(e.used().motion);
                    e.save_settings();
                    e.show_cache();
                }),
                Row::action("clear-films", tr("Clear animated covers and videos"), "", |e| {
                    let visuals = e.visuals.clone();
                    work(move || visuals.clear(), |e, ()| e.freed());
                })
                .shows(weight(space.films))
                .asks(tr("Clips will be downloaded again when needed.")),
            ]),
        ]);
        let backup = page("backup", tr("Backup and restore"), "", vec![
            group(tr("Automatic backup"), vec![
                Row::choice("auto-backup", tr("Frequency"), tr("A copy in Kalulu's data folder, without account sign-ins"), &[tr("Never"), tr("Daily"), tr("Weekly"), tr("Monthly")], c.auto_backup, |s, i| s.choices.auto_backup = i),
                Row::action("backup-folder", tr("Also save to a folder"), &match c.backup_folder_name.as_str() {
                    "" => tr("The backups stay there even if you uninstall Kalulu").to_owned(),
                    name if self.outside_trouble.get() => trf!("I couldn't write to {folder}: choose it again", folder = name),
                    name => name.to_owned(),
                }, |e| e.choose_backup_folder()),
                Row::action("backup-folder-off", tr("Stop saving to the folder"), tr("The backups already there stay"), |e| e.use_backup_folder(String::new(), String::new())).when(!c.backup_folder.is_empty()),
            ]),
            group(tr("Manual backup"), vec![
                Row::action("backup-make", tr("Create backup"), tr("Library, playlists, history and settings in a single file"), |e| e.backup()),
                Row::action("backup-restore", tr("Restore backup"), tr("From an automatic backup or a file. Meld's work too"), |e| e.restore()),
            ]),
            group(tr("Import"), vec![Row::action("import", tr("Import playlists"), tr("From Spotify, YouTube and other services, or from a file"), |e| {
                e.ui(|app| app.global::<crate::Prefs>().set_open(false));
                e.open_import();
            })]),
        ]);
        vec![storage, backup]
    }

    fn freed(self: &Rc<Self>) {
        self.show_cache();
        self.toast(tr("Space freed"));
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
        page("about", tr("About"), "", vec![
            group("", vec![Row::widget("w:brand", "Kalulu", &trf!("Version {} · free and open source\nRust rewrite of Meld", env!("CARGO_PKG_VERSION")))]),
            group(tr("Support Kalulu"), vec![Row::action("donate", tr("Donate"), tr("Kalulu is free: if you like it, you can support it with GitHub Sponsors"), |e| e.open_page(updating::SPONSORS)).icon(27)]),
            group(tr("Help"), vec![
                Row::action("shortcuts", tr("Keyboard shortcuts"), "", |e| e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Help))),
                Row::action("setup", tr("Run the first setup again"), tr("Language, colors, player, Canvas, visualizer, lyrics, transitions and accounts"), |e| {
                    e.close_prefs();
                    e.begin_setup();
                }),
                Row::action("tour", tr("Watch the tour again"), tr("Five short clips: accounts, importing, search, covers and Canvas"), |e| {
                    e.close_prefs();
                    e.begin_tour();
                }),
            ]),
            group(tr("Diagnostics"), vec![Row::action("report-errors", tr("Error reports"), tr("It stays on this computer: you decide whether to send it to anyone"), |e| {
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
        assert_eq!([0, 512, 2048, u32::MAX].map(limit_name), ["Off", "512 MB", "2 GB", "Unlimited"]);
        assert_eq!([5 << 20, 3 << 29].map(weight), ["5 MB", "1.5 GB"]);
    }
}
