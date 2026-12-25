//! Collegamento con InnerTube: lingua, visitatore, account e richieste.

use kalulu_lang::tr;
use crate::client::{self, Client};
use crate::{Error, find_visitor};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::RequestBuilder;

/// Lingua e paese dei contenuti, come li vuole YouTube (`it`, `IT`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Locale {
    pub language: String,
    pub country: String,
}

impl Locale {
    /// Dalla lingua del sistema (`it_IT.UTF-8`, o `it-IT` su Windows).
    pub fn system() -> Self {
        let tag = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
        #[cfg(windows)]
        let tag = tag.or_else(kalulu_windows::language);
        Self::parse(&tag.unwrap_or_default())
    }

    fn parse(tag: &str) -> Self {
        let tag = tag.split(['.', '@']).next().unwrap_or_default();
        let (language, country) = tag.split_once(['_', '-']).unwrap_or((tag, ""));
        let known = !language.is_empty() && !matches!(language, "C" | "POSIX");
        if known {
            Self {
                language: language.to_lowercase(),
                country: country.to_uppercase(),
            }
        } else {
            Self {
                language: "en".into(),
                country: "US".into(),
            }
        }
    }

    pub fn accept_language(&self) -> String {
        let tag = self.language.replace('_', "-");
        let base = tag.split('-').next().unwrap_or_default().to_owned();
        let regional = if tag.contains('-') || self.country.is_empty() {
            tag
        } else {
            format!("{tag}-{}", self.country)
        };
        if regional == base {
            regional
        } else {
            format!("{regional},{base};q=0.9")
        }
    }
}

/// Un account YouTube: i cookie della pagina di accesso e, per i canali del marchio, l'id della pagina.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Account {
    pub cookie: String,
    pub delegated_id: Option<String>,
    /// Quale account usare se nel browser ce ne sono più d'uno.
    pub auth_user: u32,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Account(…)")
    }
}

impl Account {
    fn sapisid(&self) -> Option<&str> {
        let find = |name: &str| {
            self.cookie
                .split(';')
                .filter_map(|c| c.trim().split_once('='))
                .find(|(k, v)| *k == name && !v.is_empty())
        };
        find("SAPISID")
            .or_else(|| find("__Secure-3PAPISID"))
            .map(|(_, v)| v)
    }

    /// Riconosce l'account senza svelare i cookie: serve a non mandare a uno quello che era per un altro.
    pub fn key(&self) -> Option<String> {
        let page = self.delegated_id.as_deref().unwrap_or_default();
        let digest = Sha1::digest(format!("{} {} {page}", self.sapisid()?, self.auth_user));
        Some(digest.iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn is_valid(&self) -> bool {
        self.sapisid().is_some()
    }

    /// La prova di possesso dei cookie che YouTube chiede: ora, SAPISID e sito, in SHA-1.
    fn authorization(&self, origin: &str, now: u64) -> Option<String> {
        let digest = Sha1::digest(format!("{now} {} {origin}", self.sapisid()?));
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        Some(format!("SAPISIDHASH {now}_{hex}"))
    }

    /// I cookie con lingua e paese giusti dentro `PREF`.
    fn cookie_with(&self, locale: &Locale) -> String {
        pref_cookie(&self.cookie, locale)
    }
}

fn pref_cookie(cookie: &str, locale: &Locale) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut pref: Vec<String> = Vec::new();
    for part in cookie.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        match part.strip_prefix("PREF=") {
            Some(old) => {
                pref.extend(
                    old.split('&')
                        .filter(|p| !p.starts_with("hl=") && !p.starts_with("gl="))
                        .map(String::from),
                );
            }
            None => parts.push(part.into()),
        }
    }
    pref.push(format!("hl={}", locale.language));
    if !locale.country.is_empty() {
        pref.push(format!("gl={}", locale.country));
    }
    parts.push(format!("PREF={}", pref.join("&")));
    parts.join("; ")
}

/// Quello che si legge da una pagina di YouTube Music: player web, visitatore, versione.
#[derive(Debug, Clone, Default)]
pub struct WatchConfig {
    pub player: String,
    pub visitor: Option<String>,
    pub version: Option<String>,
}

const CONFIG_LIFE: Duration = Duration::from_secs(60 * 60);
const MAX_REPLY: u64 = 32 << 20;

pub(crate) struct Session {
    pub agent: ureq::Agent,
    state: Mutex<State>,
}

#[derive(Clone)]
struct State {
    locale: Locale,
    visitor: Option<String>,
    account: Option<Account>,
    config: Option<(Instant, WatchConfig)>,
    /// Versioni dei client web lette dal sito.
    versions: HashMap<&'static str, String>,
}

