//! Da un codice di brano all'audio che arriva: prova i client in ordine finché uno manda davvero byte.

use kalulu_lang::{tr, trf};
use crate::catalog::{Hints, Need, Profile, Request, Transport, find, select};
use crate::format::{AudioQuality, Format, best_audio, best_video};
use crate::health::{Failure as Fault, Scope};
use crate::live::{Live, Source};
use crate::media::{Download, Failure, Origin, Renew};
use crate::player::{PlayerResponse, Reason, Tracking, sabr_id};
use crate::sabr::{Bootstrap, PendingToken, checked_url};
use crate::{Error, YouTube};
use base64::Engine;
use base64::engine::DecodePaddingMode;
use base64::engine::GeneralPurpose;
use base64::engine::general_purpose::{GeneralPurposeConfig, URL_SAFE};
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// Cosa si chiede per un brano.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub quality: AudioQuality,
    pub hints: Hints,
    /// Profili già falliti per questo brano, come `WEB_REMIX_SABR__nopo`.
    pub excluded: HashSet<String>,
}

/// Un brano pronto da ascoltare. L'audio continua ad arrivare finché vive.
pub struct Audio {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub duration_ms: u64,
    /// Quanto è più forte (o più piano) del livello di riferimento di YouTube.
    pub loudness_db: Option<f64>,
    pub format: Format,
    /// Chi ha dato l'audio, da escludere se poi si rompe.
    pub profile: String,
    /// File con dentro anche il video a bassa qualità: non va in cache.
    pub muxed: bool,
    pub tracking: Option<Tracking>,
    pub download: Download,
}

/// Quello che si è trovato: un brano, o una diretta.
pub enum Opening {
    Audio(Box<Audio>),
    Live(Box<Live>),
}

const FIRST_BYTES: Duration = Duration::from_secs(12);

/// Accetta il base64 di YouTube, con o senza `=` finali.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

pub(crate) enum Attempt {
    /// YouTube ha detto no: vale per il brano, non per il client.
    Refused(Reason, String),
    Failed(Fault, String),
    /// Funziona, ma non è un brano.
    Live(Box<Live>),
}

impl Attempt {
    pub(crate) fn text(&self) -> &str {
        match self {
            Attempt::Refused(_, s) | Attempt::Failed(_, s) => s,
            Attempt::Live(_) => tr("it's a live stream"),
        }
    }
}

pub(crate) struct Ready {
    pub(crate) origin: Origin,
    pub(crate) len: u64,
    pub(crate) duration_ms: u64,
    pub(crate) format: Format,
    pub(crate) response: PlayerResponse,
    pub(crate) with_token: bool,
}

impl YouTube {
    /// Trova l'audio di un brano e comincia a scaricarlo. Torna appena arrivano i primi byte.
    /// Una diretta è un errore: vedi [`YouTube::open_any`].
    pub fn open(&self, video_id: &str, options: &Options) -> Result<Audio, Error> {
        match self.open_any(video_id, options)? {
            Opening::Audio(audio) => Ok(*audio),
            Opening::Live(_) => Err(Error::Unplayable(tr("it's a live stream").into())),
        }
    }

