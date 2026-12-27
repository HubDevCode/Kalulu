//! Equalizzatore, velocità, tonalità e timer di spegnimento.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_player::equalizer::{FREQUENCIES, PRESETS as TONES};
use kalulu_player::sleep::Until;
use kalulu_player::{Equalizer, SPEED_RANGE};

/// Estremi del grafico, gli stessi di `Sound.span`.
const SPAN: f64 = 15.0;
const POINTS: usize = 140;

fn frequency(at: f64) -> f64 {
    FREQUENCIES.0 * (FREQUENCIES.1 / FREQUENCIES.0).powf(at.clamp(0.0, 1.0))
}

fn place(frequency: f64) -> f64 {
    (frequency / FREQUENCIES.0).ln() / (FREQUENCIES.1 / FREQUENCIES.0).ln()
}

/// La risposta dell'equalizzatore come percorso SVG; `closed` riempie fino in basso.
fn curve(equalizer: &Equalizer, width: f64, height: f64, closed: bool) -> String {
    use std::fmt::Write;
    let mut path = String::new();
    for i in 0..=POINTS {
        let at = i as f64 / POINTS as f64;
        let db = equalizer.response(frequency(at)).clamp(-SPAN, SPAN);
        let y = height * (0.5 - db / SPAN / 2.0);
        write!(path, "{} {:.1} {y:.1} ", if i == 0 { "M" } else { "L" }, at * width).ok();
    }
    if closed {
        write!(path, "L {width:.1} {height:.1} L 0 {height:.1} Z").ok();
    }
    path
}

fn hertz(frequency: f64) -> String {
    if frequency >= 1000.0 {
        let k = format!("{:.1}", frequency / 1000.0);
        format!("{}k", k.strip_suffix(".0").unwrap_or(&k))
    } else {
        format!("{frequency:.0}")
    }
}

fn semitones(pitch: f64) -> f64 {
    12.0 * pitch.log2()
}

/// Quanto manca, come 1:05:09 o 4:30.
pub(super) fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub(super) fn connect(app: &App) {
    let sound = app.global::<Sound>();
    let shown = ENGINE.with_borrow(|e| e.as_ref().map(|e| e.tone.clone())).unwrap_or_default();
    sound.on_curve(move |w, h, closed, _| curve(&shown.borrow(), w.into(), h.into(), closed).into());
    sound.on_set_equalizer(|on| with(|e| e.tune(|q| q.set_enabled(on))));
    sound.on_choose_preset(|i| {
        with(|e| {
            if let Some((id, _)) = TONES.get(i.max(0) as usize) {
                e.tune(|q| q.choose_preset(id, id));
            }
        })
    });
    sound.on_choose_profile(|id| with(|e| e.tune(|q| q.choose(&id))));
    sound.on_delete_profile(|id| with(|e| e.tune(|q| q.delete(&id))));
    sound.on_save_profile(|name| with(|e| e.tune(|q| q.save(&name, false))));
    sound.on_move_band(|i, at, gain| with(|e| e.tune(|q| q.move_band(i.max(0) as usize, gain.into(), frequency(at.into())))));
    sound.on_add_band(|| with(|e| e.tune(Equalizer::add_band)));
    sound.on_remove_band(|i| with(|e| e.tune(|q| q.remove_band(i.max(0) as usize))));
    sound.on_reset(|| with(|e| e.tune(Equalizer::reset)));
    sound.on_set_boost(|db| with(|e| e.tune(|q| q.set_boost(db.into()))));
    sound.on_set_speed(|v| with(|e| e.bend(|s| s.speed = f64::from(v).clamp(SPEED_RANGE.0, SPEED_RANGE.1))));
    sound.on_set_pitch(|v| {
        with(|e| e.bend(|s| s.pitch = 2f64.powf(f64::from(v) / 12.0).clamp(SPEED_RANGE.0, SPEED_RANGE.1)))
    });
    sound.on_set_linked(|on| with(|e| e.bend(|s| s.linked_pitch = on)));
    sound.on_sleep(|minutes| with(|e| e.sleep(minutes)));
}

impl Engine {
    pub(super) fn tune(&self, change: impl FnOnce(&mut Equalizer)) {
        change(&mut self.saved.borrow_mut().player.equalizer);
        self.show_tone();
        self.apply_soon(40);
    }