impl Session {
    pub fn new(locale: Locale) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(15)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .max_idle_connections_per_host(4)
            .user_agent(client::WEB_AGENT)
            .build()
            .into();
        let state = State {
            locale,
            visitor: None,
            account: None,
            config: None,
            versions: HashMap::new(),
        };
        Self {
            agent,
            state: Mutex::new(state),
        }
    }

    pub fn locale(&self) -> Locale {
        self.state.lock().unwrap().locale.clone()
    }

    pub fn set_locale(&self, locale: Locale) {
        let mut state = self.state.lock().unwrap();
        if state.locale.country != locale.country {
            // Il visitatore è legato al paese: con quello vecchio la ricerca dà risultati sbagliati.
            state.visitor = None;
            state.config = None;
        }
        state.locale = locale;
    }

    pub fn account(&self) -> Option<Account> {
        self.state.lock().unwrap().account.clone()
    }

    pub fn set_account(&self, account: Option<Account>) {
        let mut state = self.state.lock().unwrap();
        state.account = account.filter(Account::is_valid);
        state.visitor = None;
        state.config = None;
    }

    pub fn authenticated(&self) -> bool {
        self.state.lock().unwrap().account.is_some()
    }

    pub fn known_visitor(&self) -> Option<String> {
        self.state.lock().unwrap().visitor.clone()
    }

    pub fn set_visitor(&self, visitor: Option<String>) {
        self.state.lock().unwrap().visitor = visitor;
    }

    /// Il codice con cui YouTube riconosce questa installazione, chiesto una volta sola.
    pub fn visitor(&self) -> Result<String, Error> {
        if let Some(visitor) = self.known_visitor() {
            return Ok(visitor);
        }
        let locale = self.locale();
        let body = self
            .agent
            .get("https://www.youtube.com/sw.js_data")
            .header("Accept-Language", locale.accept_language())
            .call()?
            .body_mut()
            .read_to_string()?;
        let visitor = body
            .find('[')
            .and_then(|i| serde_json::from_str::<Value>(&body[i..]).ok())
            .and_then(|v| find_visitor(&v))
            .ok_or(Error::NoVisitor)?;
        self.set_visitor(Some(visitor.clone()));
        Ok(visitor)
    }

    /// Player web e versione attuali, tenuti per un'ora.
    pub fn watch_config(&self, video_id: &str) -> Result<WatchConfig, Error> {
        if let Some((at, config)) = &self.state.lock().unwrap().config
            && at.elapsed() < CONFIG_LIFE
        {
            return Ok(config.clone());
        }
        let locale = self.locale();
        let html = self
            .agent
            .get(format!("https://music.youtube.com/watch?v={video_id}"))
            .header("Accept", "text/html,application/xhtml+xml")
            .header("Accept-Language", locale.accept_language())
            // Senza il consenso già dato, in Europa arriva la pagina dei cookie.
            .header("Cookie", pref_cookie("SOCS=CAI", &locale))
            .call()?
            .body_mut()
            .with_config()
            .limit(4 << 20)
            .read_to_string()?;
        let config = parse_config(&html).ok_or(Error::Unplayable(
            tr("web player not found in the page").into(),
        ))?;
        let mut state = self.state.lock().unwrap();
        if state.visitor.is_none() && state.account.is_none() {
            state.visitor.clone_from(&config.visitor);
        }
        if let Some(version) = &config.version {
            state
                .versions
                .insert(client::WEB_REMIX.name, version.clone());
        }
        state.config = Some((Instant::now(), config.clone()));
        Ok(config)
    }

    /// Il codice pubblico dell'account: è uguale su tutti i dispositivi dove si è entrati con lo stesso.
    pub fn account_id(&self) -> Result<Option<String>, Error> {
        let (Some(account), locale) = (self.account(), self.locale()) else {
            return Ok(None);
        };
        let site = "https://music.youtube.com";
        let request = self
            .agent
            .get(format!("{site}/"))
            .header("Accept", "text/html,application/xhtml+xml");
        let html = sign(request, &account, site, &locale)
            .call()?
            .body_mut()
            .with_config()
            .limit(4 << 20)
            .read_to_string()?;
        Ok(parse_account_id(&html))
    }

    /// Butta la configurazione: serve quando YouTube rifiuta l'audio.
    pub fn forget_config(&self) {
        self.state.lock().unwrap().config = None;
    }

    pub fn context(&self, client: &Client) -> Value {
        let state = self.state.lock().unwrap().clone();
        let delegated = state
            .account
            .as_ref()
            .and_then(|a| a.delegated_id.as_deref());
        let mut context = client.context(&state.locale, state.visitor.as_deref(), delegated);
        if let Some(version) = state.versions.get(client.name) {
            context["client"]["clientVersion"] = version.as_str().into();
        }
        context
    }

    /// Una richiesta a InnerTube. `login` la firma con l'account, se il client lo accetta.
    pub fn post(
        &self,
        client: &Client,
        endpoint: &str,
        body: Value,
        login: bool,
    ) -> Result<Value, Error> {
        self.post_as(client, endpoint, body, login, None)
    }

    /// Come `post`, ma con un altro visitatore: le pagine successive vogliono quello della prima.
    pub fn post_as(
        &self,
        client: &Client,
        endpoint: &str,
        mut body: Value,
        login: bool,
        visitor: Option<&str>,
    ) -> Result<Value, Error> {
        body["context"] = self.context(client);
        if let Some(visitor) = visitor {
            body["context"]["client"]["visitorData"] = visitor.into();
        }
        let text = self.post_text(client, endpoint, &body, login)?;
        serde_json::from_str(&text)
            .map_err(|_| Error::Unexpected(tr("YouTube's answer can't be read").into()))
    }

    /// Manda un file o un'immagine a YouTube, sempre con l'account.
    pub fn upload(
        &self,
        url: &str,
        headers: &[(&str, String)],
        body: impl ureq::AsSendBody,
    ) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let state = self.state.lock().unwrap().clone();
        let account = state.account.as_ref().ok_or(Error::SignedOut)?;
        let origin = client::WEB_REMIX.origin();
        let request = self
            .agent
            .post(url)
            .config()
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .header("Origin", origin)
            .header("X-Origin", origin)
            .header("Referer", format!("{origin}/"));
        let mut request = sign(request, account, origin, &state.locale);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        Ok(request.send(body)?)
    }

    /// Un indirizzo delle statistiche di ascolto.
    pub fn ping(&self, client: &Client, url: &str, query: &[(&str, String)]) -> Result<(), Error> {
        let state = self.state.lock().unwrap().clone();
        let origin = if client.name == "WEB_REMIX" {
            client.origin()
        } else {
            "https://www.youtube.com"
        };
        let mut request = self
            .agent
            .get(url)
            .query_pairs(query.iter().map(|(k, v)| (*k, v.as_str())))
            .header("User-Agent", client.user_agent)
            .header("X-Goog-Api-Format-Version", "1")
            .header("X-YouTube-Client-Name", client.number.to_string())
            .header("X-YouTube-Client-Version", client.version)
            .header("Origin", origin)
            .header("X-Origin", origin)
            .header("Referer", format!("{origin}/"))
            .header("Accept-Language", state.locale.accept_language());
        if let Some(visitor) = &state.visitor {
            request = request.header("X-Goog-Visitor-Id", visitor);
        }
        if let Some(account) = state.account.as_ref().filter(|_| client.login) {
            request = sign(request, account, origin, &state.locale);
        }
        request.call()?;
        Ok(())
    }

    fn post_text(
        &self,
        client: &Client,
        endpoint: &str,
        body: &Value,
        login: bool,
    ) -> Result<String, Error> {
        let state = self.state.lock().unwrap().clone();
        let origin = if endpoint == "player" || matches!(client.name, "WEB_REMIX" | "ANDROID_MUSIC")
        {
            client.origin()
        } else {
            plain_origin(client)
        };
        let version = state
            .versions
            .get(client.name)
            .map_or(client.version, String::as_str);
        let referer = if client.embedded {
            "https://www.reddit.com/".into()
        } else {
            format!("{origin}/")
        };
        let mut request = self
            .agent
            .post(format!(
                "{origin}/youtubei/v1/{endpoint}{}prettyPrint=false",
                if endpoint.contains('?') { '&' } else { '?' }
            ))
            .header("User-Agent", client.user_agent)
            .header("X-Goog-Api-Format-Version", "1")
            .header("X-YouTube-Client-Name", client.number.to_string())
            .header("X-YouTube-Client-Version", version)
            .header("Origin", origin)
            .header("X-Origin", origin)
            .header("Referer", referer)
            .header("Accept-Language", state.locale.accept_language());
        if let Some(visitor) = body["context"]["client"]["visitorData"].as_str() {
            request = request.header("X-Goog-Visitor-Id", visitor);
        }
        if client.login {
            match state.account.as_ref().filter(|_| login) {
                Some(account) => request = sign(request, account, origin, &state.locale),
                None => request = request.header("Cookie", pref_cookie("", &state.locale)),
            }
        }
        Ok(request
            .send_json(body)?
            .body_mut()
            .with_config()
            .limit(MAX_REPLY)
            .read_to_string()?)
    }
}

