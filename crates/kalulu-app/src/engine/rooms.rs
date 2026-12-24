//! L'ascolto insieme agli amici.

use super::*;
use kalulu_together::{Connection, Event as Happened, Notice, Request, Role, State as Room, invitation};

pub(super) fn connect(app: &App) {
    let together = app.global::<Together>();
    together.on_create(|| with(|e| {
        e.keep_name();
        e.together.create();
    }));
    together.on_join(|code| with(|e| {
        e.keep_name();
        if !e.together.join(&code) {
            e.note_room("Il codice non è valido");
        }
    }));
    together.on_leave(|| with(|e| {
        if e.together.state().room.is_some() { e.together.leave() } else { e.together.cancel_request() }
    }));
    together.on_copy(|| with(|e| {
        if let Some(room) = &e.together.state().room {
            e.copy(&invitation(&room.code), "Invito copiato: mandalo a chi vuoi");
        }
    }));
    together.on_answer(|who, yes| with(|e| e.together.answer_join(&who, yes)));
    together.on_answer_wish(|id, yes| with(|e| e.together.answer_suggestion(&id, yes)));
    together.on_make_host(|who| with(|e| e.together.make_host(&who)));
    together.on_kick(|who| with(|e| e.together.kick(&who)));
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
        Notice::ConnectionFailed => "Non riesco a collegarmi al server delle stanze".into(),
        Notice::Created => "Stanza creata".into(),
        Notice::Joined => "Sei nella stanza".into(),
        Notice::Rejected(_) => "Chi guida la stanza non ti ha fatto entrare".into(),
        Notice::Kicked(_) => "Ti hanno tolto dalla stanza".into(),
        Notice::ServerError(why) => format!("Il server delle stanze risponde: {why}"),
        Notice::QueueTooLong => "La coda è troppo lunga: gli altri ne vedono solo una parte".into(),
        Notice::SongFailed => "Questo brano della stanza non si riesce ad ascoltare".into(),
        Notice::BecameHost => "Adesso scegli tu la musica".into(),
        Notice::HostChanged => "La musica la sceglie qualcun altro".into(),
        Notice::Reconnected => "Di nuovo nella stanza".into(),
        Notice::SuggestionSent => "Proposta mandata a chi guida la stanza".into(),
        Notice::SuggestionApproved => "La tua proposta è stata accettata".into(),
        Notice::SuggestionRejected => "La tua proposta non è stata accettata".into(),
        Notice::SuggestionAdded(s) => format!("{} ha aggiunto {}", s.from, s.track.title),
    }
}

impl Engine {
    pub(super) fn follow_room(&self, events: std::sync::mpsc::Receiver<Happened>) {
        std::thread::spawn(move || {
            for event in events {
                on_screen(move |e| match event {
                    Happened::State(room) => e.show_room(&room),
                    Happened::Notice(notice) => e.toast(&words(&notice)),
                    // Un ospite non comanda: ciò che sceglie diventa una proposta.
                    Happened::Asked((mut songs, start)) => {
                        let songs = songs.split_off(start.min(songs.len())).into_iter().take(1).collect();
                        e.together.suggest(songs);
                    }
                });
            }
        });
        self.ui(|app| app.global::<Together>().set_name(self.together.state().options.name.as_str().into()));
    }

    fn keep_name(&self) {
        self.ui(|app| {
            let name = app.global::<Together>().get_name().trim().to_owned();
            let options = self.together.state().options.clone();
            if options.name != name {
                self.together.set_options(kalulu_together::Options { name, ..options });
            }
        });
    }

    fn note_room(&self, text: &str) {
        self.ui(|app| app.global::<Together>().set_note(text.into()));
    }

    fn show_room(&self, state: &Room) {
        self.ui(|app| {
            let ui = app.global::<Together>();
            ui.set_phase(phase(state));
            ui.set_host(state.role == Role::Host);
            let room = state.room.as_ref();
            ui.set_code(room.map(|r| r.code.as_str()).unwrap_or_default().into());
            ui.set_note(
                match (&state.request, state.connection) {
                    (Some(Request::Join { sent: true, .. }), _) => "Aspetto che chi guida la stanza ti faccia entrare",
                    (_, Connection::Reconnecting(_)) => "Mi ricollego alla stanza…",
                    (_, Connection::Failed) => "Il server delle stanze non risponde",
                    _ => "",
                }
                .into(),
            );
            let person = |u: &kalulu_together::User| Person {
                id: u.id.as_str().into(),
                name: u.name.as_str().into(),
                host: u.host,
                me: state.me.as_deref() == Some(&u.id),
                online: u.connected,
            };
            ui.set_people(list(room.map(|r| r.users.iter().map(person).collect()).unwrap_or_default()));
            let waiting = |(id, name): &(String, String)| Person { id: id.into(), name: name.into(), ..Default::default() };
            ui.set_joins(list(state.joins.iter().map(waiting).collect()));
            let wish = |s: &kalulu_together::Suggestion| Wish {
                id: s.id.as_str().into(),
                from: s.from.as_str().into(),
                title: format!("{} · {}", s.track.title, s.track.artist).into(),
            };
            ui.set_wishes(list(state.suggestions.iter().map(wish).collect()));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
