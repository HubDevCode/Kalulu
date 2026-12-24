//! Traduzione dei testi con Google, DeepL o un modello scelto da chi ascolta.

use crate::Error;
use kalulu_youtube::Locale;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Protocol {
    #[default]
    OpenAi,
    Anthropic,
    Gemini,
}

/// Un servizio già pronto: basta la chiave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    pub name: &'static str,
    pub protocol: Protocol,
    pub url: &'static str,
    pub model: &'static str,
    pub needs_key: bool,
    /// Il suo nome su models.dev.
    pub dev: Option<&'static str>,
    /// Dà l'elenco dei modelli anche senza chiave.
    pub public_list: bool,
    /// I modelli Claude si chiedono con il protocollo di Anthropic.
    pub mixed: bool,
    /// Chi fa i modelli, non un negozio di modelli d'altri.
    pub direct: bool,
}

impl Preset {
    /// Il motore pronto da usare per questo servizio.
    pub fn engine(&self, key: &str, model: &str, prompt: &str) -> Engine {
        let claude = self.mixed && model.to_lowercase().starts_with("claude");
        Engine::Ai {
            protocol: if claude {
                Protocol::Anthropic
            } else {
                self.protocol
            },
            url: if claude {
                self.url.replace("/chat/completions", "/messages")
            } else {
                self.url.into()
            },
            key: key.into(),
            model: model.into(),
            prompt: prompt.into(),
        }
    }
}

const fn preset(
    name: &'static str,
    url: &'static str,
    model: &'static str,
    dev: &'static str,
) -> Preset {
    Preset {
        name,
        protocol: Protocol::OpenAi,
        url,
        model,
        needs_key: true,
        dev: Some(dev),
        public_list: false,
        mixed: false,
        direct: false,
    }
}

/// Chi fa i suoi modelli.
const fn maker(
    name: &'static str,
    url: &'static str,
    model: &'static str,
    dev: &'static str,
) -> Preset {
    Preset {
        direct: true,
        ..preset(name, url, model, dev)
    }
}

const GEMINI: &str =
    "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent";

