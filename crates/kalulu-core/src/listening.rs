//! Segue il player e fa quello che va fatto a ogni ascolto: cronologia, resoconto a YouTube,
//! scrobbling, stato su Discord e pezzi da saltare.

use kalulu_data::Data;
use kalulu_player::player::{Event, State, Status};
use kalulu_player::{Player, Repeat};
use kalulu_services::discord::{self, Discord};
use kalulu_services::scrobble::{Account, Rules, Scrobbler};
use kalulu_services::sponsor::{Segment, Sponsor, skip_target};
use kalulu_youtube::pages::Song;
use kalulu_youtube::{Reporter, Tracking, YouTube};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, UNIX_EPOCH};

const TICK: Duration = Duration::from_millis(500);
/// Quando si chiedono a YouTube gli indirizzi per la cronologia: prima parte la musica, e chi salta subito
/// un brano non lo sta ascoltando. Senza rete si riprova un paio di volte.
const ASK_AFTER: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(10), Duration::from_secs(30)];
/// Il formato da dichiarare quando non si sa: l'Opus che YouTube dà di solito.
const USUAL_FORMAT: u32 = 251;

#[derive(Debug, Clone)]
pub struct Options {
    /// Non si ricorda più niente, né qui né su YouTube.
    pub pause_history: bool,
    /// Da quanti secondi un ascolto entra nella cronologia.
    pub min_seconds: u32,
    /// Con l'accesso fatto, YouTube sa cosa si ascolta e migliora i consigli.
    pub report_to_youtube: bool,
    /// Salta pubblicità e chiacchiere segnalate dagli altri nei podcast.
    pub sponsor: bool,
    /// Anche nei brani, comprese le parti senza musica dei video.
    pub sponsor_music: bool,
    pub accounts: Vec<Account>,
    pub rules: Rules,
    pub discord: discord::Options,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            pause_history: false,
            min_seconds: 30,
            report_to_youtube: true,
            sponsor: false,
            sponsor_music: false,
            accounts: Vec::new(),
            rules: Default::default(),
            discord: Default::default(),
        }
    }
}

enum Message {
    Player(Box<Event>),
    Options(Box<Options>),
    Segments(String, Vec<Segment>),
    /// Dove raccontare l'ascolto numero tale, e in che formato.
    Tracking(u64, Box<Tracking>, u32),
    /// La foto dell'artista, per Discord.
    Artist(String, Option<String>),
}

/// Registra gli ascolti: chi lo usa non deve chiamare `record_play` per conto suo.
pub struct Listening(Sender<Message>);

struct Core {
    messages: Sender<Message>,
    player: Player,
    data: Data,
    youtube: YouTube,
    options: Options,
    reporter: Reporter,
    /// Il numero dell'ascolto in corso: una risposta per quello di prima non serve più.
    turn: Arc<AtomicU64>,
    scrobbler: Arc<Scrobbler>,
    discord: Discord,
    sponsor: Arc<Sponsor>,
    segments: (String, Vec<Segment>),
    artist: (String, Option<String>),
    state: Arc<State>,
    last_song: Option<String>,
}

impl Listening {
    pub fn new(
        player: Player,
        youtube: YouTube,
        data: Data,
        scrobbler: Arc<Scrobbler>,
        discord: Discord,
        sponsor: Arc<Sponsor>,
        options: Options,
    ) -> Self {
        let (messages, receiver) = channel();
        let events = player.subscribe();
        let forward = messages.clone();
        std::thread::spawn(move || {
            events
                .into_iter()
                .all(|e| forward.send(Message::Player(Box::new(e))).is_ok())
        });
        let mut core = Core {
            messages: messages.clone(),
            state: player.state(),
            reporter: Reporter::new(youtube.clone()),
            turn: Default::default(),
            player,
            data,
            youtube,
            options: Options::default(),
            scrobbler,
            discord,
            sponsor,
            segments: Default::default(),
            artist: Default::default(),
            last_song: None,
        };
        core.set_options(options);
        std::thread::Builder::new()
            .name("kalulu-ascolti".into())
            .spawn(move || core.run(&receiver))
            .expect("impossibile creare un thread");
        Self(messages)
    }

    pub fn set_options(&self, options: Options) {
        self.0.send(Message::Options(Box::new(options))).ok();
    }
}

