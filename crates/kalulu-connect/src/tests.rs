//! Due dispositivi veri che si parlano, solo dentro a questo computer.

use crate::discovery::Found;
use crate::*;
use std::time::Instant;

#[derive(Default)]
struct Fake {
    playback: Playback,
    blocked: bool,
}

/// Un player che ubbidisce subito.
#[derive(Clone, Default)]
struct Deck(Arc<Mutex<Fake>>);

impl Port for Deck {
    fn snapshot(&mut self) -> Playback {
        self.0.lock().unwrap().playback.clone()
    }
    fn apply(&mut self, wanted: &Playback, _: Change) {
        let mut deck = self.0.lock().unwrap();
        deck.playback = Playback {
            ready: true,
            ..wanted.clone()
        };
    }
    fn set_playing(&mut self, playing: bool) {
        self.0.lock().unwrap().playback.playing = playing;
    }
    fn is_blocked(&self) -> bool {
        self.0.lock().unwrap().blocked
    }
}

struct Device {
    connect: Connect,
    deck: Deck,
    dir: tempfile::TempDir,
}

fn device(account: Account) -> Device {
    let dir = tempfile::tempdir().unwrap();
    let deck = Deck::default();
    let connect = start(&deck, &dir, account);
    connect.set_enabled(true);
    let device = Device { connect, deck, dir };
    device.wait("acceso", |s| s.port != 0);
    device
}

fn start(deck: &Deck, dir: &tempfile::TempDir, account: Account) -> Connect {
    let file = dir.path().join("connect.json");
    Connect::with(Box::new(deck.clone()), file, account, false)
}

fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl Device {
    fn wait(&self, what: &str, done: impl Fn(&State) -> bool) {
        until(what, || done(&self.connect.state()));
    }

    fn dial(&self, other: &Self) {
        let address = format!("127.0.0.1:{}", other.connect.state().port);
        assert!(self.connect.connect_to(&address));
    }

    fn id(&self) -> String {
        self.connect.state().id.clone()
    }

    fn is_linked(&self) -> bool {
        let state = self.connect.state();
        state.peers.iter().any(|p| p.state == PeerState::Connected)
    }

    fn play(&self, songs: &str) {
        let list: Vec<Track> = songs.split(' ').map(track).collect();
        let command = Command {
            songs: list,
            index: 0,
            ..Command::new(Action::ReplaceQueue)
        };
        let mut deck = self.deck.0.lock().unwrap();
        deck.playback = playback::reduce(&deck.playback, &command).unwrap().0;
        deck.playback.ready = true;
    }

    fn now(&self) -> Playback {
        self.deck.0.lock().unwrap().playback.clone()
    }
}

fn track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: id.into(),
        duration: Some(200),
        ..Default::default()
    }
}

fn song_of(playback: &Playback) -> String {
    let song = playback.queue.current();
    song.map(|t| t.id.clone()).unwrap_or_default()
}

/// Due dispositivi già abbinati e collegati.
fn pair(a: &Device, b: &Device) {
    a.dial(b);
    a.wait("codice", |s| !s.requests.is_empty());
    b.wait("codice", |s| !s.requests.is_empty());
    let (ra, rb) = (a.connect.state(), b.connect.state());
    assert_eq!(ra.requests[0].code, rb.requests[0].code);
    a.connect.answer(ra.requests[0].id, true);
    a.wait("aspetta l'altro", |s| {
        s.requests.iter().all(|r| !r.needs_answer)
    });
    assert!(!a.is_linked() && !b.is_linked());
    b.connect.answer(rb.requests[0].id, true);
    until("collegati", || a.is_linked() && b.is_linked());
}

