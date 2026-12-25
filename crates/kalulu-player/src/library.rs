//! Da dove arriva l'audio: file sul disco, cache o YouTube.

use kalulu_lang::tr;
use crate::cache::{AudioCache, Meta};
use crate::decoder::Media;
use kalulu_youtube::pages::Song;
use kalulu_youtube::{AudioQuality, Failure, Opening, Options, Tracking, YouTube};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OpenError {
    /// Non è colpa del brano: si riprova quando torna la rete.
    #[error("{}", tr("no connection"))]
    Network,
    #[error("{0}")]
    Refused(String),
}

pub enum Body {
    File(PathBuf),
    Stream(Box<kalulu_youtube::Audio>),
    /// Una diretta: non ha durata, non si salta e non si tiene.
    Live(Box<kalulu_youtube::Live>),
}

/// Un brano pronto da ascoltare, anche se non ancora tutto scaricato.
pub struct Opened {
    pub meta: Meta,
    pub body: Body,
}

impl Opened {
    pub fn media(&self) -> std::io::Result<Box<dyn Media>> {
        Ok(match &self.body {
            Body::File(path) => Box::new(std::fs::File::open(path)?),
            Body::Stream(audio) => Box::new(audio.download.reader()),
            Body::Live(live) => Box::new(live.reader()),
        })
    }

    pub fn is_complete(&self) -> bool {
        match &self.body {
            Body::File(_) => true,
            Body::Stream(audio) => audio.download.is_complete(),
            Body::Live(_) => false,
        }
    }

    /// Parte già pronta, da 0 a 1.
    pub fn progress(&self) -> f64 {
        match &self.body {
            Body::File(_) | Body::Live(_) => 1.0,
            Body::Stream(audio) => audio.download.progress(),
        }
    }

    pub fn failure(&self) -> Option<Failure> {
        match &self.body {
            Body::File(_) => None,
            Body::Stream(audio) => audio.download.failure(),
            Body::Live(live) => live.failure(),
        }
    }

    pub fn profile(&self) -> Option<&str> {
        match &self.body {
            Body::File(_) => None,
            Body::Stream(audio) => Some(&audio.profile),
            Body::Live(live) => Some(&live.profile),
        }
    }

    pub fn tracking(&self) -> Option<&Tracking> {
        match &self.body {
            Body::File(_) => None,
            Body::Stream(audio) => audio.tracking.as_ref(),
            Body::Live(live) => live.tracking.as_ref(),
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(self.body, Body::Live(_))
    }

    /// Il tipo del file, senza i codec; vuoto se non si sa.
    pub fn mime(&self) -> String {
        let kind = self.meta.mime_type.split(';').next().unwrap_or_default();
        if !kind.trim().is_empty() {
            return kind.trim().to_lowercase();
        }
        let extension = match &self.body {
            Body::File(path) => path.extension().and_then(|e| e.to_str()),
            _ => None,
        };
        match extension.unwrap_or_default().to_lowercase().as_str() {
            "m4a" | "mp4" | "m4b" => "audio/mp4",
            "mp3" => "audio/mpeg",
            "flac" => "audio/flac",
            "wav" => "audio/wav",
            "ogg" | "oga" | "opus" => "audio/ogg",
            "webm" | "weba" => "audio/webm",
            _ => "",
        }
        .into()
    }

    /// TV e casse di rete lo sanno suonare. Opus in WebM no.
    pub fn is_common_format(&self) -> bool {
        const COMMON: [&str; 7] = [
            "audio/mp4",
            "audio/x-m4a",
            "audio/mpeg",
            "audio/flac",
            "audio/x-flac",
            "audio/wav",
            "audio/x-wav",
        ];
        COMMON.contains(&self.mime().as_str())
    }
}

/// Altri brani simili a quello dato.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct More {
    pub songs: Vec<Song>,
    pub next: Option<String>,
}

/// Quello che il player chiede al resto del programma. Le chiamate possono durare e girano fuori dal suo thread.
pub trait Library: Send + Sync {
    fn open(&self, song: &Song, excluded: &HashSet<String>) -> Result<Opened, OpenError>;
    /// Come `open`, in un formato che leggono anche TV e casse di rete.
    fn open_common(&self, song: &Song, excluded: &HashSet<String>) -> Result<Opened, OpenError> {
        self.open(song, excluded)
    }
    /// Da che millisecondo riprende, per gli episodi lasciati a metà.
    fn resume(&self, _: &Song) -> u64 {
        0
    }
    /// Consigli da mettere in coda dopo questo brano.
    fn radio(&self, song: &Song) -> Result<More, OpenError>;
    /// La pagina dopo di una radio.
    fn radio_more(&self, token: &str) -> Result<More, OpenError>;
    /// La pagina dopo di un album o di una playlist.
    fn list_more(&self, token: &str) -> Result<More, OpenError>;
    /// Il brano è tutto qui: si può tenere per la prossima volta.
    fn keep(&self, _: &Song, _: &Opened) {}
    /// L'analisi fatta un'altra volta, se c'è.
    fn analysis(&self, _: &str) -> Option<kalulu_dj::Analysis> {
        None
    }
    fn keep_analysis(&self, _: &str, _: &kalulu_dj::Analysis) {}
    /// L'audio si è interrotto. Senza `Failure` è il file a essere rovinato.
    fn failed(&self, _: &Song, _: &Opened, _: Option<&Failure>) {}
}

