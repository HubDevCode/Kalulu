//! I servizi collegati: Spotify, Discord, ascolti, dispositivi, programmi e stanze.

use kalulu_services::discord::Listen;
use super::*;
use kalulu_connect::PeerState;
use kalulu_remote::State as Served;
use kalulu_services::scrobble::Service;
use kalulu_together::Options as Room;

/// I codici di Discord per i tipi di attività.
const KINDS: [u8; 4] = [0, 2, 3, 5];

fn state(on: bool, detail: &str) -> String {
    match (on, detail) {
        (false, _) => "Disattivata".into(),
        (true, "") => "Attivata".into(),
        (true, detail) => format!("Attivata · {detail}"),
    }
}

fn port(text: &str, zero: bool) -> Option<u16> {
    text.parse().ok().filter(|p| *p >= 1024 || (zero && *p == 0))
}

pub(in crate::engine) fn service_name(service: &Service) -> (&'static str, String) {
    match service {
        Service::LastFm { name, .. } => ("Last.fm", name.clone()),
        Service::ListenBrainz { name, root, .. } if root.contains("sonosphere") => ("Sonosphere", name.clone()),
        Service::ListenBrainz { name, .. } => ("ListenBrainz", name.clone()),
        Service::Teal { session, .. } => ("teal.fm", session.handle.clone()),
    }
}

