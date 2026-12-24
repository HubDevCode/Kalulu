//! La coda salvata ogni tanto, così la si ritrova anche se il programma si chiude male.

use kalulu_data::SettingsFile;
use kalulu_player::{Player, Queue, Repeat, Session};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Full {
    #[serde(flatten)]
    session: Session,
    revision: String,
}

/// La parte che cambia di continuo: riscrivere ogni volta una coda lunga sarebbe uno spreco.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Point {
    revision: String,
    position_ms: u64,
    current: Option<usize>,
    repeat: Repeat,
}

struct Files {
    full: SettingsFile<Full>,
    point: SettingsFile<Point>,
    last: Option<Full>,
    last_point: Point,
}

impl Files {
    fn new(dir: &Path) -> Self {
        Self {
            full: SettingsFile::new(dir.join("coda.json")),
            point: SettingsFile::new(dir.join("coda-punto.json")),
            last: None,
            last_point: Point::default(),
        }
    }

    fn load(&self) -> Session {
        let Full {
            mut session,
            revision,
        } = self.full.load();
        let point = self.point.load();
        // Un punto salvato per un'altra coda non vale.
        if !revision.is_empty() && point.revision == revision {
            if let Some(index) = point.current {
                session.queue.go_to(index);
            }
            (session.position_ms, session.repeat) = (point.position_ms, point.repeat);
        }
        session
    }

    fn save(&mut self, session: Session) -> std::io::Result<()> {
        let same = |a: &Session, b: &Session| {
            let shape = |q: &Queue| (q.entries().len(), q.is_shuffled());
            shape(&a.queue) == shape(&b.queue)
                && a.queue.entries() == b.queue.entries()
                && a.more == b.more
                && a.title == b.title
        };
        let point = Point {
            revision: String::new(),
            position_ms: session.position_ms,
            current: session.queue.current_index(),
            repeat: session.repeat,
        };
        let revision = match self.last.as_ref().filter(|l| same(&l.session, &session)) {
            Some(last) => last.revision.clone(),
            None => {
                let full = Full {
                    session,
                    revision: kalulu_youtube::nonce(),
                };
                self.full.save(&full)?;
                let revision = full.revision.clone();
                self.last = Some(full);
                revision
            }
        };
        let point = Point { revision, ..point };
        if point != self.last_point {
            self.point.save(&point)?;
            self.last_point = point;
        }
        Ok(())
    }
}

/// Salva la coda ogni trenta secondi mentre si ascolta, e quando si mette in pausa o si riprende.
pub struct Sessions {
    player: Player,
    files: Arc<Mutex<Files>>,
    playing: Sender<bool>,
}

impl Sessions {
    /// In `dir` legge anche la `coda.json` salvata senza questa classe.
    pub fn new(player: Player, dir: &Path) -> Self {
        let files = Arc::new(Mutex::new(Files::new(dir)));
        let (playing, changes) = channel::<bool>();
        let (keeper, saved) = (player.clone(), files.clone());
        std::thread::Builder::new()
            .name("kalulu-coda".into())
            .spawn(move || {
                let mut active = false;
                loop {
                    let wait = if active {
                        EVERY
                    } else {
                        Duration::from_secs(86_400)
                    };
                    match changes.recv_timeout(wait) {
                        Ok(now) if now == active => continue,
                        Ok(now) => active = now,
                        Err(RecvTimeoutError::Timeout) if !active => continue,
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    // Un disco pieno non deve fermare la musica: si riprova al giro dopo.
                    saved.lock().unwrap().save(keeper.session()).ok();
                }
            })
            .expect("impossibile creare un thread");
        Self {
            player,
            files,
            playing,
        }
    }

    /// Rimette nel player la coda dell'ultima volta, in pausa.
    pub fn restore(&self) {
        let session = self.files.lock().unwrap().load();
        self.player.restore_session(session);
    }

    /// Da chiamare a ogni cambio di stato del player.
    pub fn set_playing(&self, playing: bool) {
        self.playing.send(playing).ok();
    }

    /// Salva adesso, per esempio alla chiusura.
    pub fn save(&self) -> std::io::Result<()> {
        self.files.lock().unwrap().save(self.player.session())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::Song;
    use std::fs;

    fn session(ids: &[&str]) -> Session {
        let songs = ids.iter().map(|id| Song {
            id: (*id).into(),
            ..Default::default()
        });
        let mut queue = Queue::default();
        queue.set(songs.collect(), 0);
        Session {
            queue,
            title: Some("Estate".into()),
            ..Default::default()
        }
    }

    #[test]
    fn riscrive_la_coda_solo_se_cambia() {
        let dir = tempfile::tempdir().unwrap();
        let mut files = Files::new(dir.path());
        let mut now = session(&["a", "b"]);
        files.save(now.clone()).unwrap();
        let written = fs::read(dir.path().join("coda.json")).unwrap();
        now.position_ms = 5000;
        now.repeat = Repeat::All;
        now.queue.go_to(1);
        files.save(now.clone()).unwrap();
        assert_eq!(fs::read(dir.path().join("coda.json")).unwrap(), written);
        assert_eq!(Files::new(dir.path()).load(), now);
        // Un punto rimasto da una coda vecchia non sposta quella nuova.
        let old = fs::read(dir.path().join("coda-punto.json")).unwrap();
        files.save(session(&["c"])).unwrap();
        fs::write(dir.path().join("coda-punto.json"), old).unwrap();
        let found = Files::new(dir.path()).load();
        assert_eq!((found.queue.entries().len(), found.position_ms), (1, 0));
    }

    #[test]
    fn legge_la_coda_di_prima() {
        let dir = tempfile::tempdir().unwrap();
        let old = session(&["a", "b"]);
        SettingsFile::new(dir.path().join("coda.json"))
            .save(&old)
            .unwrap();
        assert_eq!(Files::new(dir.path()).load(), old);
    }
}
