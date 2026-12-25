//! I messaggi scambiati con il server delle stanze.

use kalulu_lang::tr;
use crate::wire::{Fields, Writer};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use kalulu_youtube::pages::{AlbumRef, ArtistRef, Song};
use std::io::{Read, Write};

const MAX_MESSAGE: usize = 256 * 1024;
const MAX_CONTENT: usize = 2 * 1024 * 1024;

/// Cosa sa fare Kalulu; il server risponde con la sua lista.
pub const FEATURES: [&str; 9] = [
    "request_id",
    "origin_tag",
    "drift_report",
    "desync_canary",
    "server_restarting",
    "suggestion_ack",
    "replace_queue",
    "host_sequence",
    "track_revision",
];

type Decoded<T> = Result<T, &'static str>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: i64,
    pub thumbnail: Option<String>,
    pub suggested_by: Option<String>,
}

/// Le immagini arrivano da altre persone: si scaricano solo dai siti di musica.
fn safe_picture(url: &str) -> bool {
    const HOSTS: [&str; 6] = [
        "ytimg.com",
        "ggpht.com",
        "googleusercontent.com",
        "mzstatic.com",
        "scdn.co",
        "spotifycdn.com",
    ];
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let host = host.strip_suffix(":443").unwrap_or(&host);
    HOSTS.iter().any(|h| {
        host.strip_suffix(h)
            .is_some_and(|before| before.is_empty() || before.ends_with('.'))
    })
}

impl Track {
    pub fn of(song: &Song) -> Self {
        let artists: Vec<&str> = song.artists.iter().map(|a| a.name.as_str()).collect();
        Self {
            id: song.id.clone(),
            title: song.title.clone(),
            artist: artists.join(", "),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: i64::from(song.duration.unwrap_or(0)) * 1000,
            thumbnail: song.thumbnail.clone(),
            suggested_by: None,
        }
    }

    pub fn song(&self) -> Song {
        Song {
            id: self.id.clone(),
            title: self.title.clone(),
            thumbnail: self.thumbnail.clone().filter(|t| safe_picture(t)),
            artists: vec![ArtistRef {
                id: None,
                name: self.artist.clone(),
            }],
            album: self.album.clone().map(|name| AlbumRef { id: None, name }),
            duration: u32::try_from(self.duration_ms / 1000)
                .ok()
                .filter(|d| *d > 0),
            ..Default::default()
        }
    }

    /// Il brano come lo vede la stanza, tenendo quello che si sa già (pagina dell'artista, dell'album…).
    pub fn merge(&self, local: Option<Song>) -> Song {
        let remote = self.song();
        let Some(local) = local else { return remote };
        let names: Vec<&str> = local.artists.iter().map(|a| a.name.as_str()).collect();
        let artists = if names.join(", ") == self.artist {
            local.artists
        } else {
            let known = |name: &str| local.artists.iter().find(|a| a.name == name).cloned();
            let made = |name: &str| {
                known(name).unwrap_or(ArtistRef {
                    id: None,
                    name: name.into(),
                })
            };
            self.artist.split(", ").map(made).collect()
        };
        let album = if local.album.as_ref().map(|a| &a.name) == self.album.as_ref() {
            local.album
        } else {
            remote.album
        };
        Song {
            title: remote.title,
            artists,
            album,
            thumbnail: remote.thumbnail,
            duration: remote.duration,
            ..local
        }
    }

    pub(crate) fn write(&self) -> Vec<u8> {
        let w = Writer::default()
            .string(1, &self.id)
            .string(2, &self.title)
            .string(3, &self.artist)
            .optional(4, &self.album);
        w.long(5, self.duration_ms)
            .optional(6, &self.thumbnail)
            .optional(7, &self.suggested_by)
            .0
    }