impl Engine {
    pub(super) fn service_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let spotify = self.app.upgrade().map(|app| app.global::<Accounts>().get_spotify().to_string()).unwrap_or_default();
        let accounts = self.access.scrobble();
        let devices = self.deck.connect.state();
        let room = self.together.state();
        let names: Vec<&str> = accounts.iter().filter(|a| a.enabled).map(|a| service_name(&a.service).0).collect();
        let near = devices.peers.iter().find(|p| p.state == PeerState::Connected);
        let root = page(SERVICES, "Servizi collegati", "", vec![group("", vec![
            Row::link("s:spotify", "Spotify", &if spotify.is_empty() { "Non connesso".into() } else { state(true, &spotify) }).icon(24),
            Row::link("s:discord", "Discord", &state(c.discord.enabled, &self.discord_note())).icon(25),
            Row::link("s:scrobble", "Scrobbling", &state(!names.is_empty(), &names.join(", "))).icon(21),
            Row::link("s:connect", "Device Connect", &state(devices.enabled, near.map_or("Non connesso", |p| &p.name))).icon(16),
            Row::link("s:remote", "API remota", &state(saved.remote.enabled, "")).icon(14),
            Row::link("s:together", "Listen Together", &state(room.options.enabled, room.room.as_ref().map_or("Non connesso", |r| &r.code))).icon(15),
        ])]);
        let mut pages = vec![
            root,
            self.spotify_page(c, &spotify),
            discord_page(c, self.access.discord().is_some()),
            scrobble_page(c, &accounts),
            connect_page(&devices, c),
            self.remote_page(&saved.remote),
        ];
        pages.extend(together_pages(&room.options, self.room_log()));
        pages
    }

    fn spotify_page(&self, c: &Choices, name: &str) -> Page {
        let on = !name.is_empty();
        let account = if on {
            Row::action("spotify-out", name, "Esci da Spotify", |e| e.logout(Dialog::Spotify)).asks("La libreria di Spotify sparirà da Kalulu. Su Spotify non cambia niente.")
        } else {
            Row::action("spotify-in", "Collega account", "Entra in Spotify per ritrovare playlist, album e brani che ti piacciono", |e| e.open_login(Dialog::Spotify))
        };
        page("s:spotify", "Spotify", SERVICES, vec![
            group("Account", vec![account]),
            group("Home", vec![
                Row::toggle("spotify-home", "Mostra Spotify nella Home", "", c.spotify_home, |s, on| s.choices.spotify_home = on).when(on),
                Row::toggle("spotify-only", "Solo Spotify", "Nasconde le righe che arrivano da YouTube Music", c.spotify_only, |s, on| s.choices.spotify_only = on).when(on && c.spotify_home),
                Row::toggle("from-listening", "Mix e consigli dai tuoi ascolti", "", c.from_listening, |s, on| s.choices.from_listening = on).when(on && c.spotify_home),
            ]),
            group("Mi piace", vec![
                Row::toggle("push-likes", "Manda i Mi piace a Spotify", "Quelli che metti qui arrivano anche su Spotify", c.push_likes, |s, on| s.choices.push_likes = on).when(on),
                Row::toggle("pull-likes", "Prendi i Mi piace da Spotify", "Quelli che metti su Spotify arrivano anche qui", c.pull_likes, |s, on| s.choices.pull_likes = on).when(on),
                Row::toggle("youtube-likes", "Sincronizza con YouTube Music", "Con l'account Google collegato", c.likes_to_youtube, |s, on| s.choices.likes_to_youtube = on),
            ]),
        ])
    }

    fn remote_page(&self, s: &kalulu_remote::Settings) -> Page {
        let mut address = Vec::new();
        if let Served::Running { port, network } = self.remote.state() {
            let host = network.then(|| kalulu_remote::network_addresses().first().map(ToString::to_string)).flatten().unwrap_or_else(|| "127.0.0.1".into());
            let api = format!("http://{host}:{port}/api/v1/operations");
            let mcp = format!("http://{host}:{port}/mcp");
            let copy = |id: &str, title: &str, text: String| {
                let shown = text.clone();
                Row::action(id, title, &shown, move |e| e.copy(&text, "Indirizzo copiato"))
            };
            address.push(copy("remote-api", "Indirizzo API", api));
            if s.mcp {
                address.push(copy("remote-mcp", "Indirizzo MCP", mcp));
            }
        }
        page("s:remote", "API remota", SERVICES, vec![
            group("", vec![
                Row::switch("remote-on", "Attiva API remota", "Script e assistenti possono cercare, creare playlist e far partire la musica", s.enabled, |e, on| e.outside(|s| s.enabled = on)),
                Row::switch("remote-mcp-on", "Adattatore MCP", "Offre le stesse cose come strumenti per gli assistenti di IA", s.mcp, |e, on| e.outside(|s| s.mcp = on)).when(s.enabled),
                Row::switch("remote-network", "Consenti altri dispositivi", "Le chiavi viaggiano in chiaro: accendilo solo in una rete di cui ti fidi", s.network, |e, on| e.outside(|s| s.network = on)).when(s.enabled),
                Row::field("remote-port", "Porta", "Da 1024 a 65535", &s.port.to_string(), |e, text| match port(text, false) {
                    Some(port) => e.outside(|s| s.port = port),
                    None => e.toast("La porta va da 1024 a 65535"),
                }),
            ]),
            group("Indirizzo", address),
            noted("Client", "Ogni programma ha un token suo, che si può revocare.", vec![Row::widget("w:clients", "Client", "Aggiungi e revoca i programmi collegati")]),
        ])
    }

    fn outside(self: &Rc<Self>, change: impl FnOnce(&mut kalulu_remote::Settings)) {
        change(&mut self.saved.borrow_mut().remote);
        self.save_settings();
        self.ui(|app| self.fill_outside(app));
    }

    fn room(self: &Rc<Self>, change: impl FnOnce(&mut Room)) {
        let mut options = self.together.state().options.clone();
        change(&mut options);
        self.ui(|app| app.global::<Together>().set_name(options.name.as_str().into()));
        self.together.set_options(options);
        // La stanza risponde da un altro thread.
        Timer::single_shot(Duration::from_millis(80), || with(|e| e.refresh_prefs()));
    }

    fn device(self: &Rc<Self>, act: impl FnOnce(&kalulu_connect::Connect)) {
        act(&self.deck.connect);
        Timer::single_shot(Duration::from_millis(150), || with(|e| e.refresh_prefs()));
    }
}

