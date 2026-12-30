//! L'ascolto insieme agli amici.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_together::{Connection, Event as Happened, Notice, Request, Role, State as Room, invitation};

pub(super) fn connect(app: &App) {
    let together = app.global::<Together>();
    together.on_tidy(|text| tidy(&text).into());
    together.on_letter_at(|text, i| text.chars().nth(i.max(0) as usize).map(String::from).unwrap_or_default().into());
    together.on_set_name(|name| with(|e| {
        let options = e.together.state().options.clone();
        e.together.set_options(kalulu_together::Options { name: name.trim().into(), ..options });
        e.ui(|app| app.global::<Together>().set_name_error(SharedString::new()));
    }));
    together.on_create(|| with(|e| if e.has_name() { e.together.create() }));
    together.on_join(|code| with(|e| {
        if e.has_name() && !e.together.join(&code) {
            e.ui(|app| app.global::<Together>().set_code_error(tr("The code isn't valid").into()));
        }
    }));
    together.on_retry(|| with(|e| e.together.reconnect()));
    together.on_retry_song(|| with(|e| e.together.retry_song()));
    together.on_block(|name| with(|e| {
        e.together.block(&name);
        e.toast(&trf!("{name} can't join your rooms anymore", name = name));
    }));
    together.on_copy_code(|| with(|e| {
        if let Some(room) = &e.together.state().room {
            e.copy(&room.code, tr("Code copied"));
        }
    }));
    together.on_decide(|stay| with(|e| {
        let Some((mut songs, start)) = e.rooms.asked.take() else { return };
        if stay {
            let song = songs.split_off(start.min(songs.len())).into_iter().take(1).collect();
            e.together.suggest(song);
        } else {
            e.together.leave();
            // Il player torna nostro quando la stanza ha finito di chiudersi.
            Timer::single_shot(Duration::from_millis(400), move || with(|e| e.deck.play(songs, start, None)));
        }
    }));
    together.on_leave(|| with(|e| {
        if e.together.state().room.is_some() { e.together.leave() } else { e.together.cancel_request() }
    }));
    together.on_copy(|| with(|e| {
        if let Some(room) = &e.together.state().room {
            e.copy(&invitation(&room.code), tr("Invite copied: send it to whoever you like"));
        }
    }));
    together.on_answer(|who, yes| with(|e| e.together.answer_join(&who, yes)));
    together.on_answer_wish(|id, yes| with(|e| e.together.answer_suggestion(&id, yes)));
    together.on_make_host(|who| with(|e| e.together.make_host(&who)));
    together.on_kick(|who| with(|e| e.together.kick(&who)));
}

/// Quanti avvisi si tengono per capire che cosa è successo.
const LOG: usize = 300;

#[derive(Default)]
pub(super) struct Rooms {
    asked: Cell<Option<(Vec<yt::Song>, usize)>>,
    /// Ora e avviso, dal più vecchio.
    log: RefCell<Vec<(String, String)>>,
    connection: Cell<Connection>,
}

/// Solo lettere e cifre, maiuscole, al massimo otto; da un invito prende il codice.
fn tidy(text: &str) -> String {
    let code = kalulu_together::room_code(text).unwrap_or_else(|| text.to_owned());
    code.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>().to_uppercase()
}

fn letter(name: &str) -> SharedString {
    name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default().into()
}

fn phase(room: &Room) -> i32 {
    match (&room.room, &room.request, room.connection) {
        (Some(_), ..) => 2,
        (None, Some(_), _) | (None, None, Connection::Connecting | Connection::Reconnecting(_)) => 1,
        _ => 0,
    }
}

/// Un avviso della stanza a parole. Vuoto se si vede già da solo.
fn words(notice: &Notice) -> String {
    match notice {
        Notice::ConnectionFailed => tr("Couldn't connect to the room server").into(),
        Notice::Created => tr("Room created").into(),
        Notice::Joined => tr("You're in the room").into(),
        Notice::Rejected(_) => tr("The host didn't let you in").into(),
        Notice::Kicked(_) => tr("You were removed from the room").into(),
        Notice::ServerError(why) => trf!("The room server says: {why}", why = why),
        Notice::QueueTooLong => tr("The queue is too long: others only see part of it").into(),
        Notice::SongFailed => tr("This room's song can't be played").into(),
        Notice::BecameHost => tr("You pick the music now").into(),
        Notice::HostChanged => tr("Someone else picks the music").into(),
        Notice::Reconnected => tr("Back in the room").into(),
        Notice::SuggestionSent => tr("Suggestion sent to the host").into(),
        Notice::SuggestionApproved => tr("Your suggestion was accepted").into(),
        Notice::SuggestionRejected => tr("Your suggestion wasn't accepted").into(),
        Notice::SuggestionAdded(s) => trf!("{} added {}", s.from, s.track.title),
    }
}

