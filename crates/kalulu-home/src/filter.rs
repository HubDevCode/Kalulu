//! Quello che non si vuole vedere: brani e artisti bloccati, contenuti per tipo, musica fatta con l'AI.

use kalulu_data::{Data, Result};
use kalulu_youtube::pages::{ArtistRef, Item, Section, Song, VideoKind, is_podcast_page};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

const SONGS: &str = "non-mi-piace";
const ARTISTS: &str = "artisti-bloccati";
const HIDDEN: &str = "nascosti-home";
const AI_SONGS: &str = "brani-ai";
const AI_LIST: &str = "lista-ai";
const AI_LIST_URL: &str =
    "https://raw.githubusercontent.com/Override92/AiSList/main/AiSList/aislist_blocklist.txt";
const AI_LIST_MAX: u64 = 8 * 1024 * 1024;
const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub explicit_only: bool,
    pub hide_explicit: bool,
    pub hide_videos: bool,
    /// Solo i video caricati dagli utenti, non quelli ufficiali.
    pub hide_other_videos: bool,
    pub hide_podcasts: bool,
    pub hide_short_songs: bool,
    /// Secondi.
    pub shortest_song: u32,
    pub hide_ai_music: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            explicit_only: false,
            hide_explicit: false,
            hide_videos: false,
            hide_other_videos: false,
            hide_podcasts: false,
            hide_short_songs: false,
            shortest_song: 30,
            hide_ai_music: true,
        }
    }
}

/// Un artista o un podcast che non si vuole vedere.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    pub id: String,
    pub name: String,
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub podcast: bool,
}

/// Gli artisti si riconoscono dal codice; il nome vale solo quando il codice non c'è.
#[derive(Debug, Clone, Default)]
struct Artists {
    ids: HashSet<String>,
    names: HashSet<String>,
}

fn plain(name: &str) -> String {
    name.trim().to_lowercase()
}

impl Artists {
    fn new<'a>(all: impl Iterator<Item = &'a Hidden> + Clone) -> Self {
        let ids = all.clone().map(|a| a.id.clone()).collect();
        Self {
            ids,
            names: all
                .map(|a| plain(&a.name))
                .filter(|n| !n.is_empty())
                .collect(),
        }
    }

    fn has(&self, id: Option<&str>, name: &str) -> bool {
        match id.filter(|id| !id.trim().is_empty()) {
            Some(id) => self.ids.contains(id),
            None => self.names.contains(&plain(name)),
        }
    }

    fn has_ref(&self, artist: &ArtistRef) -> bool {
        self.has(artist.id.as_deref(), &artist.name)
    }
}

pub fn is_other_video(song: &Song) -> bool {
    matches!(song.kind, Some(VideoKind::User | VideoKind::Live))
}

/// Una fotografia di quello che è bloccato: si ricrea quando cambia qualcosa.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    options: Options,
    songs: HashSet<String>,
    ai_songs: HashSet<String>,
    artists: Artists,
    ai_artists: Arc<HashSet<String>>,
    hidden: Artists,
    hidden_podcasts: HashSet<String>,
}

fn bare(id: &str) -> &str {
    id.strip_prefix("VL").unwrap_or(id)
}

impl Filter {
    pub fn load(data: &Data, options: Options) -> Result<Self> {
        let keys = |space| -> Result<HashSet<String>> {
            Ok(data
                .all::<serde::de::IgnoredAny>(space)?
                .into_iter()
                .map(|(id, _)| id)
                .collect())
        };
        let hidden = hidden_items(data)?;
        let (songs, mut ai_songs, mut ai_artists) = (keys(SONGS)?, HashSet::new(), HashSet::new());
        if options.hide_ai_music {
            ai_songs = keys(AI_SONGS)?;
            ai_artists = data.get(AI_LIST, "")?.unwrap_or_default();
        }
        Ok(Self {
            options,
            songs,
            ai_songs,
            artists: Artists::new(blocked_artists(data)?.iter()),
            ai_artists: Arc::new(ai_artists),
            hidden: Artists::new(hidden.iter().filter(|h| !h.podcast)),
            hidden_podcasts: hidden
                .iter()
                .filter(|h| h.podcast)
                .map(|h| bare(&h.id).into())
                .collect(),
        })
    }