fn discord_page(c: &Choices, signed: bool) -> Page {
    let d = &c.discord;
    let own = d.enabled && d.advanced;
    let text = |id: &str, title: &str, now: &str, set: fn(&mut kalulu_services::discord::Options, String)| {
        Row::field(id, title, "", now, move |e, text| e.choose(|s| set(&mut s.choices.discord, text.into())))
    };
    let mut advanced = vec![Row::toggle("discord-advanced", "Modalità avanzata", "Scegli tu che cosa si legge. Puoi usare {song.name}, {artist.name}, {album.name} e i loro .url", d.advanced, |s, on| s.choices.discord.advanced = on).when(d.enabled)];
    let ready = Listen::ALL.iter().position(|l| l.buttons() == d.buttons);
    let mut places = vec!["YouTube Music", "Kalulu", "Kalulu e YouTube Music", "Nessuno"];
    if ready.is_none() {
        places.push("Personalizzato");
    }
    let mut buttons = vec![Row::choice("discord-listen", "Ascolta su…", "Kalulu apre il brano nell'app; a chi non ce l'ha propone l'ultima versione", &places, ready.unwrap_or(4) as i32, |s, i| {
        if let Some(listen) = Listen::ALL.get(i as usize) {
            s.choices.discord.buttons = listen.buttons();
        }
    }).when(d.enabled)];
    if own {
        let kind = KINDS.iter().position(|k| *k == d.kind).unwrap_or(1) as i32;
        advanced.extend([
            Row::choice("discord-kind", "Tipo di attività", "", &["In gioco a", "In ascolto di", "Guardando", "In gara in"], kind, |s, i| s.choices.discord.kind = KINDS[(i as usize).min(3)]),
            text("discord-name", "Nome attività", &d.name, |d, t| d.name = t),
            text("discord-details", "Dettagli", &d.details, |d, t| d.details = t),
            text("discord-state", "Stato", &d.state, |d, t| d.state = t),
            text("discord-album", "Album", &d.album, |d, t| d.album = t),
        ]);
        for (i, button) in d.buttons.iter().enumerate() {
            let n = i + 1;
            buttons.push(Row::toggle(&format!("discord-b{n}"), &format!("Pulsante {n}"), "", button.enabled, move |s, on| s.choices.discord.buttons[i].enabled = on));
            if button.enabled {
                buttons.push(Row::field(&format!("discord-l{n}"), "Testo del pulsante", "", &button.label, move |e, t| e.choose(|s| s.choices.discord.buttons[i].label = t.into())));
                buttons.push(Row::field(&format!("discord-u{n}"), "Indirizzo del pulsante", "", &button.url, move |e, t| e.choose(|s| s.choices.discord.buttons[i].url = t.into())));
            }
        }
    }
    page("s:discord", "Discord", SERVICES, vec![
        noted("", if signed { "" } else { if cfg!(target_os = "android") { "Sul telefono serve l'account." } else { "Senza account funziona solo con Discord aperto su questo computer." } }, vec![
            Row::toggle("discord-on", "Discord Rich Presence", "Mostra la musica che ascolti sul tuo profilo Discord", d.enabled, |s, on| s.choices.discord.enabled = on),
        ]),
        noted("Account", "Se gli altri non vedono la tua musica, controlla Privacy attività nelle impostazioni di questo account Discord.", vec![Row::widget("w:discord", "Account Discord", "Accedi, esci, stato del collegamento")]),
        noted("Impostazioni", "Con l'account collegato Discord riceve lo stato Online: può sostituire Invisibile o Non disturbare, anche a musica ferma.", vec![
            Row::widget("w:discord-preview", "Anteprima di Discord", "Come si vede sul profilo"),
            Row::action("discord-again", "Aggiorna RPC", "Invia nuovamente l'attività attuale a Discord", |e| {
                e.discords.link.refresh();
                e.toast("Aggiornamento in coda");
            }).when(d.enabled),
            Row::toggle("discord-artist", "Foto dell'artista", "Piccola, accanto alla copertina", d.artist_icon, |s, on| s.choices.discord.artist_icon = on).when(d.enabled),
        ]),
        group("Personalizza", advanced),
        noted("Pulsanti", "I pulsanti li vedono gli altri: sul tuo profilo Discord di solito non te li mostra.", buttons),
    ])
}

