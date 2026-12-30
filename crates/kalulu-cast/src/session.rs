//! Quello che hanno in comune i protocolli.

use crate::Problem;
use kalulu_lang::tr;
use kalulu_player::{Position, SpeakerEvent, State, Tap};
use std::io;
use std::time::{Duration, Instant};

/// Il brano come lo vede l'apparecchio.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    pub url: String,
    pub mime: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub len: u64,
    /// 0 se non si sa.
    pub duration_ms: u64,
}

/// Cosa sta facendo l'apparecchio, per quello che si sa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Now {
    pub playing: bool,
    /// Vuole suonare ma sta ancora caricando.
    pub buffering: bool,
    pub position_ms: u64,
    /// Quando era a quella posizione.
    pub at: Instant,
    pub duration_ms: u64,
    pub volume: f32,
    /// Il brano è arrivato in fondo da solo.
    pub ended: bool,
}

impl Default for Now {
    fn default() -> Self {
        Self {
            playing: false,
            buffering: false,
            position_ms: 0,
            at: Instant::now(),
            duration_ms: 0,
            volume: 1.0,
            ended: false,
        }
    }
}

impl Now {
    pub fn starting(media: &Media, position_ms: u64, playing: bool, volume: f32) -> Self {
        Self {
            playing,
            buffering: playing,
            position_ms,
            duration_ms: media.duration_ms,
            volume,
            ..Default::default()
        }
    }

    /// La posizione adesso, contando il tempo passato dall'ultima notizia.
    pub fn position(&self) -> u64 {
        let moving = self.playing && !self.buffering && !self.ended;
        let gone = if moving {
            self.at.elapsed().as_millis() as u64
        } else {
            0
        };
        let position = self.position_ms + gone;
        if self.duration_ms > 0 {
            position.min(self.duration_ms)
        } else {
            position
        }
    }

    pub fn set_position(&mut self, ms: u64) {
        (self.position_ms, self.at) = (ms, Instant::now());
    }
}

/// Un collegamento aperto. Un errore vuol dire che si è perso, tranne in `load`, che si può riprovare
/// finché [`Session::is_alive`].
pub trait Session: Send {
    /// Vuole il suono del motore invece dei brani: allora valgono solo [`Session::tune`], [`Session::follow`],
    /// [`Session::asked`], volume e fine.
    fn takes_sound(&self) -> bool {
        false
    }
    /// Da dove prendere il suono.
    fn tune(&mut self, _: Tap) {}
    /// Che cosa si sente adesso, per chi lo mostra.
    fn follow(&mut self, _: &State, _: Position) -> io::Result<()> {
        Ok(())
    }
    /// I comandi dati dall'apparecchio dall'ultima volta.
    fn asked(&mut self) -> Vec<SpeakerEvent> {
        Vec::new()
    }
    /// Aspetta che l'apparecchio accetti il brano. `stop` dice se intanto non serve più.
    fn load(
        &mut self,
        _media: &Media,
        _position_ms: u64,
        _playing: bool,
        _stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        Ok(())
    }
    fn set_playing(&mut self, _playing: bool) -> io::Result<()> {
        Ok(())
    }
    fn seek(&mut self, _ms: u64) -> io::Result<()> {
        Ok(())
    }
    fn set_volume(&mut self, volume: f32) -> io::Result<()>;
    fn stop(&mut self) -> io::Result<()>;
    /// Legge le novità, senza aspettarle.
    fn poll(&mut self) -> io::Result<()>;
    fn now(&self) -> &Now;
    fn is_alive(&self) -> bool {
        true
    }
    /// Perché si è perso.
    fn problem(&self) -> Problem {
        Problem::PlaybackFailed
    }
}

pub fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub fn abandoned() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, tr("no longer needed"))
}

/// Aspetta un attimo, o si ferma se non serve più.
pub fn pause(time: Duration, stop: &dyn Fn() -> bool) -> io::Result<()> {
    let start = Instant::now();
    while start.elapsed() < time {
        if stop() {
            return Err(abandoned());
        }
        std::thread::sleep(Duration::from_millis(20).min(time));
    }
    Ok(())
}

/// Percentuale intera di un volume, senza perdere un punto per l'arrotondamento dei decimali.
pub fn volume_percent(volume: f32) -> u32 {
    let volume = volume.clamp(0.0, 1.0);
    let low = (volume * 100.0) as u32;
    if volume == (low + 1) as f32 / 100.0 {
        low + 1
    } else {
        low
    }
}

/// Fermo a poco dalla fine: il brano è finito, anche se l'apparecchio dice solo di essere fermo.
pub fn ended_near(position_ms: u64, duration_ms: u64, interval_ms: u64) -> bool {
    duration_ms > 0 && position_ms + 1_500 + interval_ms >= duration_ms
}

/// Era alla fine e ora è di nuovo all'inizio: certe casse ripetono il brano invece di fermarsi.
pub fn restarted(last_ms: u64, position_ms: u64, duration_ms: u64, interval_ms: u64) -> bool {
    ended_near(last_ms, duration_ms, interval_ms)
        && position_ms <= (interval_ms * 2).max(1_500)
        && last_ms.saturating_sub(position_ms) >= duration_ms / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_in_percentuale() {
        assert_eq!(volume_percent(0.29), 29);
        assert_eq!(volume_percent(0.57), 57);
        assert_eq!(volume_percent(0.555), 55);
        assert_eq!(volume_percent(2.0), 100);
        for n in 0..=100 {
            assert_eq!(volume_percent(n as f32 / 100.0), n);
        }
    }

    #[test]
    fn fine_e_ricominciata() {
        assert!(ended_near(178_600, 180_000, 0) && !ended_near(178_000, 180_000, 0));
        assert!(ended_near(177_600, 180_000, 1_000) && !ended_near(10, 0, 1_000));
        assert!(restarted(179_000, 500, 180_000, 1_000));
        assert!(!restarted(179_000, 60_000, 180_000, 1_000));
        assert!(!restarted(90_000, 0, 180_000, 1_000));
    }
}
