//! Regole della stanza: orologio comune, code cambiate da più persone, indirizzi.

use crate::protocol::{Action, Room, Track};
use std::collections::{HashMap, HashSet, VecDeque};

pub const DEFAULT_SERVER: &str = "wss://metroserverx.meowery.eu/ws";

/// Stima dell'ora del server, dai ping.
#[derive(Debug, Default)]
pub struct Clock {
    offset: Option<f64>,
    best_trip: Option<i64>,
    pub samples: u32,
}

impl Clock {
    /// Vero se il campione è buono.
    pub fn sample(&mut self, sent: i64, received: i64, replied: i64, now: i64) -> bool {
        let elapsed = now - sent;
        let trip = elapsed - (replied - received);
        let good = sent >= 0
            && (0..=5000).contains(&elapsed)
            && received >= 1
            && received <= replied
            && (0..=2000).contains(&trip)
            && self.best_trip.is_none_or(|best| trip <= best + 500);
        if !good {
            return false;
        }
        let offset = replied as f64 + trip as f64 / 2.0 - now as f64;
        let weight = if self.best_trip.is_none_or(|best| trip <= best + 50) {
            0.25
        } else {
            0.05
        };
        self.offset = Some(self.offset.map_or(offset, |o| o + (offset - o) * weight));
        self.best_trip = Some(self.best_trip.map_or(trip, |b| b.min(trip)));
        self.samples += 1;
        true
    }

    pub fn server_time(&self, now: i64) -> Option<i64> {
        self.offset.map(|o| (now as f64 + o) as i64)
    }

