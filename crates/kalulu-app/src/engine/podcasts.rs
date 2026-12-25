//! I podcast come in Meld: la pagina con raccolte, canali e scaricati, quella di un podcast e la ripresa degli episodi.

use kalulu_lang::tr;
use super::covered::{LATER, NEW_EPISODES, special};
use super::*;
use crate::{Episode, PodcastShelf, Podcasts};
use kalulu_youtube::PodcastPage;

/// Se manca meno di così l'episodio è finito.
const ENDING_MS: u64 = 30_000;
/// Ogni quanto si segna il punto dell'episodio in ascolto.
const EVERY: Duration = Duration::from_secs(5);
/// Per quanto valgono le righe da scoprire.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// Senza account: da quanti podcast salvati si prendono i nuovi episodi, e quanti da ognuno.
const FOLLOWED: usize = 12;
const NEWEST: usize = 3;

#[derive(Default)]
pub(super) struct Shows {
    page: RefCell<PodcastPage>,
    /// C'è una pagina in viaggio.
    busy: Cell<bool>,
    /// Episodi scaricati e lasciati a metà, come si vedono.
    kept: RefCell<Vec<yt::Song>>,
    going: RefCell<Vec<yt::Song>>,
    found: RefCell<Vec<yt::Song>>,
    /// Le righe da scoprire, e quando sono arrivate.
    shelves: RefCell<Vec<yt::Section>>,
    asked: Cell<Option<Instant>>,
    seeking: Cell<bool>,
    marked: Cell<Option<Instant>>,
    /// L'episodio che è già nell'archivio.
    known: RefCell<String>,
}

/// Dove si era arrivati e se è già stato ascoltato: conta prima quello che si sa qui, poi YouTube.
fn progress(data: &Data, song: &yt::Song) -> (u64, bool) {
    match data.song(&song.id) {
        Ok(Some(own)) if own.song.played || own.song.resume_ms.is_some() => (own.song.resume_ms.unwrap_or(0), own.song.played),
        _ => (song.resume_ms.unwrap_or(0), song.played),
    }
}

/// Da dove far partire un brano: solo gli episodi riprendono, e quelli finiti ricominciano.
pub(super) fn resume(data: &Data, song: &yt::Song) -> u64 {
    if !song.is_podcast() {
        return 0;
    }
    let (at, played) = progress(data, song);
    let end = song.duration.map_or(u64::MAX, |s| u64::from(s) * 1000);
    if played || end.saturating_sub(at) < ENDING_MS { 0 } else { at }
}

