//! Righe della home ricavate da quello che si ascolta qui: mix, artisti simili, uscite nuove, album lasciati a metà.

use kalulu_lang::{mark, tr, trf};
use super::{Card, CardKind, Library, Shelf, Source, unique};
use crate::api::Range;
use crate::dates::{DAY, parse_iso};
use crate::matching::Confidence;
use crate::model::*;
use kalulu_data::now_ms;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;

const MAX_ARTISTS: usize = 6;
const SUBJECTS: usize = 3;
const MIN_CARDS: usize = 3;
const NEW_RELEASE_DAYS: i64 = 120;
const MAX_NEW_RELEASES: usize = 20;
const LIKES_LOOKED_AT: usize = 300;
const MIX_SIZE: usize = 50;
const MIN_LIKES_FOR_A_MIX: usize = 20;
const MAX_ARTIST_MIXES: usize = 4;
const TRACKS_OF_A_PLAYED_ARTIST: usize = 5;
const SUGGESTED_ARTISTS: usize = 4;
const TRACKS_OF_A_SUGGESTED_ARTIST: usize = 3;
const SHARED_RELATED: usize = 2;
const SONGS_OF_A_HALF_HEARD_ALBUM: usize = 3;
const PLAYS_OF_A_HALF_HEARD_ALBUM: u32 = 3;
const MIN_ALBUM_CARDS: usize = 2;
const ALBUM_LOOKUPS: usize = 4;
const KEEP_MS: i64 = DAY;
const RECENT_DAYS: i64 = 14;
const DAYS: i64 = 90;
const RECENT_FACTOR: i64 = 3;
const MIN_LISTENED_MS: i64 = 10 * 60_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mix {
    pub title: String,
    pub image: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq)]
struct Played {
    title: String,
    artists: Vec<String>,
    album: Option<String>,
    plays: u32,
}

/// Cose già chieste a Spotify, buone per un giorno. `None` vuol dire che non c'è.
#[derive(Default)]
pub struct Memory {
    artists: Mutex<HashMap<String, (i64, Option<ArtistOverview>)>>,
    albums: Mutex<HashMap<String, (i64, Option<Album>)>>,
}

/// Da dove vengono i dati, separato per i test.
trait Facts: Sync {
    fn now(&self) -> i64;
    /// Nomi degli artisti, dal più ascoltato.
    fn listened(&self) -> Vec<String>;
    fn played(&self) -> Vec<Played>;
    fn find_artist(&self, name: &str) -> Result<Option<Artist>>;
    fn artist(&self, id: &str) -> Result<ArtistOverview>;
    fn find_album(&self, name: &str, artist: &str) -> Result<Option<Album>>;
    fn liked(&self, at_most: usize) -> Result<Vec<Track>>;
    fn heard(&self, tracks: &[Track]) -> HashSet<String>;
}

/// Solo lettere e cifre: "AC/DC" e "ACDC" sono lo stesso.
fn comparable(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Chi si è ascoltato almeno dieci minuti; gli ultimi giorni contano di più.
fn rank(recent: &HashMap<String, i64>, longer: &HashMap<String, i64>) -> Vec<String> {
    let weight = |(name, ms): (&String, &i64)| {
        (
            ms + RECENT_FACTOR * recent.get(name).unwrap_or(&0),
            name.clone(),
        )
    };
    let enough = longer
        .iter()
        .filter(|(name, ms)| !name.trim().is_empty() && **ms >= MIN_LISTENED_MS);
    let mut all: Vec<(i64, String)> = enough.map(weight).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all.into_iter().map(|(_, name)| name).collect()
}

/// Mescola sempre allo stesso modo nello stesso giorno.
fn shuffle<T>(items: &mut [T], seed: (i64, &str)) {
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    for i in (1..items.len()).rev() {
        i.hash(&mut hasher);
        items.swap(i, (hasher.finish() % (i as u64 + 1)) as usize);
    }
}

/// Fa `work` su tutti insieme e tiene l'ordine.
fn together<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|s| {
        let running: Vec<_> = items.iter().map(|item| s.spawn(|| work(item))).collect();
        running
            .into_iter()
            .map(|t| t.join().expect("ricerca interrotta"))
            .collect()
    })
}

struct Rows<'a> {
    facts: &'a dyn Facts,
    memory: &'a Memory,
}

