//! L'accesso: dal cookie di chi ascolta ai gettoni che servono alle richieste.

use crate::model::{Error, Result};
use crate::net::{Request, Response, Transport};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;

pub const APP_VERSION: &str = "1.2.96.390.gd46a85db";
const CLIENT_ID: &str = "d8a5ed958d274c2e8ee717e6a4b0971d";
const HOST: &str = "https://open.spotify.com";
const TOTP_VERSION: u32 = 61;
const EXPIRY_MARGIN_MS: i64 = 60_000;
const CLIENT_TOKEN_TTL_MS: i64 = 13 * 24 * 3_600_000;
const FAILURE_TTL_MS: i64 = 30_000;
const OFFLINE_TTL_MS: i64 = 5_000;

/// Da tenere in un posto sicuro: chi ce l'ha entra nell'account.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub cookies: BTreeMap<String, String>,
    pub access_token: Option<String>,
    pub access_expires_ms: i64,
    pub client_token: Option<String>,
    pub client_fetched_ms: i64,
}

// Senza valori: una stampa per sbaglio non deve mostrare l'accesso.
impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Session {{ collegata: {} }}", self.is_logged_in())
    }
}

impl Session {
    pub fn is_logged_in(&self) -> bool {
        self.cookies
            .get("sp_dc")
            .is_some_and(|c| !c.trim().is_empty())
    }
}