impl Engine {
    pub(super) fn follow_room(&self, events: std::sync::mpsc::Receiver<Happened>) {
        std::thread::spawn(move || {
            for event in events {
                on_screen(move |e| match event {
                    Happened::State(room) => e.show_room(&room),
                    Happened::Notice(notice) => {
                        let text = words(&notice);
                        e.log_room(&text);
                        e.toast(&text);
                    }
                    // Un ospite non comanda: può proporre il brano o andarsene ad ascoltarlo.
                    Happened::Asked((songs, start)) => {
                        let Some(song) = songs.get(start) else { return };
                        let title = song.title.clone();
                        e.rooms.asked.set(Some((songs, start)));
                        e.ui(|app| {
                            app.global::<Together>().set_chosen(title.into());
                            app.global::<Nav>().set_dialog(Dialog::Guest);
                        });
                    }
                });
            }
        });
        self.show_room(&self.together.state());
    }

    fn has_name(&self) -> bool {
        let named = !self.together.state().options.name.trim().is_empty();
        self.ui(|app| app.global::<Together>().set_name_error(if named { "" } else { tr("A username is required") }.into()));
        named
    }

    fn log_room(&self, text: &str) {
        let mut log = self.rooms.log.borrow_mut();
        log.push((chrono::Local::now().format("%H:%M:%S").to_string(), text.to_owned()));
        let extra = log.len().saturating_sub(LOG);
        log.drain(..extra);
    }

    pub(super) fn room_log(&self) -> Vec<(String, String)> {
        self.rooms.log.borrow().clone()
    }

    pub(super) fn clear_room_log(&self) {
        self.rooms.log.borrow_mut().clear();
    }

    fn show_room(&self, state: &Room) {
        if self.rooms.connection.replace(state.connection) != state.connection {
            self.log_room(match state.connection {
                Connection::Off => tr("Disconnected"),
                Connection::Connecting => tr("Connecting…"),
                Connection::On => tr("Connected"),
                Connection::Reconnecting(_) => tr("Reconnecting…"),
                Connection::Failed => tr("Connection error"),
            });
        }
        self.ui(|app| {
            let ui = app.global::<Together>();
            ui.set_phase(phase(state));
            app.global::<crate::Mini>().set_guest(state.room.is_some() && state.role != Role::Host);
            ui.set_lost(state.connection == Connection::Failed);
            ui.set_name(state.options.name.as_str().into());
            ui.set_letter(letter(&state.options.name));
            let code = state.room.as_ref().map(|r| r.code.chars().collect::<Vec<_>>()).unwrap_or_default();
            ui.set_shown(code.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ").into());
            let track = state.room.as_ref().and_then(|r| r.track.as_ref());
            ui.set_title(track.map(|t| t.title.as_str()).unwrap_or_default().into());
            ui.set_artist(track.map(|t| t.artist.as_str()).unwrap_or_default().into());
            ui.set_proposed(list(state.proposed.iter().map(|(_, t)| t.title.as_str().into()).collect()));
            ui.set_failed(state.failed.as_ref().map(|t| t.title.as_str()).unwrap_or_default().into());
            ui.set_host(state.role == Role::Host);
            let room = state.room.as_ref();
            let code = room.map(|r| r.code.as_str()).unwrap_or_default();
            if ui.get_code() != code {
                ui.set_qr(if code.is_empty() { None } else { share::code(&invitation(code)) }.unwrap_or_default());
                ui.set_invite(SharedString::new());
                ui.set_code(code.into());
            }
            ui.set_note(
                match (&state.request, state.connection) {
                    (Some(Request::Join { sent: true, .. }), _) => tr("Waiting for the host's approval…"),
                    (_, Connection::Connecting) => tr("Connecting…"),
                    (_, Connection::Reconnecting(_)) => tr("Reconnecting…"),
                    (_, Connection::Failed) => tr("Connection error"),
                    (Some(Request::Join { .. }), _) => tr("Sending the join request…"),
                    _ => "",
                }
                .into(),
            );
            let person = |u: &kalulu_together::User| Person {
                id: u.id.as_str().into(),
                name: u.name.as_str().into(),
                letter: letter(&u.name),
                host: u.host,
                me: state.me.as_deref() == Some(&u.id),
                online: u.connected,
            };
            ui.set_people(list(room.map(|r| r.users.iter().map(person).collect()).unwrap_or_default()));
            let waiting = |(id, name): &(String, String)| Person { id: id.into(), name: name.into(), letter: letter(name), ..Default::default() };
            ui.set_joins(list(state.joins.iter().map(waiting).collect()));
            let wish = |s: &kalulu_together::Suggestion| Wish {
                id: s.id.as_str().into(),
                from: s.from.as_str().into(),
                song: self.song(&s.track.song()),
            };
            ui.set_wishes(list(state.suggestions.iter().map(wish).collect()));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_cleaned_while_typing() {
        assert_eq!(tidy("ab-c1 2"), "ABC12");
        assert_eq!(tidy("https://metrolist.cc/listen?code=abcd1234"), "ABCD1234");
        assert_eq!(tidy("abcd12345678"), "ABCD1234");
        assert_eq!((letter(" élodie"), letter("")), ("É".into(), "".into()));
    }

    #[test]
    fn the_page_follows_the_connection() {
        let mut state = Room::default();
        assert_eq!(phase(&state), 0);
        state.request = Some(Request::Create);
        assert_eq!(phase(&state), 1);
        (state.request, state.room) = (None, Some(Default::default()));
        assert_eq!(phase(&state), 2);
    }
}