impl Rows<'_> {
    fn overview(&self, name: &str) -> Option<ArtistOverview> {
        let now = self.facts.now();
        if let Some((at, found)) = self.memory.artists.lock().unwrap().get(name)
            && now - at < KEEP_MS
        {
            return found.clone();
        }
        let look = || {
            self.facts
                .find_artist(name)?
                .map(|a| self.facts.artist(&a.id))
                .transpose()
        };
        // Un errore non si ricorda: la prossima volta si richiede.
        let found = look().ok()?;
        self.memory
            .artists
            .lock()
            .unwrap()
            .insert(name.into(), (now, found.clone()));
        found
    }

    fn overviews(&self, listened: &[String]) -> Vec<ArtistOverview> {
        let first = &listened[..listened.len().min(MAX_ARTISTS)];
        together(first, |name| self.overview(name))
            .into_iter()
            .flatten()
            .collect()
    }

    fn day(&self) -> i64 {
        self.facts.now() / DAY
    }

    fn shelves(&self) -> Vec<Shelf> {
        let listened = self.facts.listened();
        let artists = self.overviews(&listened);
        let rows = [
            self.mixes(&artists),
            self.similar(&artists, &listened),
            self.new_releases(&artists),
            self.half_heard_albums(&artists),
        ];
        rows.into_iter().flatten().collect()
    }

    fn mixes(&self, artists: &[ArtistOverview]) -> Option<Shelf> {
        let mut cards = Vec::new();
        let liked = self.facts.liked(MIN_LIKES_FOR_A_MIX).unwrap_or_default();
        if liked.len() >= MIN_LIKES_FOR_A_MIX {
            cards.push(Card {
                kind: CardKind::Mix,
                id: "likes".into(),
                name: tr(UNPLAYED).into(),
                image: cover(&liked),
                ..Default::default()
            });
        }
        cards.extend(groups(artists).iter().take(MAX_ARTIST_MIXES).map(|group| {
            let lead = &group[0].artist;
            let others: Vec<&str> = group[1..].iter().map(|a| a.artist.name.as_str()).collect();
            Card {
                kind: CardKind::Mix,
                id: format!("artist-{}", lead.id),
                name: mix_title(&lead.name),
                detail: (!others.is_empty()).then(|| others.join(", ")),
                image: lead.image.clone(),
                ..Default::default()
            }
        }));
        (!cards.is_empty()).then(|| Shelf::new(Shelf::MIXES, cards))
    }

    fn mix(&self, id: &str) -> Result<Option<Mix>> {
        match id.strip_prefix("artist-") {
            Some(lead) => Ok(self.artist_mix(lead)),
            None => self.likes_mix(),
        }
    }

    fn likes_mix(&self) -> Result<Option<Mix>> {
        let mut tracks = self.facts.liked(LIKES_LOOKED_AT)?;
        if tracks.is_empty() {
            return Ok(None);
        }
        let heard = self.facts.heard(&tracks);
        tracks.retain(|t| !heard.contains(&t.id));
        shuffle(&mut tracks, (self.day(), ""));
        tracks.truncate(MIX_SIZE);
        Ok(Some(Mix {
            title: tr(UNPLAYED).into(),
            image: cover(&tracks),
            tracks,
        }))
    }

    fn artist_mix(&self, lead: &str) -> Option<Mix> {
        let listened = self.facts.listened();
        let artists = self.overviews(&listened);
        let group = groups(&artists)
            .into_iter()
            .find(|g| g[0].artist.id == lead)?;
        let heard: HashSet<String> = listened.iter().map(|n| comparable(n)).collect();
        // Prima chi somiglia a più artisti del gruppo.
        let mut suggested: Vec<(&Artist, usize)> = Vec::new();
        for artist in group
            .iter()
            .flat_map(|a| &a.related)
            .filter(|a| !heard.contains(&comparable(&a.name)))
        {
            match suggested.iter_mut().find(|(a, _)| a.id == artist.id) {
                Some((_, count)) => *count += 1,
                None => suggested.push((artist, 1)),
            }
        }
        suggested.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        suggested.truncate(SUGGESTED_ARTISTS);
        let theirs = together(&suggested, |(artist, _)| self.facts.artist(&artist.id).ok());
        let own = group
            .iter()
            .flat_map(|a| a.top_tracks.iter().take(TRACKS_OF_A_PLAYED_ARTIST));
        let theirs = theirs
            .iter()
            .flatten()
            .flat_map(|a| a.top_tracks.iter().take(TRACKS_OF_A_SUGGESTED_ARTIST));
        let mut seen = HashSet::new();
        let mut tracks: Vec<Track> = own
            .chain(theirs)
            .filter(|t| t.playable != Some(false) && seen.insert(t.id.clone()))
            .cloned()
            .collect();
        shuffle(&mut tracks, (self.day(), lead));
        let lead = &group[0].artist;
        Some(Mix {
            title: mix_title(&lead.name),
            image: lead.image.clone(),
            tracks,
        })
    }

    /// "Ti piace X, prova": ogni giorno un artista diverso.
    fn similar(&self, artists: &[ArtistOverview], listened: &[String]) -> Option<Shelf> {
        let heard: HashSet<String> = listened.iter().map(|n| comparable(n)).collect();
        let subjects = &artists[..artists.len().min(SUBJECTS)];
        (0..subjects.len()).find_map(|step| {
            let subject = &subjects[(self.day() as usize + step) % subjects.len()];
            let new = subject
                .related
                .iter()
                .filter(|a| !heard.contains(&comparable(&a.name)));
            let cards = unique(new.map(Card::from));
            let shelf = Shelf {
                subject: Some(subject.artist.name.clone()),
                ..Shelf::new(Shelf::SIMILAR, cards)
            };
            (shelf.cards.len() >= MIN_CARDS).then_some(shelf)
        })
    }

    fn new_releases(&self, artists: &[ArtistOverview]) -> Option<Shelf> {
        let since = self.facts.now() - NEW_RELEASE_DAYS * DAY;
        let albums = artists
            .iter()
            .flat_map(|a| a.albums.iter().map(|album| (album, &a.artist.name)));
        let date = |album: &Album| {
            album
                .release_date
                .as_deref()
                .and_then(parse_iso)
                .filter(|at| *at >= since)
        };
        let mut found: Vec<_> = albums
            .filter_map(|(album, artist)| Some((date(album)?, album, artist)))
            .collect();
        found.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
        let mut cards = unique(
            found
                .into_iter()
                .map(|(_, album, artist)| with_artist(album, artist)),
        );
        cards.truncate(MAX_NEW_RELEASES);
        (cards.len() >= MIN_CARDS).then(|| Shelf::new(Shelf::NEW_FROM_LISTENED, cards))
    }

    /// Album di cui si ascoltano sempre gli stessi pochi brani.
    fn half_heard_albums(&self, artists: &[ArtistOverview]) -> Option<Shelf> {
        let played = self.facts.played();
        let mut found = Vec::new();
        for overview in artists {
            let name = comparable(&overview.artist.name);
            let mut albums: Vec<(String, &str, HashSet<String>, u32)> = Vec::new();
            for song in played
                .iter()
                .filter(|s| s.artists.iter().any(|a| comparable(a) == name))
            {
                let Some(album) = song.album.as_deref().filter(|a| !a.trim().is_empty()) else {
                    continue;
                };
                let key = comparable(album);
                let i = albums.iter().position(|a| a.0 == key).unwrap_or_else(|| {
                    albums.push((key, album, HashSet::new(), 0));
                    albums.len() - 1
                });
                albums[i].2.insert(comparable(&song.title));
                albums[i].3 += song.plays;
            }
            albums.retain(|a| {
                a.2.len() <= SONGS_OF_A_HALF_HEARD_ALBUM && a.3 >= PLAYS_OF_A_HALF_HEARD_ALBUM
            });
            found.extend(
                albums
                    .into_iter()
                    .map(|(key, album, _, plays)| (overview, key, album, plays)),
            );
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.3));
        let mut lookups = ALBUM_LOOKUPS;
        let cards = unique(found.into_iter().filter_map(|(overview, key, name, _)| {
            let artist = &overview.artist.name;
            let mut listed = overview
                .albums
                .iter()
                .filter(|a| a.kind.as_deref() == Some("album"));
            let album = listed.find(|a| comparable(&a.name) == key).cloned();
            album
                .or_else(|| self.album(name, artist, &mut lookups))
                .map(|a| with_artist(&a, artist))
        }));
        (cards.len() >= MIN_ALBUM_CARDS).then(|| Shelf::new(Shelf::FINISH_ALBUMS, cards))
    }

    fn album(&self, name: &str, artist: &str, lookups: &mut usize) -> Option<Album> {
        let key = format!("{}/{}", comparable(artist), comparable(name));
        let now = self.facts.now();
        if let Some((at, found)) = self.memory.albums.lock().unwrap().get(&key)
            && now - at < KEEP_MS
        {
            return found.clone();
        }
        *lookups = lookups.checked_sub(1)?;
        let found = self.facts.find_album(name, artist).ok()?;
        self.memory
            .albums
            .lock()
            .unwrap()
            .insert(key, (now, found.clone()));
        found
    }
}

