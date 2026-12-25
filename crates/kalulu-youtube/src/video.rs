//! Il filmato di un brano, senza audio: per la copertina che si muove e per il videoclip.

use kalulu_lang::{tr, trf};
use crate::catalog::{Hints, Need, Request, Support, Transport, select};
use crate::media::Origin;
use crate::player::Reason;
use crate::resolve::{Attempt, Options, is_fast};
use crate::{Error, Format, YouTube};
use std::collections::HashSet;

/// Un filmato da leggere direttamente dalla rete. L'indirizzo dura qualche ora.
#[derive(Debug, Clone)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub duration_ms: u64,
    pub url: String,
    /// Da mandare con ogni richiesta, o Google rifiuta.
    pub headers: Vec<(String, String)>,
    pub format: Format,
    pub len: u64,
    /// Chi l'ha dato, da escludere se poi si rompe.
    pub profile: String,
}

impl YouTube {
    /// Il filmato più alto entro `height`. Usa solo chi dà indirizzi diretti: SABR qui non serve.
    pub fn video(
        &self,
        id: &str,
        height: u32,
        hints: &Hints,
        excluded: &HashSet<String>,
    ) -> Result<Video, Error> {
        crate::video_id(id)?;
        let options = Options {
            hints: hints.clone(),
            excluded: excluded.clone(),
            ..Default::default()
        };
        let request = Request {
            hints: hints.clone(),
            authenticated: self.is_authenticated(),
            visitor: self.session.visitor().is_ok(),
            tokens: self.tokens().map(|t| t.kinds()).unwrap_or_default(),
            excluded: excluded.clone(),
            high_quality: false,
        };
        let direct = |t: &[Transport]| t.contains(&Transport::Direct);
        let mut profiles: Vec<_> = select(&request, &self.health)
            .iter()
            .map(|c| c.profile)
            .filter(|p| !p.client.sabr && (direct(p.transports) || p.progressive_only()))
            .collect();
        // Il file unico è a bassa qualità: per ultimo.
        profiles.sort_by_key(|p| (p.progressive_only(), !is_fast(p, &request)));
        let (mut failures, mut adult) = (Vec::new(), hints.age_restricted);
        for profile in profiles {
            if adult && profile.content.age_restricted == Support::No {
                continue;
            }
            let ready = match self.prepare(profile, id, &options, &request, Some(height)) {
                Ok(ready) => ready,
                Err(why) => {
                    adult |= matches!(why, Attempt::Refused(Reason::AgeRestricted, _));
                    failures.push(format!("{} ({})", profile.id, why.text()));
                    continue;
                }
            };
            let Origin::Direct { client, url } = ready.origin else {
                continue;
            };
            let kind = if ready.with_token { "po" } else { "nopo" };
            let name = format!("{}__{kind}", profile.id);
            if excluded.contains(&name) {
                continue;
            }
            // Un indirizzo può esserci e non funzionare: meglio scoprirlo qui.
            if self.probe_len(client, &url) != Some(ready.len) {
                failures.push(trf!("{} (not responding)", profile.id));
                if let Some(tokens) = self.tokens().filter(|_| ready.with_token)
                    && profile.media_token.need != Need::None
                {
                    tokens.invalidate();
                }
                continue;
            }
            let own = |(k, v): (&str, &str)| (k.to_string(), v.to_string());
            let details = ready.response.video_details.unwrap_or_default();
            return Ok(Video {
                id: id.into(),
                title: details.title,
                duration_ms: ready.duration_ms,
                url,
                headers: client.media_headers().into_iter().map(own).collect(),
                format: ready.format,
                len: ready.len,
                profile: name,
            });
        }
        Err(Error::Unplayable(if failures.is_empty() {
            tr("no client available").into()
        } else {
            failures.join(", ")
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locale;

    #[test]
    #[ignore = "usa la rete"]
    fn filmato_dal_vivo() {
        let youtube = YouTube::new(Locale::system(), None);
        let video = youtube
            .video("dQw4w9WgXcQ", 480, &Hints::default(), &HashSet::new())
            .unwrap();
        println!(
            "{} {:?}x{:?} {} {}",
            video.profile,
            video.format.width,
            video.format.height,
            video.format.mime_type,
            video.len
        );
        assert!(video.format.height.unwrap() <= 480);
    }
}