    /// Fatto con l'AI, secondo l'elenco pubblico AiSList.
    fn is_ai(&self, id: Option<&str>, name: &str) -> bool {
        let known = |key: String| self.ai_artists.contains(&key);
        !self.ai_artists.is_empty()
            && (id.is_some_and(|id| known(id.to_lowercase())) || known(format!("@{}", plain(name))))
    }

    fn explicit(&self, explicit: bool) -> bool {
        let o = &self.options;
        if o.explicit_only {
            !explicit
        } else {
            o.hide_explicit && explicit
        }
    }

    /// Da non mostrare e da saltare nella coda.
    pub fn blocks_song(&self, song: &Song) -> bool {
        if song.unavailable {
            return false;
        }
        let o = &self.options;
        let short = |seconds: u32| seconds > 0 && seconds < o.shortest_song;
        self.songs.contains(&song.id)
            || (!song.is_upload() && !song.is_podcast() && self.ai_songs.contains(&song.id))
            || song
                .artists
                .iter()
                .any(|a| self.artists.has_ref(a) || self.is_ai(a.id.as_deref(), &a.name))
            || self.explicit(song.explicit)
            || (o.hide_videos && song.is_video() && !song.is_upload())
            || (o.hide_other_videos && is_other_video(song))
            || (o.hide_podcasts && song.is_podcast())
            || (o.hide_short_songs && song.duration.is_some_and(short))
    }

    pub fn blocks(&self, item: &Item) -> bool {
        let podcast = self.options.hide_podcasts && item.is_podcast();
        match item {
            Item::Song(song) => self.blocks_song(song),
            Item::Artist(a) => {
                self.artists.has(Some(&a.id), &a.title) || self.is_ai(Some(&a.id), &a.title)
            }
            Item::Album(a) => {
                let blocked =
                    |a: &ArtistRef| self.artists.has_ref(a) || self.is_ai(a.id.as_deref(), &a.name);
                a.artists.iter().any(blocked) || self.explicit(a.explicit)
            }
            Item::Episode(e) => {
                podcast
                    || e.artists
                        .iter()
                        .any(|a| self.is_ai(a.id.as_deref(), &a.name))
            }
            Item::Playlist(p) => {
                podcast || p.author.as_ref().is_some_and(|a| self.is_ai(None, &a.name))
            }
            Item::Podcast(_) | Item::Link(_) => podcast,
        }
    }

    fn hides_podcast(&self, id: Option<&str>) -> bool {
        id.is_some_and(|id| self.hidden_podcasts.contains(bare(id)))
    }

    /// Nascosto solo dalla home.
    pub fn hides(&self, item: &Item) -> bool {
        let first = |artists: &[ArtistRef]| artists.first().is_some_and(|a| self.hidden.has_ref(a));
        match item {
            Item::Artist(a) => self.hidden.ids.contains(&a.id),
            Item::Podcast(p) => {
                self.hides_podcast(Some(&p.id))
                    || p.author
                        .as_ref()
                        .is_some_and(|a| self.hidden.has(p.channel_id.as_deref(), a))
            }
            Item::Song(s) | Item::Episode(s) => {
                let album = s.album.as_ref().and_then(|a| a.id.as_deref());
                let author = s.artists.first().and_then(|a| a.id.as_deref());
                first(&s.artists)
                    || self.hides_podcast(s.podcast_id.as_deref())
                    || (item.is_podcast()
                        && (self.hides_podcast(album) || self.hides_podcast(author)))
            }
            Item::Album(a) => first(&a.artists),
            Item::Playlist(_) | Item::Link(_) => false,
        }
    }

    pub fn songs(&self, mut songs: Vec<Song>) -> Vec<Song> {
        songs.retain(|s| !self.blocks_song(s));
        songs
    }

    pub fn items(&self, mut items: Vec<Item>) -> Vec<Item> {
        items.retain(|i| !self.blocks(i));
        items
    }

    /// Le righe della home senza quello che non si vuole vedere. Le vuote spariscono, se non continuano.
    pub fn home(&self, sections: Vec<Section>) -> Vec<Section> {
        let keep = |mut section: Section| {
            let hidden = |id: &Option<String>| {
                id.as_ref().is_some_and(|id| self.hidden.ids.contains(id))
                    || self.hides_podcast(id.as_deref())
            };
            let podcasts = section.browse_id.as_deref().is_some_and(is_podcast_page);
            if hidden(&section.browse_id)
                || hidden(&section.title_browse_id)
                || (self.options.hide_podcasts && podcasts)
            {
                return None;
            }
            section.items.retain(|i| !self.blocks(i) && !self.hides(i));
            (!section.items.is_empty() || section.next.is_some()).then_some(section)
        };
        sections.into_iter().filter_map(keep).collect()
    }
}