const UNPLAYED: &str = mark("You like them on Spotify, never heard here");

fn mix_title(artist: &str) -> String {
    trf!("{artist} mix", artist = artist)
}

fn cover(tracks: &[Track]) -> Option<String> {
    tracks.iter().find_map(|t| t.album.as_ref()?.image.clone())
}

fn with_artist(album: &Album, artist: &str) -> Card {
    let card = Card::from(album);
    Card {
        detail: card.detail.or_else(|| Some(artist.into())),
        ..card
    }
}

/// Artisti che stanno bene insieme, nell'ordine in cui sono stati dati.
fn groups(artists: &[ArtistOverview]) -> Vec<Vec<&ArtistOverview>> {
    let alike = |a: &ArtistOverview, b: &ArtistOverview| {
        let related: HashSet<&str> = a.related.iter().map(|r| r.id.as_str()).collect();
        related.contains(b.artist.id.as_str())
            || b.related.iter().any(|r| r.id == a.artist.id)
            || b.related
                .iter()
                .filter(|r| related.contains(r.id.as_str()))
                .count()
                >= SHARED_RELATED
    };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, artist) in artists.iter().enumerate() {
        let (joined, mut rest): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|g| g.iter().any(|j| alike(&artists[*j], artist)));
        let mut group: Vec<usize> = joined.into_iter().flatten().chain([i]).collect();
        group.sort_unstable();
        rest.push(group);
        rest.sort_by_key(|g| g[0]);
        groups = rest;
    }
    groups
        .into_iter()
        .map(|g| g.into_iter().map(|i| &artists[i]).collect())
        .collect()
}

