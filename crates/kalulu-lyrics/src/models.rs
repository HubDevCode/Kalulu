//! I modelli che ogni servizio di intelligenza artificiale offre, con prezzo e gratuità.

use crate::Error;
use crate::translate::{Preset, Protocol};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const MAX_BODY: u64 = 16 * 1024 * 1024;
const FREE: &str = "google/gemma-4-26b-a4b-it:free";
/// Quando OpenRouter non risponde.
const OFFLINE: [(&str, f64, f64); 4] = [
    (FREE, 0.0, 0.0),
    ("google/gemma-4-31b-it:free", 0.0, 0.0),
    ("qwen/qwen3.7-flash", 0.03, 0.13),
    ("google/gemini-2.5-flash-lite", 0.1, 0.4),
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// Dollari per milione di pezzi di testo mandati e ricevuti.
    pub input: Option<f64>,
    pub output: Option<f64>,
    pub context: Option<u64>,
    declared_free: Option<bool>,
}

impl Model {
    fn new(id: &str, name: Option<&str>) -> Self {
        Self {
            id: id.into(),
            name: name.unwrap_or(id).into(),
            ..Default::default()
        }
    }

    pub fn is_free(&self) -> bool {
        self.declared_free != Some(false) && self.input == Some(0.0) && self.output == Some(0.0)
    }
}

impl Preset {
    /// Un modello che si può usare senza pagare.
    pub fn allows_free(&self, model: &Model) -> bool {
        model.is_free() && (!self.needs_key || model.id.ends_with(":free"))
    }

