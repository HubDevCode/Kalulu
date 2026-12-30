//! I servizi collegati: Spotify, Discord, ascolti, dispositivi, programmi e stanze.

use kalulu_lang::{mark, tr, trf};
use kalulu_services::discord::Listen;
use super::*;
use kalulu_cina::Service as China;
use kalulu_connect::PeerState;
use kalulu_remote::State as Served;
use kalulu_services::scrobble::Service;
use kalulu_together::Options as Room;

/// Sotto a ogni «Solo…».
const ONLY: &str = mark("Home and search come from here, not from YouTube Music. You can turn on more than one");

/// I codici di Discord per i tipi di attività.
const KINDS: [u8; 4] = [0, 2, 3, 5];

fn state(on: bool, detail: &str) -> String {
    match (on, detail) {
        (false, _) => tr("Off").into(),
        (true, "") => tr("On").into(),
        (true, detail) => trf!("On · {detail}", detail = detail),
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
        let root = page(SERVICES, tr("Connected services"), "", vec![group("", vec![
            Row::link("s:spotify", "Spotify", &if spotify.is_empty() { tr("Not signed in").into() } else { state(c.use_spotify, &spotify) }).icon(24),
            self.china_link(c, China::NetEase).icon(28),
            self.china_link(c, China::Qq).icon(29),
            Row::link("s:discord", "Discord", &state(c.discord.enabled, &self.discord_note())).icon(25),
            Row::link("s:scrobble", "Scrobbling", &state(!names.is_empty(), &names.join(", "))).icon(21),
            Row::link("s:connect", "Device Connect", &state(devices.enabled, near.map_or(tr("Not signed in"), |p| &p.name))).icon(16),
            Row::link("s:remote", tr("Remote API"), &state(saved.remote.enabled, "")).icon(14),
            Row::link("s:together", "Listen Together", &state(room.options.enabled, room.room.as_ref().map_or(tr("Not signed in"), |r| &r.code))).icon(15),
        ])]);
        let mut pages = vec![
            root,
            self.spotify_page(c, &spotify),
            self.china_page(c, China::NetEase),
            self.china_page(c, China::Qq),
            discord_page(c, self.access.discord().is_some()),
            scrobble_page(c, &accounts),
            connect_page(&devices, c),
            self.remote_page(&saved.remote),
        ];
        pages.extend(together_pages(&room.options, self.room_log()));
        pages
    }

    fn spotify_page(&self, c: &Choices, name: &str) -> Page {
        let account = !name.is_empty();
        let on = account && c.use_spotify;
        // Senza account non c'è niente da spegnere.
        let power = account.then(|| Row::toggle("spotify-on", tr("Use Spotify in Kalulu"), tr("Turned off, Kalulu shows nothing from Spotify and asks it nothing. You stay signed in"), c.use_spotify, |s, on| s.choices.use_spotify = on));
        let account = if account {
            Row::action("spotify-out", name, tr("Sign out of Spotify"), |e| e.logout(Dialog::Spotify)).asks(tr("Your Spotify library will disappear from Kalulu. Nothing changes on Spotify."))
        } else {
            Row::action("spotify-in", tr("Connect account"), tr("Sign in to Spotify to find your playlists, albums and liked songs"), |e| e.open_login(Dialog::Spotify))
        };
        page("s:spotify", "Spotify", SERVICES, vec![
            group("", power.into_iter().collect()),
            group(tr("Account"), vec![account]),
            group(tr("Library"), vec![
                Row::switch("spotify-library", tr("Spotify in the library list"), tr("Turned off, its playlists, albums and artists only show with the Spotify filter"), c.spotify_in_library, |e, on| {
                    e.choose(|s| s.choices.spotify_in_library = on);
                    e.show_cells();
                }).when(on),
            ]),
            group(tr("Home"), vec![
                Row::toggle("spotify-home", tr("Show Spotify on Home"), "", c.spotify_home, |s, on| s.choices.spotify_home = on).when(on),
                Row::switch("spotify-only", tr("Spotify only"), tr(ONLY), c.spotify_only, |e, on| {
                    e.choose(|s| s.choices.spotify_only = on);
                    e.china_changed();
                }).when(on && c.spotify_home),
                Row::toggle("from-listening", tr("Mixes and picks from your listening"), "", c.from_listening, |s, on| s.choices.from_listening = on).when(on && c.spotify_home),
            ]),
            group(tr("Like"), vec![
                Row::toggle("push-likes", tr("Send likes to Spotify"), tr("What you like here is liked on Spotify too"), c.push_likes, |s, on| s.choices.push_likes = on).when(on),
                Row::toggle("pull-likes", tr("Get likes from Spotify"), tr("What you like on Spotify is liked here too"), c.pull_likes, |s, on| s.choices.pull_likes = on).when(on),
                Row::toggle("youtube-likes", tr("Sync with YouTube Music"), tr("With a Google account connected"), c.likes_to_youtube, |s, on| s.choices.likes_to_youtube = on),
            ]),
        ])
    }

    fn china_link(&self, c: &Choices, service: China) -> Row {
        let name = self.china_account(service).map(|a| a.name).unwrap_or_default();
        Row::link(&format!("s:{}", service.key()), service.name(), &state(c.china.contains(&service), &name))
    }

    fn china_page(&self, c: &Choices, service: China) -> Page {
        let (key, name) = (service.key(), service.name());
        let id = |what: &str| format!("{key}-{what}");
        let address = match service {
            China::NetEase => "s:netease",
            China::Qq => "s:qqmusic",
        };
        let which = china::dialog(service);
        let on = c.china.contains(&service);
        let account = match self.china_account(service) {
            Some(who) => Row::action(&id("out"), &who.name, &trf!("Sign out of {name}", name = name), move |e| e.logout(which))
                .asks(&trf!("Your playlists will disappear from Kalulu. Nothing changes on {name}.", name = name)),
            None => Row::action(&id("in"), tr("Connect account"), tr("Not needed to search. With it you get your playlists, and the songs you can play there"), move |e| e.open_login(which)),
        };
        page(address, name, SERVICES, vec![
            group("", vec![
                Row::switch(&id("on"), &trf!("Use {name}", name = name), tr("Playlists and charts on Home, and its songs in search"), on, move |e, on| {
                    e.choose(|s| s.choices.use_china(service, on));
                    e.china_changed();
                }),
                Row::switch(&id("only"), &trf!("{name} only", name = name), tr(ONLY), c.china_only().contains(&service), move |e, on| {
                    e.choose(|s| s.choices.set_china_only(service, on));
                    e.china_changed();
                }).when(on),
            ]),
            noted(tr("Account"), tr("Songs play from here when your account can play them in full. The others are found on YouTube Music."), vec![account]),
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
                Row::action(id, title, &shown, move |e| e.copy(&text, tr("Address copied")))
            };
            address.push(copy("remote-api", tr("API address"), api));
            if s.mcp {
                address.push(copy("remote-mcp", tr("MCP address"), mcp));
            }
        }
        page("s:remote", tr("Remote API"), SERVICES, vec![
            group("", vec![
                Row::switch("remote-on", tr("Turn on remote API"), tr("Scripts and assistants can search, create playlists and start music"), s.enabled, |e, on| e.outside(|s| s.enabled = on)),
                Row::switch("remote-mcp-on", tr("MCP adapter"), tr("Offers the same things as tools for AI assistants"), s.mcp, |e, on| e.outside(|s| s.mcp = on)).when(s.enabled),
                Row::switch("remote-network", tr("Allow other devices"), tr("Keys travel unencrypted: only turn it on in a network you trust"), s.network, |e, on| e.outside(|s| s.network = on)).when(s.enabled),
                Row::field("remote-port", tr("Port"), tr("From 1024 to 65535"), &s.port.to_string(), |e, text| match port(text, false) {
                    Some(port) => e.outside(|s| s.port = port),
                    None => e.toast(tr("The port must be between 1024 and 65535")),
                }),
            ]),
            noted(tr("Permissions"), tr("They apply to every connected program."), vec![
                Row::switch("remote-delete", tr("Allow deleting"), tr("Playlists, downloads, history and sound profiles. What is deleted can't always be recovered"), s.delete, |e, on| e.outside(|s| s.delete = on)).when(s.enabled),
                Row::switch("remote-microphone", tr("Allow the microphone"), tr("To recognize the music around you, or what the computer is playing"), s.microphone, |e, on| e.outside(|s| s.microphone = on)).when(s.enabled),
            ]),
            group(tr("Address"), address),
            noted(tr("Clients"), tr("Every program has its own token, which can be revoked."), vec![Row::widget("w:clients", tr("Clients"), tr("Add and revoke connected programs"))]),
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
    let mut advanced = vec![Row::toggle("discord-advanced", tr("Advanced mode"), tr("You choose what it says. You can use {song.name}, {artist.name}, {album.name} and their .url"), d.advanced, |s, on| s.choices.discord.advanced = on).when(d.enabled)];
    let ready = Listen::ALL.iter().position(|l| l.buttons() == d.buttons);
    let mut places = vec!["YouTube Music", "Kalulu", tr("Kalulu and YouTube Music"), tr("None")];
    if ready.is_none() {
        places.push(tr("Custom"));
    }
    let mut buttons = vec![Row::choice("discord-listen", tr("Listen on…"), tr("Kalulu opens the song in the app; people who don't have it are offered the latest version"), &places, ready.unwrap_or(4) as i32, |s, i| {
        if let Some(listen) = Listen::ALL.get(i as usize) {
            s.choices.discord.buttons = listen.buttons();
        }
    }).when(d.enabled)];
    if own {
        let kind = KINDS.iter().position(|k| *k == d.kind).unwrap_or(1) as i32;
        advanced.extend([
            Row::choice("discord-kind", tr("Activity type"), "", &[tr("Playing"), tr("Listening to"), tr("Watching"), tr("Competing in")], kind, |s, i| s.choices.discord.kind = KINDS[(i as usize).min(3)]),
            text("discord-name", tr("Activity name"), &d.name, |d, t| d.name = t),
            text("discord-details", tr("Details"), &d.details, |d, t| d.details = t),
            text("discord-state", tr("State"), &d.state, |d, t| d.state = t),
            text("discord-album", tr("Album"), &d.album, |d, t| d.album = t),
        ]);
        for (i, button) in d.buttons.iter().enumerate() {
            let n = i + 1;
            buttons.push(Row::toggle(&format!("discord-b{n}"), &trf!("Button {n}", n = n), "", button.enabled, move |s, on| s.choices.discord.buttons[i].enabled = on));
            if button.enabled {
                buttons.push(Row::field(&format!("discord-l{n}"), tr("Button text"), "", &button.label, move |e, t| e.choose(|s| s.choices.discord.buttons[i].label = t.into())));
                buttons.push(Row::field(&format!("discord-u{n}"), tr("Button address"), "", &button.url, move |e, t| e.choose(|s| s.choices.discord.buttons[i].url = t.into())));
            }
        }
    }
    page("s:discord", "Discord", SERVICES, vec![
        noted("", if signed { "" } else { if cfg!(target_os = "android") { tr("On a phone you need an account.") } else { tr("Without an account it only works with Discord open on this computer.") } }, vec![
            Row::toggle("discord-on", "Discord Rich Presence", tr("Show the music you're playing on your Discord profile"), d.enabled, |s, on| s.choices.discord.enabled = on),
        ]),
        noted(tr("Account"), tr("If others can't see your music, check Activity Privacy in this Discord account's settings."), vec![Row::widget("w:discord", tr("Discord account"), tr("Sign in, sign out, connection status"))]),
        noted(tr("Settings"), tr("With the account connected, Discord gets the Online status: it can replace Invisible or Do Not Disturb, even with no music playing."), vec![
            Row::widget("w:discord-preview", tr("Discord preview"), tr("How it looks on your profile")),
            Row::action("discord-again", tr("Refresh RPC"), tr("Send the current activity to Discord again"), |e| {
                e.discords.link.refresh();
                e.toast(tr("Update queued"));
            }).when(d.enabled),
            Row::toggle("discord-artist", tr("Artist photo"), tr("Small, next to the cover"), d.artist_icon, |s, on| s.choices.discord.artist_icon = on).when(d.enabled),
        ]),
        group(tr("Customize"), advanced),
        noted(tr("Buttons"), tr("Other people see the buttons: Discord usually doesn't show them to you on your own profile."), buttons),
    ])
}

fn scrobble_page(c: &Choices, accounts: &[kalulu_services::scrobble::Account]) -> Page {
    let rules = c.rules;
    let mut groups = Vec::new();
    for account in accounts {
        let (service, name) = service_name(&account.service);
        let (id, now, out) = (account.id(), account.id(), account.id());
        groups.push(group(service, vec![
            Row::switch(&format!("on:{id}"), &name, if account.expired { tr("Your sign-in has expired: sign out and in again") } else { tr("Your plays go to the profile") }, account.enabled, move |e, on| {
                e.change_scrobble(&id, |a| a.enabled = on)
            }),
            Row::switch(&format!("now:{now}"), tr("Now playing"), tr("Also says what you're playing right now"), account.now_playing, {
                let id = now.clone();
                move |e, on| e.change_scrobble(&id, |a| a.now_playing = on)
            })
            .when(account.enabled),
            Row::action(&format!("out:{out}"), tr("Sign out"), "", {
                let id = out.clone();
                move |e| e.leave_scrobble(&id)
            })
            .asks(tr("Plays already sent stay on your profile.")),
        ]));
    }
    let has = |name: &str| accounts.iter().any(|a| service_name(&a.service).0 == name);
    groups.push(group(tr("Add an account"), [
        Row::action("add-lastfm", "Last.fm", tr("With username and password"), |e| e.open_login(Dialog::Lastfm)),
        Row::action("add-listenbrainz", "ListenBrainz", tr("With your profile token"), |e| e.open_login(Dialog::Listenbrainz)),
        Row::action("add-sonosphere", "Sonosphere", tr("With the token created in its settings"), |e| e.open_login(Dialog::Sonosphere)),
        Row::action("add-teal", "teal.fm", tr("With a Bluesky or AT Protocol account"), |e| e.open_login(Dialog::Teal)),
    ].into_iter().filter(|r| !has(&r.data.title)).collect()));
    groups.push(group(tr("When a play counts"), vec![
        Row::slider("scrobble-percent", tr("Delay"), tr("How much of the song you need to hear"), rules.percent * 100.0, 50.0, (10.0, 100.0, 5.0), format!("{:.0}%", rules.percent * 100.0), |s, v| s.choices.rules.percent = v / 100.0),
        Row::slider("scrobble-min", tr("Minimum song length"), "", rules.min_duration as f32, 30.0, (10.0, 600.0, 10.0), format!("{} s", rules.min_duration), |s, v| s.choices.rules.min_duration = v as u32),
        Row::slider("scrobble-max", tr("Maximum delay"), tr("After this time the play counts anyway"), rules.max_delay as f32, 180.0, (30.0, 600.0, 10.0), format!("{} s", rules.max_delay), |s, v| s.choices.rules.max_delay = v as u32),
    ]));
    page("s:scrobble", "Scrobbling", SERVICES, groups)
}

fn connect_page(s: &kalulu_connect::State, c: &Choices) -> Page {
    let mut near = Vec::new();
    for peer in &s.peers {
        let id = peer.id.clone();
        let (note, enabled) = match peer.state {
            PeerState::Connected => (tr("Connected"), false),
            PeerState::Connecting => (tr("Connecting…"), false),
            PeerState::Pairing => (tr("Confirm the code on both devices"), false),
            PeerState::OtherAccount => (tr("Uses another account: tap to pair it"), true),
            _ if peer.paired => (tr("Paired"), false),
            _ => (tr("Tap to pair it"), true),
        };
        near.push(Row::action(&format!("pair:{id}"), &peer.name, note, move |e| e.device(|d| d.pair(&id))).when(enabled));
    }
    let paired = s.paired.iter().map(|d| {
        let id = d.id.clone();
        Row::action(&format!("forget:{id}"), &d.name, tr("Forget this device"), move |e| e.device(|c| c.forget(&id))).asks(tr("To use it again you'll have to pair it from scratch."))
    });
    let paired: Vec<Row> = paired.collect();
    near.push(Row::action("scan", tr("Scan again"), "", |e| e.device(|d| d.search_again())));
    near.push(Row::field("connect-to", tr("Connect by IP address"), tr("For a device that doesn't show up, for example 192.168.1.20:4500"), "", |e, text| {
        e.device(|d| if !d.connect_to(text) { with(|e| e.toast(tr("The address isn't valid"))) })
    }));
    let mut own = vec![
        Row::switch("connect-on", tr("Turn on Device Connect"), tr("Control music from one device to another on the same network"), s.enabled, |e, on| e.device(|d| d.set_enabled(on))),
        Row::field("connect-name", tr("Device name"), tr("How others see it"), &s.name, |e, text| e.device(|d| d.set_name(text))),
        Row::field("connect-port", tr("Fixed port"), tr("0 picks a free one, otherwise from 1024 to 65535"), &c.connect_port.to_string(), |e, text| match port(text, true) {
            Some(port) => {
                e.choose(|s| s.choices.connect_port = port);
                e.device(|d| d.set_port(port));
            }
            None => e.toast(tr("The port is 0 or between 1024 and 65535")),
        }),
    ];
    if let Some(address) = s.address.as_ref().filter(|_| s.enabled) {
        own.push(Row::info(tr("This device"), tr("The address to type on the other one")).shows(address.as_str()));
    }
    page("s:connect", "Device Connect", SERVICES, vec![
        group("", own),
        group(tr("Nearby devices"), if s.enabled { near } else { Vec::new() }),
        group(tr("Paired devices"), paired),
    ])
}

fn server_ok(url: &str) -> bool {
    kalulu_together::is_allowed_server(url)
}

fn use_server(e: &Rc<Engine>, text: &str) {
    if !server_ok(text) {
        return e.toast(tr("Enter a wss:// address, or a ws:// address on your local network"));
    }
    let url = text.to_owned();
    e.room(|o| {
        if url != Room::default().server && !o.servers.iter().any(|s| s.url == url) {
            o.servers.push(kalulu_together::Server { url: url.clone(), name: tr("Custom server").into(), operator: tr("User").into() });
        }
        o.server = url;
    });
    if text.starts_with("ws://") {
        e.toast(tr("Unencrypted connection: only use it on a network you trust"));
    }
}

fn together_pages(o: &Room, log: Vec<(String, String)>) -> Vec<Page> {
    let home = Room::default().server;
    let mut servers = vec![(tr("The Meowery · Poland").to_owned(), home)];
    servers.extend(o.servers.iter().map(|s| (trf!("{} · Custom", s.name), s.url.clone())));
    let now = servers.iter().find(|(_, url)| *url == o.server).map_or(o.server.as_str(), |(name, _)| name).to_owned();
    let blocked = o.blocked.iter().map(|name| {
        let who = name.clone();
        Row::action(&format!("unblock:{name}"), name, tr("Unblock"), move |e| e.room(|o| o.blocked.retain(|b| *b != who)))
    });
    let choose = servers.iter().map(|(name, url)| {
        let to = url.clone();
        Row::action(&format!("server:{url}"), name, url, move |e| e.room(|o| o.server = to.clone())).shows(if *url == o.server { tr("In use") } else { "" })
    });
    let forget = o.servers.iter().map(|s| {
        let url = s.url.clone();
        Row::action(&format!("forget:{url}"), &trf!("Remove {}", s.name), &s.url, move |e| {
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
        Row::field(&format!("name:{url}"), tr("Server name"), &s.url, &s.name, move |e, text| {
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
                Row::switch("together-on", "Listen Together", tr("Listen to music with your friends in real time. Create a room to host, or join an existing one with a code"), o.enabled, |e, on| e.room(|o| o.enabled = on)),
                Row::action("together-open", tr("Open the room"), tr("Create a room or join with a code"), |e| {
                    e.close_prefs();
                    e.ui(|app| app.global::<Nav>().invoke_go(crate::Page::Together));
                }).when(o.enabled),
            ]),
            group(tr("Account"), vec![
                Row::field("together-name", tr("Username"), tr("How others see you"), &o.name, |e, text| e.room(|o| o.name = text.into())).when(o.enabled),
                Row::link("s:together-servers", tr("Server"), tr("Choose the server that connects the people in the room")).shows(now).when(o.enabled),
            ]),
            group(tr("Settings"), vec![
                Row::switch("together-joins", tr("Approve join requests automatically"), "", o.accept_joins, |e, on| e.room(|o| o.accept_joins = on)).when(o.enabled),
                Row::switch("together-wishes", tr("Approve suggested songs automatically"), tr("Approve and queue song requests from guests automatically"), o.accept_suggestions, |e, on| e.room(|o| o.accept_suggestions = on)).when(o.enabled),
                Row::switch("together-volume", tr("Sync the host's volume"), tr("Guests follow the host's volume level"), o.follow_volume, |e, on| e.room(|o| o.follow_volume = on)).when(o.enabled),
                Row::link("s:together-blocked", tr("Blocked users"), tr("People you keep out of your rooms")).shows(o.blocked.len().to_string()).when(o.enabled),
                Row::link("s:together-help", tr("How it works"), tr("Room codes, host controls and song suggestions")),
            ]),
            group(tr("Advanced"), vec![Row::link("s:together-log", tr("Server log"), tr("Debug and connection log"))]),
        ]),
        page("s:together-servers", tr("Server"), "s:together", vec![
            group(tr("Server"), choose.collect()),
            noted(tr("Add custom server"), tr("A wss:// address, or ws:// if it's on your home network."), vec![Row::field("together-server", tr("Server URL"), "", "", use_server)]),
            group(tr("Edit server details"), details.chain(forget).collect()),
        ]),
        page("s:together-blocked", tr("Blocked users"), "s:together", vec![
            group("", vec![Row::field("together-block", tr("Block"), tr("Username to block"), "", |e, text| {
                let name = text.to_owned();
                e.room(|o| if !name.is_empty() && !o.blocked.contains(&name) { o.blocked.push(name) })
            })]),
            group(tr("Users"), if o.blocked.is_empty() { vec![Row::info(tr("No blocked users"), "")] } else { blocked.collect() }),
        ]),
        page("s:together-help", tr("How it works"), "s:together", vec![noted("", tr("Listen to music in sync with your friends. The host controls playback and guests follow automatically."), vec![
            Row::info(tr("Create a room"), tr("Become the host")),
            Row::info(tr("Share the code"), tr("Send it to your friends: it works with Meld and Metrolist too")),
            Row::info(tr("Join with the code"), tr("Guests can join with the room code")),
            Row::info(tr("The host is in charge"), tr("Only the host can control playback; guests suggest songs")),
        ])]),
        page("s:together-log", tr("Connection log"), "s:together", vec![
            group("", vec![
                Row::action("log-copy", tr("Copy log"), "", move |e| e.copy(&all, tr("Log copied"))).when(!log.is_empty()),
                Row::action("log-clear", tr("Clear"), "", |e| {
                    e.clear_room_log();
                    e.refresh_prefs();
                }).when(!log.is_empty()),
            ]),
            group(tr("Log"), if log.is_empty() { vec![Row::info(tr("No log entries yet"), "")] } else { lines.collect() }),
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
        assert_eq!(state(false, "x"), "Off");
        assert_eq!((state(true, ""), state(true, "ospite")), ("On".into(), "On · ospite".into()));
    }
}