impl Facts for Library {
    fn now(&self) -> i64 {
        now_ms()
    }

    fn listened(&self) -> Vec<String> {
        let now = now_ms();
        let since = |days: i64| -> HashMap<String, i64> {
            let mut all = HashMap::new();
            for artist in self
                .0
                .data
                .stats(now - days * DAY, now)
                .unwrap_or_default()
                .artists
            {
                *all.entry(artist.name).or_default() += artist.heard_ms;
            }
            all
        };
        rank(&since(RECENT_DAYS), &since(DAYS))
    }

    fn played(&self) -> Vec<Played> {
        let now = now_ms();
        let songs = self
            .0
            .data
            .most_played(now - DAYS * DAY, now, u32::MAX, true)
            .unwrap_or_default();
        let played = |s: kalulu_data::SongStat| Played {
            artists: s.song.artists.into_iter().map(|a| a.name).collect(),
            album: s.song.album.map(|a| a.name),
            title: s.song.title,
            plays: s.plays,
        };
        songs.into_iter().map(played).collect()
    }

    fn find_artist(&self, name: &str) -> Result<Option<Artist>> {
        let found = self.0.spotify.search(name, Range::first(5))?.artists.items;
        Ok(found
            .into_iter()
            .find(|a| comparable(&a.name) == comparable(name)))
    }

    fn artist(&self, id: &str) -> Result<ArtistOverview> {
        self.0.spotify.artist(id)
    }

    fn find_album(&self, name: &str, artist: &str) -> Result<Option<Album>> {
        let found = self
            .0
            .spotify
            .search(&format!("{name} {artist}"), Range::first(5))?
            .albums
            .items;
        Ok(found.into_iter().find(|a| {
            a.kind.as_deref() == Some("album")
                && comparable(&a.name) == comparable(name)
                && a.artists
                    .iter()
                    .any(|x| comparable(&x.name) == comparable(artist))
        }))
    }

    fn liked(&self, at_most: usize) -> Result<Vec<Track>> {
        let liked = self.open(&Source::Liked);
        while liked.tracks.state().items.len() < at_most && liked.tracks.load_more()? {}
        let playable = |e: &Entry| e.track.clone().filter(|t| t.playable != Some(false));
        Ok(liked
            .tracks
            .state()
            .items
            .iter()
            .filter_map(playable)
            .take(at_most)
            .collect())
    }

