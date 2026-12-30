//! I tasti, con l'app vera e la finestra finta: arrivano sempre a Kalulu, e i comandi del computer non si perdono.
//! Va lanciato con le cartelle XDG in un posto di prova, dentro a `dbus-run-session`.

mod palco;

use kalulu_app::{App, Catalog, Mix, Nav, Page, Player};
use kalulu_data::{Data, LocalAudio};
use kalulu_youtube::pages::Song;
use palco::Stage;
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, SharedString};
use std::path::PathBuf;
use std::process::Command;

const SECONDS: u32 = 60;

fn fill() -> String {
    let folder = PathBuf::from(std::env::var_os("XDG_DATA_HOME").expect("XDG_DATA_HOME")).join("kalulu");
    std::fs::create_dir_all(&folder).unwrap();
    let data = Data::open(&folder.join("kalulu.db")).unwrap();
    let path = folder.join("brano.wav");
    let size = 8_000 * SECONDS * 2;
    let mut wav = [b"RIFF".as_slice(), &(36 + size).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &8_000u32.to_le_bytes(), &16_000u32.to_le_bytes(), &[2, 0, 16, 0], b"data", &size.to_le_bytes()].concat();
    wav.resize(wav.len() + size as usize, 0);
    std::fs::write(&path, wav).unwrap();
    let song = Song { id: "local_0".into(), title: "Brano".into(), duration: Some(SECONDS), ..Default::default() };
    let audio = LocalAudio { path, mime_type: "audio/wav".into(), bitrate: 128_000, duration_ms: u64::from(SECONDS) * 1000, loudness_db: None };
    data.set_local(&song, &audio).unwrap();
    data.create_playlist("Mia", &[song]).unwrap()
}

/// Come sullo schermo vero: passa il tempo e si disegna, se no le pagine nuove non nascono.
fn settle(stage: &Stage, ms: u64) {
    for _ in 0..ms.div_ceil(50) {
        stage.pixels();
        stage.rest(20);
    }
}

struct Hands<'a>(&'a Stage, &'a App);

impl Hands<'_> {
    fn down(&self, key: impl Into<SharedString>) {
        self.0.window.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    }
    fn up(&self, key: impl Into<SharedString>) {
        self.0.window.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }
    fn tap(&self, key: impl Into<SharedString>) {
        let key = key.into();
        self.down(key.clone());
        self.up(key);
        settle(self.0, 150);
    }
    fn with(&self, held: &[Key], key: impl Into<SharedString>) {
        held.iter().for_each(|k| self.down(*k));
        self.tap(key);
        held.iter().for_each(|k| self.up(*k));
    }
    fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        self.0.window.dispatch_event(WindowEvent::PointerMoved { position });
        self.0.window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        self.0.window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        settle(self.0, 200);
    }
    /// Lo spazio ferma o fa ripartire la musica.
    fn space(&self, when: &str) {
        let player = self.1.global::<Player>();
        let before = player.get_playing();
        self.down(" ");
        self.up(" ");
        self.0.wait(&format!("spazio {when}"), 5, || player.get_playing() != before);
    }
}

fn out(program: &str, arguments: &[&str]) -> String {
    let done = Command::new(program).args(arguments).output().unwrap();
    String::from_utf8_lossy(&done.stdout).trim().to_owned() + String::from_utf8_lossy(&done.stderr).trim()
}