// ---- Cosa è bloccato ----

/// Il brano non piace: non si mostra e non si suona da solo.
pub fn block_song(data: &Data, song: &Song) -> Result<()> {
    data.put(SONGS, &song.id, song)
}

pub fn unblock_song(data: &Data, id: &str) -> Result<()> {
    data.delete(SONGS, Some(id))
}

pub fn blocked_songs(data: &Data) -> Result<Vec<Song>> {
    Ok(data.all(SONGS)?.into_iter().map(|(_, song)| song).collect())
}

pub fn block_artist(data: &Data, artist: &Hidden) -> Result<()> {
    data.put(ARTISTS, &artist.id, artist)
}

pub fn unblock_artist(data: &Data, id: &str) -> Result<()> {
    data.delete(ARTISTS, Some(id))
}

pub fn blocked_artists(data: &Data) -> Result<Vec<Hidden>> {
    Ok(data
        .all(ARTISTS)?
        .into_iter()
        .map(|(_, artist)| artist)
        .collect())
}

/// Nasconde un artista o un podcast dalla home. Le altre cose non si possono nascondere.
pub fn hide_from_home(data: &Data, item: &Item) -> Result<bool> {
    let podcast = match item {
        Item::Artist(_) => false,
        Item::Podcast(_) => true,
        _ => return Ok(false),
    };
    let thumbnail = item.thumbnail().map(Into::into);
    let hidden = Hidden {
        id: item.id().into(),
        name: item.title().into(),
        thumbnail,
        podcast,
    };
    data.put(HIDDEN, item.id(), &hidden)?;
    Ok(true)
}

pub fn show_in_home(data: &Data, id: &str) -> Result<()> {
    data.delete(HIDDEN, Some(id))
}

pub fn hidden_items(data: &Data) -> Result<Vec<Hidden>> {
    Ok(data
        .all(HIDDEN)?
        .into_iter()
        .map(|(_, item)| item)
        .collect())
}

/// Segna un brano che YouTube dice fatto con l'AI.
pub fn mark_ai_song(data: &Data, id: &str) -> Result<()> {
    data.put(AI_SONGS, id, &true)
}