#[derive(Clone, PartialEq)]
pub struct Tokens {
    pub access: String,
    pub client: String,
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..20].copy_from_slice(&Sha1::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner = Sha1::new()
        .chain_update(block.map(|b| b ^ 0x36))
        .chain_update(message)
        .finalize();
    Sha1::new()
        .chain_update(block.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// RFC 4226.
fn hotp(key: &[u8], counter: u64, digits: u32) -> String {
    let digest = hmac_sha1(key, &counter.to_be_bytes());
    let at = usize::from(digest[19] & 15);
    let binary =
        u32::from_be_bytes(digest[at..at + 4].try_into().expect("quattro byte")) & 0x7fff_ffff;
    format!(
        "{:0width$}",
        binary % 10u32.pow(digits),
        width = digits as usize
    )
}

/// Il codice a tempo che il sito manda insieme alla richiesta.
fn totp(now_ms: i64) -> String {
    const SECRET: &[u8] = b",7/*F(\"rLJ2oxaKL^f+E1xvP@N";
    let key: String = SECRET
        .iter()
        .enumerate()
        .map(|(i, c)| (usize::from(*c) ^ (i % 33 + 9)).to_string())
        .collect();
    hotp(key.as_bytes(), now_ms.max(0) as u64 / 30_000, 6)
}

#[derive(Default)]
pub struct Auth {
    pub session: Session,
    /// Senza accesso Spotify dà comunque un gettone, buono solo per cercare.
    pub anonymous: bool,
    /// Quanto è avanti l'orologio di Spotify rispetto al nostro.
    clock_offset: i64,
    /// Dopo un rifiuto si aspetta un po' prima di richiedere.
    failure: Option<(Error, i64)>,
}

impl Auth {
    pub fn new(session: Session) -> Self {
        Self {
            session,
            ..Default::default()
        }
    }

    pub fn invalidate(&mut self, stale: &Tokens) {
        if self.session.access_token.as_ref() == Some(&stale.access) {
            self.session.access_token = None;
            self.session.client_token = None;
        }
    }

    /// I gettoni validi adesso. Il secondo valore dice se la sessione è cambiata e va salvata.
    pub fn tokens(&mut self, net: &dyn Transport, now: i64) -> Result<(Tokens, bool)> {
        if let Some((error, until)) = &self.failure
            && now < *until
        {
            return Err(error.clone());
        }
        if !self.anonymous && !self.session.is_logged_in() {
            return Err(Error::NotLoggedIn);
        }
        self.failure = None;
        let before = self.session.clone();
        let result = self.renew(net, now);
        if let Err(error) = &result {
            let ttl = match error {
                Error::Offline(_) | Error::Unavailable(_) => OFFLINE_TTL_MS,
                _ => FAILURE_TTL_MS,
            };
            self.failure = Some((error.clone(), now + ttl));
        }
        Ok((result?, self.session != before))
    }

    fn renew(&mut self, net: &dyn Transport, now: i64) -> Result<Tokens> {
        let access = self.session.access_token.clone();
        let access = match access
            .filter(|_| now + self.clock_offset < self.session.access_expires_ms - EXPIRY_MARGIN_MS)
        {
            Some(access) => access,
            None => {
                let (access, expires) = self.fetch_access(net, now)?;
                // Un orologio sballato non deve farci chiedere un gettone a ogni richiesta.
                self.session.access_expires_ms =
                    expires.max(now + self.clock_offset + 2 * EXPIRY_MARGIN_MS);
                self.session.access_token = Some(access.clone());
                access
            }
        };
        let client = self.session.client_token.clone();
        let client =
            match client.filter(|_| now - self.session.client_fetched_ms < CLIENT_TOKEN_TTL_MS) {
                Some(client) => client,
                None => {
                    let client = self.fetch_client(net)?;
                    self.session.client_token = Some(client.clone());
                    self.session.client_fetched_ms = now;
                    client
                }
            };
        Ok(Tokens { access, client })
    }

    fn cookies(&self) -> String {
        self.session
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn get(&mut self, net: &dyn Transport, url: String) -> Result<Response> {
        let headers = vec![
            ("Accept", "*/*".into()),
            ("Referer", format!("{HOST}/")),
            ("Cookie", self.cookies()),
        ];
        let response = net
            .send(&Request {
                url,
                headers,
                body: None,
            })
            .map_err(Error::Offline)?;
        for cookie in &response.set_cookies {
            let (pair, options) = cookie.split_once(';').unwrap_or((cookie, ""));
            if let Some((name, value)) = pair.split_once('=') {
                let (name, value) = (name.trim(), value.trim());
                if value.is_empty() || options.to_lowercase().contains("max-age=0") {
                    self.session.cookies.remove(name);
                } else {
                    self.session.cookies.insert(name.into(), value.into());
                }
            }
        }
        Ok(response)
    }

    fn request_access(&mut self, net: &dyn Transport, now: i64) -> Result<Response> {
        let (code, server) = (totp(now), totp(now + self.clock_offset));
        let query = format!(
            "reason=init&productType=web-player&totp={code}&totpServer={server}&totpVer={TOTP_VERSION}"
        );
        self.get(net, format!("{HOST}/api/token?{query}"))
    }

    fn fetch_access(&mut self, net: &dyn Transport, now: i64) -> Result<(String, i64)> {
        let mut response = self.request_access(net, now)?;
        if response.status == 400 && self.learn_time(net, now)? {
            response = self.request_access(net, now)?;
        }
        match response.status {
            200..=299 => {}
            300..=399
                if response
                    .location
                    .as_ref()
                    .is_some_and(|l| l.contains("_authfailed=1")) =>
            {
                return Err(Error::Expired);
            }
            401 | 403 => return Err(Error::Expired),
            429 => return Err(Error::RateLimited(FAILURE_TTL_MS as u64 / 1000)),
            status @ 500.. => return Err(Error::Unavailable(status)),
            status => {
                return Err(Error::Changed(format!(
                    "il gettone ha dato errore {status}"
                )));
            }
        }
        let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
        if !self.anonymous && body["isAnonymous"].as_bool().unwrap_or(true) && body.is_object() {
            return Err(Error::Expired);
        }
        let access = body["accessToken"]
            .as_str()
            .ok_or_else(|| Error::Changed("nessun gettone nella risposta".into()))?;
        Ok((
            access.into(),
            body["accessTokenExpirationTimestampMs"]
                .as_i64()
                .unwrap_or(0),
        ))
    }

    /// Vero se l'orologio del computer è fuori di più di trenta secondi.
    fn learn_time(&mut self, net: &dyn Transport, now: i64) -> Result<bool> {
        let response = self.get(net, format!("{HOST}/api/server-time"))?;
        let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
        let Some(seconds) = body["serverTime"]
            .as_i64()
            .filter(|_| response.status == 200)
        else {
            return Ok(false);
        };
        let offset = seconds * 1000 - now;
        let moved = (offset - self.clock_offset).abs() >= 30_000;
        if moved {
            self.clock_offset = offset;
        }
        Ok(moved)
    }

    fn fetch_client(&self, net: &dyn Transport) -> Result<String> {
        let device = self
            .session
            .cookies
            .get("sp_t")
            .cloned()
            .unwrap_or_else(kalulu_youtube::nonce);
        let body = json!({ "client_data": {
            "client_version": APP_VERSION,
            "client_id": CLIENT_ID,
            "js_sdk_data": {
                "device_brand": "unknown", "device_model": "unknown", "os": "linux", "os_version": "unknown",
                "device_id": device, "device_type": "computer"
            }
        }});
        let headers = vec![
            ("Accept", "application/json".into()),
            ("Content-Type", "application/json".into()),
            ("Origin", HOST.into()),
            ("Referer", format!("{HOST}/")),
        ];
        let url = "https://clienttoken.spotify.com/v1/clienttoken".into();
        let response = net
            .send(&Request {
                url,
                headers,
                body: Some(body.to_string()),
            })
            .map_err(Error::Offline)?;
        match response.status {
            200..=399 => {}
            429 => return Err(Error::RateLimited(FAILURE_TTL_MS as u64 / 1000)),
            status @ 500.. => return Err(Error::Unavailable(status)),
            status => {
                return Err(Error::Changed(format!(
                    "il gettone del client ha dato errore {status}"
                )));
            }
        }
        let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
        let token = body["granted_token"]["token"].as_str();
        token
            .map(String::from)
            .ok_or_else(|| Error::Changed("nessun gettone del client".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codici_a_tempo_come_da_standard() {
        let hex = |d: [u8; 20]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(hmac_sha1(b"Jefe", b"what do ya want for nothing?")),
            "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79"
        );
        assert_eq!(
            hex(hmac_sha1(
                &[0xaa; 80],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "aa4ae5e15272d00e95705637ce8a3b55ed402112"
        );
        let key = b"12345678901234567890";
        let codes = [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ];
        for (i, code) in codes.iter().enumerate() {
            assert_eq!(hotp(key, i as u64, 6), *code);
        }
        assert_eq!(hotp(key, 1_111_111_109 / 30, 8), "07081804");
        assert_eq!(totp(1_800_000_000_000), totp(1_800_000_029_999));
        assert_eq!(totp(1_800_000_000_000).len(), 6);
    }

    #[test]
    fn la_sessione_non_si_stampa() {
        let cookies = BTreeMap::from([("sp_dc".into(), "segreto".into())]);
        assert!(
            !format!(
                "{:?}",
                Session {
                    cookies,
                    ..Default::default()
                }
            )
            .contains("segreto")
        );
    }
}