    fn read(f: &Fields) -> Decoded<Self> {
        Ok(Self {
            id: f.string(1)?,
            title: f.string(2)?,
            artist: f.string(3)?,
            album: f.optional(4)?,
            duration_ms: f.long(5)?,
            thumbnail: f.optional(6)?,
            suggested_by: f.optional(7)?,
        })
    }
}

fn tracks(f: &Fields, field: u64) -> Decoded<Vec<Track>> {
    f.repeated(field)?.iter().map(Track::read).collect()
}

fn track(f: &Fields, field: u64) -> Decoded<Option<Track>> {
    f.nested(field)?.as_ref().map(Track::read).transpose()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
    pub host: bool,
    pub connected: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Room {
    pub code: String,
    pub host: String,
    pub users: Vec<User>,
    pub track: Option<Track>,
    pub playing: bool,
    pub position_ms: i64,
    /// Ora del server a cui si riferisce la posizione.
    pub updated: i64,
    pub volume: f32,
    /// Brani dopo quello attuale.
    pub queue: Vec<Track>,
    pub revision: i64,
    pub title: Option<String>,
}

impl Room {
    fn read(f: &Fields) -> Decoded<Self> {
        let user = |f: &Fields| {
            Ok(User {
                id: f.string(1)?,
                name: f.string(2)?,
                host: f.bool(3)?,
                connected: f.bool(4)?,
            })
        };
        let room = Self {
            code: f.string(1)?,
            host: f.string(2)?,
            users: f.repeated(3)?.iter().map(user).collect::<Decoded<_>>()?,
            track: track(f, 4)?,
            playing: f.bool(5)?,
            position_ms: f.long(6)?,
            updated: f.long(7)?,
            volume: f.float(8)?,
            queue: tracks(f, 9)?,
            revision: f.long(10)?,
            title: f.optional(11)?,
        };
        check_numbers(room.position_ms, room.volume, room.revision)?;
        Ok(room)
    }

    fn check(self, code: &str, user: &str) -> Decoded<Self> {
        let good =
            !code.is_empty() && !user.is_empty() && !self.host.is_empty() && self.code == code;
        if good {
            Ok(self)
        } else {
            Err(tr("invalid room"))
        }
    }
}

fn check_numbers(position: i64, volume: f32, revision: i64) -> Decoded<()> {
    if position < 0 || !(0.0..=1.0).contains(&volume) || revision < 0 {
        Err(tr("values out of range"))
    } else {
        Ok(())
    }
}

/// Un comando per la musica della stanza.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Action {
    /// `play`, `pause`, `seek`, `change_track`, `sync_queue`…
    pub kind: String,
    pub track_id: Option<String>,
    pub position_ms: i64,
    pub track: Option<Track>,
    pub insert_next: bool,
    pub queue: Vec<Track>,
    pub title: Option<String>,
    pub volume: Option<f32>,
    pub server_time: Option<i64>,
    pub revision: i64,
    pub captured_at: Option<i64>,
    pub replace_queue: bool,
    pub origin: Option<String>,
    pub host_sequence: i64,
}