#[test]
fn si_abbinano_e_si_ritrovano() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    a.wait("abbinato", |s| s.paired.len() == 1);
    assert!(a.connect.state().requests.is_empty());
    // Spento e riacceso, si riconoscono senza chiedere niente.
    let port = b.connect.state().port;
    b.connect.set_enabled(false);
    until("scollegati", || !a.is_linked());
    b.connect.set_port(port);
    b.connect.set_enabled(true);
    b.wait("acceso", |s| s.port == port);
    a.dial(&b);
    until("ricollegati", || a.is_linked() && b.is_linked());
    assert!(a.connect.state().requests.is_empty());
    // Dimenticato da una parte, l'altra deve abbinarsi di nuovo.
    b.connect.forget(&a.id());
    until("dimenticato", || {
        !a.is_linked() && b.connect.state().paired.is_empty()
    });
    a.dial(&b);
    b.wait("codice", |s| !s.requests.is_empty());
}

#[test]
fn dire_di_no_non_salva_niente() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    a.dial(&b);
    a.wait("codice", |s| !s.requests.is_empty());
    b.wait("codice", |s| !s.requests.is_empty());
    a.connect.answer(a.connect.state().requests[0].id, true);
    b.connect.answer(b.connect.state().requests[0].id, false);
    a.wait("rifiutato", |s| s.requests.is_empty() && s.direct_failed);
    assert!(a.connect.state().paired.is_empty() && b.connect.state().paired.is_empty());
}

#[test]
fn account_diversi_si_abbinano_col_codice() {
    let known = |id: &str| Account::Known(id.into());
    for (left, right) in [
        (known("anna"), known("luca")),
        (known("anna"), Account::Anonymous),
        (Account::Unresolved, Account::Anonymous),
    ] {
        let (a, b) = (device(left), device(right));
        pair(&a, &b);
        // Entrare con un account non deve staccare né far dimenticare niente.
        b.connect.set_account(known("sara"));
        std::thread::sleep(Duration::from_millis(100));
        assert!(a.is_linked() && b.is_linked() && b.connect.state().paired.len() == 1);
    }
}

/// Un indirizzo morto davanti a quello buono, come quello della SIM.
#[test]
fn se_un_indirizzo_non_risponde_prova_gli_altri() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    let found = |host: &str, port| Found { service: "s".into(), device_id: b.id(), name: "B".into(), host: host.into(), port, ..Default::default() };
    let list = [found("127.0.0.1", 1), found("127.0.0.1", b.connect.state().port)];
    a.connect.act(move |core| list.into_iter().for_each(|f| core.found(f)));
    a.wait("trovato", |s| s.peers.len() == 1);
    a.connect.pair(&b.id());
    a.wait("codice", |s| !s.requests.is_empty());
    // Se non risponde nessuno, si vede.
    let c = device(Account::Anonymous);
    let dead = Found { device_id: "morto".into(), host: "127.0.0.1".into(), port: 1, service: "m".into(), ..Default::default() };
    c.connect.act(move |core| core.found(dead));
    c.connect.pair("morto");
    c.wait("non risponde", |s| s.peers.iter().any(|p| p.state == PeerState::Failed));
}

