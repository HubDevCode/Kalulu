//! Il racconto dell'anno: raccoglie gli ascolti, apre la storia e le mette sotto la musica e gli effetti.

use kalulu_lang::{tr, trf};
use super::*;
use crate::story::{self, Ears};
use chrono::Datelike;
use kalulu_core::{Recap as Counted, card_due, listens};
use kalulu_data::Listen;
use kalulu_services::scrobble::Service;
use kalulu_wrapped::sounds::{self, Cue, Sound};
use kalulu_wrapped::tale::{Age, Diary, Play, Tale, Track, day_of};
use std::sync::mpsc::{RecvTimeoutError, channel};

const DISMISSED: &str = "recap_dismissed";
pub(super) const MONTHS: [&str; 12] = kalulu_wrapped::tale::MONTHS;
/// Le copertine dei protagonisti, da avere prima di cominciare, e quanto si aspettano al massimo.
const FIRST_COVERS: usize = 14;
const WAIT: Duration = Duration::from_secs(5);
/// Quanto dura ogni passo di una dissolvenza, e quanti sono per scendere e per salire.
const FADE_STEP: Duration = Duration::from_millis(30);
const FADE_OUT: u32 = 7;
const FADE_IN: u32 = 16;

/// Ciò che si sta raccontando.
pub(super) struct Told {
    tale: Arc<Tale>,
    /// I brani del diario, con lo stesso posto.
    songs: Vec<kalulu_youtube::pages::Song>,
    sounds: HashMap<Sound, Vec<Arc<[[f32; 2]]>>>,
}

/// Una dissolvenza in corso: il volume da rimettere e che cosa fare quando è tutto in silenzio.
#[derive(Default)]
pub(super) struct Fade {
    timer: Timer,
    full: Cell<Option<f32>>,
    step: Cell<u32>,
    then: RefCell<Option<Box<dyn FnOnce(&Rc<Engine>)>>>,
}

pub(super) fn connect(app: &App) {
    story::connect(app);
    let recap = app.global::<Recap>();
    recap.on_start(|| with(|e| e.load_recap()));
    recap.on_dismiss(|| {
        with(|e| {
            log("riepilogo", e.data.put(DISMISSED, "", &i64::from(chrono::Local::now().year())));
            e.invite_recap();
        })
    });
    recap.on_turned(|| with(|e| e.recap_turned()));
    recap.on_share(|| {
        with(|e| {
            if let Some((draw, name)) = story::poster() {
                e.share_picture(draw, name);
            }
        })
    });
}

/// Gli ascolti come li vuole il racconto.
fn diary(told: &Counted, found: &kalulu_data::Diary) -> Diary {
    let year = told.year as i32;
    let number = |day: &str| {
        let mut parts = day.split('-').skip(1).map(|p| p.parse::<u32>().unwrap_or(1));
        let (month, day) = (parts.next().unwrap_or(1), parts.next().unwrap_or(1));
        day_of(year, month.clamp(1, 12), day)
    };
    let today = chrono::Local::now().date_naive();
    Diary {
        year,
        today: if today.year() == year { today.ordinal0() as u16 } else { day_of(year, 12, 31) },
        tracks: found
            .songs
            .iter()
            .map(|s| Track {
                title: s.title.clone(),
                artists: s.artists.iter().map(|a| a.name.clone()).collect(),
                album: s.album.as_ref().map(|a| a.name.clone()),
                cover: s.thumbnail.clone().filter(|t| !t.is_empty()),
                playable: !s.id.starts_with("lastfm:") && !s.unavailable,
            })
            .collect(),
        plays: found.plays.iter().map(|p| Play { track: p.song, day: number(&p.day), hour: p.hour, ms: p.heard_ms.clamp(0, i64::from(u32::MAX)) as u32 }).collect(),
        knows_before: found.knows_before,
        old_tracks: found.old_songs.iter().copied().collect(),
        old_artists: found.old_artists.iter().cloned().collect(),
        age: told.age.map(|a| Age { age: a.age, average: a.average_year, decade: a.decade }),
    }
}

/// Quanto pesano i bassi in un pezzo di suono, da 0 a 1.
fn bass(sound: &[f32]) -> f32 {
    // Un filtro semplice: passa ciò che sta sotto ai 150 Hz.
    let mut low = 0.0;
    let power: f32 = sound.iter().map(|x| {
        low += (x - low) * 0.02;
        low * low
    }).sum();
    ((power / sound.len().max(1) as f32).sqrt() * 4.0).min(1.0)
}

fn beat() -> f32 {
    let mut force = 0.0;
    with(|e| force = bass(&e.player.spectrum().recent(1024)));
    force
}

fn play_cues(cues: Vec<Cue>) {
    with(|e| {
        let told = e.told.borrow();
        let Some(told) = &*told else { return };
        // Forti quanto la musica: chi tiene basso li vuole bassi anche loro.
        let volume = e.fade.full.get().unwrap_or(e.saved.borrow().volume);
        for (i, cue) in cues.into_iter().enumerate() {
            let Some(all) = told.sounds.get(&cue.sound) else { continue };
            let sound = &all[((cue.at * 1000.0) as usize + i) % all.len()];
            e.player.effect(sound.clone(), cue.sides().map(|s| s * volume));
        }
    });
}