impl Action {
    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default()
            .string(1, &self.kind)
            .optional(2, &self.track_id)
            .long(3, self.position_ms);
        if let Some(track) = &self.track {
            w = w.bytes(4, &track.write());
        }
        w.bool(5, self.insert_next)
            .each(&self.queue, |w, t| w.bytes(6, &t.write()))
            .optional(7, &self.title)
            .float(8, self.volume.unwrap_or(1.0))
            .long(9, self.server_time.unwrap_or(0))
            .long(10, self.revision)
            .long(11, self.captured_at.unwrap_or(0))
            .bool(12, self.replace_queue)
            .optional(13, &self.origin)
            .long(14, self.host_sequence)
            .0
    }

    fn read(f: &Fields) -> Decoded<Self> {
        let time = |field| Ok::<_, &'static str>(Some(f.long(field)?).filter(|t| *t > 0));
        let action = Self {
            kind: f.string(1)?,
            track_id: f.optional(2)?,
            position_ms: f.long(3)?,
            track: track(f, 4)?,
            insert_next: f.bool(5)?,
            queue: tracks(f, 6)?,
            title: f.optional(7)?,
            volume: Some(f.float(8)?),
            server_time: time(9)?,
            revision: f.long(10)?,
            captured_at: time(11)?,
            replace_queue: f.bool(12)?,
            origin: f.optional(13)?,
            host_sequence: f.long(14)?,
        };
        check_numbers(
            action.position_ms,
            action.volume.unwrap_or(0.0),
            action.revision,
        )?;
        Ok(action)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Capabilities {
    pub protobuf: bool,
    pub compression: bool,
    pub features: Vec<String>,
}

/// Quello che manda il server.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Created {
        code: String,
        user: String,
        token: String,
    },
    JoinRequest {
        user: String,
        name: String,
    },
    Joined {
        user: String,
        token: String,
        room: Room,
    },
    Rejected(String),
    UserJoined {
        user: String,
        name: String,
    },
    UserLeft(String),
    UserOnline(String, bool),
    HostChanged(String),
    Playback(Action),
    /// Lo stato intero; il volume e la coda ci sono sempre.
    Sync(Room),
    BufferComplete(String),
    Pong {
        sent: i64,
        received: i64,
        replied: i64,
        sequence: i64,
        drift: Option<i64>,
    },
    Reconnected {
        user: String,
        room: Room,
        host: bool,
    },
    Suggestion {
        id: String,
        name: String,
        track: Track,
    },
    SuggestionSubmitted(String, Track),
    SuggestionApproved(String),
    SuggestionRejected(String),
    Kicked(String),
    Capabilities(Capabilities),
    Restarting(i64),
    Ack,
    Error {
        code: String,
        message: String,
    },
    /// Avvisi che non cambiano niente.
    Other,
}

fn decode(kind: &str, f: &Fields) -> Decoded<Message> {
    let need_token = |token: String| {
        if token.is_empty() {
            Err(tr("the session is missing"))
        } else {
            Ok(token)
        }
    };
    let suggested = |field| Ok::<_, &'static str>(track(f, field)?.unwrap_or_default());
    Ok(match kind {
        "room_created" => {
            let (code, user) = (f.string(1)?, f.string(2)?);
            if code.is_empty() || user.is_empty() {
                return Err(tr("invalid room"));
            }
            Message::Created {
                code,
                user,
                token: need_token(f.string(3)?)?,
            }
        }
        "join_request" => Message::JoinRequest {
            user: f.string(1)?,
            name: f.string(2)?,
        },
        "join_approved" => {
            let user = f.string(2)?;
            let room =
                Room::read(&f.nested(4)?.ok_or(tr("the room is missing"))?)?.check(&f.string(1)?, &user)?;
            Message::Joined {
                user,
                token: need_token(f.string(3)?)?,
                room,
            }
        }
        "join_rejected" => Message::Rejected(f.string(1)?),
        "user_joined" => Message::UserJoined {
            user: f.string(1)?,
            name: f.string(2)?,
        },
        "user_left" => Message::UserLeft(f.string(1)?),
        "user_reconnected" => Message::UserOnline(f.string(1)?, true),
        "user_disconnected" => Message::UserOnline(f.string(1)?, false),
        "host_changed" => Message::HostChanged(f.string(1)?),
        "sync_playback" => Message::Playback(Action::read(f)?),
        "sync_state" => {
            let room = Room {
                track: track(f, 1)?,
                playing: f.bool(2)?,
                position_ms: f.long(3)?,
                updated: f.long(4)?,
                queue: tracks(f, 5)?,
                volume: f.float(6)?,
                revision: f.long(7)?,
                title: f.optional(8)?,
                ..Default::default()
            };
            check_numbers(room.position_ms, room.volume, room.revision)?;
            Message::Sync(room)
        }
        "buffer_complete" => Message::BufferComplete(f.string(1)?),
        "pong" => Message::Pong {
            sent: f.long(1)?,
            received: f.long(2)?,
            replied: f.long(3)?,
            sequence: f.long(4)?,
            drift: f.bool(5)?.then(|| f.long(6)).transpose()?,
        },
        "reconnected" => {
            let user = f.string(2)?;
            let room =
                Room::read(&f.nested(3)?.ok_or(tr("the room is missing"))?)?.check(&f.string(1)?, &user)?;
            Message::Reconnected {
                user,
                room,
                host: f.bool(4)?,
            }
        }
        "suggestion_received" => Message::Suggestion {
            id: f.string(1)?,
            name: f.string(3)?,
            track: suggested(4)?,
        },
        "suggestion_submitted" => Message::SuggestionSubmitted(f.string(1)?, suggested(2)?),
        "suggestion_approved" => Message::SuggestionApproved(f.string(1)?),
        "suggestion_rejected" => Message::SuggestionRejected(f.string(1)?),
        "kicked" => Message::Kicked(f.string(1)?),
        "server_capabilities" => Message::Capabilities(Capabilities {
            protobuf: f.bool(1)?,
            compression: f.bool(2)?,
            features: f.strings(4)?,
        }),
        "server_restarting" => Message::Restarting(f.long(1)?),
        "ack" => Message::Ack,
        "error" => Message::Error {
            code: f.string(1)?,
            message: f.string(2)?,
        },
        "buffer_wait" => Message::Other,
        _ => return Err(tr("unknown message")),
    })
}

