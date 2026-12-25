//! Le richieste, separate da chi le manda: i test usano risposte finte.

use kalulu_lang::tr;
use std::time::Duration;

pub struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    /// Con un corpo è una POST.
    pub body: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Response {
    pub status: u16,
    pub body: String,
    pub location: Option<String>,
    pub retry_after: Option<u64>,
    pub set_cookies: Vec<String>,
}

pub trait Transport: Send + Sync {
    /// Un errore qui vuol dire che la risposta non è arrivata; gli errori HTTP sono risposte.
    fn send(&self, request: &Request) -> Result<Response, String>;
}

const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:153.0) Gecko/20100101 Firefox/153.0";
const MAX_BODY: u64 = 2 << 20;

pub struct Http(ureq::Agent);

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(USER_AGENT)
            .build();
        Self(config.into())
    }
}

impl Transport for Http {
    fn send(&self, request: &Request) -> Result<Response, String> {
        let response = match &request.body {
            Some(body) => request
                .headers
                .iter()
                .fold(self.0.post(&request.url), |r, (k, v)| r.header(*k, v))
                .send(body.as_str()),
            None => request
                .headers
                .iter()
                .fold(self.0.get(&request.url), |r, (k, v)| r.header(*k, v))
                .call(),
        };
        // Il messaggio d'errore non deve portarsi dietro l'indirizzo.
        let mut response = response.map_err(|e| short(&e))?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(String::from)
        };
        let cookies = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok());
        Ok(Response {
            status: response.status().as_u16(),
            location: header("location"),
            retry_after: header("retry-after").and_then(|v| v.parse().ok()),
            set_cookies: cookies.map(String::from).collect(),
            body: response
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_to_string()
                .map_err(|e| short(&e))?,
        })
    }
}

fn short(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Io(e) => e.kind().to_string(),
        ureq::Error::Timeout(_) => "tempo scaduto".into(),
        ureq::Error::HostNotFound => tr("address not found").into(),
        ureq::Error::BodyExceedsLimit(_) => tr("answer too large").into(),
        _ => tr("connection failed").into(),
    }
}
