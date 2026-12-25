//! Altri programmi che comandano Kalulu, e chi traduce i testi.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_lyrics::{Engine as Translates, Models, PRESETS as SERVICES};
use kalulu_remote::{ClientError, State as Served};

pub(super) fn connect(app: &App) {
    let outside = app.global::<Outside>();
    outside.on_changed_options(|| {
        with(|e| {
            e.ui(|app| {
                let outside = app.global::<Outside>();
                let settings = &mut e.saved.borrow_mut().remote;
                settings.enabled = outside.get_enabled();
                settings.network = outside.get_network();
                settings.mcp = outside.get_mcp();
            });
            e.save_settings();
            e.serve();
        })
    });
    outside.on_add(|name| {
        with(|e| match e.remote.add_client(name.trim()) {
            Ok((_, key)) => {
                e.ui(|app| app.global::<Outside>().set_key(key.into()));
                e.show_clients();
            }
            Err(ClientError::NoName) => e.toast(tr("Type the program's name")),
            Err(ClientError::TooMany) => e.toast(tr("There are already too many programs: remove one")),
            Err(error) => e.toast(&trf!("Couldn't save: {error}", error = error)),
        })
    });
    outside.on_revoke(|id| {
        with(|e| {
            log("programmi", e.remote.revoke_client(&id));
            e.show_clients();
        })
    });
    outside.on_copy_key(|| {
        with(|e| {
            let key = e.app.upgrade().map(|app| app.global::<Outside>().get_key()).unwrap_or_default();
            e.copy(&key, tr("Key copied"));
        })
    });

    let translator = app.global::<Translator>();
    translator.set_services(list(SERVICES.iter().map(|s| s.name.into()).collect()));
    translator.on_changed_options(|| with(|e| e.translator_changed()));
    translator.on_find_models(|| {
        with(|e| {
            let Some(app) = e.app.upgrade() else { return };
            let t = app.global::<Translator>();
            let Some(service) = SERVICES.get(t.get_service().max(0) as usize) else { return };
            let key = t.get_key().to_string();
            t.set_note(tr("Looking for models…").into());
            work(
                move || {
                    let models = Models::new().list(service, key.trim(), false)?;
                    let best = kalulu_lyrics::default_model(service, &models, false);
                    Ok((models, best))
                },
                |e, found: Result<_, kalulu_lyrics::Error>| {
                    e.ui(|app| {
                        let t = app.global::<Translator>();
                        match found {
                            Ok((models, best)) => {
                                t.set_note(trf!("{} models", models.len()).into());
                                t.set_models(list(models.iter().take(60).map(|m| m.id.as_str().into()).collect()));
                                if let (true, Some(best)) = (t.get_model().is_empty(), best) {
                                    t.set_model(best.into());
                                }
                            }
                            Err(error) => t.set_note(trf!("That didn't work: {error}", error = error).into()),
                        }
                    });
                    e.translator_changed();
                },
            );
        })
    });
}

impl Engine {
    pub(super) fn fill_outside(&self, app: &App) {
        let outside = app.global::<Outside>();
        let saved = self.saved.borrow().remote.clone();
        outside.set_enabled(saved.enabled);
        outside.set_network(saved.network);
        outside.set_mcp(saved.mcp);
        self.serve();
        self.show_clients();

        let t = app.global::<Translator>();
        let used = self.access.translator();
        t.set_engine(match &used {
            Translates::Google => 0,
            Translates::DeepLFree => 1,
            Translates::DeepL { .. } => 2,
            Translates::Ai { .. } => 3,
        });
        match used {
            Translates::DeepL { key, .. } => t.set_key(key.into()),
            Translates::Ai { key, model, url, .. } => {
                t.set_service(SERVICES.iter().position(|s| s.url == url).unwrap_or(0) as i32);
                t.set_key(key.into());
                t.set_model(model.into());
            }
            _ => {}
        }
        self.use_translator();
    }

    /// Accende o spegne il server con le scelte di adesso.
    fn serve(&self) {
        let saved = self.saved.borrow();
        self.remote.set_filter(saved.choices.filter.clone());
        let note = match self.remote.set_settings(saved.remote.clone()) {
            Served::Stopped => String::new(),
            Served::Failed(why) => trf!("It won't start: {why}", why = why),
            Served::Running { port, network } => {
                let host = if network { kalulu_remote::network_addresses().first().map(ToString::to_string) } else { None };
                let host = host.unwrap_or_else(|| "127.0.0.1".into());
                let mcp = if saved.remote.mcp { trf!("\nFor assistants: http://{host}:{port}/mcp", host = host, port = port) } else { String::new() };
                format!("http://{host}:{port}/api/v1/operations{mcp}")
            }
        };
        self.ui(|app| app.global::<Outside>().set_note(note.into()));
    }

    fn show_clients(&self) {
        let clients = self.remote.clients().into_iter().map(|c| Choice {
            id: c.id.into(),
            name: c.name.into(),
            note: match c.last_used_at.and_then(chrono::DateTime::from_timestamp_millis) {
                Some(at) => trf!("Used on {}", at.with_timezone(&chrono::Local).format(tr("%b %d at %H:%M"))).into(),
                None => tr("Never used").into(),
            },
            has: false,
        });
        self.ui(|app| app.global::<Outside>().set_clients(list(clients.collect())));
    }

    /// La chiave sta con gli accessi e non tra le impostazioni, che finiscono nelle copie.
    pub(super) fn translator_changed(&self) {
        self.ui(|app| {
            let t = app.global::<Translator>();
            let key = t.get_key().trim().to_owned();
            // Formalità e istruzioni si scelgono altrove: qui restano com'erano.
            let (formality, prompt) = match self.access.translator() {
                Translates::DeepL { formality, .. } => (formality, String::new()),
                Translates::Ai { prompt, .. } => ("default".into(), prompt),
                _ => ("default".into(), String::new()),
            };
            let engine = match t.get_engine() {
                1 => Translates::DeepLFree,
                2 => Translates::DeepL { key, formality },
                3 => match SERVICES.get(t.get_service().max(0) as usize) {
                    Some(service) => {
                        let model = t.get_model();
                        let model = if model.is_empty() { service.model } else { model.trim() };
                        service.engine(&key, model, &prompt)
                    }
                    None => Translates::Google,
                },
                _ => Translates::Google,
            };
            self.access.set_translator(engine);
        });
        self.use_translator();
        self.refresh_prefs();
    }

    pub(super) fn use_translator(&self) {
        let mut options = self.saved.borrow().lyrics.clone();
        options.engine = self.access.translator();
        self.finder.set_options(options);
    }
}