/// I nuovi episodi: quelli dell'account, o gli ultimi dei podcast salvati qui.
pub(super) fn latest(youtube: &YouTube, data: &Data) -> Result<Vec<yt::Song>, Error> {
    if youtube.is_authenticated() {
        return youtube.new_episodes();
    }
    let saved = data.saved_podcasts(false).unwrap_or_default().into_iter();
    let saved = saved.filter_map(|s| if let SavedItem::Podcast(p) = s.item { Some(p.id) } else { None }).take(FOLLOWED);
    let pages: Vec<_> = std::thread::scope(|threads| {
        let asked: Vec<_> = saved.map(|id| threads.spawn(move || youtube.podcast(&id))).collect();
        asked.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    let mut all: Vec<Vec<yt::Song>> = Vec::new();
    let mut wrong = None;
    for page in pages {
        match page {
            Ok(page) => all.push(page.episodes.into_iter().take(NEWEST).collect()),
            Err(e) => wrong = Some(e),
        }
    }
    match wrong {
        Some(e) if all.is_empty() => Err(e),
        // Prima il più nuovo di ogni podcast, poi il secondo…
        _ => Ok((0..NEWEST).flat_map(|i| all.iter().filter_map(move |p| p.get(i).cloned())).collect()),
    }
}

/// Gli episodi per dopo: quelli dell'account e quelli messi da parte qui.
pub(super) fn for_later(youtube: &YouTube, data: &Data) -> Result<Vec<yt::Song>, Error> {
    let mut all = if youtube.is_authenticated() { youtube.saved_episodes()? } else { Vec::new() };
    for episode in &all {
        log("episodi", data.set_in_library(episode, true));
    }
    let own = data.library_songs(Sort::Added).unwrap_or_default().into_iter().map(|s| s.song).filter(yt::Song::is_podcast);
    let seen: HashSet<String> = all.iter().map(|e| e.id.clone()).collect();
    all.extend(own.filter(|e| !seen.contains(&e.id)));
    Ok(all)
}

/// "1 ora e 5 minuti", come la scrive Meld.
fn spoken(seconds: u32) -> String {
    let many = |n: u32, one: &str, more: &str| format!("{n} {}", if n == 1 { one } else { more });
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    match (hours, minutes) {
        (0, 0) => many(seconds, tr("second"), tr("seconds")),
        (0, m) => many(m, tr("minute"), tr("minutes")),
        (h, 0) => many(h, tr("hour"), tr("hours")),
        (h, m) => format!("{} {}", many(h, tr("hour"), tr("hours")), many(m, tr("minute"), tr("minutes"))),
    }
}

fn matches(song: &yt::Song, query: &str) -> bool {
    let text = format!("{} {} {}", song.title, song.artist_names(), song.description.as_deref().unwrap_or_default()).to_lowercase();
    query.split_whitespace().all(|word| text.contains(word))
}

pub(super) fn connect(app: &App) {
    let p = app.global::<Podcasts>();
    p.on_open_shelf(|at| with(|e| e.open_podcast_shelf(at)));
    p.on_arrange_kept(|| with(|e| e.show_kept_episodes()));
    p.on_play_kept(|at| with(|e| e.play_episodes(&e.shows.kept, at)));
    p.on_play_going(|at| with(|e| e.play_episodes(&e.shows.going, at)));
    p.on_play_found(|at| with(|e| e.play_episodes(&e.shows.found, at)));
    p.on_shuffle_kept(|| {
        with(|e| {
            let songs = e.shows.kept.borrow().clone();
            e.play_shuffled(songs)
        })
    });
    p.on_search_inside(|| {
        with(|e| {
            e.show_episodes();
            e.more_episodes();
        })
    });
    p.on_load_more(|| with(|e| e.more_episodes()));
    p.on_retry(|| with(|e| e.reopen()));
    p.on_play(|at| {
        with(|e| {
            let songs = e.seen_episodes();
            e.deck.play(songs, at.max(0) as usize, None);
        })
    });
    p.on_play_latest(|| {
        with(|e| {
            let songs = e.shows.page.borrow().episodes.clone();
            e.deck.play(songs, 0, None);
        })
    });
    p.on_show_author(|| {
        with(|e| {
            let podcast = e.shows.page.borrow().podcast.clone();
            if let (Some(id), Some(title)) = (podcast.channel_id, podcast.author) {
                e.show(Found::Artist(yt::Artist { id, title, ..Default::default() }));
            }
        })
    });
}

/// L'inizio di una descrizione, tutto di seguito.
fn brief(text: &str) -> String {
    // Due righe della finestra.
    const ROOM: usize = 150;
    let mut short = String::new();
    for word in text.split_whitespace() {
        if short.chars().count() + word.chars().count() > ROOM {
            return short.trim_end().to_owned() + "…";
        }
        short.push_str(word);
        short.push(' ');
    }
    short.trim_end().into()
}

impl Engine {
    pub(super) fn progress_of(&self, song: &yt::Song) -> (u64, bool) {
        progress(&self.data, song)
    }

    pub(super) fn is_for_later(&self, song: &yt::Song) -> bool {
        song.is_podcast() && self.data.song(&song.id).ok().flatten().is_some_and(|s| s.library_at.is_some())
    }

    fn episode(&self, song: &yt::Song) -> Episode {
        self.ask(song);
        let (at, played) = self.progress_of(song);
        let length = u64::from(song.duration.unwrap_or(0)) * 1000;
        let stats = join([song.plays.clone(), song.date.clone(), song.duration.map(spoken)]);
        Episode {
            song: self.song(song),
            about: song.description.clone().unwrap_or_default().into(),
            brief: brief(song.description.as_deref().unwrap_or_default()).into(),
            stats: stats.replace(" · ", " • ").into(),
            part: if length == 0 { 0.0 } else { (at as f32 / length as f32).min(1.0) },
            played,
        }
    }

    fn episodes(&self, songs: &[yt::Song]) -> ModelRc<Episode> {
        list(songs.iter().map(|s| self.episode(s)).collect())
    }

    fn play_episodes(&self, all: &RefCell<Vec<yt::Song>>, at: i32) {
        let songs = all.borrow().clone();
        self.deck.play(songs, at.max(0) as usize, None);
    }

    // La pagina dei podcast

    /// Raccolte, podcast salvati, canali, episodi a metà e scaricati.
    pub(super) fn show_podcasts(&self) {
        let data = self.data.clone();
        work(
            move || {
                let saved = data.saved_podcasts(false).unwrap_or_default().into_iter();
                let shows: Vec<yt::Podcast> = saved.filter_map(|s| if let SavedItem::Podcast(p) = s.item { Some(p) } else { None }).collect();
                let kept: Vec<yt::Song> = data.downloaded_songs(Sort::Added).unwrap_or_default().into_iter().map(|s| s.song).filter(yt::Song::is_podcast).collect();
                (shows, kept, data.episodes_in_progress().unwrap_or_default())
            },
            |e, (shows, kept, going)| {
                let mut seen = HashSet::new();
                let channels = shows.iter().filter_map(|p| {
                    let title = p.author.clone().unwrap_or_else(|| p.title.clone());
                    let thumbnail = p.thumbnail.clone();
                    seen.insert(p.channel_id.clone().unwrap_or_else(|| p.id.clone())).then(|| match &p.channel_id {
                        Some(id) => Found::Artist(yt::Artist { id: id.clone(), title, thumbnail, subtitle: Some(tr("Channel").into()), ..Default::default() }),
                        None => Found::Podcast(p.clone()),
                    })
                });
                let channels = channels.collect::<Vec<_>>();
                let shows: Vec<_> = shows.into_iter().map(Found::Podcast).collect();
                e.shows.kept.replace(kept);
                e.shows.going.replace(going);
                e.ui(|app| {
                    let p = app.global::<Podcasts>();
                    p.set_lists(e.items(&[special(NEW_EPISODES, None), special(LATER, None)]));
                    p.set_shows(e.items(&shows));
                    p.set_channels(e.items(&channels));
                    p.set_going(e.episodes(&e.shows.going.borrow()));
                });
                e.show_kept_episodes();
            },
        );
    }

    pub(super) fn finding_podcasts(&self) -> bool {
        self.shows.seeking.get()
    }

    /// Cambiata la lingua si ricomincia.
    pub(super) fn forget_podcasts(&self) {
        self.shows.asked.set(None);
    }

    /// Le righe che stavano nella home sotto al pulsante Podcast. Valgono mezz'ora.
    pub(super) fn find_podcasts(&self) {
        if self.shows.asked.get().is_some_and(|at| at.elapsed() < FRESH) {
            return;
        }
        self.shows.asked.set(Some(Instant::now()));
        self.shows.seeking.set(true);
        let empty = self.shows.shelves.borrow().is_empty();
        self.ui(|app| app.global::<Podcasts>().set_finding(empty));
        let home = self.home.clone();
        work(
            move || home.podcasts(),
            |e, found| {
                e.shows.seeking.set(false);
                e.ui(|app| app.global::<Podcasts>().set_finding(false));
                let Some(found) = log("podcast", found) else { return e.shows.asked.set(None) };
                let shelves = found.iter().map(|s| PodcastShelf {
                    title: s.title.as_deref().unwrap_or(tr("Podcast")).into(),
                    opens: s.browse_id.is_some(),
                    songs: s.items.iter().all(|i| matches!(i, Found::Song(_) | Found::Episode(_))),
                    items: e.items(&s.items),
                });
                let shelves = list(shelves.collect());
                e.shows.shelves.replace(found);
                e.ui(|app| app.global::<Podcasts>().set_shelves(shelves));
            },
        );
    }

    fn open_podcast_shelf(self: &Rc<Self>, at: i32) {
        let shelf = self.shows.shelves.borrow().get(at.max(0) as usize).cloned();
        if let Some(yt::Section { browse_id: Some(id), title, params, .. }) = shelf {
            self.show(Found::Link(yt::Link { id, title: title.unwrap_or_default(), params, ..Default::default() }));
        }
    }

    fn show_kept_episodes(&self) {
        self.ui(|app| {
            let p = app.global::<Podcasts>();
            let (query, sort, down) = (p.get_kept_query().trim().to_lowercase(), p.get_kept_sort(), p.get_kept_down());
            let mut all: Vec<_> = self.data.downloaded_songs(Sort::Added).unwrap_or_default();
            all.retain(|s| s.song.is_podcast() && matches(&s.song, &query));
            match sort {
                1 => all.sort_by_key(|s| s.song.title.to_lowercase()),
                2 => all.sort_by_key(|s| s.song.artist_names().to_lowercase()),
                _ => all.sort_by_key(|s| s.downloaded_at),
            }
            if down {
                all.reverse();
            }
            self.shows.kept.replace(all.into_iter().map(|s| s.song).collect());
            p.set_kept(self.episodes(&self.shows.kept.borrow()));
        });
    }

    /// Gli episodi trovati cercando: si vedono sotto ai podcast.
    pub(super) fn show_found_episodes(&self, songs: Vec<yt::Song>) {
        self.ui(|app| app.global::<Podcasts>().set_found(self.episodes(&songs)));
        self.shows.found.replace(songs);
    }

    // La pagina di un podcast

    pub(super) fn open_podcast(&self, podcast: &yt::Podcast, turn: u64) {
        self.shows.page.replace(PodcastPage { podcast: podcast.clone(), ..Default::default() });
        self.shows.busy.set(true);
        self.ui(|app| {
            let p = app.global::<Podcasts>();
            p.set_query(SharedString::new());
            p.set_error(SharedString::new());
            p.set_loading(true);
        });
        self.show_episodes();
        let (youtube, id) = (self.youtube.clone(), podcast.id.clone());
        work(
            move || youtube.podcast(&id),
            move |e, found| {
                if e.opening.get() != turn {
                    return;
                }
                e.shows.busy.set(false);
                e.ui(|app| app.global::<Podcasts>().set_loading(false));
                match found {
                    Ok(mut page) => {
                        // La pagina può non dire titolo e copertina: restano quelli della scheda.
                        let old = std::mem::take(&mut e.shows.page.borrow_mut().podcast);
                        page.podcast.thumbnail = page.podcast.thumbnail.or(old.thumbnail);
                        page.podcast.author = page.podcast.author.or(old.author);
                        page.podcast.channel_id = page.podcast.channel_id.or(old.channel_id);
                        let full = Found::Podcast(page.podcast.clone());
                        let item = e.item(&full);
                        {
                            let mut o = e.opened.borrow_mut();
                            o.place = Some(Place::Here(full));
                            o.songs = page.episodes.clone();
                        }
                        e.shows.page.replace(page);
                        e.ui(|app| app.global::<Nav>().set_item(item));
                        e.show_saved();
                        e.show_episodes();
                    }
                    Err(why) => e.ui(|app| app.global::<Podcasts>().set_error(problem(&why).into())),
                }
            },
        );
    }

    fn seen_episodes(&self) -> Vec<yt::Song> {
        let query = self.app.upgrade().map(|app| app.global::<Podcasts>().get_query().trim().to_lowercase()).unwrap_or_default();
        self.shows.page.borrow().episodes.iter().filter(|e| matches(e, &query)).cloned().collect()
    }

    pub(super) fn show_episodes(&self) {
        let shown = self.episodes(&self.seen_episodes());
        let page = self.shows.page.borrow();
        self.ui(|app| {
            let p = app.global::<Podcasts>();
            p.set_author(page.podcast.author.clone().unwrap_or_default().into());
            p.set_has_author(page.podcast.channel_id.is_some());
            p.set_about(page.description.clone().unwrap_or_default().into());
            p.set_more(page.next.is_some());
            p.set_episodes(shown);
        });
    }

    /// La pagina dopo. Se si sta cercando si leggono tutte, una dopo l'altra.
    fn more_episodes(&self) {
        let page = self.shows.page.borrow().clone();
        if page.next.is_none() || self.shows.busy.replace(true) {
            return;
        }
        let (youtube, turn) = (self.youtube.clone(), self.opening.get());
        work(
            move || youtube.more_episodes(&page),
            move |e, found| {
                if e.opening.get() != turn {
                    return;
                }
                e.shows.busy.set(false);
                let mut fresh = false;
                {
                    let mut page = e.shows.page.borrow_mut();
                    match log("episodi", found) {
                        Some(next) => {
                            let seen: HashSet<String> = page.episodes.iter().map(|e| e.id.clone()).collect();
                            let added: Vec<_> = next.episodes.into_iter().filter(|e| !seen.contains(&e.id)).collect();
                            fresh = !added.is_empty();
                            page.episodes.extend(added);
                            page.next = next.next.filter(|_| fresh);
                        }
                        None => page.next = None,
                    }
                    e.opened.borrow_mut().songs = page.episodes.clone();
                }
                e.show_episodes();
                let searching = e.app.upgrade().is_some_and(|app| !app.global::<Podcasts>().get_query().trim().is_empty());
                if searching && fresh {
                    e.more_episodes();
                }
            },
        );
    }

    /// Le copertine appena arrivate.
    pub(super) fn paint_podcasts(&self, app: &App) {
        let p = app.global::<Podcasts>();
        for model in [p.get_lists(), p.get_shows(), p.get_channels()] {
            repaint(&model, |item| self.paint(&mut item.song));
        }
        for shelf in p.get_shelves().iter() {
            repaint(&shelf.items, |item| self.paint(&mut item.song));
        }
        for model in [p.get_kept(), p.get_going(), p.get_found(), p.get_episodes()] {
            repaint(&model, |one| self.paint(&mut one.song));
        }
    }

    // Avanzamento

    /// Segna a che punto è l'episodio in ascolto, ogni pochi secondi.
    pub(super) fn mark_episode(&self, at: &sound::Position) {
        let state = self.state.borrow().clone();
        let Some(song) = state.song.as_ref().filter(|s| s.is_podcast() && state.playing) else { return };
        // Appena partito il punto può essere ancora quello di prima.
        if at.ms < 3000 || at.duration_ms == 0 || self.shows.marked.get().is_some_and(|last| last.elapsed() < EVERY) {
            return;
        }
        self.shows.marked.set(Some(Instant::now()));
        if *self.shows.known.borrow() != song.id {
            log("episodi", self.data.save_songs(std::slice::from_ref(song)));
            self.shows.known.replace(song.id.clone());
        }
        let done = at.duration_ms.saturating_sub(at.ms) < ENDING_MS;
        log("episodi", self.data.set_progress(&song.id, Some(at.ms).filter(|_| !done), done));
    }

    /// Avanti e indietro: negli episodi, se lo si è scelto, spostano invece di cambiare.
    pub(super) fn skip(&self, by: i32) {
        let podcast = self.state.borrow().song.as_ref().is_some_and(yt::Song::is_podcast);
        let step = self.saved.borrow().choices.seek_seconds;
        if podcast && self.saved.borrow().choices.podcast_skip {
            return self.ui(|app| app.global::<Player>().invoke_jump(by.signum() * step));
        }
        self.change_song(by);
    }

    pub(super) fn change_song(&self, by: i32) {
        if by > 0 { self.deck.next() } else { self.deck.previous() }
    }

    // Menu

    pub(super) fn act_episode(self: &Rc<Self>, action: Action, song: yt::Song) {
        match action {
            Action::Podcast => {
                let Some(id) = song.podcast_id else { return };
                let title = song.artists.first().map(|a| a.name.clone()).unwrap_or_else(|| tr("Podcast").into());
                self.show(Found::Podcast(yt::Podcast { id, title, ..Default::default() }));
            }
            Action::Played => {
                let (at, played) = self.progress_of(&song);
                log("episodi", self.data.save_songs(std::slice::from_ref(&song)));
                // Lo zero dice che si è scelto di risentirlo, anche se per YouTube è finito.
                let (at, now) = if played { (Some(0), false) } else { (Some(at).filter(|a| *a > 0), true) };
                log("episodi", self.data.set_progress(&song.id, at, now));
                self.toast(if now { tr("Marked as played") } else { tr("Marked as unplayed") });
                self.show_episodes();
                self.show_podcasts();
            }
            Action::Later => {
                let saved = !self.is_for_later(&song);
                log("episodi", self.data.set_in_library(&song, saved));
                self.toast(if saved { tr("You'll find it in episodes for later") } else { tr("Removed from episodes for later") });
                if self.youtube.is_authenticated() {
                    let youtube = self.youtube.clone();
                    work(move || youtube.save_episode(&song.id, saved), |e, done| {
                        if log("episodi", done).is_none() {
                            e.toast(tr("Done here, but YouTube Music didn't answer"));
                        }
                    });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn episode(id: &str) -> yt::Song {
        yt::Song { id: id.into(), title: format!("Puntata {id}"), podcast_id: Some("MPSPx".into()), duration: Some(1000), ..Default::default() }
    }

    #[test]
    fn a_brief_has_no_line_breaks() {
        assert_eq!(brief("Uno.\n\n Due\ttre \n"), "Uno. Due tre");
        let long = brief(&"parola ".repeat(500));
        assert!(long.ends_with("parola…") && long.chars().count() <= 151);
        assert_eq!(brief(""), "");
    }

    #[test]
    fn episodes_go_on_from_where_they_were() {
        let data = Data::in_memory().unwrap();
        let mut song = episode("a");
        assert_eq!(resume(&data, &song), 0);
        // Lo sa solo YouTube.
        song.resume_ms = Some(40_000);
        assert_eq!(resume(&data, &song), 40_000);
        data.save_songs(std::slice::from_ref(&song)).unwrap();
        data.set_progress("a", Some(300_000), false).unwrap();
        assert_eq!(resume(&data, &song), 300_000);
        assert_eq!(data.episodes_in_progress().unwrap().len(), 1);
        data.set_progress("a", Some(980_000), false).unwrap();
        assert_eq!(resume(&data, &song), 0);
        data.set_progress("a", None, true).unwrap();
        assert_eq!((resume(&data, &song), progress(&data, &song).1), (0, true));
        assert!(data.episodes_in_progress().unwrap().is_empty());
        // Segnato da risentire: non conta più ciò che dice YouTube.
        song.played = true;
        data.set_progress("a", Some(0), false).unwrap();
        assert_eq!(progress(&data, &song), (0, false));
        let music = yt::Song { podcast_id: None, ..song };
        assert_eq!(resume(&data, &yt::Song { resume_ms: Some(9), ..music }), 0);
    }

    #[test]
    fn lengths_are_spoken_and_search_reads_descriptions() {
        assert_eq!(spoken(3900), "1 hour 5 minutes");
        assert_eq!((spoken(45 * 60), spoken(7200), spoken(1)), ("45 minutes".into(), "2 hours".into(), "1 second".into()));
        let song = yt::Song { description: Some("Si parla di mare".into()), ..episode("b") };
        assert!(matches(&song, "puntata mare") && !matches(&song, "monti"));
    }
}