    /// Come [`YouTube::open`], ma accetta anche le dirette.
    pub fn open_any(&self, video_id: &str, options: &Options) -> Result<Opening, Error> {
        crate::video_id(video_id)?;
        let visitor = self.session.visitor().ok();
        let authenticated = self.session.authenticated();
        let request = Request {
            hints: options.hints.clone(),
            authenticated,
            visitor: visitor.is_some(),
            tokens: self.tokens().map(|t| t.kinds()).unwrap_or_default(),
            excluded: options.excluded.clone(),
            high_quality: options.quality == AudioQuality::High,
        };
        let mut candidates: Vec<&'static Profile> = select(&request, &self.health)
            .iter()
            .map(|c| c.profile)
            .collect();
        let hints = &options.hints;
        let premium_high = hints.premium && authenticated && request.high_quality;
        if hints.force.is_none()
            && !hints.age_restricted
            && !hints.uploaded
            && !hints.live
            && !premium_high
        {
            // Prima chi non vuole né token né player web: sono i più veloci a partire.
            candidates.sort_by_key(|p| !is_fast(p, &request));
        }
        let scope = Scope::of(hints, authenticated);
        let mut age_restricted = hints.age_restricted;
        let mut refusals = Vec::new();
        let mut failures = Vec::new();
        for profile in candidates {
            if age_restricted
                && hints.force.is_none()
                && profile.content.age_restricted == crate::catalog::Support::No
            {
                continue;
            }
            match self.attempt(profile, video_id, options, &request) {
                Ok(audio) => {
                    self.health.success(profile.id, Some(scope));
                    return Ok(Opening::Audio(audio.into()));
                }
                Err(Attempt::Live(live)) => {
                    self.health.success(profile.id, Some(scope));
                    return Ok(Opening::Live(live));
                }
                Err(why) => {
                    failures.push(format!("{} ({})", profile.id, why.text()));
                    match why {
                        Attempt::Refused(reason, text) => {
                            age_restricted |= reason == Reason::AgeRestricted;
                            refusals.push((reason, text));
                        }
                        Attempt::Failed(fault, _) => {
                            self.health.failure(profile.id, fault, Some(scope))
                        }
                        Attempt::Live(_) => {}
                    }
                }
            }
        }
        // La ragione più utile da mostrare: età, poi brano non disponibile, poi accesso.
        for wanted in [
            Reason::AgeRestricted,
            Reason::Unavailable,
            Reason::LoginRequired,
        ] {
            if let Some((_, message)) = refusals.iter().find(|(r, _)| *r == wanted) {
                return Err(Error::Refused {
                    reason: wanted,
                    message: message.clone(),
                });
            }
        }
        Err(Error::Unplayable(if failures.is_empty() {
            tr("no client available").into()
        } else {
            failures.join(", ")
        }))
    }

    fn attempt(
        &self,
        profile: &'static Profile,
        id: &str,
        options: &Options,
        request: &Request,
    ) -> Result<Audio, Attempt> {
        let ready = self.prepare(profile, id, options, request, None)?;
        let profile_id = format!(
            "{}__{}",
            profile.id,
            if ready.with_token { "po" } else { "nopo" }
        );
        if options.excluded.contains(&profile_id) {
            return Err(Attempt::Failed(
                Fault::Media,
                tr("already ruled out for this song").into(),
            ));
        }
        let renew = self.renewer(profile, id, options, request, &ready);
        let download = Download::start(
            self.session.agent.clone(),
            ready.origin,
            ready.len,
            ready.duration_ms,
            renew,
        );
        download.wait_first(FIRST_BYTES).map_err(|e| {
            let fault = match &e {
                Failure::Forbidden => Fault::Forbidden,
                Failure::Attestation => Fault::Token,
                _ => Fault::Media,
            };
            if ready.with_token
                && matches!(e, Failure::Forbidden | Failure::Attestation)
                && let Some(tokens) = self.tokens()
            {
                tokens.invalidate();
            }
            Attempt::Failed(fault, e.to_string())
        })?;
        let details = ready.response.video_details.clone().unwrap_or_default();
        Ok(Audio {
            video_id: id.into(),
            title: details.title,
            author: details.author,
            duration_ms: ready.duration_ms,
            loudness_db: ready.response.loudness(&ready.format),
            muxed: profile.progressive_only(),
            format: ready.format,
            profile: profile_id,
            tracking: ready.response.playback_tracking,
            download,
        })
    }

    /// Rinnova un indirizzo scaduto senza fermare il decoder: solo se il file è identico, e al massimo due volte.
    /// Un profilo senza token rifiutato non si riprova: ci pensa il player, escludendolo.
    fn renewer(
        &self,
        profile: &'static Profile,
        id: &str,
        options: &Options,
        request: &Request,
        ready: &Ready,
    ) -> Renew {
        let (youtube, id, options, request) = (
            self.clone(),
            id.to_owned(),
            options.clone(),
            request.clone(),
        );
        let (itag, len, with_token) = (ready.format.itag, ready.len, ready.with_token);
        let mut left = if profile.media_token.need == Need::None || with_token {
            2
        } else {
            0
        };
        Box::new(move |why| {
            if !matches!(why, Failure::Forbidden) || left == 0 {
                return None;
            }
            left -= 1;
            youtube.session.forget_config();
            if let Some(tokens) = youtube.tokens().filter(|_| with_token) {
                tokens.invalidate();
            }
            let new = youtube
                .prepare(profile, &id, &options, &request, None)
                .ok()?;
            (new.format.itag == itag && new.len == len).then_some(new.origin)
        })
    }