    /// Dove dev'essere adesso la musica che a `at` era a `position`.
    pub fn position(
        &self,
        position: i64,
        at: Option<i64>,
        playing: bool,
        duration: i64,
        now: i64,
    ) -> i64 {
        let limit = if duration > 0 { duration } else { i64::MAX };
        let base = position.clamp(0, limit);
        match (at.filter(|at| playing && *at > 0), self.server_time(now)) {
            (Some(at), Some(server)) if server > at => base.saturating_add(server - at).min(limit),
            _ => base,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Correction {
    None,
    /// Un po' più veloce o più lento per questo tempo: non si sente.
    Speed(f64, i64),
    Seek(i64),
}

pub fn correction(position: i64, target: i64, playing: bool, clock: bool) -> Correction {
    let drift = target - position;
    if drift.abs() < 50 {
        return Correction::None;
    }
    if !playing || !clock || drift.abs() > 750 {
        return Correction::Seek(target);
    }
    let delta = (drift as f64 / 20_000.0).clamp(-0.015, 0.015);
    let time = (drift.abs() as f64 / delta.abs().max(0.001)) as i64;
    Correction::Speed(1.0 + delta, time.min(60_000))
}

/// Lo stato della stanza dopo un comando.
pub fn reduce(room: &mut Room, action: &Action) {
    room.revision = room.revision.max(action.revision);
    let kind = action.kind.as_str();
    if matches!(kind, "play" | "pause" | "seek" | "change_track") {
        room.position_ms = action.position_ms;
        room.updated = action.server_time.unwrap_or(room.updated);
    }
    match kind {
        "play" => room.playing = true,
        "pause" => room.playing = false,
        "change_track" => {
            room.track = action.track.clone();
            room.playing = false;
            if action.replace_queue || action.revision > 0 {
                room.queue = action.queue.clone();
            }
            room.title = action.title.clone();
        }
        "sync_queue" => {
            room.queue = action.queue.clone();
            room.title = action.title.clone();
        }
        // I server nuovi mandano sempre la coda intera, quelli vecchi solo il cambiamento.
        "queue_add" | "queue_remove" | "queue_clear" if action.revision > 0 => {
            room.queue = action.queue.clone()
        }
        "queue_add" => {
            if let Some(track) = &action.track {
                let at = if action.insert_next {
                    0
                } else {
                    room.queue.len()
                };
                room.queue.insert(at, track.clone());
            }
        }
        "queue_remove" => {
            let gone = room
                .queue
                .iter()
                .position(|t| Some(&t.id) == action.track_id.as_ref());
            gone.map(|i| room.queue.remove(i));
        }
        "queue_clear" => room.queue.clear(),
        "set_volume" => room.volume = action.volume.unwrap_or(room.volume).clamp(0.0, 1.0),
        _ => {}
    }
}

/// Quanta coda si può mandare al server.
pub fn publishable(queue: &[Track]) -> &[Track] {
    let mut bytes = 0;
    let fits = |t: &&Track| {
        let optional =
            [&t.album, &t.thumbnail, &t.suggested_by].map(|o| o.as_ref().map_or(0, String::len));
        bytes += 32 + t.id.len() + t.title.len() + t.artist.len() + optional.iter().sum::<usize>();
        bytes <= 200 * 1024
    };
    &queue[..queue.iter().take(1000).take_while(fits).count()]
}

/// Un brano e la sua ripetizione, perché lo stesso può stare in coda più volte.
type Key<'a> = (&'a str, usize);

fn keys(queue: &[Track]) -> Vec<Key<'_>> {
    let mut counts = HashMap::new();
    let mut next = |id| {
        let count = counts.entry(id).or_insert(0);
        *count += 1;
        (id, *count)
    };
    queue.iter().map(|t| next(t.id.as_str())).collect()
}

/// Unisce i cambi fatti qui (`local`) e quelli arrivati dal server (`canonical`) dopo l'ultima coda pubblicata.
pub fn reconcile(published: &[Track], local: &[Track], canonical: &[Track]) -> Vec<Track> {
    let (published_keys, local_keys) = (keys(published), keys(local));
    let published_set: HashSet<Key> = published_keys.iter().copied().collect();
    let local_set: HashSet<Key> = local_keys.iter().copied().collect();
    let entries: Vec<(Key, &Track)> = keys(canonical).into_iter().zip(canonical).collect();
    let by_key: HashMap<Key, &Track> = entries.iter().copied().collect();
    let mut kept: Vec<(Key, &Track)> = local_keys.iter().copied().zip(local).collect();
    kept.retain(|(key, _)| !published_set.contains(key) || by_key.contains_key(key));
    // Se qui non si è cambiato l'ordine, vale quello del server.
    let local_order = local_keys.iter().filter(|k| published_set.contains(*k));
    if local_order.eq(published_keys.iter().filter(|k| local_set.contains(*k))) {
        let both = |e: &&(Key, &Track)| local_set.contains(&e.0) && published_set.contains(&e.0);
        let mut remote: VecDeque<(Key, &Track)> = entries.iter().filter(both).copied().collect();
        for entry in kept.iter_mut().filter(|e| published_set.contains(&e.0)) {
            if let Some(first) = remote.pop_front() {
                *entry = first;
            }
        }
    }
    let kept_keys: HashSet<Key> = kept.iter().map(|k| k.0).collect();
    for (index, entry) in entries.iter().enumerate() {
        if published_set.contains(&entry.0) {
            continue;
        }
        let next = entries[index + 1..]
            .iter()
            .find(|e| kept_keys.contains(&e.0));
        let at = next
            .and_then(|n| kept.iter().position(|k| k.0 == n.0))
            .unwrap_or(kept.len());
        kept.insert(if index == 0 { 0 } else { at }, *entry);
    }
    let pick = |(key, track): (Key, &Track)| match by_key.get(&key) {
        Some(remote) if published_set.contains(&key) => (*remote).clone(),
        _ => track.clone(),
    };
    kept.into_iter().map(pick).collect()
}

/// Cifrato, oppure sul proprio computer o nella rete di casa.
pub fn is_allowed_server(url: &str) -> bool {
    let lower = url.trim().to_lowercase();
    let (secure, rest) = match (lower.strip_prefix("wss://"), lower.strip_prefix("ws://")) {
        (Some(rest), _) => (true, rest),
        (_, Some(rest)) => (false, rest),
        _ => return false,
    };
    let address = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = match address.strip_prefix('[').and_then(|a| a.split_once(']')) {
        Some((host, port)) => (host, port.strip_prefix(':')),
        None => address
            .split_once(':')
            .map_or((address, None), |(host, port)| (host, Some(port))),
    };
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0));
    !host.is_empty()
        && !host.contains(['@', ' '])
        && port_ok
        && (secure || host == "localhost" || is_home(host))
}