fn scrobble_page(c: &Choices, accounts: &[kalulu_services::scrobble::Account]) -> Page {
    let rules = c.rules;
    let mut groups = Vec::new();
    for account in accounts {
        let (service, name) = service_name(&account.service);
        let (id, now, out) = (account.id(), account.id(), account.id());
        groups.push(group(service, vec![
            Row::switch(&format!("on:{id}"), &name, if account.expired { "L'accesso è scaduto: esci e rifallo" } else { "Gli ascolti finiscono sul profilo" }, account.enabled, move |e, on| {
                e.change_scrobble(&id, |a| a.enabled = on)
            }),
            Row::switch(&format!("now:{now}"), "In riproduzione", "Dice anche che cosa stai ascoltando adesso", account.now_playing, {
                let id = now.clone();
                move |e, on| e.change_scrobble(&id, |a| a.now_playing = on)
            })
            .when(account.enabled),
            Row::action(&format!("out:{out}"), "Esci", "", {
                let id = out.clone();
                move |e| e.leave_scrobble(&id)
            })
            .asks("Gli ascolti già mandati restano sul profilo."),
        ]));
    }
    let has = |name: &str| accounts.iter().any(|a| service_name(&a.service).0 == name);
    groups.push(group("Aggiungi un account", [
        Row::action("add-lastfm", "Last.fm", "Con nome utente e password", |e| e.open_login(Dialog::Lastfm)),
        Row::action("add-listenbrainz", "ListenBrainz", "Con il token del profilo", |e| e.open_login(Dialog::Listenbrainz)),
        Row::action("add-sonosphere", "Sonosphere", "Con il token creato nelle sue impostazioni", |e| e.open_login(Dialog::Sonosphere)),
        Row::action("add-teal", "teal.fm", "Con un account Bluesky o AT Protocol", |e| e.open_login(Dialog::Teal)),
    ].into_iter().filter(|r| !has(&r.data.title)).collect()));
    groups.push(group("Quando conta un ascolto", vec![
        Row::slider("scrobble-percent", "Ritardo", "Quanto brano serve ascoltare", rules.percent * 100.0, 50.0, (10.0, 100.0, 5.0), format!("{:.0}%", rules.percent * 100.0), |s, v| s.choices.rules.percent = v / 100.0),
        Row::slider("scrobble-min", "Durata minima del brano", "", rules.min_duration as f32, 30.0, (10.0, 600.0, 10.0), format!("{} s", rules.min_duration), |s, v| s.choices.rules.min_duration = v as u32),
        Row::slider("scrobble-max", "Ritardo massimo", "Dopo questo tempo l'ascolto conta comunque", rules.max_delay as f32, 180.0, (30.0, 600.0, 10.0), format!("{} s", rules.max_delay), |s, v| s.choices.rules.max_delay = v as u32),
    ]));
    page("s:scrobble", "Scrobbling", SERVICES, groups)
}

fn connect_page(s: &kalulu_connect::State, c: &Choices) -> Page {
    let mut near = Vec::new();
    for peer in &s.peers {
        let id = peer.id.clone();
        let (note, enabled) = match peer.state {
            PeerState::Connected => ("Connesso", false),
            PeerState::Connecting => ("Mi collego…", false),
            PeerState::Pairing => ("Conferma il codice su tutti e due i dispositivi", false),
            PeerState::OtherAccount => ("Usa un altro account: tocca per associarlo", true),
            _ if peer.paired => ("Associato", false),
            _ => ("Tocca per associarlo", true),
        };
        near.push(Row::action(&format!("pair:{id}"), &peer.name, note, move |e| e.device(|d| d.pair(&id))).when(enabled));
    }
    let paired = s.paired.iter().map(|d| {
        let id = d.id.clone();
        Row::action(&format!("forget:{id}"), &d.name, "Dimentica questo dispositivo", move |e| e.device(|c| c.forget(&id))).asks("Per usarlo di nuovo servirà associarlo da capo.")
    });
    let paired: Vec<Row> = paired.collect();
    near.push(Row::action("scan", "Ripeti scansione", "", |e| e.device(|d| d.search_again())));
    near.push(Row::field("connect-to", "Connettiti con indirizzo IP", "Per un dispositivo che non compare, per esempio 192.168.1.20:4500", "", |e, text| {
        e.device(|d| if !d.connect_to(text) { with(|e| e.toast("L'indirizzo non è valido")) })
    }));
    let mut own = vec![
        Row::switch("connect-on", "Attiva Device Connect", "Comanda la musica da un dispositivo all'altro nella stessa rete", s.enabled, |e, on| e.device(|d| d.set_enabled(on))),
        Row::field("connect-name", "Nome dispositivo", "Come lo vedono gli altri", &s.name, |e, text| e.device(|d| d.set_name(text))),
        Row::field("connect-port", "Porta fissa", "0 ne sceglie una libera, altrimenti da 1024 a 65535", &c.connect_port.to_string(), |e, text| match port(text, true) {
            Some(port) => {
                e.choose(|s| s.choices.connect_port = port);
                e.device(|d| d.set_port(port));
            }
            None => e.toast("La porta è 0 oppure va da 1024 a 65535"),
        }),
    ];
    if let Some(address) = s.address.as_ref().filter(|_| s.enabled) {
        own.push(Row::info("Questo dispositivo", "L'indirizzo da scrivere sull'altro").shows(address.as_str()));
    }
    page("s:connect", "Device Connect", SERVICES, vec![
        group("", own),
        group("Dispositivi vicini", if s.enabled { near } else { Vec::new() }),
        group("Dispositivi associati", paired),
    ])
}