    /// Con `video` cerca il filmato, alto al massimo così, al posto dell'audio.
    pub(crate) fn prepare(
        &self,
        profile: &'static Profile,
        id: &str,
        options: &Options,
        request: &Request,
        video: Option<u32>,
    ) -> Result<Ready, Attempt> {
        let client = &profile.client;
        let failed =
            |fault: Fault, e: &dyn std::fmt::Display| Attempt::Failed(fault, e.to_string());

        let mut player_url = String::new();
        let mut timestamp = None;
        if client.timestamp || profile.cipher {
            player_url = self
                .session
                .watch_config(id)
                .map_err(|e| failed(Fault::Request, &e))?
                .player;
            timestamp = Some(
                self.cipher
                    .timestamp(&player_url)
                    .map_err(|e| failed(Fault::Request, &e))?,
            );
        }

        let premium = profile.premium(request);
        let rules = [&profile.player_token, &profile.media_token];
        let without_failed = options.excluded.contains(&format!("{}__nopo", profile.id));
        let must = rules.iter().any(|r| r.required(premium)) || without_failed;
        let can = !premium && rules.iter().any(|r| r.available(&request.tokens));
        let visitor = self.session.known_visitor();
        let (mut player_token, mut media_token, mut late) = (None, None, None);
        if let Some(provider) = self.tokens().filter(|_| can) {
            let visitor = visitor
                .ok_or_else(|| Attempt::Failed(Fault::Token, tr("the visitor is missing").into()))?;
            if must {
                let tokens = provider
                    .mint(id, &visitor)
                    .map_err(|e| failed(Fault::Token, &e))?;
                player_token = (profile.player_token.need != Need::None).then_some(tokens.player);
                media_token = Some(tokens.media);
            } else if client.sabr {
                // Facoltativo: l'audio parte subito e il token si aggiunge quando arriva.
                let pending = Arc::new(PendingToken::default());
                let (slot, id) = (pending.clone(), id.to_owned());
                std::thread::spawn(move || {
                    let token = provider
                        .mint(&id, &visitor)
                        .ok()
                        .and_then(|t| BASE64.decode(t.media).ok());
                    slot.set(token);
                });
                late = Some(pending);
            }
        } else if must && !premium {
            return Err(Attempt::Failed(Fault::Token, tr("a token is needed").into()));
        }

        let response = self.player(profile, id, timestamp, player_token.as_deref())?;
        let duration = |f: &Format| f.approx_duration_ms.or(response.duration_ms()).unwrap_or(0);
        if client.sabr {
            let formats = &response.streaming_data.adaptive_formats;
            let format = best_audio(formats, options.quality, |f| response.sabr_audio(f)).cloned();
            let format =
                format.ok_or_else(|| failed(Fault::Playability, &tr("no SABR audio format")))?;
            let token = media_token
                .as_deref()
                .and_then(|t| BASE64.decode(t).ok())
                .map(|t| Arc::new(PendingToken::ready(t)));
            let with_token = token.is_some();
            let bootstrap =
                self.bootstrap(profile, &player_url, &response, &format, token.or(late))?;
            let len = format
                .content_length
                .ok_or_else(|| failed(Fault::Playability, &"lunghezza sconosciuta"))?;
            let duration_ms = bootstrap.duration_ms;
            return Ok(Ready {
                origin: Origin::Sabr(Box::new(bootstrap)),
                len,
                duration_ms,
                format,
                response,
                with_token,
            });
        }

        let format = if profile.transports == [Transport::Progressive] {
            let muxed =
                |f: &&Format| f.width.is_some() && f.audio_sample_rate.is_some() && f.url.is_some();
            response.streaming_data.formats.iter().find(muxed).cloned()
        } else if let Some(height) = video {
            best_video(&response.streaming_data.adaptive_formats, height).cloned()
        } else {
            best_audio(
                &response.streaming_data.adaptive_formats,
                options.quality,
                |f| f.url.is_some() || f.signature_cipher.is_some(),
            )
            .cloned()
        };
        let mut format =
            format.ok_or_else(|| failed(Fault::Playability, &tr("no direct address")))?;
        let url = self
            .playable_url(&player_url, &format)
            .map_err(|e| failed(Fault::Playability, &e))?;
        let url = with_params(&url, media_token.as_deref())
            .ok_or_else(|| failed(Fault::Playability, &tr("invalid address")))?;
        let len = match format.content_length {
            Some(len) => len,
            None => self
                .probe_len(client, &url)
                .ok_or_else(|| failed(Fault::Media, &"lunghezza sconosciuta"))?,
        };
        format.content_length = Some(len);
        format.url = None;
        let duration_ms = duration(&format);
        let origin = Origin::Direct { client, url };
        Ok(Ready {
            origin,
            len,
            duration_ms,
            format,
            response,
            with_token: media_token.is_some(),
        })
    }

