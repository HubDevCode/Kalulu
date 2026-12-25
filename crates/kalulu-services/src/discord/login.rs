//! L'accesso a Discord come lo fa Meld: OAuth ufficiale con PKCE, senza mai vedere la password.
//! Il codice arriva all'indirizzo registrato per l'app di Kalulu, che chi mostra la pagina intercetta.

use kalulu_lang::tr;
use super::APPLICATION;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Dove Discord rimanda dopo il consenso.
pub const RETURN: &str = "kalulu-auth://discord/callback";
const SCOPES: &str = "openid sdk.social_layer_presence";
pub(super) const API: &str = "https://discord.com/api";
pub(super) const AGENT: &str = concat!("Kalulu/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("{}", tr("Discord denied the authorization"))]
    Denied,
    #[error("{}", tr("Discord sign-in failed: try again"))]
    Exchange,
    #[error("{}", tr("Your Discord sign-in has expired: connect it again"))]
    Expired,
    #[error("{}", tr("Discord refused the connection"))]
    Refused,
    #[error("{}", tr("Discord isn't responding, I'll keep trying"))]
    Network,
}

/// Le chiavi dell'account. Niente `Debug`: non devono finire in un registro.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
    /// In secondi dal 1970; 0 se non si sa.
    pub expires: u64,
}

pub(super) fn seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

impl Tokens {
    /// Meld le rinnova quando manca meno di un'ora.
    pub(super) fn stale(&self) -> bool {
        self.expires > 0 && self.expires < seconds() + 3600
    }
}

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .user_agent(AGENT)
        .build()
        .into()
}

fn random(length: usize) -> String {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("il sistema non dà numeri a caso");
    BASE64.encode(bytes)
}

/// Un accesso in corso: vale solo la risposta che porta lo stesso `state`.
pub struct Attempt {
    pub address: String,
    verifier: String,
    state: String,
}

impl Default for Attempt {
    fn default() -> Self {
        let (verifier, state) = (random(64), random(16));
        let challenge = BASE64.encode(Sha256::digest(&verifier));
        let address = format!(
            "https://discord.com/oauth2/authorize?client_id={APPLICATION}&response_type=code&redirect_uri={}&scope={}&state={state}&code_challenge_method=S256&code_challenge={challenge}",
            RETURN.replace(':', "%3A").replace('/', "%2F"),
            SCOPES.replace(' ', "%20"),
        );
        Self { address, verifier, state }
    }
}

impl Attempt {
    /// Dal ritorno di Discord alle chiavi. Usa la rete.
    pub fn finish(&self, returned: &str) -> Result<Tokens, Problem> {
        let code = self.code(returned)?;
        exchange(API, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", RETURN), ("code_verifier", &self.verifier)])
    }

    fn code(&self, returned: &str) -> Result<String, Problem> {
        let query = returned.strip_prefix(RETURN).and_then(|r| r.strip_prefix('?')).ok_or(Problem::Exchange)?;
        let (mut code, mut state, mut error) = (None, None, None);
        for (name, value) in query.split('&').filter_map(|p| p.split_once('=')) {
            let place = match name {
                "code" => &mut code,
                "state" => &mut state,
                "error" => &mut error,
                _ => continue,
            };
            // Un nome ripetuto è una risposta costruita male.
            if place.replace(plain(value)).is_some() {
                return Err(Problem::Exchange);
            }
        }
        if state.as_deref() != Some(self.state.as_str()) {
            return Err(Problem::Exchange);
        }
        if error.is_some() {
            return Err(Problem::Denied);
        }
        code.filter(|c| !c.is_empty()).ok_or(Problem::Exchange)
    }
}

/// Toglie le codifiche `%xx` e `+`.
fn plain(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
        match (first, hex(tail.first()), hex(tail.get(1))) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                rest = &tail[2..];
                continue;
            }
            (b'+', ..) => out.push(b' '),
            _ => out.push(*first),
        }
        rest = tail;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn renew(api: &str, refresh: &str) -> Result<Tokens, Problem> {
    exchange(api, &[("grant_type", "refresh_token"), ("refresh_token", refresh)])
}

fn exchange(api: &str, fields: &[(&str, &str)]) -> Result<Tokens, Problem> {
    let form = [("client_id", APPLICATION)].into_iter().chain(fields.iter().copied());
    let mut answer = agent().post(format!("{api}/v10/oauth2/token")).send_form(form).map_err(|_| Problem::Network)?;
    let status = answer.status();
    let body: Value = answer.body_mut().read_json().unwrap_or_default();
    if !status.is_success() {
        return Err(if status.as_u16() == 400 && body["error"] == "invalid_grant" { Problem::Expired } else { Problem::Network });
    }
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
    let tokens = Tokens {
        access: text("access_token"),
        refresh: text("refresh_token"),
        expires: body["expires_in"].as_u64().map_or(0, |s| seconds() + s),
    };
    if tokens.access.is_empty() { Err(Problem::Network) } else { Ok(tokens) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_answer_counts() {
        let attempt = Attempt::default();
        assert!(attempt.address.contains("redirect_uri=kalulu-auth%3A%2F%2Fdiscord%2Fcallback&scope=openid%20sdk.social_layer_presence"));
        assert!(attempt.verifier.len() == 86 && !attempt.address.contains(&attempt.verifier));
        let back = |rest: &str| attempt.code(&format!("{RETURN}?{}", rest.replace("STATE", &attempt.state)));
        assert_eq!(back("code=a%2Bb&state=STATE"), Ok("a+b".into()));
        assert_eq!(back("code=a&state=altro"), Err(Problem::Exchange));
        assert_eq!(back("code=a"), Err(Problem::Exchange));
        assert_eq!(back("code=a&code=b&state=STATE"), Err(Problem::Exchange));
        assert_eq!(back("error=access_denied&state=STATE"), Err(Problem::Denied));
        assert_eq!(attempt.code("kalulu-auth://altro/callback?code=a"), Err(Problem::Exchange));
        assert_ne!(Attempt::default().state, attempt.state);
    }
}