/// Un altro servizio coi suoi brani, che possono avere anche il loro audio.
pub trait Elsewhere: Send + Sync {
    fn owns(&self, id: &str) -> bool;
    /// L'audio del servizio; `None` se chi ascolta non può averlo o se è tra gli esclusi.
    fn audio(&self, song: &Song, excluded: &HashSet<String>, quality: AudioQuality) -> Option<kalulu_youtube::Audio>;
    /// Lo stesso brano su YouTube Music.
    fn twin(&self, song: &Song) -> Result<Song, OpenError>;
    /// Brani simili; vuoto se conviene chiederli a YouTube. Con `last` non c'è più nessun altro a cui chiedere.
    fn radio(&self, song: &Song, last: bool) -> Vec<Song>;
}

/// Dice dove si trova un brano scaricato o locale, se c'è.
pub type Files = Box<dyn Fn(&Song) -> Option<(Meta, PathBuf)> + Send + Sync>;
/// Toglie i brani bloccati dai consigli.
pub type Filter = Box<dyn Fn(Vec<Song>) -> Vec<Song> + Send + Sync>;
/// Dice da dove riprende un episodio, in millisecondi.
pub type Resume = Box<dyn Fn(&Song) -> u64 + Send + Sync>;

#[derive(Debug, Clone, Copy, Default)]
pub struct Preferences {
    pub quality: AudioQuality,
    /// Byte concessi alla cache; `None` senza limite, zero per spegnerla.
    pub cache_limit: Option<u64>,
    /// Consigli sul singolo brano invece del mix di YouTube.
    pub classic_radio: bool,
}

/// La libreria vera: prima il disco, poi YouTube.
pub struct Online {
    youtube: YouTube,
    pub cache: AudioCache,
    files: Files,
    filter: Filter,
    resume: std::sync::OnceLock<Resume>,
    elsewhere: std::sync::OnceLock<Box<dyn Elsewhere>>,
    preferences: std::sync::Mutex<Preferences>,
}

impl Online {
    pub fn new(youtube: YouTube, cache: AudioCache, files: Files, filter: Filter) -> Arc<Self> {
        Arc::new(Self {
            youtube,
            cache,
            files,
            filter,
            resume: Default::default(),
            elsewhere: Default::default(),
            preferences: Default::default(),
        })
    }

    /// Si sceglie una volta sola, prima di ascoltare.
    pub fn set_resume(&self, resume: Resume) {
        self.resume.set(resume).ok();
    }

    /// Chi conosce i brani che non sono di YouTube. Si sceglie una volta sola.
    pub fn set_elsewhere(&self, elsewhere: Box<dyn Elsewhere>) {
        self.elsewhere.set(elsewhere).ok();
    }

    fn elsewhere(&self, id: &str) -> Option<&dyn Elsewhere> {
        self.elsewhere.get().map(|e| &**e).filter(|e| e.owns(id))
    }

    pub fn set_preferences(&self, preferences: Preferences) {
        *self.preferences.lock().unwrap() = preferences;
    }

    pub fn preferences(&self) -> Preferences {
        *self.preferences.lock().unwrap()
    }
}

fn refused(error: kalulu_youtube::Error) -> OpenError {
    if error.is_network() {
        OpenError::Network
    } else {
        OpenError::Refused(error.to_string())
    }
}

impl Online {
    fn open_as(
        &self,
        song: &Song,
        excluded: &HashSet<String>,
        common: bool,
    ) -> Result<Opened, OpenError> {
        let sources = [&|| (self.files)(song), &|| self.cache.find(&song.id)]
            as [&dyn Fn() -> Option<(Meta, PathBuf)>; 2];
        for (meta, path) in sources.iter().filter_map(|find| find()) {
            let opened = Opened {
                meta,
                body: Body::File(path),
            };
            if !common || opened.is_common_format() {
                return Ok(opened);
            }
        }
        let options = Options {
            quality: if common {
                AudioQuality::Mp4
            } else {
                self.preferences().quality
            },
            excluded: excluded.clone(),
            ..Default::default()
        };
        let opening = match self.elsewhere(&song.id) {
            Some(other) => match other.audio(song, excluded, self.preferences().quality) {
                Some(audio) => Opening::Audio(audio.into()),
                None => self.youtube.open_any(&other.twin(song)?.id, &options).map_err(refused)?,
            },
            None => self.youtube.open_any(&song.id, &options).map_err(refused)?,
        };
        let audio = match opening {
            Opening::Audio(audio) => audio,
            Opening::Live(live) => {
                let meta = Meta {
                    title: live.title.clone(),
                    author: live.author.clone(),
                    mime_type: "application/x-mpegURL".into(),
                    ..Default::default()
                };
                return Ok(Opened {
                    meta,
                    body: Body::Live(live),
                });
            }
        };
        let format = &audio.format;
        let meta = Meta {
            title: audio.title.clone(),
            author: audio.author.clone(),
            duration_ms: audio.duration_ms,
            loudness_db: audio.loudness_db,
            itag: format.itag,
            mime_type: format.mime_type.clone(),
            bitrate: format.bitrate,
            len: audio.download.len(),
        };
        Ok(Opened {
            meta,
            body: Body::Stream(audio),
        })
    }
}