    fn player(
        &self,
        profile: &Profile,
        id: &str,
        timestamp: Option<u32>,
        token: Option<&str>,
    ) -> Result<PlayerResponse, Attempt> {
        let client = &profile.client;
        let mut body = json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        if !client.music_endpoint {
            body["videoCheckOk"] = true.into();
        }
        if client.timestamp {
            let mut playback = json!({ "signatureTimestamp": timestamp });
            if !client.music_endpoint {
                playback["html5Preference"] = "HTML5_PREF_WANTS".into();
            }
            body["playbackContext"] = json!({ "contentPlaybackContext": playback });
        }
        if let Some(token) = token {
            body["serviceIntegrityDimensions"] = json!({ "poToken": token });
        }
        let value = self.session.post(client, "player", body, true);
        let value = value.map_err(|e| Attempt::Failed(Fault::Request, e.to_string()))?;
        let response: PlayerResponse = serde_json::from_value(value)
            .map_err(|e| Attempt::Failed(Fault::Request, e.to_string()))?;
        // YouTube a volte risponde con un altro video al posto di quello chiesto.
        if response
            .video_details
            .as_ref()
            .is_some_and(|d| !d.video_id.is_empty() && d.video_id != id)
        {
            return Err(Attempt::Failed(
                Fault::Playability,
                tr("answer for another video").into(),
            ));
        }
        let status = &response.playability_status;
        let usable = !response.streaming_data.adaptive_formats.is_empty()
            || !response.streaming_data.formats.is_empty();
        if status.status != "OK" && !(client.skip_validation && usable) {
            let text = status
                .reason
                .clone()
                .unwrap_or_else(|| status.status.clone());
            return Err(match status.why() {
                Reason::Other => Attempt::Failed(Fault::Playability, text),
                reason => Attempt::Refused(reason, text),
            });
        }
        if response.is_live() {
            return Err(self.live(profile, id, response, token));
        }
        Ok(response)
    }

    /// Non tutti i client danno le dirette in HLS: chi non lo fa lascia il posto al prossimo.
    fn live(
        &self,
        profile: &Profile,
        id: &str,
        response: PlayerResponse,
        token: Option<&str>,
    ) -> Attempt {
        let url = response
            .streaming_data
            .hls_manifest_url
            .and_then(|url| manifest_url(&url));
        let Some(url) = url else {
            return Attempt::Refused(Reason::Unavailable, tr("the live stream has no audio").into());
        };
        let details = response.video_details.unwrap_or_default();
        let source = Source {
            agent: self.session.agent.clone(),
            headers: profile.client.media_headers(),
            url,
        };
        let kind = if token.is_some() { "po" } else { "nopo" };
        Attempt::Live(Box::new(Live::new(
            source,
            id,
            details.title,
            details.author,
            format!("{}__{kind}", profile.id),
            response.playback_tracking,
        )))
    }