/// Aggiunge l'account a una richiesta.
fn sign<B>(
    request: RequestBuilder<B>,
    account: &Account,
    origin: &str,
    locale: &Locale,
) -> RequestBuilder<B> {
    let mut request = request
        .header("Cookie", account.cookie_with(locale))
        .header("X-Goog-AuthUser", account.auth_user.to_string());
    if let Some(id) = &account.delegated_id {
        request = request.header("X-Goog-PageId", id);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    match account.authorization(origin, now) {
        Some(proof) => request.header("Authorization", proof),
        None => request,
    }
}

fn plain_origin(client: &Client) -> &'static str {
    match client.name {
        "MWEB" | "WEB_CREATOR" => client.origin(),
        _ => "https://www.youtube.com",
    }
}

/// `<canale>||<utente>` per i canali del marchio, `<utente>||` per gli altri: conta il primo che c'è.
fn parse_account_id(html: &str) -> Option<String> {
    let raw = html.split_once("\"DATASYNC_ID\":\"")?.1.split('"').next()?;
    let text: String = serde_json::from_str(&format!("\"{raw}\"")).ok()?;
    let id = text.split("||").map(str::trim).find(|p| !p.is_empty());
    id.map(String::from)
}

fn parse_config(html: &str) -> Option<WatchConfig> {
    let field = |keys: &[&str]| {
        keys.iter().find_map(|key| {
            let rest = html.split_once(&format!("\"{key}\":\""))?.1;
            let raw = rest.split('"').next()?;
            serde_json::from_str::<String>(&format!("\"{raw}\""))
                .ok()
                .filter(|v| !v.is_empty())
        })
    };
    let player = field(&["PLAYER_JS_URL", "jsUrl"]).or_else(|| {
        let start = html.find("/s/player/")?;
        let end = html[start..].find(".js")? + 3;
        Some(html[start..start + end].to_owned())
    })?;
    crate::cipher::player_hash(&player)?;
    let visitor = field(&["VISITOR_DATA", "visitorData"]);
    Some(WatchConfig {
        player,
        visitor,
        version: field(&["INNERTUBE_CLIENT_VERSION"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lingua_del_sistema() {
        let it = Locale::parse("it_IT.UTF-8");
        assert_eq!((it.language.as_str(), it.country.as_str()), ("it", "IT"));
        assert_eq!(it.accept_language(), "it-IT,it;q=0.9");
        assert_eq!(Locale::parse("C.UTF-8").language, "en");
        assert_eq!(
            Locale {
                language: "zh-TW".into(),
                country: "TW".into()
            }
            .accept_language(),
            "zh-TW,zh;q=0.9"
        );
    }

    #[test]
    fn firma_dell_account() {
        let account = Account {
            cookie: "SID=x; SAPISID=abc/def; HSID=y".into(),
            ..Default::default()
        };
        // printf '1700000000 abc/def https://music.youtube.com' | sha1sum
        assert_eq!(
            account
                .authorization("https://music.youtube.com", 1_700_000_000)
                .unwrap(),
            "SAPISIDHASH 1700000000_523b01f033dd8ed738175261f406736fe239c73d"
        );
        assert!(
            !Account {
                cookie: "SID=x".into(),
                ..Default::default()
            }
            .is_valid()
        );
        assert!(!format!("{account:?}").contains("abc"));
    }

    #[test]
    fn lingua_nei_cookie() {
        let locale = Locale::parse("it_IT");
        assert_eq!(pref_cookie("", &locale), "PREF=hl=it&gl=IT");
        assert_eq!(
            pref_cookie("A=1; PREF=f6=400&hl=en; B=2", &locale),
            "A=1; B=2; PREF=f6=400&hl=it&gl=IT"
        );
    }

    #[test]
    fn legge_la_pagina() {
        let html = r#"{"INNERTUBE_CLIENT_VERSION":"1.2026","VISITOR_DATA":"Cgt%3D","x":{"jsUrl":"\/s\/player\/e03ac44d\/x\/base.js"}}"#;
        let config = parse_config(html).unwrap();
        assert_eq!(config.player, "/s/player/e03ac44d/x/base.js");
        assert_eq!(
            (config.version.as_deref(), config.visitor.as_deref()),
            (Some("1.2026"), Some("Cgt%3D"))
        );
        assert!(parse_config("<html>").is_none());
    }

    #[test]
    fn trova_il_codice_dell_account() {
        let page = |id: &str| format!(r#"ytcfg.set({{"DATASYNC_ID":"{id}","X":1}})"#);
        assert_eq!(parse_account_id(&page("12||34")).as_deref(), Some("12"));
        assert_eq!(parse_account_id(&page("||34")).as_deref(), Some("34"));
        assert_eq!(parse_account_id(&page("34||")).as_deref(), Some("34"));
        assert_eq!(parse_account_id(&page("")), None);
    }
}
