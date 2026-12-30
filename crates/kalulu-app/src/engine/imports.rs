//! La pagina che porta qui la musica degli altri servizi: link, elenchi, file, altre app e la libreria di
//! Spotify. E le playlist che vanno in un file.

use kalulu_lang::{tr, trf};
use super::*;
use crate::{ImportRow, ImportStep};
use kalulu_import::{Destination, Doubt, Error as Refused, Format, Job, Progress, Provider, Report, Source, Step, Track, provider_of};
use kalulu_spotify::Source as Shelf;

/// Quante righe del resoconto si vedono insieme: sistemate quelle, arrivano le altre.
const SEEN: usize = 60;

/// Che cosa c'è sulla pagina dell'importazione.
#[derive(Default)]
pub(super) struct Desk {
    /// Playlist, album e "mi piace" di Spotify.
    cards: [Vec<Card>; 3],
    /// Ciò che è arrivato da link o da un file, e se è un album.
    sources: Vec<(Source, bool)>,
    linked: bool,
    picked: HashSet<String>,
    /// Chi è arrivato tardi non scrive più sulla pagina.
    turn: u64,
    doubtful: Vec<(usize, Track)>,
    missing: Vec<(usize, Track)>,
    choosing: Option<(usize, Track)>,
    candidates: Vec<yt::Song>,
}

pub(super) fn connect(app: &App) {
    let imports = app.global::<Imports>();
    imports.on_open(|| with(|e| e.open_import()));
    imports.on_back(|| {
        with(|e| {
            if !e.import_back() {
                e.ui(|app| app.global::<Nav>().invoke_back());
            }
        })
    });
    imports.on_spotify(|| with(|e| e.list_spotify()));
    imports.on_show_tab(|i| {
        with(|e| {
            e.ui(|app| app.global::<Imports>().set_tab(i));
            e.show_picks();
        })
    });
    imports.on_toggle(|i| with(|e| e.toggle_import(i as usize)));
    imports.on_toggle_all(|| with(|e| e.toggle_imports()));
    imports.on_read(|text| with(|e| e.read_links(text.to_string())));
    imports.on_open_file(|| {
        with(|e| {
            let importer = e.importer.clone();
            e.read_import(move || {
                let dialog = crate::FileDialog::new().set_title(tr("Open a playlist"));
                let dialog = dialog.add_filter(tr("Playlist"), &["csv", "tsv", "m3u", "m3u8", "json", "txt"]);
                let path = dialog.add_filter(tr("All files"), &["*"]).pick_file()?;
                Some(vec![importer.read_file(&path).map(|s| (s, false))])
            });
        })
    });
    imports.on_open_app(|| with(|e| e.import_app()));
    imports.on_start(|| with(|e| e.start_import()));
    imports.on_cancel(|| {
        with(|e| {
            e.importer.cancel();
            e.ui(|app| app.global::<Imports>().set_stopping(true));
        })
    });
    imports.on_review(|| with(|e| e.show_outcome()));
    imports.on_finish(|| {
        with(|e| {
            e.ui(|app| {
                let nav = app.global::<Nav>();
                nav.invoke_go(Page::Library);
                nav.invoke_visited();
            })
        })
    });
    imports.on_check(|i| {
        with(|e| {
            let one = e.desk.borrow().doubtful.get(i as usize).cloned();
            e.choose_for(one);
        })
    });
    imports.on_find(|i| {
        with(|e| {
            let one = e.desk.borrow().missing.get(i as usize).cloned();
            e.choose_for(one);
        })
    });
    imports.on_look(|words| {
        with(|e| {
            let (importer, words) = (e.importer.clone(), words.trim().to_owned());
            if !words.is_empty() {
                e.weigh(move || importer.search(&words));
            }
        })
    });
    imports.on_choose(|i| with(|e| e.chose_import(i as usize)));
}