/// Prova a mano col telefono vero: `KALULU_TELEFONO=192.168.1.3:41879 cargo test -p kalulu-connect col_telefono -- --ignored --nocapture`
#[test]
#[ignore = "serve un telefono acceso"]
fn col_telefono() {
    let a = device(Account::Known("prova".into()));
    assert!(a.connect.connect_to(&std::env::var("KALULU_TELEFONO").unwrap()));
    let start = Instant::now();
    let mut last = String::new();
    while start.elapsed() < Duration::from_secs(50) {
        let s = a.connect.state();
        let deck = a.now();
        let now = format!("suona «{}» {} {:?} codici {:?} fallito {}", song_of(&deck), deck.playing, s.peers.iter().map(|p| (&p.name, p.state)).collect::<Vec<_>>(), s.requests.iter().map(|r| (&r.code, r.needs_answer)).collect::<Vec<_>>(), s.direct_failed);
        if now != last {
            println!("{:.1}s {now}", start.elapsed().as_secs_f32());
            last = now;
        }
        if let Some(r) = s.requests.iter().find(|r| r.needs_answer) {
            a.connect.answer(r.id, true);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn due_collegamenti_insieme_diventano_uno() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    let live = |d: &Device| {
        d.connect
            .state()
            .peers
            .iter()
            .filter(|p| p.state == PeerState::Connected)
            .count()
    };
    b.dial(&a);
    std::thread::sleep(Duration::from_millis(300));
    until("uno solo", || live(&a) == 1 && live(&b) == 1);
    assert!(a.connect.state().requests.is_empty() && b.connect.state().requests.is_empty());
}

#[test]
fn la_musica_si_sposta_e_si_comanda_da_lontano() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    a.play("uno due tre");
    a.deck.0.lock().unwrap().playback.position_ms = 42_000;
    let target = b.id();
    // I dati del dispositivo arrivano un attimo dopo il collegamento.
    until("spostata", || {
        a.connect.play_on(&target);
        std::thread::sleep(Duration::from_millis(50));
        b.now().playing
    });
    assert_eq!(song_of(&b.now()), "uno");
    assert!(b.now().position_ms >= 42_000);
    assert!(!a.now().playing);
    a.wait("segue", |s| {
        s.playback.following && !s.playback.waiting && s.playback.playback.is_some()
    });
    assert!(a.connect.position_ms().unwrap() >= 42_000);

    assert!(a.connect.command(Command::new(Action::Next)));
    until("prossimo", || song_of(&b.now()) == "due");
    assert!(a.connect.command(Command::seek(9_000)));
    until("punto", || b.now().position_ms == 9_000);
    assert!(a.connect.command(Command::volume(0.25)));
    until("volume", || b.now().volume == 0.25);
    assert!(a.connect.command(Command::pause()));
    until("pausa", || !b.now().playing);
    let seen = |s: &State| s.playback.playback.clone().unwrap_or_default();
    a.wait("vede la pausa", |s| {
        !seen(s).playing && seen(s).volume == 0.25
    });

    // Un cambio fatto su chi suona arriva a chi comanda.
    b.play("altro");
    a.wait("coda nuova", |s| song_of(&seen(s)) == "altro");
    // Chi suona non manda i suoi comandi a nessuno.
    assert!(!b.connect.command(Command::new(Action::Next)));

    a.connect.play_here();
    until("tornata", || a.now().playing && !b.now().playing);
    assert_eq!(song_of(&a.now()), "altro");
    a.wait("finito", |s| s.playback.target.is_none());
    b.wait("finito", |s| s.playback.target.is_none());
}

#[test]
fn perso_chi_suona_la_coda_resta_qui_in_pausa() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    a.play("uno due");
    let target = b.id();
    until("spostata", || {
        a.connect.play_on(&target);
        std::thread::sleep(Duration::from_millis(50));
        b.now().playing
    });
    a.connect.command(Command::new(Action::Next));
    let song = |s: &State| s.playback.playback.as_deref().map(song_of);
    a.wait("prossimo", |s| song(s).as_deref() == Some("due"));
    b.connect.set_enabled(false);
    a.wait("perso", |s| s.playback.target.is_none());
    until("coda", || song_of(&a.now()) == "due" && !a.now().playing);
    assert!(b.now().playing);
}

#[test]
fn i_file_del_computer_e_le_stanze_non_si_spostano() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    a.play("local_1 due");
    let target = b.id();
    until("rifiutata", || {
        a.connect.play_on(&target);
        std::thread::sleep(Duration::from_millis(50));
        a.connect.state().playback.error == Some(SyncError::UnshareableQueue)
    });
    a.play("uno");
    a.deck.0.lock().unwrap().blocked = true;
    a.connect.play_on(&target);
    a.wait("bloccata", |s| {
        s.playback.error == Some(SyncError::NotAllowed)
    });
    assert!(a.now().playing && !b.now().playing);
}