fn server_ok(url: &str) -> bool {
    kalulu_together::is_allowed_server(url)
}

fn use_server(e: &Rc<Engine>, text: &str) {
    if !server_ok(text) {
        return e.toast("Inserisci un indirizzo wss:// o un indirizzo ws:// nella tua rete locale");
    }
    let url = text.to_owned();
    e.room(|o| {
        if url != Room::default().server && !o.servers.iter().any(|s| s.url == url) {
            o.servers.push(kalulu_together::Server { url: url.clone(), name: "Server personalizzato".into(), operator: "Utente".into() });
        }
        o.server = url;
    });
    if text.starts_with("ws://") {
        e.toast("Connessione non cifrata: usala solo su una rete di cui ti fidi");
    }
}

fn together_pages(o: &Room, log: Vec<(String, String)>) -> Vec<Page> {
    let home = Room::default().server;
    let mut servers = vec![("The Meowery · Polonia".to_owned(), home)];
    servers.extend(o.servers.iter().map(|s| (format!("{} · Personalizzata", s.name), s.url.clone())));
    let now = servers.iter().find(|(_, url)| *url == o.server).map_or(o.server.as_str(), |(name, _)| name).to_owned();
    let blocked = o.blocked.iter().map(|name| {
        let who = name.clone();
        Row::action(&format!("unblock:{name}"), name, "Sblocca", move |e| e.room(|o| o.blocked.retain(|b| *b != who)))
    });
    let choose = servers.iter().map(|(name, url)| {
        let to = url.clone();
        Row::action(&format!("server:{url}"), name, url, move |e| e.room(|o| o.server = to.clone())).shows(if *url == o.server { "In uso" } else { "" })
    });
    let forget = o.servers.iter().map(|s| {
        let url = s.url.clone();
        Row::action(&format!("forget:{url}"), &format!("Rimuovi {}", s.name), &s.url, move |e| {
            e.room(|o| {
                o.servers.retain(|s| s.url != url);
                if o.server == url {
                    o.server = Room::default().server;
                }
            })
        })
    });
    let details = o.servers.iter().map(|s| {
        let url = s.url.clone();
        Row::field(&format!("name:{url}"), "Nome server", &s.url, &s.name, move |e, text| {
            e.room(|o| if let Some(s) = o.servers.iter_mut().find(|s| s.url == url) { s.name = text.into() })
        })
    });
    let lines = log.iter().rev().take(60).enumerate().map(|(i, (at, text))| {
        let mut row = Row::info(text, at);
        row.data.id = format!("log:{i}").into();
        row
    });
    let all = log.iter().map(|(at, text)| format!("{at} {text}")).collect::<Vec<_>>().join("\n");
    vec![
        page("s:together", "Listen Together", SERVICES, vec![
            group("", vec![
                Row::switch("together-on", "Listen Together", "Ascolta la musica con i tuoi amici in tempo reale. Crea una stanza per ospitare o unisciti a una stanza esistente con un codice", o.enabled, |e, on| e.room(|o| o.enabled = on)),
                Row::action("together-open", "Apri la stanza", "Crea una stanza o entra con un codice", |e| {
                    e.close_prefs();
                    e.ui(|app| app.global::<Nav>().invoke_go(crate::Page::Together));
                }).when(o.enabled),
            ]),
            group("Account", vec![
                Row::field("together-name", "Nome utente", "Come ti vedono gli altri", &o.name, |e, text| e.room(|o| o.name = text.into())).when(o.enabled),
                Row::link("s:together-servers", "Server", "Scegli il server che connette i membri della stanza").shows(now).when(o.enabled),
            ]),
            group("Impostazioni", vec![
                Row::switch("together-joins", "Approva automaticamente le richieste di partecipazione", "", o.accept_joins, |e, on| e.room(|o| o.accept_joins = on)).when(o.enabled),
                Row::switch("together-wishes", "Approva automaticamente i brani suggeriti", "Approva e inserisce in coda automaticamente le richieste dei brani dagli ospiti", o.accept_suggestions, |e, on| e.room(|o| o.accept_suggestions = on)).when(o.enabled),
                Row::switch("together-volume", "Sincronizza il volume dell'host", "Gli ospiti seguono il livello del volume dell'host", o.follow_volume, |e, on| e.room(|o| o.follow_volume = on)).when(o.enabled),
                Row::link("s:together-blocked", "Utenti bloccati", "Persone a cui impedisci di partecipare alle tue stanze").shows(o.blocked.len().to_string()).when(o.enabled),
                Row::link("s:together-help", "Come funziona", "Codici delle stanze, controlli dell'host e suggerimenti musicali"),
            ]),
            group("Avanzate", vec![Row::link("s:together-log", "Log del server", "Log di debug e connessione")]),
        ]),
        page("s:together-servers", "Server", "s:together", vec![
            group("Server", choose.collect()),
            noted("Aggiungi server personalizzato", "Un indirizzo wss://, oppure ws:// se è sulla tua rete di casa.", vec![Row::field("together-server", "URL server", "", "", use_server)]),
            group("Modifica dettagli server", details.chain(forget).collect()),
        ]),
        page("s:together-blocked", "Utenti bloccati", "s:together", vec![
            group("", vec![Row::field("together-block", "Blocca", "Username da bloccare", "", |e, text| {
                let name = text.to_owned();
                e.room(|o| if !name.is_empty() && !o.blocked.contains(&name) { o.blocked.push(name) })
            })]),
            group("Utenti", if o.blocked.is_empty() { vec![Row::info("Nessun utente bloccato", "")] } else { blocked.collect() }),
        ]),
        page("s:together-help", "Come funziona", "s:together", vec![noted("", "Ascolta la musica in sincronia con i tuoi amici. L'host controlla la riproduzione e gli ospiti la seguono automaticamente.", vec![
            Row::info("Crea una stanza", "Diventi l'host"),
            Row::info("Condividi il codice", "Mandalo ai tuoi amici: vale anche con Meld e Metrolist"),
            Row::info("Entra con il codice", "Gli ospiti possono unirsi con il codice stanza"),
            Row::info("Comanda l'host", "Solo l'host può controllare la riproduzione; gli ospiti propongono brani"),
        ])]),
        page("s:together-log", "Log di connessione", "s:together", vec![
            group("", vec![
                Row::action("log-copy", "Copia i log", "", move |e| e.copy(&all, "Log copiati")).when(!log.is_empty()),
                Row::action("log-clear", "Cancella", "", |e| {
                    e.clear_room_log();
                    e.refresh_prefs();
                }).when(!log.is_empty()),
            ]),
            group("Log", if log.is_empty() { vec![Row::info("Ancora nessun log", "")] } else { lines.collect() }),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports_are_checked() {
        assert_eq!((port("8080", false), port("80", false), port("0", true), port("0", false), port("x", true)), (Some(8080), None, Some(0), None, None));
    }

    #[test]
    fn states_in_words() {
        assert_eq!(state(false, "x"), "Disattivata");
        assert_eq!((state(true, ""), state(true, "ospite")), ("Attivata".into(), "Attivata · ospite".into()));
    }
}