    fn heard(&self, tracks: &[Track]) -> HashSet<String> {
        let played = self
            .0
            .data
            .most_played(0, now_ms(), u32::MAX, true)
            .unwrap_or_default();
        let played: HashSet<String> = played.into_iter().map(|s| s.song.id).collect();
        let was = |t: &&Track| {
            self.0
                .resolver
                .matched_at(&t.id)
                .is_some_and(|(song, _)| played.contains(&song))
        };
        tracks.iter().filter(was).map(|t| t.id.clone()).collect()
    }
}

impl Library {
    pub(super) fn listening_shelves(&self) -> Vec<Shelf> {
        Rows {
            facts: self,
            memory: &self.0.listening,
        }
        .shelves()
    }

    pub(super) fn mix(&self, id: &str) -> Result<Option<Mix>> {
        Rows {
            facts: self,
            memory: &self.0.listening,
        }
        .mix(id)
    }

    /// Come [`Confidence`], ma da mostrare: quanto è sicuro l'abbinamento di un brano.
    pub fn confidence(&self, track_id: &str) -> Option<Confidence> {
        self.0.resolver.stored_confidence(track_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: i64 = 20_789;

    fn artist(name: &str) -> Artist {
        Artist {
            id: name.to_lowercase().replace(' ', ""),
            name: name.into(),
            ..Default::default()
        }
    }

    fn album(id: &str, name: &str, kind: &str, date: &str) -> Album {
        let release_date = Some(date.into());
        Album {
            id: id.into(),
            name: name.into(),
            kind: Some(kind.into()),
            release_date,
            ..Default::default()
        }
    }

    #[derive(Default)]
    struct Fake {
        listened: Vec<String>,
        played: Vec<Played>,
        pages: HashMap<String, ArtistOverview>,
        albums: HashMap<String, Album>,
        likes: usize,
        failing: Mutex<HashSet<String>>,
        asked: Mutex<Vec<String>>,
        later: Mutex<i64>,
    }

    impl Fake {
        fn with(listened: &[&str]) -> Self {
            Self {
                listened: listened.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            }
        }
        fn has(&mut self, name: &str, related: &[&str], albums: Vec<Album>, top: usize) {
            let artist = artist(name);
            let track = |i| Track {
                id: format!("{}{i}", artist.id),
                ..Default::default()
            };
            let top_tracks = (0..top).map(track).collect();
            let related = related.iter().map(|r| self::artist(r)).collect();
            self.pages.insert(
                artist.id.clone(),
                ArtistOverview {
                    artist,
                    top_tracks,
                    related,
                    albums,
                    ..Default::default()
                },
            );
        }
        fn play(&mut self, title: &str, artist: &str, album: &str, plays: u32) {
            self.played.push(Played {
                title: title.into(),
                artists: vec![artist.into()],
                album: Some(album.into()),
                plays,
            });
        }
        fn shelf(&self, memory: &Memory, key: &str) -> Option<Shelf> {
            Rows {
                facts: self,
                memory,
            }
            .shelves()
            .into_iter()
            .find(|s| s.key == key)
        }
        fn check(&self, what: &str) -> Result<()> {
            self.asked.lock().unwrap().push(what.into());
            if self.failing.lock().unwrap().contains(what) {
                Err(Error::Unavailable(503))
            } else {
                Ok(())
            }
        }
    }

    impl Facts for Fake {
        fn now(&self) -> i64 {
            (TODAY + *self.later.lock().unwrap()) * DAY + DAY / 2
        }
        fn listened(&self) -> Vec<String> {
            self.listened.clone()
        }
        fn played(&self) -> Vec<Played> {
            self.played.clone()
        }
        fn find_artist(&self, name: &str) -> Result<Option<Artist>> {
            self.check(name)?;
            Ok(self.pages.get(&artist(name).id).map(|a| a.artist.clone()))
        }
        fn artist(&self, id: &str) -> Result<ArtistOverview> {
            Ok(self.pages[id].clone())
        }
        fn find_album(&self, name: &str, artist: &str) -> Result<Option<Album>> {
            let key = format!("{artist}/{name}");
            self.check(&key)?;
            Ok(self.albums.get(&key).cloned())
        }
        fn liked(&self, at_most: usize) -> Result<Vec<Track>> {
            Ok((0..self.likes.min(at_most))
                .map(|i| Track {
                    id: format!("l{i}"),
                    ..Default::default()
                })
                .collect())
        }
        fn heard(&self, tracks: &[Track]) -> HashSet<String> {
            tracks.iter().step_by(2).map(|t| t.id.clone()).collect()
        }
    }

    fn names(shelf: &Shelf) -> Vec<&str> {
        shelf.cards.iter().map(|c| c.name.as_str()).collect()
    }

    #[test]
    fn chi_si_ascolta_da_poco_viene_prima() {
        let minutes = |all: &[(&str, i64)]| {
            all.iter()
                .map(|(n, m)| (n.to_string(), m * 60_000))
                .collect()
        };
        let longer = minutes(&[("Always", 200), ("Now", 90), ("Una volta", 4), ("", 500)]);
        assert_eq!(
            rank(&minutes(&[("Now", 60)]), &longer),
            ["Now", "Always"]
        );
        let nobody = Fake::default();
        assert!(
            Rows {
                facts: &nobody,
                memory: &Memory::default()
            }
            .shelves()
            .is_empty()
        );
    }

    #[test]
    fn artisti_simili_diversi_ogni_giorno() {
        let mut s = Fake::with(&["Muse", "Gorillaz", "Blur"]);
        s.has(
            "Muse",
            &["Radiohead", "GORILLAZ", "Placebo", "Keane"],
            vec![],
            0,
        );
        s.has("Gorillaz", &["Blur", "Beck", "Air", "Moby"], vec![], 0);
        s.has("Blur", &["Pulp", "Oasis"], vec![], 0);
        let mut subjects = HashMap::new();
        for day in 0..3 {
            *s.later.lock().unwrap() = day;
            let shelf = s.shelf(&Memory::default(), Shelf::SIMILAR).unwrap();
            subjects.insert(shelf.subject.clone().unwrap(), names(&shelf).join(" "));
        }
        assert_eq!(subjects.len(), 2);
        assert_eq!(
            (subjects["Muse"].as_str(), subjects["Gorillaz"].as_str()),
            ("Radiohead Placebo Keane", "Beck Air Moby")
        );
    }

    #[test]
    fn uscite_nuove_dalla_piu_recente() {
        let new = |id: &str, date: &str| album(id, id, "album", date);
        let mut s = Fake::with(&["Muse", "Gorillaz"]);
        s.has(
            "Muse",
            &[],
            vec![
                new("old", "2019-03-01T00:00:00Z"),
                new("m1", "2026-10-20T00:00:00Z"),
                new("year", "2026"),
                new("m2", "2026-11-28"),
            ],
            0,
        );
        s.has(
            "Gorillaz",
            &[],
            vec![
                new("g1", "2026-11-05"),
                new("m1", "2026-10-20"),
                new("limit", "2026-08-01"),
            ],
            0,
        );
        let shelf = s
            .shelf(&Memory::default(), Shelf::NEW_FROM_LISTENED)
            .unwrap();
        assert_eq!(names(&shelf), ["m2", "g1", "m1"]);
        assert_eq!(shelf.cards[1].detail.as_deref(), Some("Gorillaz"));
        *s.later.lock().unwrap() = 100;
        assert!(
            s.shelf(&Memory::default(), Shelf::NEW_FROM_LISTENED)
                .is_none()
        );
    }

    #[test]
    fn quello_che_si_e_letto_vale_un_giorno() {
        let mut s = Fake::with(&["Sconosciuti", "Giu", "Muse"]);
        s.has("Muse", &["A", "B", "C"], vec![], 0);
        s.has("Giu", &["D", "E", "F"], vec![], 0);
        s.failing.lock().unwrap().insert("Giu".into());
        let memory = Memory::default();
        assert_eq!(
            s.shelf(&memory, Shelf::SIMILAR).unwrap().subject.as_deref(),
            Some("Muse")
        );
        assert_eq!(s.asked.lock().unwrap().len(), 3);
        s.failing.lock().unwrap().clear();
        s.shelf(&memory, Shelf::SIMILAR);
        assert_eq!(s.asked.lock().unwrap()[3..], ["Giu"]);
        *s.later.lock().unwrap() = 1;
        s.shelf(&memory, Shelf::SIMILAR);
        assert_eq!(s.asked.lock().unwrap().len(), 7);
    }

    #[test]
    fn mix_dei_mi_piace_mai_sentiti() {
        let mut s = Fake {
            likes: 19,
            ..Default::default()
        };
        let memory = Memory::default();
        assert!(s.shelf(&memory, Shelf::MIXES).is_none());
        s.likes = 120;
        assert_eq!(s.shelf(&memory, Shelf::MIXES).unwrap().cards[0].id, "likes");
        let rows = Rows {
            facts: &s,
            memory: &memory,
        };
        let mix = rows.mix("likes").unwrap().unwrap();
        assert_eq!(mix.tracks.len(), 50);
        assert!(
            mix.tracks
                .iter()
                .all(|t| t.id[1..].parse::<usize>().unwrap() % 2 == 1)
        );
        assert_eq!(rows.mix("likes").unwrap().unwrap(), mix);
        *s.later.lock().unwrap() = 1;
        assert_ne!(rows.mix("likes").unwrap().unwrap(), mix);
        assert!(rows.mix("artist-nessuno").unwrap().is_none());
    }

    #[test]
    fn artisti_che_stanno_bene_insieme_fanno_un_mix_solo() {
        let mut s = Fake::with(&["Muse", "Gorillaz", "Radiohead", "Blur"]);
        s.has("Muse", &["Radiohead", "Placebo", "Keane"], vec![], 10);
        s.has("Radiohead", &["Muse", "Placebo", "Portishead"], vec![], 10);
        s.has("Gorillaz", &["Beck", "Air", "Moby"], vec![], 10);
        s.has("Blur", &["Beck", "Air", "Pulp"], vec![], 10);
        for name in [
            "Placebo",
            "Keane",
            "Portishead",
            "Beck",
            "Air",
            "Moby",
            "Pulp",
        ] {
            s.has(name, &[], vec![], 10);
        }
        let memory = Memory::default();
        let shelf = s.shelf(&memory, Shelf::MIXES).unwrap();
        assert_eq!(names(&shelf), ["Muse mix", "Gorillaz mix"]);
        assert_eq!(shelf.cards[0].detail.as_deref(), Some("Radiohead"));
        let mix = Rows {
            facts: &s,
            memory: &memory,
        }
        .mix("artist-muse")
        .unwrap()
        .unwrap();
        let count = |name: &str| mix.tracks.iter().filter(|t| t.id.starts_with(name)).count();
        assert_eq!(
            ["muse", "radiohead", "placebo", "keane", "portishead"].map(count),
            [5, 5, 3, 3, 3]
        );
    }

    #[test]
    fn album_ascoltati_a_meta() {
        let mut s = Fake::with(&["Muse", "Gorillaz"]);
        let albums = vec![
            album("abs", "Absolution", "album", "2003-09-15"),
            album("single", "Time Is Running Out", "single", "2003-08-01"),
            album("oos", "Origin of Symmetry", "album", "2001-06-18"),
        ];
        s.has("Muse", &[], albums, 0);
        s.has(
            "Gorillaz",
            &[],
            vec![album("dd", "Demon Days", "album", "2005-05-11")],
            0,
        );
        s.play("Hysteria", "Muse", "Absolution", 6);
        s.play("Time Is Running Out", "Muse", "ABSOLUTION", 2);
        s.play("Time Is Running Out", "Muse", "Time Is Running Out", 9);
        for title in ["New Born", "Bliss", "Plug In Baby", "Citizen Erased"] {
            s.play(title, "Muse", "Origin of Symmetry", 3);
        }
        s.play("Feel Good Inc.", "Gorillaz", "Demon Days", 4);
        s.play("Starlight", "Muse", "Black Holes", 5);
        s.albums.insert(
            "Muse/Black Holes".into(),
            album("bh", "Black Holes", "album", "2006-07-03"),
        );
        let memory = Memory::default();
        let ids = |s: &Fake| -> Vec<String> {
            s.shelf(&memory, Shelf::FINISH_ALBUMS)
                .unwrap()
                .cards
                .into_iter()
                .map(|c| c.id)
                .collect()
        };
        assert_eq!(ids(&s), ["abs", "bh", "dd"]);
        let asked = |s: &Fake| {
            s.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|a| a.contains('/'))
                .count()
        };
        assert_eq!(asked(&s), 2);
        ids(&s);
        assert_eq!(asked(&s), 2, "anche quelli che non ci sono si ricordano");
    }
}