    fn models_url(&self) -> String {
        static END: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"/(?:chat/completions|messages|models/[^/]+:generateContent)$").unwrap()
        });
        let base = END.replace(self.url, "/models");
        match self.protocol {
            Protocol::Anthropic => format!("{base}?limit=1000"),
            Protocol::Gemini => format!("{base}?pageSize=1000"),
            Protocol::OpenAi => base.into(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct DevProvider {
    models: BTreeMap<String, DevModel>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct DevModel {
    name: Option<String>,
    cost: Option<Cost>,
    limit: Option<Limit>,
    provider: Option<Implementation>,
    modalities: Option<Modalities>,
    status: Option<String>,
    expiration_date: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Cost {
    input: Option<f64>,
    output: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Limit {
    context: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Implementation {
    npm: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Modalities {
    input: Option<Vec<String>>,
    output: Option<Vec<String>>,
}

impl DevModel {
    fn is_text(&self) -> bool {
        let modes = self.modalities.clone().unwrap_or_default();
        is_active(self.status.as_deref(), self.expiration_date.as_deref())
            && modes.input.is_none_or(|i| i.iter().any(|m| m == "text"))
            && modes.output.is_none_or(|o| o == ["text"])
    }

    /// Il servizio lo fa parlare in un modo che sappiamo usare.
    fn is_supported(&self) -> bool {
        let npm = self.provider.as_ref().and_then(|p| p.npm.as_deref());
        npm.is_none_or(|n| matches!(n, "@ai-sdk/anthropic" | "@ai-sdk/openai-compatible"))
    }
}

fn is_active(status: Option<&str>, expires: Option<&str>) -> bool {
    !matches!(
        status,
        Some("deprecated" | "preview" | "alpha" | "beta")
    ) && expires.is_none_or(|date| date > kalulu_data::date(kalulu_data::now_ms()).as_str())
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

/// Servono i dati sul tipo di risposta solo dove il servizio li dà sempre.
fn is_text(entry: &Value, need_details: bool) -> bool {
    let modes = |key: &str| -> Vec<&str> {
        let list = entry["architecture"][key].as_array();
        list.into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    };
    if let Some(endpoints) = entry["endpoints"].as_array()
        && !endpoints
            .iter()
            .any(|e| e.as_str().is_some_and(|e| e.ends_with("/chat/completions")))
    {
        return false;
    }
    let (input, output) = (modes("input_modalities"), modes("output_modalities"));
    if input.is_empty() && output.is_empty() {
        return !need_details;
    }
    input.contains(&"text") && output == ["text"]
}

fn parse(protocol: Protocol, root: &Value, need_details: bool) -> Vec<Model> {
    let key = if protocol == Protocol::Gemini {
        "models"
    } else {
        "data"
    };
    let entries = root[key].as_array().into_iter().flatten();
    let read = |e: &Value| match protocol {
        Protocol::Anthropic => Some(Model::new(e["id"].as_str()?, e["display_name"].as_str())),
        Protocol::Gemini => {
            let methods = e["supportedGenerationMethods"].as_array()?;
            methods.iter().find(|m| *m == "generateContent")?;
            let id = e["name"].as_str()?.trim_start_matches("models/");
            Some(Model {
                context: e["inputTokenLimit"].as_u64(),
                ..Model::new(id, e["displayName"].as_str())
            })
        }
        Protocol::OpenAi => {
            let active = is_active(e["status"].as_str(), e["expiration_date"].as_str());
            if !active || !is_text(e, need_details) {
                return None;
            }
            let price = |key: &str| number(&e["pricing"][key]).map(|p| p * 1_000_000.0);
            Some(Model {
                input: price("prompt"),
                output: price("completion"),
                context: e["context_length"].as_u64(),
                declared_free: e["isFree"].as_bool(),
                ..Model::new(e["id"].as_str()?, e["name"].as_str())
            })
        }
    };
    entries.filter_map(read).collect()
}

fn from_dev(provider: &DevProvider) -> Vec<Model> {
    let usable = provider
        .models
        .iter()
        .filter(|(_, m)| m.is_supported() && m.is_text());
    usable
        .map(|(id, m)| Model {
            input: m.cost.as_ref().and_then(|c| c.input),
            output: m.cost.as_ref().and_then(|c| c.output),
            context: m.limit.as_ref().and_then(|l| l.context),
            ..Model::new(id, m.name.as_deref())
        })
        .collect()
}

/// Aggiunge i prezzi che il servizio non dice e toglie i modelli che non servono ai testi.
fn priced(models: Vec<Model>, dev: Option<&DevProvider>, preset: &Preset) -> Vec<Model> {
    let Some(dev) = dev else {
        return sorted(models);
    };
    let keep = |m: &Model| {
        let entry = dev.models.get(&m.id);
        if entry.is_some_and(|e| !e.is_text()) {
            false
        } else if preset.mixed {
            entry.is_none_or(DevModel::is_supported)
        } else {
            !(preset.direct && preset.protocol == Protocol::OpenAi) || entry.is_some()
        }
    };
    let price = |mut m: Model| {
        let cost = dev.models.get(&m.id).and_then(|e| e.cost.as_ref());
        if let (None, Some(cost)) = (m.input, cost) {
            (m.input, m.output) = (cost.input, cost.output);
        }
        m
    };
    sorted(models.into_iter().filter(keep).map(price).collect())
}

/// Lascia quelli adatti e non cari, prima i gratuiti e poi per prezzo.
fn sorted(models: Vec<Model>) -> Vec<Model> {
    static UNFIT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("(?i)^~|preview|experimental|deprecated|:batch|embed|realtime|audio|tts|whisper|transcri|image|safeguard|prompt-guard|moderation").unwrap()
    });
    let cheap = |price: Option<f64>, max: f64| price.is_none_or(|p| (0.0..=max).contains(&p));
    let mut seen = HashSet::new();
    let mut models: Vec<Model> = models
        .into_iter()
        .filter(|m| !UNFIT.is_match(&m.id) && cheap(m.input, 1.0) && cheap(m.output, 5.0))
        .filter(|m| seen.insert(m.id.clone()))
        .collect();
    let cost = |m: &Model| m.input.unwrap_or(f64::MAX) + m.output.unwrap_or(f64::MAX);
    models.sort_by(|a, b| {
        (b.is_free().cmp(&a.is_free()))
            .then(cost(a).total_cmp(&cost(b)))
            .then(a.id.cmp(&b.id))
    });
    models
}

/// Il modello da proporre tra quelli dati.
pub fn default_model(preset: &Preset, models: &[Model], free_only: bool) -> Option<String> {
    let candidates = sorted(
        models
            .iter()
            .filter(|m| !free_only || preset.allows_free(m))
            .cloned()
            .collect(),
    );
    let wanted = if free_only && preset.name == "OpenRouter" {
        FREE
    } else {
        preset.model
    };
    let best = candidates
        .iter()
        .find(|m| m.id == wanted)
        .or(candidates.first());
    best.map(|m| m.id.clone())
}

/// L'elenco dei modelli, tenuto in memoria. Le chiamate aspettano la rete.
pub struct Models {
    agent: ureq::Agent,
    known: Mutex<HashMap<String, Vec<Model>>>,
    /// Tutti i codici che il servizio ha elencato, solo se l'elenco era completo.
    listed: Mutex<HashMap<String, HashSet<String>>>,
    speeds: Mutex<HashMap<String, Option<f64>>>,
    dev: Mutex<Option<HashMap<String, DevProvider>>>,
}

impl Default for Models {
    fn default() -> Self {
        Self::new()
    }
}

impl Models {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent("Kalulu")
            .build()
            .into();
        Self {
            agent,
            known: Mutex::default(),
            listed: Mutex::default(),
            speeds: Mutex::default(),
            dev: Mutex::default(),
        }
    }

    fn cache_key(preset: &Preset, key: &str) -> String {
        format!("{}|{:x}", preset.name, Sha256::digest(key.trim()))
    }

    /// I modelli di un servizio, prima i gratuiti. Con `refresh` li richiede da capo.
    pub fn list(&self, preset: &Preset, key: &str, refresh: bool) -> Result<Vec<Model>, Error> {
        let cache = Self::cache_key(preset, key);
        if let Some(known) = self
            .known
            .lock()
            .unwrap()
            .get(&cache)
            .filter(|_| !refresh)
        {
            return Ok(known.clone());
        }
        let asked = self.ask(preset, key, &cache);
        if asked.is_err() {
            self.listed.lock().unwrap().remove(&cache);
        }
        let dev = preset.dev.and_then(|id| self.dev(id));
        let router = preset.name == "OpenRouter";
        let models = match (&asked, &dev) {
            (Ok(found), _) => {
                let models = priced(found.clone(), dev.as_ref(), preset);
                match &dev {
                    Some(dev) if models.is_empty() && !router => {
                        priced(from_dev(dev), Some(dev), preset)
                    }
                    _ => models,
                }
            }
            (Err(_), Some(dev)) => priced(from_dev(dev), Some(dev), preset),
            (Err(_), None) if router => Vec::new(),
            (Err(_), None) => return asked,
        };
        let models = if models.is_empty() && router && asked.is_err() {
            let offline = OFFLINE.map(|(id, input, output)| Model {
                input: Some(input),
                output: Some(output),
                ..Model::new(id, None)
            });
            sorted(offline.into())
        } else {
            models
        };
        self.known.lock().unwrap().insert(cache, models.clone());
        Ok(models)
    }

    /// Il modello salvato, o un altro se il servizio non ce l'ha più.
    pub fn validated(&self, preset: &Preset, key: &str, saved: &str, free_only: bool) -> String {
        let Ok(models) = self.list(preset, key, false) else {
            return saved.into();
        };
        let listed = self.listed.lock().unwrap();
        let Some(ids) = listed
            .get(&Self::cache_key(preset, key))
            .filter(|i| !i.is_empty())
        else {
            return saved.into();
        };
        let candidates: Vec<Model> = models.into_iter().filter(|m| ids.contains(&m.id)).collect();
        let free = candidates
            .iter()
            .any(|m| m.id == saved && preset.allows_free(m));
        if ids.contains(saved) && (!free_only || free) {
            return saved.into();
        }
        default_model(preset, &candidates, free_only || saved.ends_with(":free"))
            .unwrap_or_else(|| saved.into())
    }

    /// Pezzi di testo al secondo del più veloce tra chi offre il modello su OpenRouter.
    pub fn speed(&self, model: &str) -> Option<f64> {
        if let Some(known) = self.speeds.lock().unwrap().get(model) {
            return *known;
        }
        let url = format!("https://openrouter.ai/api/v1/models/{model}/endpoints");
        let reply = self.get(&url, &[]).ok();
        let speed = reply.as_ref().and_then(read_speed);
        self.speeds.lock().unwrap().insert(model.into(), speed);
        speed
    }

    fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<Value, Error> {
        let mut request = self.agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        let mut reply = request.call()?;
        if !reply.status().is_success() {
            return Err(Error::Status(reply.status().as_u16()));
        }
        Ok(reply.body_mut().with_config().limit(MAX_BODY).read_json()?)
    }

    fn ask(&self, preset: &Preset, key: &str, cache: &str) -> Result<Vec<Model>, Error> {
        let key = key.trim();
        if key.is_empty() && !preset.public_list {
            return Err(Error::NeedsKey);
        }
        let headers = match preset.protocol {
            _ if key.is_empty() => vec![],
            Protocol::Anthropic => vec![
                ("x-api-key", key.into()),
                ("anthropic-version", "2023-06-01".into()),
            ],
            Protocol::Gemini => vec![("x-goog-api-key", key.into())],
            Protocol::OpenAi => vec![("Authorization", format!("Bearer {key}"))],
        };
        let root = self.get(&preset.models_url(), &headers)?;
        let (list, id) = if preset.protocol == Protocol::Gemini {
            ("models", "name")
        } else {
            ("data", "id")
        };
        let ids = root[list].as_array().into_iter().flatten();
        let ids = ids
            .filter_map(|e| Some(e[id].as_str()?.trim_start_matches("models/").to_string()))
            .collect();
        let incomplete =
            root["has_more"] == true || root["nextPageToken"].as_str().is_some_and(|t| t != "");
        let mut listed = self.listed.lock().unwrap();
        if incomplete {
            listed.remove(cache);
        } else {
            listed.insert(cache.into(), ids);
        }
        drop(listed);
        Ok(parse(preset.protocol, &root, preset.name == "OpenRouter"))
    }

    /// Prezzi e caratteristiche secondo models.dev.
    fn dev(&self, id: &str) -> Option<DevProvider> {
        let mut dev = self.dev.lock().unwrap();
        if dev.is_none() {
            let mut reply = self.agent.get("https://models.dev/api.json").call().ok()?;
            if !reply.status().is_success() {
                return None;
            }
            *dev = reply
                .body_mut()
                .with_config()
                .limit(MAX_BODY)
                .read_json()
                .ok();
        }
        dev.as_ref()?.get(id).cloned()
    }
}

fn read_speed(reply: &Value) -> Option<f64> {
    let endpoints = reply["data"]["endpoints"].as_array()?;
    let speeds = endpoints.iter().filter_map(|e| {
        let speed = &e["throughput_last_30m"];
        number(speed).or_else(|| number(&speed["p50"]))
    });
    speeds.max_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translate::PRESETS;
    use serde_json::json;

    fn preset(name: &str) -> &'static Preset {
        PRESETS.iter().find(|p| p.name == name).unwrap()
    }

    #[test]
    fn indirizzi_degli_elenchi() {
        assert_eq!(
            preset("OpenRouter").models_url(),
            "https://openrouter.ai/api/v1/models"
        );
        assert_eq!(
            preset("Anthropic").models_url(),
            "https://api.anthropic.com/v1/models?limit=1000"
        );
        assert_eq!(
            preset("Gemini").models_url(),
            "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000"
        );
    }

    #[test]
    fn legge_e_ordina() {
        let text = json!({ "input_modalities": ["text", "image"], "output_modalities": ["text"] });
        let root = json!({ "data": [
            { "id": "caro", "architecture": text, "pricing": { "prompt": "0.00001", "completion": "0" } },
            { "id": "medio", "architecture": text, "pricing": { "prompt": "0.0000005", "completion": "0.000001" } },
            { "id": "zero:free", "architecture": text, "pricing": { "prompt": "0", "completion": "0" }, "context_length": 9 },
            { "id": "finto", "isFree": false, "architecture": text, "pricing": { "prompt": "0", "completion": "0" } },
            { "id": "un-tts", "architecture": text },
            { "id": "disegna", "architecture": { "input_modalities": ["text"], "output_modalities": ["image"] } },
            { "id": "senza-dati" },
            { "id": "vecchio", "architecture": text, "expiration_date": "2020-01-01" },
        ] });
        let found = sorted(parse(Protocol::OpenAi, &root, true));
        let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["zero:free", "finto", "medio"]);
        assert_eq!((found[0].context, found[2].output), (Some(9), Some(1.0)));
        let router = preset("OpenRouter");
        assert_eq!(
            default_model(router, &found, true).as_deref(),
            Some("zero:free")
        );
        assert!(!router.allows_free(&found[1]) && !found[1].is_free());
        let gemini = json!({ "models": [
            { "name": "models/a", "displayName": "A", "supportedGenerationMethods": ["generateContent"], "inputTokenLimit": 5 },
            { "name": "models/b", "supportedGenerationMethods": ["embedContent"] },
        ] });
        let found = parse(Protocol::Gemini, &gemini, false);
        assert_eq!(
            (found.len(), found[0].id.as_str(), found[0].name.as_str()),
            (1, "a", "A")
        );
    }

    #[test]
    fn prezzi_da_models_dev() {
        let dev: DevProvider = serde_json::from_value(json!({ "id": "x", "models": {
            "buono": { "name": "Buono", "cost": { "input": 0.2, "output": 0.4 }, "limit": { "context": 7 } },
            "strano": { "provider": { "npm": "@ai-sdk/google" } },
            "voce": { "modalities": { "input": ["audio"], "output": ["text"] } },
        } })).unwrap();
        let models = from_dev(&dev);
        assert_eq!(
            (models.len(), models[0].context, models[0].input),
            (1, Some(7), Some(0.2))
        );
        let bare = |ids: &[&str]| ids.iter().map(|i| Model::new(i, None)).collect::<Vec<_>>();
        let ids = |p: &str| -> Vec<String> {
            priced(
                bare(&["buono", "strano", "voce", "ignoto"]),
                Some(&dev),
                preset(p),
            )
            .into_iter()
            .map(|m| m.id)
            .collect()
        };
        assert_eq!(ids("OpenAI"), ["buono", "strano"]);
        assert_eq!(ids("OpenCode Zen"), ["buono", "ignoto"]);
        assert_eq!(ids("Groq"), ["buono", "ignoto", "strano"]);
    }

    #[test]
    fn velocita() {
        let reply = json!({ "data": { "endpoints": [
            { "throughput_last_30m": { "p50": 12.5 } }, { "throughput_last_30m": 40 }, { "throughput_last_30m": null }
        ] } });
        assert_eq!(read_speed(&reply), Some(40.0));
        assert_eq!(read_speed(&json!({})), None);
    }

    /// `cargo test -p kalulu-lyrics -- --ignored modelli_dal_vivo --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn modelli_dal_vivo() {
        let models = Models::new();
        for name in ["OpenRouter", "OpenCode Zen", "Kilo"] {
            let found = models.list(preset(name), "", false).unwrap();
            println!(
                "{name}: {} modelli, {} gratuiti, primo {:?}",
                found.len(),
                found.iter().filter(|m| m.is_free()).count(),
                found.first()
            );
            assert!(!found.is_empty());
        }
    }
}