/// Il messaggio e il numero della richiesta a cui risponde.
pub fn unpack(data: &[u8]) -> Decoded<(Message, i64)> {
    if data.len() > MAX_MESSAGE {
        return Err(tr("message too large"));
    }
    let envelope = Fields::read(data)?;
    let mut content = envelope.bytes(2)?.to_vec();
    if envelope.bool(3)? {
        let packed = std::mem::take(&mut content);
        GzDecoder::new(&packed[..])
            .take(MAX_CONTENT as u64 + 1)
            .read_to_end(&mut content)
            .map_err(|_| "messaggio rovinato")?;
    }
    if content.len() > MAX_CONTENT {
        return Err(tr("message too large"));
    }
    Ok((
        decode(&envelope.string(1)?, &Fields::read(&content)?)?,
        envelope.long(4)?,
    ))
}

/// `None` se è troppo grande per il server.
pub fn pack(kind: &str, content: &[u8], compress: bool, request: i64) -> Option<Vec<u8>> {
    let mut packed = None;
    if compress && content.len() > 100 {
        let mut gzip = GzEncoder::new(Vec::new(), Default::default());
        gzip.write_all(content).ok()?;
        packed = gzip.finish().ok().filter(|p| p.len() < content.len());
    }
    let content_out = packed.as_deref().unwrap_or(content);
    let mut w = Writer::default().string(1, kind);
    if !content_out.is_empty() {
        w = w.bytes(2, content_out);
    }
    let out = w.bool(3, packed.is_some()).long(4, request).0;
    (content.len() <= MAX_CONTENT && out.len() <= MAX_MESSAGE).then_some(out)
}