#[test]
fn il_dispositivo_scelto_prende_la_musica_da_solo() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    a.connect.set_default(Some(b.id()));
    let song = kalulu_youtube::pages::Song {
        id: "uno".into(),
        ..Default::default()
    };
    until("partita di là", || {
        a.connect
            .command(Command::play(std::slice::from_ref(&song), 0, None, false))
            || a.connect.state().playback.following
    });
    until("suona", || song_of(&b.now()) == "uno" && b.now().playing);
}

#[test]
fn il_codice_e_gli_abbinamenti_restano_sul_disco() {
    let (a, b) = (device(Account::Anonymous), device(Account::Anonymous));
    pair(&a, &b);
    let id = a.id();
    let Device { connect, deck, dir } = a;
    drop(connect);
    let connect = start(&deck, &dir, Account::Anonymous);
    until("riacceso", || connect.state().port != 0);
    assert_eq!(connect.state().id, id);
    assert_eq!(connect.state().paired.len(), 1);
}

#[test]
fn chi_non_segue_le_regole_viene_chiuso() {
    use tungstenite::Message;
    let a = device(Account::Anonymous);
    let url = format!("ws://127.0.0.1:{}/connect", a.connect.state().port);
    let bad = [
        "ciao",
        r#"{"type":"ping","payload":"{}","version":2}"#,
        r#"{"type":"hello","payload":"{}","version":2}"#,
        r#"{"type":"hello_commit","payload":"{}","version":1}"#,
    ];
    for text in bad {
        let (mut socket, _) = tungstenite::connect(&url).unwrap();
        let first = socket.read().unwrap().to_string();
        assert!(first.contains("hello_commit"), "{first}");
        socket.send(Message::text(text)).unwrap();
        loop {
            match socket.read() {
                Ok(Message::Text(_)) => panic!("ha risposto a {text}"),
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => {}
            }
        }
    }
    let other = url.replace("/connect", "/altro");
    assert!(tungstenite::connect(other).is_err());
    assert!(a.connect.state().paired.is_empty());
}

/// Un player vero, senza rete e senza suono.
#[test]
fn il_player_prende_la_coda_di_un_altro() {
    use kalulu_player::library::{Library, More, OpenError, Opened};
    struct Empty;
    impl Library for Empty {
        fn open(
            &self,
            _: &Song,
            _: &std::collections::HashSet<String>,
        ) -> Result<Opened, OpenError> {
            Err(OpenError::Refused("niente".into()))
        }
        fn radio(&self, _: &Song) -> Result<More, OpenError> {
            Ok(More::default())
        }
        fn radio_more(&self, _: &str) -> Result<More, OpenError> {
            Ok(More::default())
        }
        fn list_more(&self, _: &str) -> Result<More, OpenError> {
            Ok(More::default())
        }
    }
    use kalulu_youtube::pages::Song;
    let settings = kalulu_player::Settings {
        skip_on_error: false,
        ..Default::default()
    };
    let output = kalulu_player::Silent::new(1.0, false);
    let player = Player::new(Arc::new(Empty), Box::new(output), settings);
    let mut port = port::PlayerPort::new(player);
    let mut wanted = Playback::default();
    let play = Command {
        songs: vec![track("a"), track("b"), track("c")],
        index: 1,
        start_playing: Some(false),
        ..Command::new(Action::ReplaceQueue)
    };
    wanted = playback::reduce(&wanted, &play).unwrap().0;
    wanted = playback::reduce(&wanted, &Command::new(Action::Shuffle))
        .unwrap()
        .0;
    (wanted.volume, wanted.speed, wanted.repeat_mode) = (0.5, 1.25, RepeatMode::All);
    port.apply(
        &wanted,
        Change {
            track: true,
            seek: true,
        },
    );
    let now = port.snapshot();
    assert!(
        now.queue.is_same(&wanted.queue) && now.queue.current_index == wanted.queue.current_index
    );
    assert_eq!(
        (now.volume, now.speed, now.repeat_mode),
        (0.5, 1.25, RepeatMode::All)
    );
    assert!(now.is_valid() && !now.playing);
}