impl Core {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = if self.state.playing {
                messages.recv_timeout(TICK)
            } else {
                messages.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match message {
                Ok(message) => self.on(message),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn set_options(&mut self, options: Options) {
        self.scrobbler
            .set_accounts(options.accounts.clone(), options.rules);
        self.discord.set_options(options.discord.clone());
        self.options = options;
        self.show();
    }

    fn on(&mut self, message: Message) {
        match message {
            Message::Options(options) => {
                self.set_options(*options);
                if let Some(song) = self.state.song.clone() {
                    self.look_up(&song);
                }
            }
            Message::Segments(id, segments) => self.segments = (id, segments),
            Message::Tracking(turn, tracking, itag) => {
                // Non dal profilo dell'audio: questi li ha dati il client web, con l'account.
                if turn == self.turn.load(Relaxed) && self.reports() {
                    self.reporter.start(*tracking, "", itag, None, self.player.position().ms);
                }
            }
            Message::Artist(id, photo) => {
                self.artist = (id, photo);
                self.show();
            }
            Message::Player(event) => self.on_player(*event),
        }
    }

    fn on_player(&mut self, event: Event) {
        match event {
            Event::State(state) => {
                let changed = (state.status != self.state.status) || state.song != self.state.song;
                self.state = state;
                if changed {
                    self.scrobbler
                        .update(self.state.song.as_ref(), self.sounds(), false);
                    self.show();
                    self.sample();
                }
            }
            Event::Started {
                song, itag, ..
            } => {
                let again =
                    self.last_song.as_ref() == Some(&song.id) && self.state.repeat != Repeat::Off;
                self.last_song = Some(song.id.clone());
                self.scrobbler.update(Some(&song), true, again);
                self.tell_youtube(&song, itag);
                self.look_up(&song);
            }
            Event::Listened {
                song,
                started,
                heard_ms,
                ..
            } => {
                self.turn.fetch_add(1, Relaxed);
                self.reporter.finish(None);
                if !self.options.pause_history
                    && heard_ms >= u64::from(self.options.min_seconds) * 1000
                {
                    let at = started
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| d.as_millis() as i64);
                    self.data.record_play(&song, at, heard_ms, None).ok();
                }
            }
            Event::Dj => {}
        }
    }

    /// Si può dire a YouTube che cosa si ascolta.
    fn reports(&self) -> bool {
        self.options.report_to_youtube && !self.options.pause_history && self.youtube.is_authenticated()
    }

    /// Il brano va nella cronologia di YouTube Music, da qualunque parte arrivi l'audio: rete, cache o scaricati.
    fn tell_youtube(&self, song: &Song, itag: u32) {
        let turn = self.turn.fetch_add(1, Relaxed) + 1;
        if !self.reports() || kalulu_youtube::elsewhere::is_unknown(&song.id) {
            return;
        }
        let (youtube, messages, now, id) = (self.youtube.clone(), self.messages.clone(), self.turn.clone(), song.id.clone());
        let itag = if itag == 0 { USUAL_FORMAT } else { itag };
        std::thread::spawn(move || {
            for wait in ASK_AFTER {
                std::thread::sleep(wait);
                if now.load(Relaxed) != turn {
                    return;
                }
                match youtube.tracking(&id) {
                    Ok(tracking) => {
                        messages.send(Message::Tracking(turn, tracking.into(), itag)).ok();
                        return;
                    }
                    Err(e) => {
                        eprintln!("cronologia di YouTube, {id}: {e}");
                        if !e.is_network() {
                            return;
                        }
                    }
                }
            }
        });
    }

    fn sounds(&self) -> bool {
        self.state.playing && self.state.status == Status::Playing
    }

    /// Cerca quello che serve sapere del brano, senza fermare il resto.
    fn look_up(&self, song: &Song) {
        if self.options.sponsor && self.segments.0 != song.id && !kalulu_youtube::elsewhere::is_unknown(&song.id) {
            let (sponsor, messages, music, song) = (
                self.sponsor.clone(),
                self.messages.clone(),
                self.options.sponsor_music,
                song.clone(),
            );
            std::thread::spawn(move || {
                let segments = sponsor.segments(&song, music);
                messages.send(Message::Segments(song.id, segments)).ok();
            });
        }
        let discord = &self.options.discord;
        let artist = song.artists.first().and_then(|a| a.id.clone());
        if let Some(artist) =
            artist.filter(|a| !kalulu_youtube::elsewhere::is_chinese(a) && discord.enabled && discord.artist_icon && self.artist.0 != *a)
        {
            let (youtube, messages) = (self.youtube.clone(), self.messages.clone());
            std::thread::spawn(move || {
                let photo = youtube.artist(&artist).ok().and_then(|a| a.thumbnail);
                messages.send(Message::Artist(artist, photo)).ok();
            });
        }
    }

    fn sample(&mut self) {
        self.reporter
            .sample(self.player.position().ms, self.sounds(), self.state.speed);
    }

    fn tick(&mut self) {
        self.sample();
        let position = self.player.position();
        let here = self
            .state
            .song
            .as_ref()
            .is_some_and(|s| s.id == self.segments.0);
        // In una stanza la posizione la decide chi guida.
        if self.options.sponsor && here && !self.state.locked && self.sounds() {
            let duration = Some(position.duration_ms).filter(|d| *d > 0);
            if let Some(to) = skip_target(&self.segments.1, position.ms, duration) {
                self.player.seek(to);
            }
        }
    }

    fn show(&self) {
        let playing = self
            .state
            .song
            .clone()
            .filter(|_| self.options.discord.enabled)
            .map(|song| {
                let mine = song.artists.first().and_then(|a| a.id.as_ref()) == Some(&self.artist.0);
                let position = self.player.position();
                discord::Playing {
                    artist_icon: self.artist.1.clone().filter(|_| mine),
                    song,
                    position_ms: position.ms,
                    duration_ms: Some(position.duration_ms).filter(|d| *d > 0),
                    speed: self.state.speed,
                    playing: self.state.playing,
                    loading: matches!(
                        self.state.status,
                        Status::Loading | Status::Buffering | Status::Reconnecting
                    ),
                }
            });
        self.discord.update(playing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_player::cache::Meta;
    use kalulu_player::library::{Body, Library, More, OpenError, Opened};
    use kalulu_player::{Settings, Silent};
    use kalulu_youtube::Locale;
    use std::collections::HashSet;
    use std::path::PathBuf;

    /// Un silenzio lungo quanto dice il codice.
    struct Shelf(PathBuf);

    impl Library for Shelf {
        fn open(&self, song: &Song, _: &HashSet<String>) -> Result<Opened, OpenError> {
            let path = self.0.join(&song.id);
            let len = song.id[1..].parse::<u32>().unwrap() * 8000;
            let mut wav = b"RIFF".to_vec();
            wav.extend((36 + len).to_le_bytes());
            wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data");
            wav.extend(len.to_le_bytes());
            wav.resize(wav.len() + len as usize, 128);
            std::fs::write(&path, wav).unwrap();
            Ok(Opened {
                meta: Meta::default(),
                body: Body::File(path),
            })
        }
        fn radio(&self, _: &Song) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn radio_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
        fn list_more(&self, _: &str) -> Result<More, OpenError> {
            Err(OpenError::Network)
        }
    }

    #[test]
    fn ascolti_e_pezzi_saltati() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Arc::new(Shelf(dir.path().into()));
        let settings = Settings {
            autoplay: false,
            ..Default::default()
        };
        let player = Player::new(shelf, Box::new(Silent::new(1.0, false)), settings);
        let data = Data::in_memory().unwrap();
        let youtube = YouTube::new(Locale::system(), None);
        let scrobbler = Arc::new(Scrobbler::new(data.clone(), Default::default()).0);
        let options = Options {
            min_seconds: 1,
            sponsor: true,
            ..Default::default()
        };
        let listening = Listening::new(
            player.clone(),
            youtube,
            data.clone(),
            scrobbler,
            Discord::new().0,
            Arc::new(Sponsor::default()),
            options.clone(),
        );
        // Per un codice così non si chiede niente a SponsorBlock: i pezzi si danno a mano.
        let song = |id: &str| Song {
            id: id.into(),
            title: id.into(),
            ..Default::default()
        };
        player.play(vec![song("a60"), song("b60")], 0, None);
        std::thread::sleep(Duration::from_millis(700));
        listening
            .0
            .send(Message::Segments(
                "a60".into(),
                vec![Segment {
                    start_ms: 0,
                    end_ms: 40_000,
                }],
            ))
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        assert!(player.position().ms >= 40_000, "{:?}", player.position());
        player.next();
        std::thread::sleep(Duration::from_millis(500));
        let history = data.history("", 10, 0).unwrap();
        assert_eq!(
            history
                .iter()
                .map(|h| h.song.id.as_str())
                .collect::<Vec<_>>(),
            ["a60"]
        );
        assert!(
            (1000..5000).contains(&history[0].heard_ms),
            "{}",
            history[0].heard_ms
        );
        listening.set_options(Options {
            pause_history: true,
            ..options
        });
        std::thread::sleep(Duration::from_millis(1500));
        player.stop();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(data.history("", 10, 0).unwrap().len(), 1);
    }
}