    fn bootstrap(
        &self,
        profile: &'static Profile,
        player: &str,
        response: &PlayerResponse,
        audio: &Format,
        token: Option<Arc<PendingToken>>,
    ) -> Result<Bootstrap, Attempt> {
        let missing =
            |what: &str| Attempt::Failed(Fault::Playability, trf!("SABR without {what}", what = what));
        let client = &profile.client;
        let url = response
            .streaming_data
            .server_abr_streaming_url
            .as_deref()
            .ok_or_else(|| missing("indirizzo"))?;
        let url = self
            .transform_n(player, url)
            .map_err(|e| Attempt::Failed(Fault::Playability, e.to_string()))?;
        let config = response
            .player_config
            .media_common_config
            .media_ustreamer_request_config
            .video_playback_ustreamer_config
            .as_deref();
        let config = config.and_then(|c| BASE64.decode(c.replace('+', "-").replace('/', "_")).ok());
        let video = response.sabr_video().ok_or_else(|| missing("video"))?;
        let details = response
            .video_details
            .as_ref()
            .ok_or_else(|| missing("dettagli"))?;
        let version = self.session.context(client)["client"]["clientVersion"]
            .as_str()
            .unwrap_or(client.version)
            .to_owned();
        Ok(Bootstrap {
            video_id: details.video_id.clone(),
            url: checked_url(&url).map_err(|e| Attempt::Failed(Fault::Playability, e.message))?,
            config: config.ok_or_else(|| missing("configurazione"))?,
            client_number: client.number,
            client_version: version,
            audio: sabr_id(audio),
            video: sabr_id(video),
            video_height: video.height.unwrap_or(144),
            duration_ms: audio
                .approx_duration_ms
                .or(response.duration_ms())
                .ok_or_else(|| missing("durata"))?,
            length: audio.content_length,
            audio_track: audio.audio_track.as_ref().and_then(|t| t.id.clone()),
            is_drc: audio.is_drc,
            user_agent: client.user_agent,
            origin: matches!(client.name, "WEB_REMIX" | "MWEB" | "WEB").then(|| client.origin()),
            token,
        })
    }

    /// Indirizzo dell'audio con firma e `n` a posto.
    fn playable_url(&self, player: &str, format: &Format) -> Result<String, Error> {
        let Some(cipher) = &format.signature_cipher else {
            return self.transform_n(player, format.url.as_deref().unwrap_or_default());
        };
        let bad = || Error::Unexpected(tr("unreadable signature").into());
        let field = |name: &str| {
            url::form_urlencoded::parse(cipher.as_bytes())
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.into_owned())
        };
        let (url, signature) = field("url").zip(field("s")).ok_or_else(bad)?;
        let mut url = Url::parse(&url).map_err(|_| bad())?;
        let n = n_parameter(&url);
        let solved = self
            .cipher
            .solve(player, vec![signature], n.clone().into_iter().collect())?;
        let signature = solved
            .signatures
            .into_iter()
            .next()
            .flatten()
            .ok_or_else(bad)?;
        url.query_pairs_mut().append_pair(
            &field("sp").unwrap_or_else(|| "signature".into()),
            &signature,
        );
        match n {
            Some(_) => replace_n(
                &url,
                &solved.ns.into_iter().next().flatten().ok_or_else(bad)?,
            ),
            None => Ok(url.into()),
        }
    }

    /// Senza la trasformazione di `n` YouTube dà l'audio lentissimo, o non lo dà.
    fn transform_n(&self, player: &str, url: &str) -> Result<String, Error> {
        let parsed =
            Url::parse(url).map_err(|_| Error::Unexpected(tr("invalid address").into()))?;
        let Some(n) = n_parameter(&parsed).filter(|_| !player.is_empty()) else {
            return Ok(url.into());
        };
        let solved = self
            .cipher
            .solve(player, vec![], vec![n])?
            .ns
            .into_iter()
            .next()
            .flatten();
        replace_n(
            &parsed,
            &solved.ok_or_else(|| Error::Unexpected(tr("parameter n not deciphered").into()))?,
        )
    }

    pub(crate) fn probe_len(&self, client: &crate::Client, url: &str) -> Option<u64> {
        let mut request = self.session.agent.get(url).header("Range", "bytes=0-0");
        for (name, value) in client.media_headers() {
            request = request.header(name, value);
        }
        request
            .call()
            .ok()?
            .headers()
            .get("content-range")?
            .to_str()
            .ok()?
            .rsplit('/')
            .next()?
            .parse()
            .ok()
    }
}

/// Client che parte subito: niente token, niente player web da scaricare.
pub(crate) fn is_fast(profile: &Profile, request: &Request) -> bool {
    let premium = profile.premium(request);
    !profile.client.timestamp
        && !profile.progressive_only()
        && ![&profile.player_token, &profile.media_token]
            .iter()
            .any(|r| r.required(premium))
}