impl Engine {
    pub(super) fn invite_recap(&self) {
        let today = chrono::Local::now().date_naive();
        let dismissed = self.data.get::<i64>(DISMISSED, "").ok().flatten().unwrap_or(0);
        let due = card_due((today.year().into(), today.month(), today.day()), dismissed);
        self.ui(|app| {
            let recap = app.global::<Recap>();
            recap.set_invited(due);
            // Il primo gennaio si racconta ancora l'anno prima.
            let year = if (today.month(), today.day()) == (1, 1) { today.year() - 1 } else { today.year() };
            recap.set_year(year);
        });
        let data = self.data.clone();
        work(
            move || {
                let now = kalulu_data::now_ms();
                let year = i64::from(chrono::Local::now().year());
                let from = data.days_range((year - 1, 12, 31), (year, 1, 1)).map_or(now, |r| r.0);
                data.stats_with(from, now + 1, kalulu_data::Ranking::Time, &[]).unwrap_or_default()
            },
            |e, n| {
                e.ui(|app| {
                    let recap = app.global::<Recap>();
                    let mut seen = HashSet::new();
                    let songs = n.songs.iter().map(|s| &s.song).filter(|s| s.thumbnail.as_ref().is_some_and(|t| seen.insert(t.clone())));
                    let covers = songs.take(3).map(|s| {
                        e.ask(s);
                        e.song(s)
                    });
                    recap.set_covers(list(covers.collect()));
                    recap.set_teaser(if n.plays < 5 { SharedString::new() } else { trf!("{} minutes, {} songs and {} artists", n.heard_ms / 60_000, n.songs.len(), n.artists.len()).into() });
                })
            },
        );
    }

    /// Gli ascolti di Last.fm tra due istanti, se c'è l'account.
    pub(super) fn lastfm_listens(&self) -> impl FnOnce(i64, i64) -> Vec<Listen> + Send + 'static {
        let name = self.access.scrobble().into_iter().find_map(|a| match a.service {
            Service::LastFm { name, .. } => Some(name),
            _ => None,
        });
        let lastfm = self.scrobbler.lastfm();
        move |from, to| {
            let Some(name) = name else { return Vec::new() };
            let history = lastfm.history(&name, (from / 1000).max(0) as u64, (to / 1000).max(0) as u64, |page, _| page < 50);
            log("Last.fm plays", history).map(listens).unwrap_or_default()
        }
    }

    fn load_recap(&self) {
        let busy = self.app.upgrade().is_none_or(|app| {
            let recap = app.global::<Recap>();
            recap.get_loading() || recap.get_open()
        });
        if busy {
            return;
        }
        self.ui(|app| app.global::<Recap>().set_loading(true));
        let (data, youtube, listens, folder) = (self.data.clone(), self.youtube.clone(), self.lastfm_listens(), self.covers.borrow().folder());
        work(
            move || {
                let now = kalulu_data::now_ms();
                // Il primo gennaio si racconta ancora l'anno prima.
                let start = i64::from(chrono::Local::now().year()) - 1;
                let from = data.days_range((start, 1, 1), (start, 1, 1)).map_or(0, |r| r.0);
                let heard = listens(from, now);
                let told = log("riepilogo", Counted::build(&data, Some(&youtube), &heard, now)).flatten()?;
                let (from, to) = log("riepilogo", data.days_range((told.year, 1, 1), (told.year, 12, 31)))?;
                let to = to.min(now);
                let heard: Vec<Listen> = heard.into_iter().filter(|l| (from..=to).contains(&l.at)).collect();
                let found = log("riepilogo", data.diary(from, to, &heard))?;
                let tale = Arc::new(Tale::new(&diary(&told, &found))?);
                let sounds = Sound::ALL.into_iter().map(|s| (s, (0..3).map(|i| sounds::render(s, i).into()).collect())).collect();
                let covers = gather(folder, tale.covers());
                Some((Told { tale, songs: found.songs, sounds }, covers))
            },
            |e, ready| {
                e.ui(|app| app.global::<Recap>().set_loading(false));
                match ready {
                    Some((told, covers)) => e.tell(told, covers),
                    None => e.toast(tr("You haven't listened to anything this year yet")),
                }
            },
        );
    }

    fn tell(&self, told: Told, covers: Vec<Found>) {
        // La coda di chi ascolta torna com'era alla fine.
        let free = self.deck.remote().is_none() && !self.state.borrow().locked && !self.state.borrow().in_room;
        self.before_recap.replace(free.then(|| (self.player.session(), self.state.borrow().playing)));
        let tale = told.tale.clone();
        self.told.replace(Some(told));
        let font = self.saved.borrow().choices.font.clone();
        self.ui(|app| {
            story::open(app, tale, &font, free.then_some(Ears { beat, play: play_cues }));
            covers.into_iter().for_each(|(url, picture, tint)| story::hang(url, picture, tint));
        });
        self.pace();
    }

    /// Abbassa la musica, fa una cosa nel silenzio e la rialza piano.
    fn fade(&self, then: impl FnOnce(&Rc<Engine>) + 'static) {
        let fade = &self.fade;
        // Una dissolvenza nuova prende il posto di quella di prima, dal punto in cui era.
        fade.then.replace(Some(Box::new(then)));
        if fade.full.get().is_none() {
            fade.full.set(Some(self.saved.borrow().volume));
            fade.step.set(0);
        } else if fade.step.get() > FADE_OUT {
            let up = (fade.step.get() - FADE_OUT) as f32 / FADE_IN as f32;
            fade.step.set(((1.0 - up) * FADE_OUT as f32) as u32);
        }
        fade.timer.start(TimerMode::Repeated, FADE_STEP, || with(|e| e.fade_step()));
    }

    fn fade_step(self: &Rc<Self>) {
        let fade = &self.fade;
        let Some(full) = fade.full.get() else { return fade.timer.stop() };
        let step = fade.step.get() + 1;
        fade.step.set(step);
        if step <= FADE_OUT {
            self.player.set_volume(full * (1.0 - step as f32 / FADE_OUT as f32));
        }
        if step == FADE_OUT {
            let then = fade.then.take();
            if let Some(then) = then {
                then(self);
            }
        } else if step > FADE_OUT {
            self.player.set_volume(full * ((step - FADE_OUT) as f32 / FADE_IN as f32).min(1.0));
            if step >= FADE_OUT + FADE_IN {
                fade.timer.stop();
                fade.full.set(None);
            }
        }
    }

    /// La colonna sonora segue la scheda; alla fine torna la musica di prima.
    fn recap_turned(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let recap = app.global::<Recap>();
        if !recap.get_open() {
            story::close(&app);
            self.told.take();
            if let Some((session, playing)) = self.before_recap.take()
                && self.recap_song.take().is_some()
            {
                self.fade(move |e| {
                    e.player.stop();
                    e.player.restore_session(session);
                    if playing {
                        e.player.resume();
                    }
                });
            }
            return self.pace();
        }
        if self.before_recap.borrow().is_none() {
            return;
        }
        if !recap.get_music() {
            return self.player.pause();
        }
        let song = {
            let told = self.told.borrow();
            told.as_ref().and_then(|t| story::card()?.tune(&t.tale).map(|i| t.songs[i].clone())).filter(|s| !s.id.starts_with("lastfm:") && !s.unavailable)
        };
        let playing = self.recap_song.borrow().clone();
        match song {
            Some(song) if playing.as_ref() != Some(&song.id) => {
                self.recap_song.replace(Some(song.id.clone()));
                // Dopo l'introduzione, dove di solito c'è il pezzo più bello.
                let from = u64::from(song.duration.unwrap_or(0)) * 1000 * 3 / 10;
                self.fade(move |e| {
                    e.player.play(vec![song], 0, None);
                    e.player.seek(from);
                });
            }
            _ if playing.is_some() => self.player.resume(),
            _ => {}
        }
    }
}