fn is_home(host: &str) -> bool {
    match host.split('%').next().unwrap_or(host).parse() {
        Ok(std::net::IpAddr::V4(ip)) => {
            ip.is_private()
                || ip.is_loopback()
                || ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
        Err(_) => false,
    }
}

/// La pagina degli inviti: sui telefoni apre Kalulu, a chi non ce l'ha mostra il codice e come entrare con Meld.
const INVITE: &str = "https://kalulu.vercel.app/insieme/?code=";

/// Il codice dentro a un invito, o scritto a mano.
pub fn room_code(text: &str) -> Option<String> {
    let text = text.trim();
    let after = |prefix: &str| {
        text.strip_prefix(prefix)
            .map(|r| r.split(['&', '#', '/']).next().unwrap_or_default())
    };
    let code = [
        INVITE,
        "https://metrolist.cc/listen?code=",
        "https://metrolist.cc/party?r=",
        "metrolist://listen-together/",
    ]
    .iter()
    .find_map(|p| after(p))
    .unwrap_or(text);
    let code: String = code.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    (code.len() == 8 && code.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| code.to_uppercase())
}

pub fn invitation(code: &str) -> String {
    format!("{INVITE}{code}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(ids: &str) -> Vec<Track> {
        ids.chars()
            .map(|c| Track {
                id: c.into(),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn code_unite() {
        let merge = |published, local, canonical| -> String {
            reconcile(&queue(published), &queue(local), &queue(canonical))
                .iter()
                .map(|t| t.id.as_str())
                .collect()
        };
        assert_eq!(merge("abc", "abc", "xabc"), "xabc");
        assert_eq!(merge("abc", "abcd", "acx"), "acdx");
        assert_eq!(merge("abc", "cab", "abc"), "cab");
        assert_eq!(merge("abc", "bcd", "cab"), "cbd");
        assert_eq!(merge("aa", "aab", "aax"), "aabx");
        assert_eq!(merge("abc", "abc", ""), "");
    }

    #[test]
    fn orologio() {
        let mut clock = Clock::default();
        assert!(!clock.sample(100, 1000, 1101, 200));
        assert_eq!(clock.server_time(200), None);
        assert!(clock.sample(100, 1000, 1020, 200));
        assert_eq!(clock.server_time(200), Some(1060));
        assert_eq!(clock.position(500, Some(1000), true, 0, 200), 560);
        assert_eq!(
            clock.position(i64::MAX - 5, Some(1000), true, 0, 200),
            i64::MAX
        );
        assert_eq!(
            clock.position(i64::MAX - 5, Some(1000), true, 10_000, 200),
            10_000
        );
        assert_eq!(clock.position(500, Some(1000), false, 0, 200), 500);
        assert!(!clock.sample(100, 1000, 1000, 900));
    }

    #[test]
    fn correzioni() {
        assert_eq!(correction(1000, 1049, true, true), Correction::None);
        assert_eq!(
            correction(1000, 1200, true, true),
            Correction::Speed(1.01, 20_000)
        );
        assert_eq!(
            correction(1000, 400, true, true),
            Correction::Speed(0.985, 40_000)
        );
        assert_eq!(correction(1000, 1800, true, true), Correction::Seek(1800));
        assert_eq!(correction(1000, 1200, false, true), Correction::Seek(1200));
        assert_eq!(correction(1000, 1200, true, false), Correction::Seek(1200));
    }

    #[test]
    fn comandi() {
        let mut room = Room {
            queue: queue("ab"),
            volume: 1.0,
            ..Default::default()
        };
        let act = |kind: &str| Action {
            kind: kind.into(),
            ..Default::default()
        };
        reduce(
            &mut room,
            &Action {
                track: Some(queue("x")[0].clone()),
                insert_next: true,
                ..act("queue_add")
            },
        );
        assert_eq!(room.queue, queue("xab"));
        reduce(
            &mut room,
            &Action {
                track_id: Some("a".into()),
                ..act("queue_remove")
            },
        );
        assert_eq!(room.queue, queue("xb"));
        reduce(
            &mut room,
            &Action {
                revision: 4,
                queue: queue("z"),
                ..act("queue_add")
            },
        );
        assert_eq!((&room.queue, room.revision), (&queue("z"), 4));
        reduce(
            &mut room,
            &Action {
                track: Some(queue("t")[0].clone()),
                position_ms: 5,
                server_time: Some(9),
                ..act("change_track")
            },
        );
        assert_eq!(
            (
                room.position_ms,
                room.updated,
                room.queue.len(),
                room.playing
            ),
            (5, 9, 1, false)
        );
        reduce(
            &mut room,
            &Action {
                volume: Some(0.5),
                revision: 2,
                ..act("set_volume")
            },
        );
        assert_eq!((room.volume, room.revision, room.position_ms), (0.5, 4, 5));
        assert_eq!(publishable(&queue(&"a".repeat(2000))).len(), 1000);
    }

    #[test]
    fn indirizzi_e_inviti() {
        for good in [
            DEFAULT_SERVER,
            "ws://127.0.0.1:80/ws",
            "ws://192.168.1.10",
            "ws://172.16.0.1/ws",
            "ws://[::1]:9/",
            "WSS://a.it",
        ] {
            assert!(is_allowed_server(good), "{good}");
        }
        for bad in [
            "ws://8.8.8.8/ws",
            "ws://public.example/ws",
            "https://a.it",
            "wss://",
            "wss://a:99999/",
            "ws://localhost@evil.it/",
        ] {
            assert!(!is_allowed_server(bad), "{bad}");
        }
        for text in [
            "https://metrolist.cc/listen?code=abcd1234",
            "metrolist://listen-together/ABCD1234",
            "https://kalulu.vercel.app/insieme/?code=abcd1234",
            " abcd-1234 ",
            &invitation("ABCD1234"),
        ] {
            assert_eq!(room_code(text).as_deref(), Some("ABCD1234"), "{text}");
        }
        assert_eq!(room_code("https://evil.it/listen?code=abcd1234"), None);
    }
}