fn n_parameter(url: &Url) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == "n")
        .map(|(_, v)| v.into_owned())
}

fn replace_n(url: &Url, n: &str) -> Result<String, Error> {
    let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let mut url = url.clone();
    url.query_pairs_mut().clear().extend_pairs(
        pairs
            .iter()
            .map(|(k, v)| (k.as_str(), if k == "n" { n } else { v.as_str() })),
    );
    Ok(url.into())
}

/// Aggiunge il token e il codice di riproduzione. Accetta solo i server audio di Google.
fn with_params(url: &str, token: Option<&str>) -> Option<String> {
    let mut url = Url::parse(url).ok()?;
    let host = url.host_str()?;
    let google = ["googlevideo.com", "youtube.com"]
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")));
    if url.scheme() != "https" || !google || url.path() != "/videoplayback" {
        return None;
    }
    let has = |url: &Url, name: &str| url.query_pairs().any(|(k, _)| k == name);
    if let Some(token) = token.filter(|_| !has(&url, "pot")) {
        url.query_pairs_mut().append_pair("pot", token);
    }
    if !has(&url, "cpn") {
        url.query_pairs_mut().append_pair("cpn", &nonce());
    }
    Some(url.into())
}

/// L'elenco di una diretta, solo dai server di Google e con il codice di riproduzione.
fn manifest_url(url: &str) -> Option<String> {
    let mut url = Url::parse(url).ok()?;
    let host = url.host_str()?;
    let google = ["googlevideo.com", "youtube.com"]
        .iter()
        .any(|h| host == *h || host.ends_with(&format!(".{h}")));
    let path = url.path();
    let manifest = path.starts_with("/manifest/") || path.starts_with("/api/manifest/");
    if url.scheme() != "https" || !google || !manifest {
        return None;
    }
    if !url.query_pairs().any(|(k, _)| k == "cpn") {
        url.query_pairs_mut().append_pair("cpn", &nonce());
    }
    Some(url.into())
}

/// Codice casuale di 16 caratteri con cui YouTube riconosce un singolo ascolto.
pub fn nonce() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let random = || RandomState::new().build_hasher().finish().to_le_bytes();
    URL_SAFE.encode([random(), random()].concat())[..16].into()
}

/// Il profilo a cui appartiene un id come `WEB_REMIX__po`.
pub fn profile_of(id: &str) -> Option<&'static Profile> {
    find(id.split("__").next()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggiunge_i_parametri_solo_ai_server_di_google() {
        let url = with_params("https://r1.googlevideo.com/videoplayback?a=1", Some("t=k")).unwrap();
        assert!(url.contains("a=1&pot=t%3Dk&cpn="));
        assert!(with_params("https://example.com/videoplayback", None).is_none());
        assert!(with_params("http://r1.googlevideo.com/videoplayback", None).is_none());
        let kept = with_params(
            "https://r1.googlevideo.com/videoplayback?pot=x&cpn=y",
            Some("z"),
        )
        .unwrap();
        assert!(kept.ends_with("?pot=x&cpn=y"));
    }

    #[test]
    fn cambia_solo_n() {
        let url =
            Url::parse("https://r1.googlevideo.com/videoplayback?sn=1&n=abc&x=a%2Fb").unwrap();
        assert_eq!(n_parameter(&url).as_deref(), Some("abc"));
        assert_eq!(
            replace_n(&url, "Z").unwrap(),
            "https://r1.googlevideo.com/videoplayback?sn=1&n=Z&x=a%2Fb"
        );
    }

    #[test]
    fn solo_dirette_di_google() {
        let url =
            manifest_url("https://manifest.googlevideo.com/api/manifest/hls_variant/x").unwrap();
        assert!(url.contains("?cpn="));
        assert!(manifest_url("https://example.com/api/manifest/x").is_none());
        assert!(manifest_url("https://r1.googlevideo.com/videoplayback").is_none());
    }

    #[test]
    fn codici_casuali() {
        let (a, b) = (nonce(), nonce());
        assert_eq!(a.len(), 16);
        assert_ne!(a, b);
    }
}