#[test]
#[ignore = "usa l'audio e un bus di prova"]
fn keys_always_reach_kalulu() {
    let list = fill();
    let (app, stage) = palco::open();
    let (nav, player, catalog) = (app.global::<Nav>(), app.global::<Player>(), app.global::<Catalog>());
    let hands = Hands(&stage, &app);
    nav.set_setup(false);
    player.invoke_set_volume(0.0);
    settle(&stage, 300);

    // Il nome sul bus: chi arriva dopo non lo porta via, e i comandi del computer funzionano.
    let name = "org.mpris.MediaPlayer2.kalulu";
    let bus = ["--user", "call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName", "su", name];
    assert_eq!(out("busctl", &[&bus[..], &["6"]].concat()), "u 3", "il nome si può ancora rubare");

    // Un brano di questo computer, dalla libreria.
    stage.wait("libreria", 10, || nav.get_page() == Page::Home || nav.get_page() == Page::Library);
    let song = kalulu_app::Song { id: list.into(), title: "Mia".into(), ..Default::default() };
    nav.invoke_show(kalulu_app::Item { kind: kalulu_app::Kind::Playlist, song });
    settle(&stage, 1000);
    catalog.invoke_play(0);
    stage.wait("suona", 20, || player.get_playing());
    out("playerctl", &["-p", "kalulu", "play-pause"]);
    stage.wait("pausa dal computer", 5, || !player.get_playing());
    out("playerctl", &["-p", "kalulu", "play-pause"]);
    stage.wait("ripresa dal computer", 5, || player.get_playing());

    hands.space("appena aperta");
    hands.space("di nuovo");
    // Un rilascio che si perde non blocca il tasto.
    let before = player.get_playing();
    hands.down(" ");
    stage.wait("spazio senza rilascio", 5, || player.get_playing() != before);
    hands.space("dopo un rilascio perso");
    // Tenendolo premuto vale una volta sola.
    let before = player.get_playing();
    hands.down(" ");
    for _ in 0..5 {
        stage.window.dispatch_event(WindowEvent::KeyPressRepeated { text: " ".into() });
        settle(&stage, 60);
    }
    hands.up(" ");
    settle(&stage, 200);
    assert_ne!(player.get_playing(), before, "tenuto premuto si ripete");

    // Ctrl+F: si scrive subito, e lo spazio è uno spazio.
    hands.with(&[Key::Control], "f");
    settle(&stage, 300);
    println!("cerca {} cursore {} chiesto {}", nav.get_page() == Page::Search, catalog.get_seeking(), catalog.get_seek());
    assert!(nav.get_page() == Page::Search && catalog.get_seeking(), "il campo non ha il cursore");
    let playing = player.get_playing();
    for key in ["a", " ", "b"] {
        hands.tap(key);
    }
    assert_eq!(catalog.get_typed(), "a b");
    assert_eq!(player.get_playing(), playing);
    stage.shot("tasti-cerca");
    // Di nuovo: quello di prima è selezionato e si sovrascrive.
    hands.with(&[Key::Control], "f");
    hands.tap("c");
    assert_eq!(catalog.get_typed(), "c");
    // Un clic nel campo lo tiene, Esc lo lascia senza cambiare pagina.
    let x = 1440.0 / 2.0;
    hands.tap(Key::Escape);
    assert!(!catalog.get_seeking() && nav.get_page() == Page::Search && catalog.get_typed() == "c");
    hands.space("dopo Esc");
    hands.with(&[Key::Control], "l");
    assert!(catalog.get_seeking());
    hands.click(x, 860.0);
    assert!(!catalog.get_seeking(), "il clic fuori non lascia il campo");
    hands.space("dopo un clic fuori");

    // Dal player grande e dalle impostazioni.
    nav.set_expanded(true);
    settle(&stage, 500);
    hands.space("nel player grande");
    hands.with(&[Key::Control], "f");
    settle(&stage, 300);
    assert!(!nav.get_expanded() && catalog.get_seeking());
    // Sparendo il campo la tastiera non deve restare a nessuno.
    nav.invoke_go(Page::Home);
    settle(&stage, 300);
    hands.space("dopo che il campo è sparito");

    hands.with(&[Key::Alt, Key::Shift], "H");
    assert!(nav.get_page() == Page::Home);
    let volume = player.get_volume();
    hands.with(&[Key::Control], Key::UpArrow);
    assert!(player.get_volume() > volume);
    player.invoke_set_volume(0.0);

    // Il pilota automatico: si accende, dice che cosa fa e si salva.
    nav.invoke_go(Page::Dj);
    let mix = app.global::<Mix>();
    mix.set_autopilot(true);
    mix.set_energy(0.8);
    nav.invoke_settings_changed();
    stage.wait("pilota", 5, || !mix.get_autopilot_note().is_empty());
    settle(&stage, 600);
    stage.shot("tasti-pilota");
    let saved = std::fs::read_to_string(PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap()).join("kalulu/impostazioni.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!((&saved["autopilot"], &saved["energy"]), (&serde_json::json!(true), &serde_json::json!(0.8)));
}