fn parse_ai_list(text: &str) -> BTreeSet<String> {
    let channel = |line: &str| {
        line.strip_prefix("UC").is_some_and(|rest| {
            (20..=24).contains(&rest.len())
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
    };
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('@') || channel(l))
        .map(str::to_lowercase)
        .collect()
}

/// Riscarica l'elenco degli artisti AI, al massimo una volta al giorno. Se non riesce resta quello vecchio.
pub fn refresh_ai_list(data: &Data, force: bool) -> bool {
    let fresh = |(_, age): (BTreeSet<String>, i64)| age < DAY;
    if !force
        && data
            .get_with_age(AI_LIST, "")
            .ok()
            .flatten()
            .is_some_and(fresh)
    {
        return false;
    }
    let read = || {
        ureq::get(AI_LIST_URL)
            .call()?
            .into_body()
            .with_config()
            .limit(AI_LIST_MAX)
            .read_to_string()
    };
    let list = read().map(|text| parse_ai_list(&text)).unwrap_or_default();
    !list.is_empty() && data.put(AI_LIST, "", &list).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kalulu_youtube::pages::{Artist, Podcast};

    fn song(id: &str, artist: Option<&str>, name: &str) -> Song {
        let artist = ArtistRef {
            id: artist.map(Into::into),
            name: name.into(),
        };
        Song {
            id: id.into(),
            artists: vec![artist],
            duration: Some(200),
            ..Default::default()
        }
    }

    #[test]
    fn blocca_per_codice_e_per_nome() {
        let data = Data::in_memory().unwrap();
        let muse = Hidden {
            id: "UC1".into(),
            name: "Muse".into(),
            ..Default::default()
        };
        block_artist(&data, &muse).unwrap();
        block_song(&data, &song("no", None, "X")).unwrap();
        mark_ai_song(&data, "finto").unwrap();
        data.put(
            AI_LIST,
            "",
            &parse_ai_list("# elenco\n@Robot Band\nUCaaaaaaaaaaaaaaaaaaaaaa\nUCcorto\n"),
        )
        .unwrap();
        let filter = Filter::load(&data, Options::default()).unwrap();
        let blocked = |id, artist, name| filter.blocks_song(&song(id, artist, name));
        assert!(blocked("a", Some("UC1"), "Altro"));
        assert!(blocked("a", None, " MUSE "));
        assert!(
            !blocked("a", Some("UC2"), "Muse"),
            "lo stesso nome con un altro codice è un altro artista"
        );
        assert!(blocked("no", None, "X") && blocked("finto", None, "X"));
        assert!(
            blocked("a", None, "robot band") && blocked("a", Some("UCAAAAAAAAAAAAAAAAAAAAAA"), "Y")
        );
        let off = Options {
            hide_ai_music: false,
            ..Default::default()
        };
        let filter = Filter::load(&data, off).unwrap();
        assert!(!filter.blocks_song(&song("finto", None, "robot band")));
        unblock_artist(&data, "UC1").unwrap();
        unblock_song(&data, "no").unwrap();
        assert!(
            blocked_artists(&data).unwrap().is_empty() && blocked_songs(&data).unwrap().is_empty()
        );
    }

    #[test]
    fn filtra_per_tipo() {
        let filter = |options| Filter {
            options,
            ..Default::default()
        };
        let plain = song("a", None, "A");
        let explicit = Song {
            explicit: true,
            ..plain.clone()
        };
        let short = Song {
            duration: Some(20),
            ..plain.clone()
        };
        let user = Song {
            kind: Some(VideoKind::User),
            ..plain.clone()
        };
        let official = Song {
            kind: Some(VideoKind::Official),
            ..plain.clone()
        };
        let all = [&plain, &explicit, &short, &user, &official];
        let blocked = |o: Options| all.map(|s| filter(o.clone()).blocks_song(s) as u8);
        let base = Options::default();
        assert_eq!(blocked(base.clone()), [0; 5]);
        assert_eq!(
            blocked(Options {
                hide_explicit: true,
                ..base.clone()
            }),
            [0, 1, 0, 0, 0]
        );
        assert_eq!(
            blocked(Options {
                explicit_only: true,
                hide_explicit: true,
                ..base.clone()
            }),
            [1, 0, 1, 1, 1]
        );
        assert_eq!(
            blocked(Options {
                hide_short_songs: true,
                ..base.clone()
            }),
            [0, 0, 1, 0, 0]
        );
        assert_eq!(
            blocked(Options {
                hide_videos: true,
                ..base.clone()
            }),
            [0, 0, 0, 1, 1]
        );
        assert_eq!(
            blocked(Options {
                hide_other_videos: true,
                ..base
            }),
            [0, 0, 0, 1, 0]
        );
    }

    #[test]
    fn nasconde_solo_dalla_home() {
        let data = Data::in_memory().unwrap();
        let artist = Item::Artist(Artist {
            id: "UC1".into(),
            title: "Muse".into(),
            ..Default::default()
        });
        let podcast = Item::Podcast(Podcast {
            id: "MPSPx".into(),
            ..Default::default()
        });
        assert!(
            hide_from_home(&data, &artist).unwrap() && hide_from_home(&data, &podcast).unwrap()
        );
        assert!(!hide_from_home(&data, &Item::Song(song("a", None, "A"))).unwrap());
        let filter = Filter::load(&data, Options::default()).unwrap();
        let theirs = Item::Song(song("a", Some("UC1"), "Muse"));
        assert!(filter.hides(&theirs) && !filter.blocks(&theirs) && filter.hides(&podcast));
        let section = |browse: Option<&str>, items: Vec<Item>| Section {
            browse_id: browse.map(Into::into),
            items,
            ..Default::default()
        };
        let other = Item::Song(song("b", None, "B"));
        let rows = filter.home(vec![
            section(None, vec![theirs.clone(), other.clone()]),
            section(None, vec![theirs]),
            section(Some("UC1"), vec![other]),
        ]);
        assert_eq!(rows.iter().map(|r| r.items.len()).collect::<Vec<_>>(), [1]);
        show_in_home(&data, "UC1").unwrap();
        assert_eq!(hidden_items(&data).unwrap().len(), 1);
    }
}