    pub(super) fn bend(&self, change: impl FnOnce(&mut sound::Settings)) {
        change(&mut self.saved.borrow_mut().player);
        self.show_tone();
        self.apply_soon(80);
    }

    pub(super) fn show_tone(&self) {
        let settings = self.saved.borrow().player.clone();
        let equalizer = settings.equalizer;
        self.ui(|app| {
            let sound = app.global::<Sound>();
            sound.set_equalizer(equalizer.enabled);
            let band = |b: &kalulu_player::equalizer::Band| Band {
                at: place(b.frequency) as f32,
                gain: b.gain as f32,
                label: hertz(b.frequency).into(),
            };
            // Finché le bande sono le stesse si aggiornano sul posto, per non interrompere chi trascina.
            let bands: Vec<Band> = equalizer.current.bands.iter().map(band).collect();
            let old = sound.get_bands();
            if old.row_count() == bands.len() {
                bands.into_iter().enumerate().for_each(|(i, b)| old.set_row_data(i, b));
            } else {
                sound.set_bands(list(bands));
            }
            let id = equalizer.current.id.as_str();
            sound.set_preset(TONES.iter().position(|t| t.0 == id).map_or(-1, |i| i as i32));
            let named = |p: &kalulu_player::equalizer::Profile| Named { id: p.id.as_str().into(), name: p.name.as_str().into() };
            sound.set_profiles(list(equalizer.saved.iter().map(named).collect()));
            sound.set_profile(id.into());
            sound.set_edited(!equalizer.current.bands.is_empty() && equalizer.has_changes());
            sound.set_boost(equalizer.current.boost as f32);
            sound.set_speed(settings.speed as f32);
            sound.set_pitch(semitones(settings.pitch) as f32);
            sound.set_linked(settings.linked_pitch);
            self.tone.replace(equalizer.clone());
            sound.set_revision(sound.get_revision().wrapping_add(1));
        });
    }

    pub(super) fn sleep(&self, minutes: i32) {
        let Some(app) = self.app.upgrade() else { return };
        let sound = app.global::<Sound>();
        let until = match minutes {
            0 => {
                self.player.cancel_sleep();
                return self.toast(tr("Timer off"));
            }
            -1 => Until::EndOfSong,
            i32::MIN..=-2 => Until::EndOfQueue,
            _ => Until::Time { ms: minutes as u64 * 60_000, finish_song: sound.get_sleep_finish() },
        };
        self.player.sleep(until, sound.get_sleep_fade());
        self.toast(&match minutes {
            -1 => tr("Music stops at the end of the song").into(),
            i32::MIN..=-2 => tr("Music stops at the end of the queue").into(),
            1 => tr("Music stops in one minute").into(),
            _ => trf!("Music stops in {minutes} minutes", minutes = minutes),
        });
    }

    pub(super) fn show_sleep(&self, app: &App, left: Option<Duration>) {
        let text = match (self.state.borrow().sleep, left) {
            (None, _) => String::new(),
            (Some(Until::EndOfSong), _) => tr("end of song").into(),
            (Some(Until::EndOfQueue), None) => tr("end of queue").into(),
            (_, left) => clock(left.unwrap_or_default().as_secs()),
        };
        let sound = app.global::<Sound>();
        if sound.get_sleep_left() != text {
            sound.set_sleep_left(text.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_flat_in_the_middle_and_rises_with_the_bass() {
        let mut q = Equalizer::default();
        q.set_enabled(true);
        let first = |q: &Equalizer| -> f64 { curve(q, 100.0, 60.0, false).split(' ').nth(2).unwrap().parse().unwrap() };
        assert_eq!(first(&q), 30.0);
        q.choose_preset("bass", "bass");
        assert!(first(&q) < 25.0);
        assert!(curve(&q, 100.0, 60.0, true).ends_with('Z'));
    }

    #[test]
    fn frequencies_and_places_match() {
        for f in [20.0, 440.0, 20_000.0] {
            assert!((frequency(place(f)) - f).abs() < 0.01);
        }
        assert_eq!([31.6, 1000.0, 1_600.0].map(hertz), ["32", "1k", "1.6k"]);
        assert!((semitones(2.0) - 12.0).abs() < 1e-9);
        assert_eq!([65, 3909].map(clock), ["1:05", "1:05:09"]);
    }
}