pub const PRESETS: &[Preset] = &[
    Preset {
        public_list: true,
        ..preset(
            "OpenRouter",
            "https://openrouter.ai/api/v1/chat/completions",
            "qwen/qwen3.7-flash",
            "openrouter",
        )
    },
    Preset {
        public_list: true,
        mixed: true,
        ..preset(
            "OpenCode Zen",
            "https://opencode.ai/zen/v1/chat/completions",
            "deepseek-v4-flash",
            "opencode",
        )
    },
    Preset {
        public_list: true,
        mixed: true,
        ..preset(
            "OpenCode Go",
            "https://opencode.ai/zen/go/v1/chat/completions",
            "glm-5.3-flash",
            "opencode-go",
        )
    },
    Preset {
        needs_key: false,
        public_list: true,
        dev: None,
        ..preset(
            "Kilo",
            "https://ai-gateway.kilo.ai/api/v1/chat/completions",
            "kilo-auto/free",
            "",
        )
    },
    preset(
        "Groq",
        "https://api.groq.com/openai/v1/chat/completions",
        "openai/gpt-oss-20b",
        "groq",
    ),
    maker(
        "OpenAI",
        "https://api.openai.com/v1/chat/completions",
        "gpt-6-luna",
        "openai",
    ),
    Preset {
        protocol: Protocol::Anthropic,
        ..maker(
            "Anthropic",
            "https://api.anthropic.com/v1/messages",
            "claude-haiku-5-5",
            "anthropic",
        )
    },
    Preset {
        protocol: Protocol::Gemini,
        ..maker("Gemini", GEMINI, "gemini-flash-lite-latest", "google")
    },
    maker(
        "xAI",
        "https://api.x.ai/v1/chat/completions",
        "grok-build-0.1",
        "xai",
    ),
    maker(
        "Mistral",
        "https://api.mistral.ai/v1/chat/completions",
        "mistral-small-latest",
        "mistral",
    ),
    Preset {
        public_list: true,
        ..maker(
            "Inception",
            "https://api.inceptionlabs.ai/v1/chat/completions",
            "mercury-2.5",
            "inception",
        )
    },
    maker(
        "DeepSeek",
        "https://api.deepseek.com/v1/chat/completions",
        "deepseek-flash",
        "deepseek",
    ),
    maker(
        "Perplexity",
        "https://api.perplexity.ai/chat/completions",
        "sonar",
        "perplexity",
    ),
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Engine {
    /// Senza chiave.
    #[default]
    Google,
    /// DeepL come lo usa la sua estensione per il browser, senza chiave.
    DeepLFree,
    DeepL {
        key: String,
        /// `default`, `more`, `less`…
        formality: String,
    },
    Ai {
        protocol: Protocol,
        url: String,
        key: String,
        model: String,
        /// Istruzioni al posto di quelle normali; vuote per usare quelle.
        prompt: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Translate,
    /// Il suono scritto con l'alfabeto della lingua scelta.
    Transcribe,
    Romanize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translated {
    pub lines: Vec<String>,
    /// Google la dà insieme alla traduzione.
    #[serde(default)]
    pub romanized: Vec<String>,
}

const SYSTEM: &str = "You are a lyrics localization engine. Return only JSON that matches the provided schema. Do not explain, think aloud, use markdown, merge lines, split lines, or add notes. Return exactly {lineCount} strings in `lines`, preserving input line order. Empty input lines must stay empty. Make translations natural for music listening while staying faithful to meaning, tense, names, punctuation, and repeated hooks. Preserve text already in the target language verbatim, including the target-language parts of mixed lines.";

pub(crate) struct Translator {
    agent: ureq::Agent,
    /// Codice a caso che DeepL vuole da chi non ha una chiave.
    instance: String,
}

/// Chiave della memoria: cambia con il testo, la lingua e il motore, ma non contiene la chiave d'accesso.
pub(crate) fn memory_key(lines: &[String], target: &str, engine: &Engine, mode: Mode) -> String {
    let mut hasher = DefaultHasher::new();
    let engine = match engine {
        Engine::Google => vec!["google"],
        Engine::DeepLFree => vec!["deepl"],
        Engine::DeepL { formality, .. } => vec!["deepl", formality],
        Engine::Ai {
            url, model, prompt, ..
        } => vec![url.as_str(), model, prompt],
    };
    (lines, target, engine, mode).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn aligned(source: &[String], output: &[String]) -> bool {
    source.len() == output.len()
        && source
            .iter()
            .zip(output)
            .all(|(a, b)| a.trim().is_empty() == b.trim().is_empty())
}

/// Manda le righe piene a gruppi e rimette i risultati al loro posto.
fn in_batches(
    lines: &[String],
    max: usize,
    mut translate: impl FnMut(&[&str]) -> Result<Vec<String>, Error>,
) -> Result<Vec<String>, Error> {
    let mut result = vec![String::new(); lines.len()];
    let full: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .map(|(i, l)| (i, l.trim_end()))
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    let mut rest = &full[..];
    while !rest.is_empty() {
        let mut length = 0;
        let fits = |(_, line): &&(usize, &str)| {
            length += line.chars().count();
            length <= max
        };
        let count = rest.iter().take_while(fits).count().max(1);
        let (batch, others) = rest.split_at(count);
        let texts: Vec<&str> = batch.iter().map(|b| b.1).collect();
        let found = translate(&texts)?;
        if found.len() != batch.len() {
            return Err(Error::Unexpected);
        }
        for ((i, _), text) in batch.iter().zip(found) {
            result[*i] = text.trim().into();
        }
        rest = others;
    }
    Ok(result)
}

fn split_markers(text: &str, count: usize) -> Option<Vec<String>> {
    let mut rest = text;
    let mut parts = Vec::with_capacity(count);
    for i in 1..count {
        let (part, after) = rest.split_once(&format!("__KALULU_LINE_{i}__"))?;
        parts.push(part.trim().to_string());
        rest = after;
    }
    parts.push(rest.trim().into());
    Some(parts)
}

fn read_google(reply: &Value) -> (String, Option<String>) {
    let empty = Vec::new();
    let segments = reply[0].as_array().unwrap_or(&empty);
    let text = segments.iter().filter_map(|s| s[0].as_str()).collect();
    let mut readings = segments
        .iter()
        .filter(|s| s[0].is_null())
        .filter_map(|s| s[2].as_str().or(s[3].as_str()));
    (
        text,
        readings.find(|r| !r.trim().is_empty()).map(Into::into),
    )
}

/// Cerca nella risposta l'oggetto o la lista giusta, anche se il modello ci ha scritto attorno.
fn read_lines(content: &str, count: usize) -> Option<Vec<String>> {
    let strings = |v: &Value| -> Option<Vec<String>> {
        let text = |v: &Value| v.as_str().or_else(|| v["line"].as_str()).map(String::from);
        v.as_array()?.iter().map(text).collect()
    };
    let read = |open, close| {
        let (from, to) = (content.find(open)?, content.rfind(close)?);
        serde_json::from_str::<Value>(content.get(from..=to)?).ok()
    };
    let object = read('{', '}').and_then(|v| {
        ["lines", "translations", "result"]
            .iter()
            .find_map(|k| strings(&v[*k]))
    });
    object
        .or_else(|| strings(&read('[', ']')?))
        .filter(|l| l.len() == count)
}

/// Inglese e portoghese cambiano da un paese all'altro.
fn deepl_language(code: &str, country: &str) -> String {
    let country = country.to_uppercase();
    match (code.to_lowercase().as_str(), country.as_str()) {
        ("zh-cn" | "zh-hans", _) => "zh-Hans".into(),
        ("zh-tw" | "zh-hant", _) => "zh-Hant".into(),
        ("en", "US" | "GB") | ("pt", "PT" | "BR") => format!("{code}-{country}"),
        _ => code.into(),
    }
}

fn uuid() -> String {
    let random = || RandomState::new().build_hasher().finish();
    let hex = format!("{:016x}{:016x}", random(), random());
    let parts = [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]];
    parts.join("-")
}

impl Translator {
    pub fn new() -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .user_agent("Kalulu")
            .build()
            .into();
        Self {
            agent,
            instance: uuid(),
        }
    }

    pub fn translate(
        &self,
        lines: &[String],
        target: &str,
        engine: &Engine,
        mode: Mode,
    ) -> Result<Translated, Error> {
        if lines.iter().all(|l| l.trim().is_empty()) {
            return Err(Error::Nothing);
        }
        let translated = match engine {
            Engine::Google => self.google(lines, target, mode)?,
            Engine::DeepLFree => Translated {
                lines: self.deepl_free(lines, target)?,
                ..Default::default()
            },
            Engine::DeepL { key, .. } if key.trim().is_empty() => return Err(Error::NeedsKey),
            Engine::DeepL { key, formality } => Translated {
                lines: self.deepl(lines, target, key, formality)?,
                ..Default::default()
            },
            Engine::Ai {
                protocol,
                url,
                key,
                model,
                prompt,
            } => {
                let keyless = PRESETS.iter().any(|p| !p.needs_key && p.url == url);
                if key.trim().is_empty() && !keyless {
                    return Err(Error::NeedsKey);
                }
                let prompts = (prompt.as_str(), self.question(lines, target, mode));
                Translated {
                    lines: self.ai(lines, *protocol, url, key, model, prompts)?,
                    ..Default::default()
                }
            }
        };
        if aligned(lines, &translated.lines) {
            Ok(translated)
        } else {
            Err(Error::Unexpected)
        }
    }

    fn google(&self, lines: &[String], target: &str, mode: Mode) -> Result<Translated, Error> {
        let ask = |text: &str| -> Result<(String, Option<String>), Error> {
            let form = [
                ("client", "gtx"),
                ("sl", "auto"),
                ("tl", target),
                ("dt", "t"),
                ("dt", "rm"),
                ("q", text),
            ];
            let mut reply = self
                .agent
                .post("https://translate.googleapis.com/translate_a/single")
                .send_form(form)?;
            if !reply.status().is_success() {
                return Err(Error::Status(reply.status().as_u16()));
            }
            Ok(read_google(&reply.body_mut().read_json()?))
        };
        let mut romanized: Vec<Option<Vec<String>>> = Vec::new();
        let translated = in_batches(lines, 1200, |batch| {
            let mut input = String::new();
            for (i, line) in batch.iter().enumerate() {
                if i > 0 {
                    input += &format!("\n__KALULU_LINE_{i}__\n");
                }
                input += line;
            }
            let (text, reading) = ask(&input)?;
            romanized.push(reading.and_then(|r| split_markers(&r, batch.len())));
            match split_markers(&text, batch.len()) {
                Some(parts) => Ok(parts),
                None => batch.iter().map(|line| ask(line).map(|r| r.0)).collect(),
            }
        })?;
        // La pronuncia vale solo se è arrivata per tutte le righe.
        let mut readings = romanized
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
            .concat()
            .into_iter();
        let full = lines.iter().filter(|l| !l.trim().is_empty()).count();
        let romanized: Vec<String> = if readings.len() == full {
            lines
                .iter()
                .map(|l| {
                    if l.trim().is_empty() {
                        String::new()
                    } else {
                        readings.next().unwrap_or_default()
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(match mode {
            Mode::Romanize if !romanized.is_empty() => Translated {
                lines: romanized,
                romanized: Vec::new(),
            },
            Mode::Romanize => return Err(Error::Nothing),
            _ => Translated {
                lines: translated,
                romanized,
            },
        })
    }

    fn deepl(
        &self,
        lines: &[String],
        target: &str,
        key: &str,
        formality: &str,
    ) -> Result<Vec<String>, Error> {
        let host = if key.trim().ends_with(":fx") {
            "api-free"
        } else {
            "api"
        };
        // DeepL accetta al massimo 50 righe per volta.
        let mut result = Vec::with_capacity(lines.len());
        for lines in lines.chunks(50) {
            let mut body = json!({ "text": lines, "target_lang": deepl_language(target, &Locale::system().country).to_uppercase(), "preserve_formatting": true });
            if !formality.is_empty() && formality != "default" {
                body["formality"] = formality.into();
            }
            let request = self
                .agent
                .post(format!("https://{host}.deepl.com/v2/translate"));
            let mut reply = request
                .header("Authorization", format!("DeepL-Auth-Key {}", key.trim()))
                .send_json(body)?;
            if !reply.status().is_success() {
                return Err(Error::Status(reply.status().as_u16()));
            }
            let reply: Value = reply.body_mut().read_json()?;
            let texts = reply["translations"].as_array().ok_or(Error::Unexpected)?;
            result.extend(
                texts
                    .iter()
                    .map(|t| t["text"].as_str().unwrap_or_default().to_string()),
            );
        }
        Ok(result)
    }

    fn deepl_free(&self, lines: &[String], target: &str) -> Result<Vec<String>, Error> {
        let target = deepl_language(target, &Locale::system().country);
        in_batches(lines, 1400, |batch| {
            let body = json!({
                "text": batch,
                "target_lang": target,
                "usage_type": "translate",
                "app_information": {
                    "app_version": "1.59.0",
                    "app_build": "10059000",
                    "app_name": "chromeExtension",
                    "os": "macOS",
                    "os_version": "10.15.7",
                    "device": "MacIntel",
                    "instance_id": self.instance,
                },
            });
            let mut reply = self
                .agent
                .post("https://oneshot-free.www.deepl.com/v1/translate")
                .header("Origin", "chrome-extension://cofdbpoegempjloogbagkncekinflcnj")
                .header("Authorization", "None")
                .send_json(body)?;
            if !reply.status().is_success() {
                return Err(Error::Status(reply.status().as_u16()));
            }
            let reply: Value = reply.body_mut().read_json()?;
            let texts = reply["translations"].as_array().ok_or(Error::Unexpected)?;
            let text = |t: &Value| t["text"].as_str().map(Into::into);
            Ok(texts.iter().filter_map(text).collect())
        })
    }

    fn question(&self, lines: &[String], target: &str, mode: Mode) -> String {
        let count = lines.len();
        let input = json!({ "lines": lines });
        match mode {
            Mode::Translate => format!(
                "Translate the `lines` JSON array to {target} for synced song lyrics. Keep line order, repeated hooks, names, punctuation, and empty lines. Leave text already in {target} unchanged. Within mixed-language lines, translate only the foreign passages. Return exactly {count} output lines.\n\n{input}"
            ),
            Mode::Transcribe => format!(
                "Transliterate the `lines` JSON array phonetically into {target} script. Do not translate meaning. Return exactly {count} output lines.\n\n{input}"
            ),
            Mode::Romanize => format!(
                "Romanize the `lines` JSON array into simple ASCII Latin script. Do not translate meaning. Return exactly {count} output lines.\n\n{input}"
            ),
        }
    }

    fn ai(
        &self,
        lines: &[String],
        protocol: Protocol,
        url: &str,
        key: &str,
        model: &str,
        (prompt, question): (&str, String),
    ) -> Result<Vec<String>, Error> {
        if !url.starts_with("https://") && !is_local(url) {
            return Err(Error::Unexpected);
        }
        let count = lines.len();
        let system = if prompt.trim().is_empty() {
            SYSTEM
        } else {
            prompt
        }
        .replace("{lineCount}", &count.to_string());
        let url = url.replace("{model}", model);
        let bodies = requests(protocol, model, &system, &question, count);
        let last = bodies.len() - 1;
        for (i, body) in bodies.into_iter().enumerate() {
            let mut request = self.agent.post(&url);
            request = match protocol {
                Protocol::Anthropic => request
                    .header("x-api-key", key.trim())
                    .header("anthropic-version", "2023-06-01"),
                Protocol::Gemini => request.header("x-goog-api-key", key.trim()),
                Protocol::OpenAi if key.trim().is_empty() => request,
                Protocol::OpenAi => {
                    request.header("Authorization", format!("Bearer {}", key.trim()))
                }
            };
            let mut reply = request.send_json(body)?;
            match reply.status().as_u16() {
                200..300 => {
                    let content = read_content(protocol, &reply.body_mut().read_json()?)
                        .ok_or(Error::Unexpected)?;
                    return read_lines(&content, count).ok_or(Error::Unexpected);
                }
                // Non tutti i servizi sanno rispondere con uno schema: si riprova chiedendo meno.
                400 | 422 if i < last => {}
                status => return Err(Error::Status(status)),
            }
        }
        Err(Error::Unexpected)
    }
}

fn is_local(url: &str) -> bool {
    let local = Regex::new(r"^http://(?:localhost|127\.0\.0\.1|\[::1\])(?::\d+)?/").unwrap();
    local.is_match(url)
}

fn requests(
    protocol: Protocol,
    model: &str,
    system: &str,
    question: &str,
    count: usize,
) -> Vec<Value> {
    let tokens = count * 192 + 2048;
    let schema = json!({
        "type": "object",
        "properties": { "lines": { "type": "array", "items": { "type": "string" } } },
        "required": ["lines"],
        "additionalProperties": false,
    });
    match protocol {
        Protocol::OpenAi => {
            let base = json!({
                "model": model,
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": question }],
                "temperature": 0.1,
                "max_tokens": tokens,
            });
            let strict = json!({ "type": "json_schema", "json_schema": { "name": "lyrics_translation", "strict": true, "schema": schema } });
            let with = |format: Value| {
                let mut body = base.clone();
                body["response_format"] = format;
                body
            };
            vec![
                with(strict),
                with(json!({ "type": "json_object" })),
                base.clone(),
            ]
        }
        Protocol::Anthropic => vec![json!({
            "model": model,
            "max_tokens": tokens,
            "temperature": 0.1,
            "system": system,
            "messages": [{ "role": "user", "content": question }],
            "tools": [{ "name": "return_lyrics_translation", "description": "Return the structured lyrics result.", "input_schema": schema }],
            "tool_choice": { "type": "tool", "name": "return_lyrics_translation" },
        })],
        Protocol::Gemini => vec![json!({
            "contents": [{ "role": "user", "parts": [{ "text": format!("{system}\n\n{question}") }] }],
            "generationConfig": {
                "temperature": 0.1,
                "maxOutputTokens": tokens,
                "responseMimeType": "application/json",
                "responseSchema": { "type": "OBJECT", "properties": { "lines": { "type": "ARRAY", "items": { "type": "STRING" } } }, "required": ["lines"] },
            },
        })],
    }
}

fn read_content(protocol: Protocol, reply: &Value) -> Option<String> {
    let texts = |v: &Value| -> Option<String> {
        let parts = v.as_array()?.iter().filter_map(|p| p["text"].as_str());
        Some(parts.collect::<String>()).filter(|t| !t.is_empty())
    };
    match protocol {
        Protocol::OpenAi => {
            let content = &reply["choices"][0]["message"]["content"];
            content
                .as_str()
                .map(String::from)
                .or_else(|| texts(content))
        }
        Protocol::Anthropic => {
            let content = &reply["content"];
            let tool = content
                .as_array()?
                .iter()
                .find(|c| c["type"] == "tool_use")
                .map(|c| c["input"].to_string());
            tool.or_else(|| texts(content))
        }
        Protocol::Gemini => texts(&reply["candidates"][0]["content"]["parts"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gruppi_e_risposte() {
        let lines: Vec<String> = ["uno", "", "due", "tre "].map(String::from).into();
        let mut sizes = Vec::new();
        let out = in_batches(&lines, 6, |batch| {
            sizes.push(batch.len());
            Ok(batch.iter().map(|l| l.to_uppercase()).collect())
        });
        assert_eq!(
            (out.unwrap(), sizes),
            (
                vec!["UNO".to_string(), String::new(), "DUE".into(), "TRE".into()],
                vec![2, 1]
            )
        );
        assert_eq!(
            split_markers("a\n__KALULU_LINE_1__\n b", 2),
            Some(vec!["a".into(), "b".into()])
        );
        assert_eq!(split_markers("a b", 2), None);
        let google = json!([
            [
                ["ciao ", "x"],
                ["a tutti", "y"],
                [null, null, null, "nǐ hǎo"]
            ],
            null,
            "zh"
        ]);
        assert_eq!(
            read_google(&google),
            ("ciao a tutti".into(), Some("nǐ hǎo".into()))
        );
        assert_eq!(
            read_lines("Ecco:\n```json\n{\"lines\":[\"a\",\"\"]}\n```", 2),
            Some(vec!["a".into(), String::new()])
        );
        assert_eq!(
            (
                read_lines("[\"a\"]", 1).is_some(),
                read_lines("{\"lines\":[\"a\"]}", 2)
            ),
            (true, None)
        );
        assert!(
            aligned(&lines, &["a".into(), "".into(), "b".into(), "c".into()])
                && !aligned(&lines, &["a".into(), "x".into(), "b".into(), "c".into()])
        );
    }

    #[test]
    fn lingue_di_deepl_e_modelli_misti() {
        assert_eq!(deepl_language("en", "gb"), "en-GB");
        assert_eq!(deepl_language("pt", "IT"), "pt");
        assert_eq!(deepl_language("zh-CN", ""), "zh-Hans");
        assert_eq!(uuid().split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
        let zen = PRESETS.iter().find(|p| p.mixed).unwrap();
        let Engine::Ai { protocol, url, .. } = zen.engine("k", "claude-haiku", "") else {
            panic!()
        };
        assert_eq!(
            (protocol, url.as_str()),
            (Protocol::Anthropic, "https://opencode.ai/zen/v1/messages")
        );
    }

    /// `cargo test -p kalulu-lyrics -- --ignored deepl_dal_vivo --nocapture`
    #[test]
    #[ignore = "usa la rete"]
    fn deepl_dal_vivo() {
        let lines = ["Good morning".to_string(), String::new(), "The sea is blue".into()];
        let found = Translator::new()
            .translate(&lines, "it", &Engine::DeepLFree, Mode::Translate)
            .unwrap();
        println!("{:?}", found.lines);
        assert!(found.lines[1].is_empty() && found.lines[2].contains("mare"));
    }

    #[test]
    fn protocolli() {
        let anthropic = json!({ "content": [{ "type": "text", "text": "ok" }, { "type": "tool_use", "input": { "lines": ["a"] } }] });
        let read = |p, v: &Value| read_lines(&read_content(p, v).unwrap(), 1).unwrap()[0].clone();
        assert_eq!(read(Protocol::Anthropic, &anthropic), "a");
        assert_eq!(
            read(
                Protocol::OpenAi,
                &json!({ "choices": [{ "message": { "content": "{\"lines\":[\"b\"]}" } }] })
            ),
            "b"
        );
        assert_eq!(
            read(
                Protocol::Gemini,
                &json!({ "candidates": [{ "content": { "parts": [{ "text": "[\"c\"]" }] } }] })
            ),
            "c"
        );
        assert!(is_local("http://127.0.0.1:1234/v1") && !is_local("http://esempio.it/v1"));
        // La chiave non finisce nella memoria.
        let engine = |key: &str| Engine::DeepL {
            key: key.into(),
            formality: "default".into(),
        };
        assert_eq!(
            memory_key(&[], "it", &engine("a"), Mode::Translate),
            memory_key(&[], "it", &engine("b"), Mode::Translate)
        );
    }
}