/// Ogni riga è un link a una playlist? Se no è un elenco di brani.
fn links(text: &str) -> Option<Vec<String>> {
    let lines: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(Into::into).collect();
    let playlist = |line: &String| provider_of(line).is_some_and(|p| p != Provider::YouTube || line.contains("list="));
    let one = lines.len() == 1 && provider_of(&lines[0]).is_some();
    (one || !lines.is_empty() && lines.iter().all(playlist)).then_some(lines)
}

/// Il link di un album: qui resta un album. Quelli di YouTube sono già playlist.
pub(super) fn is_album(link: &str) -> bool {
    provider_of(link).is_some_and(|p| p != Provider::YouTube) && (link.contains("/album") || link.starts_with("spotify:album:"))
}

/// Con le colonne già scelte e almeno un brano.
pub(super) fn tidy(mut source: Source) -> Result<Source, Refused> {
    if let Some(csv) = source.csv.take() {
        source.tracks = csv.tracks(&csv.guess(), &|_| None)?;
    }
    if source.title.trim().is_empty() {
        source.title = tr("Imported playlist").into();
    }
    if source.tracks.is_empty() { Err(Refused::NothingRecognized) } else { Ok(source) }
}

/// Una lista di Spotify riletta da capo, con i brani di questo computer in fondo.
fn read_shelf(library: &kalulu_spotify::Library, shelf: &Shelf) -> Result<Source, Refused> {
    use kalulu_spotify::model::Error;
    let wrong = |e: Error| match e {
        Error::NotLoggedIn => Refused::SignedOut,
        e => Refused::Save(e.to_string()),
    };
    let open = library.open(shelf);
    if open.tracks.state().complete {
        open.tracks.refresh(true).map_err(wrong)?;
    }
    let (tracks, own) = library.content(shelf).map_err(wrong)?;
    let names = |artists: &[kalulu_spotify::model::Artist]| artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ");
    let there = tracks.into_iter().map(|t| Track {
        title: t.name,
        artist: names(&t.artists),
        album: t.album.map(|a| a.name).unwrap_or_default(),
        duration: Some((t.duration_ms / 1000) as u32).filter(|d| *d > 0),
        ..Default::default()
    });
    let here = own.into_iter().map(|s| Track { title: s.title.clone(), artist: s.artist_names(), video_id: Some(s.id), ..Default::default() });
    let info = open.info().unwrap_or_default();
    Ok(Source {
        title: info.title,
        tracks: there.chain(here).collect(),
        cover: info.image,
        provider: Some(Provider::Spotify),
        origin: Some(format!("spotify:{shelf}")),
        ..Default::default()
    })
}

fn doubt_note(doubt: Doubt) -> &'static str {
    match doubt {
        Doubt::Version => tr("Maybe it's another version"),
        Doubt::Live => tr("Maybe it's a live version"),
    }
}

impl Engine {
    pub(super) fn open_import(&self) {
        let running = self.importer.status().is_some_and(|s| s.is_running());
        self.ui(|app| {
            let (imports, nav) = (app.global::<Imports>(), app.global::<Nav>());
            imports.set_error(SharedString::new());
            imports.set_step(if running { ImportStep::Run } else { ImportStep::From });
            nav.set_dialog(Dialog::None);
            nav.invoke_go(Page::Imports);
            nav.invoke_visited();
        });
        if running { self.show_running() } else { self.show_last() }
    }

    /// Indietro dentro alla pagina. Falso se si deve uscire.
    pub(super) fn import_back(&self) -> bool {
        let Some(app) = self.app.upgrade() else { return false };
        let imports = app.global::<Imports>();
        if !matches!(imports.get_step(), ImportStep::Link | ImportStep::Pick) {
            return false;
        }
        self.desk.borrow_mut().turn += 1;
        imports.set_busy(false);
        imports.set_error(SharedString::new());
        imports.set_step(ImportStep::From);
        true
    }