/// Un riassunto di brano e coda: se quello del server è diverso, qualcosa si è perso.
pub fn room_hash(track: Option<&str>, queue: &[Track]) -> i64 {
    let mut crc = flate2::Crc::new();
    crc.update(track.unwrap_or_default().as_bytes());
    crc.update(b"\n");
    for track in queue {
        crc.update(track.id.as_bytes());
        crc.update(b"\n");
    }
    crc.sum().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    fn named(id: &str) -> Track {
        Track {
            id: id.into(),
            title: "T".into(),
            artist: "Uno, Due".into(),
            duration_ms: 180_000,
            ..Default::default()
        }
    }

    #[test]
    fn i_byte_sono_quelli_di_meld() {
        let ping = pack(
            "ping",
            &Writer::default().long(1, 123).long(2, 7).0,
            false,
            0,
        )
        .unwrap();
        assert_eq!(ping, hex("0a0470696e671204087b1007"));
        for bad in [
            "00",
            "0a80",
            "0880808080808080808002",
            "0affffffffffffffffff01",
            "0d01",
            "0b",
        ] {
            assert!(Fields::read(&hex(bad)).is_err(), "{bad}");
        }
        assert!(Fields::read(&[8, 1].repeat(100_000)).is_err());
        // Vince l'ultimo valore, e i campi nuovi si ignorano.
        assert_eq!(
            Fields::read(&hex("08010802a1060100000000000000"))
                .unwrap()
                .long(1),
            Ok(2)
        );
        assert_eq!(
            Fields::read(&Writer::default().long(1, i64::MIN).0)
                .unwrap()
                .long(1),
            Ok(i64::MIN)
        );
        assert!(unpack(&hex("0a07666f726569676e")).is_err());
        assert!(unpack(&pack("join_approved", &[], false, 0).unwrap()).is_err());
    }

    #[test]
    fn valori_mancanti() {
        let play = pack("sync_playback", &hex("0a04706c6179"), false, 0).unwrap();
        let Ok((Message::Playback(play), 0)) = unpack(&play) else {
            panic!()
        };
        assert_eq!(
            (
                play.kind.as_str(),
                play.position_ms,
                play.volume,
                play.track
            ),
            ("play", 0, Some(0.0), None)
        );
        assert_eq!(
            unpack(&pack("sync_state", &[], false, 9).unwrap()),
            Ok((Message::Sync(Room::default()), 9))
        );
        assert_eq!(
            unpack(&pack("server_restarting", &[], false, 0).unwrap()),
            Ok((Message::Restarting(0), 0))
        );
        assert_eq!(
            unpack(&pack("ack", &[], false, 7).unwrap()),
            Ok((Message::Ack, 7))
        );
    }

    #[test]
    fn code_lunghe_compresse() {
        let action = Action {
            kind: "sync_queue".into(),
            queue: vec![named("a"); 300],
            volume: Some(1.0),
            revision: 3,
            origin: Some("host".into()),
            host_sequence: 8,
            ..Default::default()
        };
        let content = action.write();
        let packed = pack("sync_playback", &content, true, 1).unwrap();
        assert!(packed.len() < content.len() / 10);
        assert_eq!(unpack(&packed), Ok((Message::Playback(action), 1)));
        let bomb = pack("sync_state", &vec![0; MAX_CONTENT + 1], true, 0);
        assert!(bomb.is_none());
        assert!(unpack(&vec![0; MAX_MESSAGE + 1]).is_err());
    }

    #[test]
    fn riassunto_come_il_server() {
        assert_eq!(
            room_hash(Some("current"), &[named("next"), named("später")]),
            1_549_424_594
        );
        assert_eq!(room_hash(None, &[]), 852_952_723);
    }

    #[test]
    fn brani() {
        assert!(
            safe_picture("https://i.ytimg.com/a.jpg") && safe_picture("https://i.scdn.co:443/x")
        );
        for bad in [
            "http://i.ytimg.com/a",
            "https://ytimg.com.evil.it/a",
            "https://a@i.ytimg.com:8080/",
            "https://evilytimg.com/",
        ] {
            assert!(!safe_picture(bad), "{bad}");
        }
        let artist = |id: &str, name: &str| ArtistRef {
            id: Some(id.into()),
            name: name.into(),
        };
        let local = Song {
            id: "a".into(),
            artists: vec![artist("1", "Uno")],
            explicit: true,
            ..Default::default()
        };
        let merged = named("a").merge(Some(local));
        assert_eq!(
            (
                merged.artists[0].id.as_deref(),
                merged.artists[1].name.as_str()
            ),
            (Some("1"), "Due")
        );
        assert!(merged.explicit && merged.duration == Some(180));
    }
}