impl Library for Online {
    fn resume(&self, song: &Song) -> u64 {
        self.resume.get().map_or(0, |resume| resume(song))
    }

    fn open(&self, song: &Song, excluded: &HashSet<String>) -> Result<Opened, OpenError> {
        self.open_as(song, excluded, false)
    }

    fn open_common(&self, song: &Song, excluded: &HashSet<String>) -> Result<Opened, OpenError> {
        self.open_as(song, excluded, true)
    }

    fn radio(&self, song: &Song) -> Result<More, OpenError> {
        let youtube = |id: &str| {
            self.youtube
                .radio(id, self.preferences().classic_radio)
                .map_err(refused)
        };
        let radio = if let Some(other) = self.elsewhere(&song.id) {
            let alone = |songs| More {
                songs: (self.filter)(songs),
                next: None,
            };
            let similar = other.radio(song, false);
            if !similar.is_empty() {
                return Ok(alone(similar));
            }
            match other.twin(song).and_then(|twin| youtube(&twin.id)) {
                Ok(radio) => radio,
                Err(error) => {
                    let songs = other.radio(song, true);
                    return if songs.is_empty() { Err(error) } else { Ok(alone(songs)) };
                }
            }
        } else {
            youtube(&song.id)?
        };
        Ok(More {
            songs: (self.filter)(radio.songs),
            next: radio.next,
        })
    }

    fn radio_more(&self, token: &str) -> Result<More, OpenError> {
        let radio = self.youtube.radio_more(token).map_err(refused)?;
        Ok(More {
            songs: (self.filter)(radio.songs),
            next: radio.next,
        })
    }

    fn list_more(&self, token: &str) -> Result<More, OpenError> {
        let page = self.youtube.more_items(token).map_err(refused)?;
        let songs = page.items.into_iter().filter_map(|i| match i {
            kalulu_youtube::pages::Item::Song(song) => Some(song),
            _ => None,
        });
        Ok(More {
            songs: songs.collect(),
            next: page.next,
        })
    }

    fn keep(&self, song: &Song, opened: &Opened) {
        let limit = self.preferences().cache_limit;
        let Body::Stream(audio) = &opened.body else {
            return;
        };
        if limit == Some(0) || audio.muxed {
            return;
        }
        if let Some(data) = audio.download.bytes() {
            // Se il disco è pieno si ascolta lo stesso.
            self.cache.store(&song.id, &opened.meta, &data, limit).ok();
        }
    }

    fn analysis(&self, id: &str) -> Option<kalulu_dj::Analysis> {
        self.cache.analysis(id)
    }

    fn keep_analysis(&self, id: &str, analysis: &kalulu_dj::Analysis) {
        // Se non si salva si rifà la prossima volta.
        self.cache.store_analysis(id, analysis).ok();
    }

    fn failed(&self, song: &Song, opened: &Opened, failure: Option<&Failure>) {
        match (failure, opened.profile()) {
            (Some(Failure::Network(_)), _) => self.youtube.network_changed(),
            (failure, Some(profile)) => {
                self.youtube
                    .report_failure(profile, matches!(failure, Some(Failure::Forbidden)));
            }
            // La prossima volta si riscarica.
            (_, None) => self.cache.remove(&song.id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::{Decoder, RATE};

    /// `DIRETTA=codice cargo test -p kalulu-player -- --ignored diretta_dal_vivo --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn diretta_dal_vivo() {
        let id = std::env::var("DIRETTA").unwrap_or_else(|_| "4xDzrJKXOOY".into());
        let youtube = YouTube::new(kalulu_youtube::Locale::system(), None);
        let Opening::Live(live) = youtube.open_any(&id, &Options::default()).unwrap() else {
            panic!("non è una diretta");
        };
        println!("{} di {}, con {}", live.title, live.author, live.profile);
        let mut decoder = Decoder::open(Box::new(live.reader())).unwrap();
        let mut frames = Vec::new();
        while frames.len() < 20 * RATE as usize && decoder.next(&mut frames).unwrap() {}
        let loudest = frames.iter().map(|f| f[0].abs()).fold(0.0, f32::max);
        println!("{} istanti, picco {loudest}", frames.len());
        assert!(frames.len() >= 20 * RATE as usize && loudest > 0.01);
    }
}