    /// Il resoconto dell'ultima volta si può riaprire.
    fn show_last(&self) {
        let reports = self.importer.reports();
        let left: usize = reports.iter().map(|r| r.missing.len() + r.doubtful.len()).sum();
        let title = match reports.as_slice() {
            [] => String::new(),
            [one] => one.title.clone(),
            [one, rest @ ..] => trf!("{} and {n} more", one.title, n = rest.len()),
        };
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_last(title.into());
            imports.set_last_note(if left == 0 { tr("All good").into() } else { trf!("To check: {n}", n = left).into() });
        });
    }

    fn reading(&self, busy: bool) {
        self.ui(|app| app.global::<Imports>().set_busy(busy));
    }

    fn import_problem(&self, why: &str) {
        self.ui(|app| app.global::<Imports>().set_error(why.into()));
    }

    fn import_turn(&self) -> u64 {
        let mut desk = self.desk.borrow_mut();
        desk.turn += 1;
        desk.turn
    }

    // Che cosa importare

    fn list_spotify(&self) {
        let turn = self.import_turn();
        {
            let mut desk = self.desk.borrow_mut();
            desk.linked = false;
            desk.cards = Default::default();
            desk.picked.clear();
        }
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_error(SharedString::new());
            imports.set_busy(true);
            imports.set_tab(0);
            imports.set_into_likes(false);
            imports.set_step(ImportStep::Pick);
        });
        self.show_picks();
        // Le tre liste arrivano ognuna per conto suo.
        for tab in 0..3 {
            let library = self.reader.library.clone();
            let read = move || -> Result<Vec<Card>, kalulu_spotify::model::Error> {
                Ok(match tab {
                    0 => library.all_playlists(None)?.iter().map(Card::from).collect(),
                    1 => library.albums().load_all()?.iter().map(Card::from).collect(),
                    _ => {
                        let liked = library.open(&Shelf::Liked);
                        if liked.tracks.state().items.is_empty() {
                            liked.tracks.load_more()?;
                        }
                        let state = liked.tracks.state();
                        let count = state.total.unwrap_or(state.items.len() as u32);
                        let card = Card { kind: CardKind::Liked, name: tr("Liked songs").into(), count: Some(count), ..Default::default() };
                        if count == 0 { Vec::new() } else { vec![card] }
                    }
                })
            };
            work(read, move |e, found| {
                if e.desk.borrow().turn != turn {
                    return;
                }
                match found {
                    Ok(cards) => e.desk.borrow_mut().cards[tab] = cards,
                    Err(why) => e.import_problem(&capital(&why.to_string())),
                }
                if tab == 0 {
                    e.reading(false);
                }
                e.show_picks();
            });
        }
    }

    fn read_links(&self, text: String) {
        let importer = self.importer.clone();
        self.read_import(move || {
            let read = |input: &str| importer.read(input, "IT", &mut |_, _| true);
            Some(match links(&text) {
                Some(all) => all.iter().map(|link| read(link).map(|s| (s, is_album(link)))).collect(),
                None => vec![read(&text).map(|s| (s, false))],
            })
        });
    }

    /// Legge le fonti in un altro thread; `None` se chi ascolta ci ha ripensato.
    fn read_import(&self, read: impl FnOnce() -> Option<Vec<Result<(Source, bool), Refused>>> + Send + 'static) {
        let turn = self.import_turn();
        self.reading(true);
        self.import_problem("");
        let read = move || Some(read()?.into_iter().map(|one| one.and_then(|(s, album)| Ok((tidy(s)?, album)))).collect::<Vec<_>>());
        work(read, move |e, found| {
            if e.desk.borrow().turn != turn {
                return;
            }
            e.reading(false);
            let Some(found) = found else { return };
            let (good, bad): (Vec<_>, Vec<_>) = found.into_iter().partition(Result::is_ok);
            let sources: Vec<(Source, bool)> = good.into_iter().flatten().collect();
            if let Some(why) = bad.iter().find_map(|r| r.as_ref().err()) {
                let why = capital(&why.to_string());
                e.import_problem(&if sources.is_empty() { why } else { trf!("Links not read: {n}. {why}", n = bad.len(), why = why) });
            }
            if sources.is_empty() {
                return;
            }
            let name = sources[0].0.title.clone();
            {
                let mut desk = e.desk.borrow_mut();
                desk.linked = true;
                desk.picked = (0..sources.len()).map(|i| i.to_string()).collect();
                desk.sources = sources;
            }
            e.ui(|app| {
                let imports = app.global::<Imports>();
                imports.set_name(name.into());
                imports.set_links(SharedString::new());
                imports.set_into_likes(false);
                imports.set_step(ImportStep::Pick);
            });
            e.show_picks();
        });
    }

    /// I codici delle righe che si vedono.
    fn pick_keys(&self, tab: usize) -> Vec<String> {
        let desk = self.desk.borrow();
        if desk.linked { (0..desk.sources.len()).map(|i| i.to_string()).collect() } else { desk.cards[tab].iter().map(places::card_key).collect() }
    }

    fn import_picture(&self, id: &str, title: &str, note: String, url: Option<&str>) -> Song {
        if let Some(url) = url {
            self.covers.borrow_mut().ask(url, SMALL, false);
        }
        self.look(id, title, note, url)
    }

    fn show_picks(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let imports = app.global::<Imports>();
        let tab = imports.get_tab().clamp(0, 2) as usize;
        let keys = self.pick_keys(tab);
        let desk = self.desk.borrow();
        let songs: Vec<Song> = if desk.linked {
            let one = |(i, (s, _)): (usize, &(Source, bool))| {
                let note = join([Some(lists::quantity(s.tracks.len())), s.provider.map(|p| p.name().to_owned()), None]);
                self.import_picture(&format!("importa {i}"), &s.title, note, s.cover.as_deref())
            };
            desk.sources.iter().enumerate().map(one).collect()
        } else {
            let one = |c: &Card| {
                let count = c.count.map(|n| lists::quantity(n as usize));
                let note = if c.kind == CardKind::Album { join([c.detail.clone(), count, None]) } else { count.or(c.detail.clone()).unwrap_or_default() };
                self.import_picture(&places::card_key(c), &c.name, note, c.image.as_deref())
            };
            desk.cards[tab].iter().map(one).collect()
        };
        let rows = keys.iter().zip(songs).map(|(key, song)| ImportRow { song, picked: desk.picked.contains(key), ..Default::default() });
        imports.set_rows(list(rows.collect()));
        imports.set_linked(desk.linked);
        drop(desk);
        self.count_picks(&imports, &keys);
    }

    fn count_picks(&self, imports: &Imports, keys: &[String]) {
        let desk = self.desk.borrow();
        imports.set_picked(desk.picked.len() as i32);
        imports.set_all_picked(!keys.is_empty() && keys.iter().all(|k| desk.picked.contains(k)));
    }

    fn toggle_import(&self, at: usize) {
        self.ui(|app| {
            let imports = app.global::<Imports>();
            let keys = self.pick_keys(imports.get_tab().clamp(0, 2) as usize);
            let (Some(key), Some(mut row)) = (keys.get(at), imports.get_rows().row_data(at)) else { return };
            row.picked = !row.picked;
            {
                let mut desk = self.desk.borrow_mut();
                if row.picked { desk.picked.insert(key.clone()) } else { desk.picked.remove(key) };
            }
            imports.get_rows().set_row_data(at, row);
            self.count_picks(&imports, &keys);
        });
    }

    fn toggle_imports(&self) {
        self.ui(|app| {
            let imports = app.global::<Imports>();
            let keys = self.pick_keys(imports.get_tab().clamp(0, 2) as usize);
            let on = !imports.get_all_picked();
            {
                let mut desk = self.desk.borrow_mut();
                for key in &keys {
                    if on { desk.picked.insert(key.clone()) } else { desk.picked.remove(key) };
                }
            }
            repaint(&imports.get_rows(), |row| std::mem::replace(&mut row.picked, on) != on);
            self.count_picks(&imports, &keys);
        });
    }

    // L'importazione

    fn start_import(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let imports = app.global::<Imports>();
        let online = imports.get_youtube() && self.youtube.is_authenticated();
        let new = if online { Destination::NewOnYouTube } else { Destination::NewLocal };
        let desk = self.desk.borrow();
        let jobs: Vec<Job> = if desk.linked {
            let picked = desk.sources.iter().enumerate().filter(|(i, _)| desk.picked.contains(&i.to_string()));
            let one = |(_, (source, album)): (usize, &(Source, bool))| {
                let named = desk.sources.len() == 1 && !imports.get_name().trim().is_empty();
                let source = source.clone();
                Job {
                    title: if named { imports.get_name().trim().into() } else { source.title.clone() },
                    cover: source.cover.clone(),
                    total: source.tracks.len(),
                    destination: if imports.get_into_likes() { Destination::Liked } else if *album { Destination::Album } else { new.clone() },
                    load: Box::new(|| Ok(source)),
                }
            };
            picked.map(one).collect()
        } else {
            let one = |card: &Card| {
                let (library, shelf) = (self.reader.library.clone(), card.source()?);
                Some(Job {
                    title: card.name.clone(),
                    cover: card.image.clone(),
                    total: card.count.unwrap_or_default() as usize,
                    destination: match card.kind {
                        CardKind::Album => Destination::Album,
                        CardKind::Liked => Destination::Liked,
                        _ => new.clone(),
                    },
                    load: Box::new(move || read_shelf(&library, &shelf)),
                })
            };
            desk.cards.iter().flatten().filter(|c| desk.picked.contains(&places::card_key(c))).filter_map(one).collect()
        };
        drop(desk);
        if jobs.is_empty() {
            return;
        }
        if !self.importer.start_all(jobs) {
            return self.toast(tr("Wait for the previous import to finish"));
        }
        imports.set_error(SharedString::new());
        imports.set_stopping(false);
        imports.set_step(ImportStep::Run);
        self.show_running();
    }

    /// Aggiunge a una playlist importata i brani arrivati dopo.
    pub(super) fn refresh_import(&self, id: String) {
        let (Some(origin), Ok(Some(playlist))) = (self.importer.origin(&id), self.data.playlist(&id)) else { return };
        if self.spotify.is_off() && origin.from.starts_with("spotify:") {
            return self.toast(&kalulu_spotify::model::Error::Off.to_string());
        }
        let (importer, library) = (self.importer.clone(), self.reader.library.clone());
        let shelf: Option<Shelf> = origin.from.strip_prefix("spotify:").and_then(|s| s.parse().ok()).filter(|_| self.spotify.is_logged_in());
        let job = Job {
            title: playlist.name,
            cover: playlist.cover,
            total: 0,
            destination: Destination::Existing(id),
            load: Box::new(move || match shelf {
                Some(shelf) => read_shelf(&library, &shelf),
                None => tidy(importer.read(&origin.from, "IT", &mut |_, _| true)?),
            }),
        };
        let started = self.importer.start_all(vec![job]);
        self.toast(if started { tr("Looking for new songs") } else { tr("Wait for the previous import to finish") });
    }

    /// Le righe dell'importazione in corso: cambia solo quella che si è mossa.
    fn show_running(&self) {
        let reports = self.importer.reports();
        self.ui(|app| {
            let imports = app.global::<Imports>();
            let rows = imports.get_rows();
            let same = rows.row_count() == reports.len() && rows.iter().all(|r| r.state > 0);
            let line = |(i, r): (usize, &Report)| {
                let (state, note) = match &r.step {
                    Step::Waiting => (1, tr("Waiting").to_owned()),
                    Step::Running if r.done == 0 => (2, tr("Reading…").to_owned()),
                    Step::Running => (2, trf!("{done} of {total}", done = r.done, total = r.total)),
                    Step::Done => (3, lists::quantity(r.found())),
                    Step::Failed(why) => (4, capital(why)),
                    Step::Stopped => (4, tr("Stopped").to_owned()),
                };
                (state, note, r.done as f32 / r.total.max(1) as f32, format!("importazione {i}"))
            };
            if same {
                for (i, report) in reports.iter().enumerate() {
                    let (state, note, progress, _) = line((i, report));
                    let Some(mut row) = rows.row_data(i) else { continue };
                    if row.state != state || row.song.artist != note.as_str() {
                        (row.state, row.progress, row.song.artist) = (state, progress, note.into());
                        rows.set_row_data(i, row);
                    }
                }
                return;
            }
            let new = |(i, r): (usize, &Report)| {
                let (state, note, progress, id) = line((i, r));
                ImportRow { song: self.import_picture(&id, &r.title, note, r.cover.as_deref()), picked: false, state, progress }
            };
            imports.set_rows(list(reports.iter().enumerate().map(new).collect()));
        });
    }

    fn on_import_page(&self) -> Option<ImportStep> {
        let app = self.app.upgrade()?;
        (app.global::<Nav>().get_page() == Page::Imports).then(|| app.global::<Imports>().get_step())
    }

    /// Chiamata a ogni passo dell'importazione.
    pub(super) fn show_import(self: &Rc<Self>) {
        if self.on_import_page() == Some(ImportStep::Run) {
            self.show_running();
        }
        let Some(status) = self.importer.status() else {
            return self.ui(|app| app.global::<Imports>().set_doing(SharedString::new()));
        };
        let (doing, done, total) = match status.progress {
            Progress::Matching { done, total, title, .. } if title.is_empty() => (trf!("{}: reading the songs", status.title), done, total),
            Progress::Matching { done, total, title, artist } => (trf!("{}: looking for {title} · {artist}", status.title, title = title, artist = artist), done, total),
            Progress::Saving { done, total } => (trf!("{}: saving the songs", status.title), done, total),
            Progress::Done(_) | Progress::Failed(_) => return self.import_over(),
        };
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_doing(doing.into());
            imports.set_progress(done as f32 / total.max(1) as f32);
        });
    }

    fn import_over(self: &Rc<Self>) {
        self.importer.dismiss();
        self.load_library();
        self.home.contents_changed();
        let reports = self.importer.reports();
        self.ui(|app| app.global::<Imports>().set_stopping(false));
        if let Some(one) = reports.last().filter(|r| r.update) {
            let here = self.app.upgrade().is_some_and(|app| {
                let nav = app.global::<Nav>();
                nav.get_page() == Page::Collection && Some(nav.get_item().song.id.as_str()) == one.playlist.as_deref()
            });
            if here && one.added > 0 {
                self.reopen();
            }
            return self.toast(&match &one.step {
                Step::Failed(why) => format!("{}: {why}", one.title),
                _ if one.added == 0 => trf!("{}: no new songs", one.title),
                _ => trf!("{}: new songs, {n}", one.title, n = one.added),
            });
        }
        if self.on_import_page() == Some(ImportStep::Run) {
            return self.show_outcome();
        }
        if self.on_import_page().is_some() {
            self.show_last();
        }
        let (found, total) = tally(&reports);
        self.toast(&trf!("Imported {found} of {total} songs", found = found, total = total));
    }

    fn show_outcome(&self) {
        let reports = self.importer.reports();
        let (found, total) = tally(&reports);
        let failed = reports.iter().enumerate().filter_map(|(i, r)| {
            let why = match &r.step {
                Step::Failed(why) => capital(why),
                Step::Stopped => tr("Stopped").into(),
                _ => return None,
            };
            Some(self.import_picture(&format!("importazione {i}"), &r.title, why, r.cover.as_deref()))
        });
        let failed = failed.collect();
        let doubtful: Vec<_> = reports.iter().enumerate().flat_map(|(i, r)| r.doubtful.iter().map(move |c| (i, c))).collect();
        let missing: Vec<_> = reports.iter().enumerate().flat_map(|(i, r)| r.missing.iter().map(move |t| (i, t.clone()))).collect();
        let hidden = doubtful.len().saturating_sub(SEEN) + missing.len().saturating_sub(SEEN);
        let checks = doubtful.iter().take(SEEN).map(|(_, c)| {
            let title = self.aliases.borrow().names(&c.song.artists);
            self.import_picture(&c.song.id, &c.track.title, join([Some(doubt_note(c.doubt).to_owned()), Some(title), None]), c.song.thumbnail.as_deref())
        });
        let checks = checks.collect();
        let lost = missing.iter().take(SEEN).map(|(_, t)| Song {
            title: t.title.as_str().into(),
            artist: if t.artist.is_empty() { tr("Unknown artist").into() } else { t.artist.as_str().into() },
            ..Default::default()
        });
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_found(found.to_string().into());
            imports.set_total(trf!("of {total} songs imported", total = total).into());
            imports.set_failed(list(failed));
            imports.set_doubtful(list(checks));
            imports.set_missing(list(lost.collect()));
            imports.set_more(if hidden > 0 { trf!("And {n} more", n = hidden).into() } else { SharedString::new() });
            imports.set_step(ImportStep::Done);
        });
        let mut desk = self.desk.borrow_mut();
        desk.doubtful = doubtful.into_iter().map(|(i, c)| (i, c.track.clone())).collect();
        desk.missing = missing;
    }

    // Il brano giusto

    fn choose_for(&self, one: Option<(usize, Track)>) {
        let Some((report, track)) = one else { return };
        self.desk.borrow_mut().choosing = Some((report, track.clone()));
        self.ui(|app| {
            let imports = app.global::<Imports>();
            imports.set_choosing(track.title.as_str().into());
            let length = track.duration.map(|d| tone::clock(d.into()));
            let known = join([Some(track.artist.clone()).filter(|a| !a.is_empty()), Some(track.album.clone()).filter(|a| !a.is_empty()), length]);
            imports.set_wanted(if known.is_empty() { tr("Which one is right?").into() } else { trf!("Which one is right? You had: {known}", known = known).into() });
            imports.set_words(join([Some(track.title.clone()), Some(track.artist.clone()).filter(|a| !a.is_empty()), None]).replace(" · ", " ").into());
            app.global::<Nav>().set_dialog(Dialog::Choice);
        });
        let (importer, provider) = (self.importer.clone(), self.importer.reports().get(report).and_then(|r| r.provider.clone()));
        self.weigh(move || importer.candidates(&track, provider.as_deref()));
    }

    /// Mette nel foglio i brani trovati, con quello di adesso già segnato.
    fn weigh(&self, find: impl FnOnce() -> Result<Vec<yt::Song>, Refused> + Send + 'static) {
        let turn = self.import_turn();
        self.ui(|app| app.global::<Imports>().set_weighing(true));
        work(find, move |e, found| {
            if e.desk.borrow().turn != turn {
                return;
            }
            let mut songs = match found {
                Ok(songs) => songs,
                Err(why) => {
                    e.toast(&capital(&why.to_string()));
                    Vec::new()
                }
            };
            let now = {
                let desk = e.desk.borrow();
                let of = |(report, track): &(usize, Track)| {
                    let reports = e.importer.reports();
                    reports.get(*report)?.doubtful.iter().find(|c| c.track == *track).map(|c| c.song.clone())
                };
                desk.choosing.as_ref().and_then(of)
            };
            if let Some(now) = &now {
                songs.retain(|s| s.id != now.id);
                songs.insert(0, now.clone());
            }
            let row = |s: &yt::Song| {
                let note = join([Some(e.aliases.borrow().names(&s.artists)), s.duration.map(|d| tone::clock(d.into())), None]);
                let song = e.import_picture(&s.id, &s.title, note, s.thumbnail.as_deref());
                ImportRow { song, picked: now.as_ref().is_some_and(|n| n.id == s.id), ..Default::default() }
            };
            let rows = songs.iter().map(row).collect();
            e.ui(|app| {
                let imports = app.global::<Imports>();
                imports.set_choices(list(rows));
                imports.set_weighing(false);
            });
            e.desk.borrow_mut().candidates = songs;
        });
    }

    fn chose_import(&self, at: usize) {
        let picked = {
            let desk = self.desk.borrow();
            desk.choosing.clone().zip(desk.candidates.get(at).cloned())
        };
        let Some(((report, track), song)) = picked else { return };
        self.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
        let importer = self.importer.clone();
        work(move || importer.choose(report, &track, &song), |e, result| match result {
            Ok(()) => {
                if e.on_import_page() == Some(ImportStep::Done) {
                    e.show_outcome();
                }
                e.load_library();
            }
            Err(why) => e.toast(&capital(&why.to_string())),
        });
    }

    /// Le copertine appena arrivate.
    pub(super) fn paint_imports(&self, app: &App) {
        let imports = app.global::<Imports>();
        for rows in [imports.get_rows(), imports.get_choices()] {
            repaint(&rows, |row| self.paint(&mut row.song));
        }
        for songs in [imports.get_failed(), imports.get_doubtful()] {
            repaint(&songs, |song| self.paint(song));
        }
    }

    fn import_app(&self) {
        self.reading(true);
        self.import_problem("");
        let data = self.data.clone();
        work(
            move || {
                let path = crate::FileDialog::new().set_title(tr("Open another app's backup")).pick_file()?;
                Some(data.import_library(&path).map_err(|e| e.to_string()))
            },
            |e, result| {
                e.reading(false);
                match result {
                    Some(Ok(found)) => {
                        // I mi piace sono già qui: restano da dire ai servizi collegati.
                        let (votes, likes) = (e.votes.clone(), found.likes);
                        std::thread::spawn(move || {
                            for song in &likes {
                                log("likes", votes.set_liked(song, true));
                            }
                        });
                        e.load_library();
                        e.home.contents_changed();
                        e.toast(&trf!("From {}: {} and {} playlists", format_args!("{:?}", found.app), lists::quantity(found.songs), found.playlists));
                    }
                    Some(Err(why)) => e.import_problem(&trf!("Couldn't read the file: {why}", why = why)),
                    None => {}
                }
            },
        );
    }

    pub(super) fn export(self: &Rc<Self>, item: &Item) {
        let name = kalulu_files::disk_name(&item.song.title);
        self.gather(item, move |e, songs| {
            let data = e.data.clone();
            work(
                move || {
                    let dialog = crate::FileDialog::new().set_title(tr("Export playlist")).set_file_name(format!("{name}.csv"));
                    let path = dialog.add_filter(tr("CSV table"), &["csv"]).add_filter(tr("M3U playlist"), &["m3u"]).save_file()?;
                    let format = if path.extension().is_some_and(|e| e == "m3u") { Format::M3u } else { Format::Csv };
                    Some(kalulu_import::export(&data, &songs, format, &path).map_err(|e| e.to_string()).and_then(|()| crate::deliver(&path)))
                },
                |e, saved| match saved {
                    Some(Ok(())) => e.toast(tr("Playlist exported")),
                    Some(Err(why)) => e.toast(&trf!("Couldn't export it: {why}", why = why)),
                    None => {}
                },
            );
        });
    }
}

pub(super) fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// Quanti brani sono arrivati e quanti dovevano essere.
fn tally(reports: &[Report]) -> (usize, usize) {
    (reports.iter().map(Report::found).sum(), reports.iter().map(|r| r.total).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_links_or_one_list() {
        let two = "https://open.spotify.com/playlist/37i9dQZF1DX0XUsuxWHRQd\n\n https://music.youtube.com/playlist?list=PL1234567890 ";
        assert_eq!(links(two).map(|l| l.len()), Some(2));
        assert_eq!(links("Mina - Uno\nhttps://youtu.be/abcdefghijk"), None);
        // Due video sono due brani, non due playlist.
        assert_eq!(links("https://youtu.be/abcdefghijk\nhttps://youtu.be/abcdefghijz"), None);
        assert_eq!(links("  "), None);
        assert!(is_album("https://open.spotify.com/album/4aawyAB9vmqN3uQ7FjRGTy"));
        assert!(!is_album("https://www.deezer.com/playlist/1"));
    }
}
