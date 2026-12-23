//! Dice a YouTube cosa si è ascoltato, come fa la sua app: così la cronologia e i consigli funzionano.

use crate::client::{Client, WEB_REMIX};
use crate::{Error, Tracking, YouTube, nonce, profile_of};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const MIN_SEGMENT_MS: u64 = 500;
const JUMP_MS: i64 = 1500;
/// Dopo un'ora YouTube non accetta più quegli indirizzi.
const EXPIRES: Duration = Duration::from_secs(3600);

type Segment = (u64, u64);

/// I pezzi del brano ascoltati davvero, senza contare due volte quelli riascoltati.
#[derive(Debug, Default)]
struct Segments {
    pending: Vec<Segment>,
    reported: Vec<Segment>,
    open: Option<u64>,
    last: u64,
}

fn merge(mut parts: Vec<Segment>) -> Vec<Segment> {
    parts.sort_unstable();
    let mut merged: Vec<Segment> = Vec::new();
    for (start, end) in parts {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

impl Segments {
    fn progress(&mut self, position: u64) {
        if self.open.is_none() {
            self.open = Some(position);
            self.last = position;
        }
        self.last = self.last.max(position);
    }

    fn close(&mut self) {
        if let Some(start) = self.open.take().filter(|s| *s < self.last) {
            self.pending.push((start, self.last));
        }
    }

    fn jump(&mut self, to: u64) {
        self.close();
        self.open = Some(to);
        self.last = to;
    }

    /// Quello che non è ancora stato detto.
    fn drain(&mut self) -> Vec<Segment> {
        let playing = self.open.is_some();
        self.close();
        let mut new = merge(std::mem::take(&mut self.pending));
        for &(from, to) in &self.reported {
            let cut = |(a, b): Segment| {
                [(a, b.min(from)), (a.max(to), b)]
                    .into_iter()
                    .filter(|p| p.0 < p.1)
            };
            new = new.into_iter().flat_map(cut).collect();
        }
        new.retain(|(a, b)| b - a >= MIN_SEGMENT_MS);
        self.open = playing.then_some(self.last);
        let known = self.reported.iter().chain(&new).copied().collect();
        self.reported = merge(known);
        new
    }
}

fn seconds(ms: u64) -> String {
    let tenths = (ms + 50) / 100;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Quando va detto per la volta numero `index`.
fn flush_at(tracking: &Tracking, index: usize) -> Option<Duration> {
    let mut schedule: Vec<u32> = tracking
        .schedule
        .iter()
        .copied()
        .filter(|s| *s > 0)
        .collect();
    schedule.sort_unstable();
    schedule.dedup();
    let at = schedule.get(index).copied().or_else(|| {
        let interval = tracking.interval.filter(|i| *i > 0)?;
        let last = schedule.last().copied().unwrap_or(0);
        Some(last + (index - schedule.len() + 1) as u32 * interval)
    });
    at.map(|s| Duration::from_secs(s.into()))
}

struct Ping {
    client: &'static Client,
    url: String,
    query: Vec<(&'static str, String)>,
    made: Instant,
}

struct Listening {
    tracking: Tracking,
    client: &'static Client,
    cpn: String,
    itag: u32,
    playlist: Option<String>,
    began: Instant,
    segments: Segments,
    sample: Option<(u64, Instant)>,
    flushes: usize,
}

/// Va chiamato da chi segue il player: [`start`](Self::start), poi [`sample`](Self::sample) più o meno
/// ogni secondo, infine [`finish`](Self::finish). Le richieste partono da sole in un altro thread.
pub struct Reporter {
    pings: Sender<Ping>,
    now: Option<Listening>,
}

fn is_stats(url: &str) -> bool {
    let hosts = [
        "https://s.youtube.com/",
        "https://www.youtube.com/",
        "https://music.youtube.com/",
    ];
    hosts.iter().any(|h| {
        url.strip_prefix(h)
            .is_some_and(|p| p.starts_with("api/stats/"))
    })
}

impl Reporter {
    pub fn new(youtube: YouTube) -> Self {
        let (pings, receiver) = channel();
        std::thread::spawn(move || {
            deliver(&receiver, |p| {
                youtube.session.ping(p.client, &p.url, &p.query)
            })
        });
        Self { pings, now: None }
    }

    /// `profile` è [`crate::Audio::profile`], `itag` il formato dell'audio.
    pub fn start(
        &mut self,
        tracking: Tracking,
        profile: &str,
        itag: u32,
        playlist: Option<String>,
        position: u64,
    ) {
        self.finish(None);
        let client = profile_of(profile).map_or(&WEB_REMIX, |p| &p.client);
        let mut listening = Listening {
            tracking,
            client,
            cpn: nonce(),
            itag,
            playlist,
            began: Instant::now(),
            segments: Segments::default(),
            sample: Some((position, Instant::now())),
            flushes: 0,
        };
        listening.segments.progress(position);
        let mut query = listening.common(position);
        query.extend(listening.playlist.clone().map(|p| ("list", p)));
        self.send(&listening, listening.tracking.playback.clone(), query);
        self.now = Some(listening);
    }

    fn send(&self, listening: &Listening, url: Option<String>, query: Vec<(&'static str, String)>) {
        if let Some(url) = url.filter(|u| is_stats(u)) {
            self.pings
                .send(Ping {
                    client: listening.client,
                    url: without_cpn(&url),
                    query,
                    made: Instant::now(),
                })
                .ok();
        }
    }

    pub fn sample(&mut self, position: u64, playing: bool, speed: f64) {
        let Some(mut now) = self.now.take() else {
            return;
        };
        let mut due = false;
        if !playing {
            if now.segments.open.is_some() {
                now.segments.progress(position);
                now.segments.close();
                due = true;
            }
            now.sample = None;
        } else {
            let jumped = now.sample.is_some_and(|(before, at)| {
                let moved = position as i64 - before as i64;
                let expected = (at.elapsed().as_millis() as f64 * speed.clamp(0.1, 4.0)) as i64;
                moved < -JUMP_MS || moved > expected + JUMP_MS
            });
            if jumped {
                now.segments.jump(position);
                due = true;
            } else {
                now.segments.progress(position);
            }
            now.sample = Some((position, Instant::now()));
            while flush_at(&now.tracking, now.flushes).is_some_and(|at| now.began.elapsed() >= at) {
                now.flushes += 1;
                due = true;
            }
        }
        if due {
            self.watched(&mut now, position, false);
        }
        self.now = Some(now);
    }

    /// Il brano è finito, o si passa a un altro. Senza posizione vale l'ultima vista.
    pub fn finish(&mut self, position: Option<u64>) {
        let Some(mut now) = self.now.take() else {
            return;
        };
        if now.segments.open.is_some() {
            now.segments.progress(position.unwrap_or(0));
        }
        now.segments.close();
        let last = now.segments.last;
        self.watched(&mut now, last, true);
    }

    fn watched(&self, now: &mut Listening, position: u64, last: bool) {
        let mut parts = now.segments.drain();
        if parts.is_empty() {
            if !last {
                return;
            }
            parts.push((position, position));
        }
        let times = |get: fn(&Segment) -> u64| {
            parts
                .iter()
                .map(|p| seconds(get(p)))
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut query = now.common(position);
        query.extend([
            ("st", times(|p| p.0)),
            ("et", times(|p| p.1)),
            ("rt", seconds(now.began.elapsed().as_millis() as u64)),
            ("final", u8::from(last).to_string()),
        ]);
        self.send(now, now.tracking.watchtime.clone(), query);
    }
}

impl Listening {
    fn common(&self, position: u64) -> Vec<(&'static str, String)> {
        vec![
            ("prettyPrint", "false".into()),
            ("ver", "2".into()),
            ("c", self.client.name.into()),
            ("cpn", self.cpn.clone()),
            ("cmt", seconds(position)),
            ("fmt", self.itag.to_string()),
        ]
    }
}

fn without_cpn(url: &str) -> String {
    let (page, query) = url.split_once('?').unwrap_or((url, ""));
    let rest: Vec<&str> = query
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("cpn="))
        .collect();
    if rest.is_empty() {
        page.into()
    } else {
        format!("{page}?{}", rest.join("&"))
    }
}

/// Manda le richieste in ordine; senza rete le tiene da parte e riprova.
fn deliver(pings: &Receiver<Ping>, mut send: impl FnMut(&Ping) -> Result<(), Error>) {
    let mut waiting: Vec<Ping> = Vec::new();
    let mut pause = Duration::from_secs(30);
    loop {
        let next = if waiting.is_empty() {
            pings.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            pings.recv_timeout(pause)
        };
        match next {
            Ok(ping) => waiting.push(ping),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        waiting.retain(|p| p.made.elapsed() < EXPIRES);
        while let Some(ping) = waiting.first() {
            match send(ping) {
                Err(e) if e.is_network() => {
                    pause = (pause * 2).min(Duration::from_secs(600));
                    break;
                }
                // Se YouTube la rifiuta non serve ripeterla.
                _ => {
                    pause = Duration::from_secs(30);
                    waiting.remove(0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conta_solo_quello_ascoltato() {
        let mut s = Segments::default();
        s.progress(0);
        s.progress(10_000);
        assert_eq!(s.drain(), [(0, 10_000)]);
        s.progress(12_000);
        s.jump(5_000);
        s.progress(15_000);
        assert_eq!(s.drain(), [(10_000, 15_000)]);
        s.jump(30_000);
        s.progress(30_200);
        assert_eq!(s.drain(), []);
        assert_eq!((seconds(1260), seconds(0)), ("1.3".into(), "0.0".into()));
    }

    #[test]
    fn quando_e_cosa_dice() {
        let tracking = Tracking {
            playback: Some("https://s.youtube.com/api/stats/playback?a=1&cpn=x".into()),
            watchtime: Some("https://s.youtube.com/api/stats/watchtime?a=1".into()),
            schedule: vec![20, 10],
            interval: Some(40),
        };
        let at = |i| flush_at(&tracking, i).unwrap().as_secs();
        assert_eq!([at(0), at(1), at(2), at(3)], [10, 20, 60, 100]);
        let (pings, receiver) = channel();
        let mut reporter = Reporter { pings, now: None };
        reporter.start(tracking, "", 251, None, 0);
        let first = receiver.recv().unwrap();
        assert_eq!(first.url, "https://s.youtube.com/api/stats/playback?a=1");
        reporter.sample(1000, true, 1.0);
        reporter.sample(60_000, true, 1.0);
        let jump = receiver.recv().unwrap();
        let get = |p: &Ping, k: &str| p.query.iter().find(|q| q.0 == k).unwrap().1.clone();
        assert_eq!(
            (get(&jump, "st"), get(&jump, "et"), get(&jump, "final")),
            ("0.0".into(), "1.0".into(), "0".into())
        );
        reporter.finish(Some(61_000));
        let last = receiver.recv().unwrap();
        assert_eq!(
            (get(&last, "st"), get(&last, "et"), get(&last, "final")),
            ("60.0".into(), "61.0".into(), "1".into())
        );
        assert_eq!(get(&last, "cpn"), get(&first, "cpn"));
        assert!(!is_stats("https://esempio.it/api/stats/playback"));
    }
}
