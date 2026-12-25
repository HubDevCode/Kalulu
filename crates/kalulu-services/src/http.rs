//! Richieste e risposte, con quello che serve per decidere se riprovare.

use kalulu_lang::{tr, trf};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;
use ureq::http::{Response, StatusCode};

const MAX_BODY: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Vale la pena riprovare più tardi.
    Retry,
    Permanent,
    /// L'accesso non vale più, o è sbagliato.
    SignedOut,
}

#[derive(Debug, Clone, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    pub message: String,
    pub kind: Kind,
    pub retry_after: Option<Duration>,
    /// Il numero di errore di Last.fm.
    pub code: Option<i64>,
}

impl Error {
    pub(crate) fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind,
            retry_after: None,
            code: None,
        }
    }

    fn of_status(status: StatusCode) -> Kind {
        match status.as_u16() {
            401 | 403 => Kind::SignedOut,
            408 | 425 | 429 | 500.. => Kind::Retry,
            _ => Kind::Permanent,
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        // L'indirizzo può contenere una chiave: nel messaggio non ci va.
        let kind = if matches!(e, ureq::Error::BadUri(_)) {
            Kind::Permanent
        } else {
            Kind::Retry
        };
        Self::new(kind, tr("the service isn't responding"))
    }
}

pub(crate) fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .user_agent("Kalulu")
        .build()
        .into()
}

pub(crate) struct Reply {
    pub status: StatusCode,
    pub body: Option<Value>,
    pub retry_after: Option<Duration>,
}

pub(crate) fn read(mut response: Response<ureq::Body>) -> Reply {
    let header = |name: &str| {
        response
            .headers()
            .get(name)?
            .to_str()
            .ok()
            .map(str::to_string)
    };
    let until = |when: SystemTime| when.duration_since(SystemTime::now()).unwrap_or_default();
    let retry_after = header("Retry-After")
        .and_then(|v| match v.trim().parse() {
            Ok(seconds) => Some(Duration::from_secs(seconds)),
            Err(_) => httpdate::parse_http_date(v.trim()).ok().map(until),
        })
        .or_else(|| {
            Some(until(
                UNIX_EPOCH + Duration::from_secs(header("ratelimit-reset")?.parse().ok()?),
            ))
        });
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_json()
        .ok();
    Reply {
        status: response.status(),
        body,
        retry_after,
    }
}

impl Reply {
    pub fn error(&self, message: Option<&str>) -> Error {
        let message = message.map_or_else(
            || trf!("the service answered {}", self.status.as_u16()),
            String::from,
        );
        Error {
            retry_after: self.retry_after,
            ..Error::new(Error::of_status(self.status), message)
        }
    }

    /// Il contenuto, se è andata bene.
    pub fn success(self) -> Result<Value, Error> {
        match &self.body {
            Some(_) if self.status.is_success() => Ok(self.body.expect("appena controllato")),
            body => {
                let get = |key: &str| body.as_ref()?.get(key)?.as_str();
                Err(self.error(get("message").or(get("error"))))
            }
        }
    }
}

/// `2026-12-23T10:00:00.000Z`
pub(crate) fn iso(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, rest) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    // Calendario civile di Howard Hinnant.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + u64::from(month <= 2);
    let (h, m, s) = (rest / 3600, rest / 60 % 60, rest % 60);
    format!(
        "{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{:03}Z",
        since.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date() {
        assert_eq!(
            iso(UNIX_EPOCH + Duration::from_millis(1_709_210_096_789)),
            "2024-02-29T12:34:56.789Z"
        );
        assert_eq!(iso(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
    }
}
