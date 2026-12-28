//! Controllo dal desktop: tasti multimediali, pannelli e schermata di blocco, con MPRIS.

use kalulu_lang::tr;
use crate::player::{Event, Player, Repeat, State, Status};
use kalulu_youtube::pages::Song;
use std::collections::HashMap;
use zbus::blocking::Connection;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};
use zbus::fdo::RequestNameFlags;
use zbus::{fdo, interface};

const PATH: &str = "/org/mpris/MediaPlayer2";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";

struct Root {
    raise: Box<dyn Fn() + Send + Sync>,
    quit: Box<dyn Fn() + Send + Sync>,
}

#[interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {
        (self.raise)();
    }

    fn quit(&self) {
        (self.quit)();
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Kalulu"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        "kalulu"
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Remote(Player);

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Remote {
    fn next(&self) {
        self.0.next();
    }

    fn previous(&self) {
        self.0.previous();
    }

    fn pause(&self) {
        self.0.pause();
    }

    fn play_pause(&self) {
        self.0.toggle();
    }

    fn stop(&self) {
        self.0.pause();
    }

    fn play(&self) {
        self.0.resume();
    }

    async fn seek(
        &self,
        offset: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let now = self.0.position();
        let to = (now.ms as i64 + offset / 1000).max(0) as u64;
        if now.duration_ms > 0 && to >= now.duration_ms {
            self.0.next();
            return Ok(());
        }
        self.0.seek(to);
        Ok(Self::seeked(&emitter, to as i64 * 1000).await?)
    }

    async fn set_position(
        &self,
        track: ObjectPath<'_>,
        position: i64,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let state = self.0.state();
        // La richiesta può riguardare un brano già passato.
        if track.as_str() != track_path(&state)
            || position < 0
            || position as u64 / 1000 > state.duration_ms
        {
            return Ok(());
        }
        self.0.seek(position as u64 / 1000);
        Ok(Self::seeked(&emitter, position).await?)
    }

    fn open_uri(&self, _uri: String) -> fdo::Result<()> {
        Err(fdo::Error::NotSupported(
            tr("Kalulu doesn't open addresses from here").into(),
        ))
    }

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &str {
        playback_status(&self.0.state())
    }

    #[zbus(property)]
    fn loop_status(&self) -> &str {
        match self.0.state().repeat {
            Repeat::Off => "None",
            Repeat::All => "Playlist",
            Repeat::One => "Track",
        }
    }

    #[zbus(property)]
    fn set_loop_status(&self, value: String) {
        self.0.set_repeat(match value.as_str() {
            "Track" => Repeat::One,
            "Playlist" => Repeat::All,
            _ => Repeat::Off,
        });
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.0.state().queue.is_shuffled()
    }

    #[zbus(property)]
    fn set_shuffle(&self, value: bool) {
        if value != self.shuffle() {
            self.0.toggle_shuffle();
        }
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.0
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        f64::from(self.0.state().volume)
    }

    #[zbus(property)]
    fn set_volume(&self, value: f64) {
        self.0.set_volume(value as f32);
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        self.0.position().ms as i64 * 1000
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, OwnedValue> {
        metadata(&self.0.state())
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        !self.0.state().queue.is_empty()
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        !self.0.state().queue.is_empty()
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        !self.0.state().queue.is_empty()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        !self.0.state().queue.is_empty()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.0.state().song.is_some()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}

fn playback_status(state: &State) -> &'static str {
    match state.status {
        Status::Stopped => "Stopped",
        _ if state.playing => "Playing",
        _ => "Paused",
    }
}

fn track_path(state: &State) -> String {
    state.queue.current().map_or_else(
        || NO_TRACK.into(),
        |e| format!("/io/kalulu/brano/{}", e.key),
    )
}

fn metadata(state: &State) -> HashMap<String, OwnedValue> {
    let mut map = HashMap::new();
    let mut put = |key: &str, value: Value| {
        if let Ok(value) = value.try_to_owned() {
            map.insert(key.to_owned(), value);
        }
    };
    if let Ok(path) = ObjectPath::try_from(track_path(state)) {
        put("mpris:trackid", path.into());
    }
    let Some(song) = &state.song else { return map };
    put("mpris:length", (state.duration_ms as i64 * 1000).into());
    put("xesam:title", song.title.as_str().into());
    put("xesam:artist", artists(song).into());
    if let Some(album) = &song.album {
        put("xesam:album", album.name.as_str().into());
    }
    if let Some(cover) = &song.thumbnail {
        put("mpris:artUrl", cover.as_str().into());
    }
    if let Some(page) = kalulu_youtube::elsewhere::song_page(&song.id) {
        put("xesam:url", page.into());
    }
    map
}

fn artists(song: &Song) -> Vec<String> {
    song.artists.iter().map(|a| a.name.clone()).collect()
}

/// Lasciandolo cadere Kalulu sparisce dai controlli del desktop.
pub struct Mpris {
    _connection: Connection,
}

impl Mpris {
    pub fn start(
        player: Player,
        raise: impl Fn() + Send + Sync + 'static,
        quit: impl Fn() + Send + Sync + 'static,
    ) -> zbus::Result<Self> {
        let events = player.subscribe();
        let connection = zbus::blocking::connection::Builder::session()?
            .serve_at(
                PATH,
                Root {
                    raise: Box::new(raise),
                    quit: Box::new(quit),
                },
            )?
            .serve_at(PATH, Remote(player.clone()))?
            .build()?;
        // Un'altra copia aperta prende un nome con il suo numero, come chiede lo standard.
        let name = "org.mpris.MediaPlayer2.kalulu";
        // Di suo zbus lascia che chi arriva dopo si prenda il nome: chiusa quella copia, i tasti non troverebbero più nessuno.
        let ours = RequestNameFlags::DoNotQueue;
        if connection.request_name_with_flags(name, ours.into()).is_err() {
            connection.request_name_with_flags(format!("{name}.instance{}", std::process::id()), ours.into())?;
        }
        let remote = connection.object_server().interface::<_, Remote>(PATH)?;
        std::thread::Builder::new()
            .name("kalulu-mpris".into())
            .spawn(move || {
                let mut old = player.state();
                for event in events {
                    let Event::State(new) = event else { continue };
                    let emitter = remote.signal_emitter();
                    let result = zbus::block_on(async {
                        let it = remote.get();
                        if playback_status(&old) != playback_status(&new) {
                            it.playback_status_changed(emitter).await?;
                        }
                        if old.song != new.song
                            || old.duration_ms != new.duration_ms
                            || track_path(&old) != track_path(&new)
                        {
                            it.metadata_changed(emitter).await?;
                        }
                        if old.repeat != new.repeat {
                            it.loop_status_changed(emitter).await?;
                        }
                        if old.queue.is_shuffled() != new.queue.is_shuffled() {
                            it.shuffle_changed(emitter).await?;
                        }
                        if old.volume != new.volume {
                            it.volume_changed(emitter).await?;
                        }
                        if old.queue.is_empty() != new.queue.is_empty() {
                            it.can_go_next_changed(emitter).await?;
                            it.can_go_previous_changed(emitter).await?;
                            it.can_play_changed(emitter).await?;
                            it.can_pause_changed(emitter).await?;
                            it.can_seek_changed(emitter).await?;
                        }
                        zbus::Result::Ok(())
                    });
                    // Un avviso perso non deve far tacere i prossimi.
                    if let Err(e) = result {
                        eprintln!("mpris: {e}");
                    }
                    old = new;
                }
            })?;
        Ok(Self {
            _connection: connection,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Queue;
    use kalulu_youtube::pages::ArtistRef;
    use std::sync::Arc;

    #[test]
    fn racconta_il_brano() {
        let artists = vec![ArtistRef {
            id: None,
            name: "Lucio".into(),
        }];
        let song = Song {
            id: "abc".into(),
            title: "Title".into(),
            artists,
            ..Default::default()
        };
        let mut queue = Queue::default();
        queue.set(vec![song.clone()], 0);
        let state = State {
            song: Some(song),
            queue: Arc::new(queue),
            duration_ms: 2000,
            playing: true,
            status: Status::Loading,
            ..Default::default()
        };
        let map = metadata(&state);
        assert_eq!(i64::try_from(&map["mpris:length"]).unwrap(), 2_000_000);
        assert_eq!(<&str>::try_from(&map["xesam:title"]).unwrap(), "Title");
        assert_eq!(playback_status(&state), "Playing");
        assert_eq!(metadata(&State::default()).len(), 1);
        assert_eq!(playback_status(&State::default()), "Stopped");
    }
}
