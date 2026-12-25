//! L'audio: dal servizio se l'account può, altrimenti lo stesso brano su YouTube Music.

use crate::*;
use kalulu_player::{Elsewhere, OpenError};
use kalulu_youtube::{Audio, AudioQuality, Download, Format};
use std::collections::HashSet;

struct Remote {
    url: String,
    len: u64,
    mime: String,
}

/// `bytes 0-1/1234` → 1234.
pub(crate) fn whole(range: &str) -> Option<u64> {
    range.rsplit('/').next()?.trim().parse().ok().filter(|n| *n > 0)
}

pub(crate) fn mime(url: &str, told: &str) -> String {
    let path = url.split('?').next().unwrap_or_default().to_lowercase();
    match path.rsplit('.').next().unwrap_or_default() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" => "audio/ogg",
        _ => told.split(';').next().filter(|t| t.starts_with("audio/")).unwrap_or("audio/mpeg"),
    }
    .into()
}

impl China {
    /// Guarda se l'indirizzo risponde e quanto è lungo il file. Prima cifrato, poi com'era.
    fn probe(&self, url: String) -> Option<Remote> {
        let safe = https(url.clone());
        let mut tries = vec![safe];
        if !tries.contains(&url) {
            tries.push(url);
        }
        tries.into_iter().find_map(|url| {
            let reply = self.0.agent.get(&url).header("Range", "bytes=0-1").call().ok().filter(|r| r.status() == 206)?;
            let head = |name: &str| reply.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
            Some(Remote { len: whole(&head("Content-Range"))?, mime: mime(&url, &head("Content-Type")), url })
        })
    }

    fn address(&self, id: &str, quality: AudioQuality) -> Result<Option<String>> {
        let Some((service, own)) = Service::of(id) else { return Ok(None) };
        match service {
            Service::NetEase => self.netease_address(own, match quality {
                AudioQuality::Low => "standard",
                AudioQuality::High => "lossless",
                _ => "exhigh",
            }),
            Service::Qq => {
                const FILES: [(&str, &str); 3] = [("F000", "flac"), ("M800", "mp3"), ("M500", "mp3")];
                self.qq_address(own, &FILES[match quality {
                    AudioQuality::High => 0,
                    AudioQuality::Low => 2,
                    _ => 1,
                }..])
            }
        }
    }

    /// L'audio del servizio, se c'è e si può ascoltare per intero.
    pub fn stream(&self, song: &Song, quality: AudioQuality) -> Option<Audio> {
        let (service, _) = Service::of(&song.id)?;
        let remote = self.probe(self.address(&song.id, quality).ok()??)?;
        let duration_ms = u64::from(song.duration.unwrap_or(0)) * 1000;
        let (again, wanted, len) = (self.clone(), song.id.clone(), remote.len);
        let mut left = 3;
        // Gli indirizzi scadono: se ne chiede uno nuovo, ma dev'essere lo stesso file.
        let renew = move || {
            left -= 1;
            let new = again.probe(again.address(&wanted, quality).ok()??)?;
            (left >= 0 && new.len == len).then_some(new.url)
        };
        Some(Audio {
            video_id: song.id.clone(),
            title: song.title.clone(),
            author: song.artist_names(),
            duration_ms,
            loudness_db: None,
            format: Format {
                mime_type: remote.mime,
                bitrate: (len * 8000).checked_div(duration_ms).unwrap_or(0) as u32,
                content_length: Some(len),
                ..Default::default()
            },
            profile: service.key().into(),
            muxed: false,
            tracking: None,
            download: Download::plain(self.0.media.clone(), remote.url, len, duration_ms, renew),
        })
    }

    /// L'audio dello stesso brano sull'altro servizio.
    pub(crate) fn sibling(&self, song: &Song, service: Service, quality: AudioQuality) -> Option<Audio> {
        let query = twin::query(song);
        let text = format!("{} {}", query.title, query.artists.first().map_or("", String::as_str));
        let found = self.search(service, text.trim(), Kind::Songs, 10).ok()?;
        let songs: Vec<Song> = found.into_iter().filter_map(|i| if let Item::Song(s) = i { Some(s) } else { None }).collect();
        let (best, _) = kalulu_spotify::matching::best(&query, songs.iter().map(|s| twin::alike(&query, s)).collect())?;
        let audio = self.stream(songs.iter().find(|s| s.id == best.id)?, quality)?;
        Some(Audio { video_id: song.id.clone(), ..audio })
    }

    fn similar(&self, song: &Song) -> Vec<Song> {
        let found = match Service::of(&song.id) {
            Some((Service::NetEase, id)) => self.netease_similar(id),
            Some((Service::Qq, id)) => self.qq_similar(id),
            None => return Vec::new(),
        };
        found.unwrap_or_default()
    }
}

impl Elsewhere for China {
    fn owns(&self, id: &str) -> bool {
        Service::of(id).is_some()
    }

    fn audio(&self, song: &Song, excluded: &HashSet<String>, quality: AudioQuality) -> Option<Audio> {
        let (service, _) = Service::of(&song.id)?;
        if !excluded.contains(service.key())
            && let Some(audio) = self.stream(song, quality)
        {
            return Some(audio);
        }
        // Se neanche YouTube Music ce l'ha, o non risponde, resta l'altro servizio.
        if matches!(self.find_twin(song), Ok(Some(_))) {
            return None;
        }
        Service::ALL.into_iter().filter(|s| *s != service && !excluded.contains(s.key())).find_map(|s| self.sibling(song, s, quality))
    }

    fn twin(&self, song: &Song) -> std::result::Result<Song, OpenError> {
        match self.find_twin(song) {
            Ok(Some(found)) => Ok(found),
            Ok(None) => Err(OpenError::Refused(tr("your account can't play it and it isn't on YouTube Music").into())),
            Err(error) if error.is_network() => Err(OpenError::Network),
            Err(error) => Err(OpenError::Refused(error.to_string())),
        }
    }

    fn radio(&self, song: &Song, last: bool) -> Vec<Song> {
        let similar = self.similar(song);
        if !similar.is_empty() || !(last || self.0.alone.load(std::sync::atomic::Ordering::Relaxed)) {
            return similar;
        }
        // Senza consigli restano gli altri brani dell'artista.
        let artist = song.artists.iter().find_map(|a| a.id.as_deref());
        let mut songs = artist.and_then(|id| self.artist(id).ok()).map(|p| p.songs).unwrap_or_default();
        songs.retain(|s| s.id != song.id);
        songs
    }
}