type Found = (String, kalulu_wrapped::Picture, [u8; 3]);

/// Cerca le copertine, sei alla volta: torna con le prime, le altre arrivano mentre si racconta.
fn gather(folder: std::path::PathBuf, urls: Vec<String>) -> Vec<Found> {
    let first: HashSet<String> = urls.iter().take(FIRST_COVERS).cloned().collect();
    let wanted = first.len();
    let queue = Arc::new(Mutex::new(urls.into_iter().enumerate().collect::<std::collections::VecDeque<_>>()));
    let (sender, found) = channel::<Found>();
    for _ in 0..6 {
        let (queue, sender, folder) = (queue.clone(), sender.clone(), folder.clone());
        std::thread::spawn(move || {
            loop {
                let next = queue.lock().unwrap().pop_front();
                let Some((i, url)) = next else { return };
                let Some((image, tint)) = crate::covers::picture(&folder, &url) else { continue };
                let picture = story::sized(&image, if i < FIRST_COVERS { 480 } else { 224 });
                // Se la storia è già cominciata non aspetta più nessuno: va dritta sul palco.
                if let Err(late) = sender.send((url, picture, tint)) {
                    let (url, picture, tint) = late.0;
                    on_screen(move |_| story::hang(url, picture, tint));
                }
            }
        });
    }
    drop(sender);
    let end = Instant::now() + WAIT;
    let mut all: Vec<Found> = Vec::new();
    while all.iter().filter(|f| first.contains(&f.0)).count() < wanted {
        match found.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(one) => all.push(one),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
    all.extend(found.try_iter());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_bass_counts() {
        let wave = |hz: f32| (0..1024).map(|i| (i as f32 / 48_000.0 * hz * std::f32::consts::TAU).sin() * 0.8).collect::<Vec<_>>();
        assert!(bass(&wave(70.0)) > 0.8 && bass(&wave(4_000.0)) < 0.1);
        assert_eq!(bass(&[]), 0.0);
    }
}
