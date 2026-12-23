use super::text::similarity;
use super::title::{Marker, Title, markers_in, parse, split_artists};
use kalulu_youtube::pages::Song;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const TITLE_WEIGHT: f64 = 0.45;
const ARTIST_WEIGHT: f64 = 0.30;
const DURATION_WEIGHT: f64 = 0.20;
const ALBUM_WEIGHT: f64 = 0.05;
const MIN_TITLE: f64 = 0.65;
const MIN_TITLE_HIGH: f64 = 0.80;
const MIN_ARTIST: f64 = 0.50;
const DURATION_HIGH_LIMIT_MS: u64 = 15_000;
const DURATION_REJECT_LIMIT_MS: u64 = 45_000;
const ARTIST_NAME_MATCH: f64 = 0.85;
const EXTRAS_MISMATCH: f64 = 0.10;
const UNKNOWN_DURATION: f64 = 0.5;
const DURATION_SCALE_MS: f64 = 12_000.0;
const VIDEO_PENALTY: f64 = 0.05;
const EXPLICIT_PENALTY: f64 = 0.05;

/// Sopra questo punteggio l'abbinamento è sicuro.
pub const ACCEPT: f64 = 0.80;
/// Sotto questo non è un abbinamento.
pub const LOW: f64 = 0.65;
/// Da aumentare quando i punteggi cambiano: quelli salvati si rifanno.
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    /// `None` se la fonte non lo sa: allora non si confronta.
    pub explicit: Option<bool>,
    pub isrc: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub explicit: Option<bool>,
    pub video: bool,
}

impl From<&Song> for Candidate {
    fn from(song: &Song) -> Self {
        let video = song.is_video();
        Self {
            id: song.id.clone(),
            title: song.title.clone(),
            artists: song.artists.iter().map(|a| a.name.clone()).collect(),
            album: song.album.as_ref().map(|a| a.name.clone()),
            duration_ms: song.duration.map(|s| u64::from(s) * 1000),
            // I video non dicono mai di no.
            explicit: if song.explicit {
                Some(true)
            } else {
                (!video).then_some(false)
            },
            video,
        }
    }
}

/// Dal migliore: così ordinare mette prima i sicuri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Confidence {
    High,
    /// Si può suonare, ma conviene segnalarlo.
    Low,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Title,
    Artist,
    Duration,
    Score,
}

/// Le parti `None` non si potevano confrontare e non contano nel totale.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub total: f64,
    pub confidence: Confidence,
    pub title: f64,
    pub artist: Option<f64>,
    pub duration: Option<f64>,
    pub album: Option<f64>,
    pub one_sided: BTreeSet<Marker>,
    pub penalty: f64,
    pub reject: Option<Reject>,
}

/// Tutti i candidati dal migliore; a pari punti resta l'ordine della ricerca.
pub fn rank(query: &Query, candidates: Vec<Candidate>) -> Vec<(Candidate, Score)> {
    let prepared = Prepared::new(query);
    let mut all: Vec<_> = candidates
        .into_iter()
        .map(|c| (prepared.score(&c), c))
        .map(|(s, c)| (c, s))
        .collect();
    all.sort_by(|(_, a), (_, b)| {
        a.confidence
            .cmp(&b.confidence)
            .then(b.total.total_cmp(&a.total))
    });
    all
}

pub fn best(query: &Query, candidates: Vec<Candidate>) -> Option<(Candidate, Score)> {
    rank(query, candidates)
        .into_iter()
        .next()
        .filter(|(_, s)| s.confidence != Confidence::None)
}

struct Prepared<'a> {
    query: &'a Query,
    title: Title,
    artists: Vec<String>,
    album: String,
    title_words: BTreeSet<Marker>,
}

fn unique(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn credits(artists: &[String]) -> impl Iterator<Item = String> + '_ {
    artists.iter().flat_map(|a| split_artists(a))
}

fn join(primary: &str, extras: &str) -> String {
    format!("{primary} {extras}").trim().to_owned()
}

impl<'a> Prepared<'a> {
    fn new(query: &'a Query) -> Self {
        let title = parse(&query.title, &[]);
        Self {
            artists: unique(credits(&query.artists).chain(title.featured.iter().cloned())),
            album: query
                .album
                .as_ref()
                .map(|a| parse(a, &[]).primary)
                .unwrap_or_default(),
            title_words: markers_in(&title.primary),
            title,
            query,
        }
    }

    fn score(&self, candidate: &Candidate) -> Score {
        let title = &self.title;
        let parsed = parse(&candidate.title, &self.artists);
        // Un artista scritto dentro al titolo del video vale come credito, non come titolo.
        let padded = format!(" {} ", parsed.primary);
        let ours = format!(" {} ", title.primary);
        let inside = |text: &str, name: &str| text.contains(&format!(" {name} "));
        let named: Vec<&String> = self
            .artists
            .iter()
            .filter(|a| inside(&padded, a) && !inside(&ours, a))
            .collect();
        let stripped = named.iter().fold(padded.clone(), |t, name| {
            t.replace(&format!(" {name} "), " ")
        });
        let primary = if stripped.trim().is_empty() {
            parsed.primary.as_str()
        } else {
            stripped.trim()
        };
        let theirs = unique(
            credits(&candidate.artists)
                .chain(parsed.featured.iter().cloned())
                .chain(named.into_iter().cloned()),
        );

        let extras = if title.extras == parsed.extras {
            0.0
        } else {
            EXTRAS_MISMATCH
        };
        let title_score = similarity(
            &join(&title.primary, &title.extras),
            &join(primary, &parsed.extras),
        )
        .max(similarity(&title.primary, primary) - extras);
        let artist = (!self.artists.is_empty()).then(|| artist_similarity(&self.artists, &theirs));
        let known = |ms: Option<u64>| ms.filter(|ms| *ms > 0);
        let delta = known(self.query.duration_ms)
            .zip(known(candidate.duration_ms))
            .map(|(a, b)| a.abs_diff(b));
        let duration = delta.map(|d| (-(d as f64 / DURATION_SCALE_MS).powi(2)).exp());
        let album = candidate.album.as_ref().map(|a| parse(a, &[]).primary);
        let album = album
            .filter(|a| !a.is_empty() && !self.album.is_empty())
            .map(|a| similarity(&self.album, &a));

        let one_sided = self.one_sided(&parsed, &markers_in(primary));
        let signals = [
            (TITLE_WEIGHT, Some(title_score)),
            (ARTIST_WEIGHT, artist),
            (DURATION_WEIGHT, Some(duration.unwrap_or(UNKNOWN_DURATION))),
            (ALBUM_WEIGHT, album),
        ];
        let (sum, weights) = signals
            .iter()
            .filter_map(|(w, s)| s.map(|s| (w * s, w)))
            .fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
        let explicit =
            matches!((self.query.explicit, candidate.explicit), (Some(a), Some(b)) if a != b);
        // La somma di zero elementi in Rust fa -0.
        let penalty = 0.0
            + one_sided.iter().map(|m| m.penalty()).sum::<f64>()
            + if candidate.video { VIDEO_PENALTY } else { 0.0 }
            + if explicit { EXPLICIT_PENALTY } else { 0.0 };
        let total = (sum / weights - penalty).clamp(0.0, 1.0);
        let reject = if title_score < MIN_TITLE {
            Some(Reject::Title)
        } else if artist.is_some_and(|a| a < MIN_ARTIST) {
            Some(Reject::Artist)
        } else if delta.is_some_and(|d| d > DURATION_REJECT_LIMIT_MS) {
            Some(Reject::Duration)
        } else {
            (total < LOW).then_some(Reject::Score)
        };
        let verified = title_score >= MIN_TITLE_HIGH
            && artist.is_some()
            && delta.is_some_and(|d| d <= DURATION_HIGH_LIMIT_MS);
        let confidence = match reject {
            Some(_) => Confidence::None,
            None if verified && total >= ACCEPT => Confidence::High,
            None => Confidence::Low,
        };
        Score {
            total,
            confidence,
            title: title_score,
            artist,
            duration,
            album,
            one_sided,
            penalty,
            reject,
        }
    }

    /// Le versioni dette da uno solo, o dette da tutti e due ma diverse (due concerti, due remix).
    fn one_sided(&self, parsed: &Title, words: &BTreeSet<Marker>) -> BTreeSet<Marker> {
        let mine: BTreeSet<Marker> = self
            .title
            .markers
            .keys()
            .chain(self.title_words.difference(words))
            .copied()
            .collect();
        let theirs: BTreeSet<Marker> = parsed
            .markers
            .keys()
            .chain(words.difference(&self.title_words))
            .copied()
            .collect();
        let different = self.title.markers.iter().filter(|(marker, detail)| {
            let other = parsed.markers.get(marker);
            other.is_some_and(|o| !detail.is_empty() && !o.is_empty() && detail.is_disjoint(o))
        });
        mine.symmetric_difference(&theirs)
            .copied()
            .chain(different.map(|(m, _)| *m))
            .collect()
    }
}

fn artist_similarity(query: &[String], candidate: &[String]) -> f64 {
    if candidate.is_empty() {
        return 0.0;
    }
    let same = |name: &&String| {
        candidate
            .iter()
            .any(|c| c == *name || similarity(c, name) >= ARTIST_NAME_MATCH)
    };
    let matched = query.iter().filter(same).count() as f64;
    let (short, long) = (
        query.len().min(candidate.len()) as f64,
        query.len().max(candidate.len()) as f64,
    );
    (0.7 * matched / short + 0.3 * matched / long).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::Confidence::{High, Low as Weak, None as No};
    use super::*;
    use crate::matching::{Step, plan};
    use kalulu_youtube::pages::{AlbumRef, ArtistRef, VideoKind};

    fn q(title: &str, artists: &[&str]) -> Query {
        let artists = artists.iter().map(|a| a.to_string()).collect();
        Query {
            title: title.into(),
            artists,
            duration_ms: Some(200_000),
            ..Default::default()
        }
    }

    fn c(title: &str, artists: &[&str]) -> Candidate {
        let artists = artists.iter().map(|a| a.to_string()).collect();
        Candidate {
            id: title.into(),
            title: title.into(),
            artists,
            duration_ms: Some(200_000),
            ..Default::default()
        }
    }

    fn id(id: &str, candidate: Candidate) -> Candidate {
        Candidate {
            id: id.into(),
            ..candidate
        }
    }

    fn score(query: &Query, candidate: &Candidate) -> Score {
        Prepared::new(query).score(candidate)
    }

    fn confidence(query: &Query, candidate: &Candidate) -> Confidence {
        score(query, candidate).confidence
    }

    fn winner(query: &Query, candidates: Vec<Candidate>) -> Option<String> {
        best(query, candidates).map(|(c, _)| c.id)
    }

    #[test]
    fn lo_stesso_brano_e_sicuro() {
        let s = score(
            &q("Bohemian Rhapsody", &["Queen"]),
            &c("Bohemian Rhapsody", &["Queen"]),
        );
        assert!(s.total >= 0.95 && s.confidence == High, "{s:?}");
        let s = score(
            &q(
                "Lose Yourself (feat. Eminem) [Remastered 2023]",
                &["Eminem"],
            ),
            &c("Lose Yourself", &["Eminem"]),
        );
        assert!(s.total >= 0.90 && s.confidence == High, "{s:?}");
    }

    #[test]
    fn altro_artista_o_altro_brano_non_vanno() {
        assert_eq!(
            score(
                &q("Imagine", &["John Lennon"]),
                &c("Imagine", &["Ariana Grande"])
            )
            .reject,
            Some(Reject::Artist)
        );
        assert_eq!(
            score(&q("Yellow", &["Coldplay"]), &c("Clocks", &["Coldplay"])).reject,
            Some(Reject::Title)
        );
        assert_eq!(
            score(&q("Hello", &["Artist"]), &c("Hello Goodbye", &["Artist"])).reject,
            Some(Reject::Title)
        );
        for (a, b) in [
            ("Symphony No. 5", "Symphony No. 9"),
            ("Hello", "Hello Again"),
            ("Stay With Me", "Stay"),
            ("", ""),
            ("!!!", "???"),
        ] {
            assert_eq!(
                confidence(&q(a, &["Artist"]), &c(b, &["Artist"])),
                No,
                "{a} / {b}"
            );
        }
    }

    #[test]
    fn durata() {
        let flowers = q("Flowers", &["Miley Cyrus"]);
        let s = score(
            &flowers,
            &Candidate {
                duration_ms: None,
                ..c("Flowers", &["Miley Cyrus"])
            },
        );
        assert!(
            s.total >= 0.80 && s.duration.is_none() && s.confidence == Weak,
            "{s:?}"
        );
        let at = |ms| Candidate {
            duration_ms: Some(ms),
            ..c("Song", &["Artist"])
        };
        let totals: Vec<f64> = (0..=60)
            .map(|i| score(&q("Song", &["Artist"]), &at(200_000 + i * 1000)).total)
            .collect();
        assert!(
            totals
                .windows(2)
                .all(|w| w[0] >= w[1] && w[0] - w[1] < 0.02),
            "{totals:?}"
        );
        let studio = Query {
            duration_ms: Some(180_000),
            ..q("Song", &["Artist"])
        };
        assert_eq!(
            (
                confidence(&studio, &at(183_000)),
                confidence(&studio, &at(200_000))
            ),
            (High, Weak)
        );
        assert_eq!(score(&studio, &at(420_000)).reject, Some(Reject::Duration));
    }

    #[test]
    fn altri_alfabeti() {
        for (title, artist, other) in [
            ("夜に駆ける", "YOASOBI", "群青"),
            ("Группа крови", "Кино", "Звезда по имени Солнце"),
            ("तुम ही हो", "अरिजीत सिंह", "चन्ना मेरेया"),
            ("نور العين", "عمرو دياب", "تملي معاك"),
        ] {
            assert_eq!(
                confidence(&q(title, &[artist]), &c(title, &[&artist.to_uppercase()])),
                High,
                "{title}"
            );
            assert_eq!(
                confidence(&q(title, &[artist]), &c(other, &[artist])),
                No,
                "{other}"
            );
        }
        assert_eq!(
            score(
                &q("夜に駆ける", &["ヨアソビ"]),
                &c("夜に駆ける", &["米津玄師"])
            )
            .reject,
            Some(Reject::Artist)
        );
        assert_eq!(
            confidence(&q("Halo", &["Beyoncé"]), &c("Halo", &["Beyonce"])),
            High
        );
        assert_eq!(
            confidence(
                &q("Con Altura", &["ROSALÍA", "J Balvin"]),
                &c("Con Altura", &["Rosalia", "J. Balvin"])
            ),
            High
        );
    }

    #[test]
    fn le_decorazioni_non_nascondono_il_brano() {
        assert_eq!(
            score(
                &q("Blinding Lights", &["The Weeknd"]),
                &c("Blinding Lights (Official Audio)", &["The Weeknd"])
            )
            .total,
            1.0
        );
        assert_eq!(
            confidence(
                &q("夜に駆ける", &["YOASOBI"]),
                &c("夜に駆ける (Yoru ni Kakeru)", &["YOASOBI"])
            ),
            High
        );
        assert_eq!(
            confidence(
                &q("Let It Go - From \"Frozen\"", &["Idina Menzel"]),
                &c("Let It Go", &["Idina Menzel"])
            ),
            High
        );
        let video = Candidate {
            video: true,
            ..c(
                "Bad Company - Bad Company (Official Audio)",
                &["Bad Company"],
            )
        };
        assert_eq!(
            score(&q("Bad Company", &["Bad Company"]), &video).title,
            1.0
        );
    }

    #[test]
    fn dal_vivo() {
        let studio = q("As It Was", &["Harry Styles"]);
        let live = c("As It Was (Live)", &["Harry Styles"]);
        let s = score(&studio, &live);
        assert_eq!(
            (s.one_sided, s.confidence),
            (BTreeSet::from([Marker::Live]), Weak)
        );
        assert_eq!(
            winner(
                &studio,
                vec![live, id("studio", c("As It Was", &["Harry Styles"]))]
            )
            .unwrap(),
            "studio"
        );
        assert_eq!(
            confidence(
                &q("As It Was - Live", &["Harry Styles"]),
                &c("As It Was", &["Harry Styles"])
            ),
            Weak
        );
        let wembley = q(
            "Bohemian Rhapsody - Live at Wembley Stadium, July 1986",
            &["Queen"],
        );
        let s = score(
            &wembley,
            &c("Bohemian Rhapsody (Live at Wembley '86)", &["Queen"]),
        );
        assert!(s.one_sided.is_empty() && s.confidence == High, "{s:?}");
        assert_eq!(
            confidence(&wembley, &c("Bohemian Rhapsody (Live)", &["Queen"])),
            High
        );
        assert!(
            score(
                &wembley,
                &c("Bohemian Rhapsody (Live in Montreal)", &["Queen"])
            )
            .one_sided
            .contains(&Marker::Live)
        );
        // Parole che fanno parte del nome.
        assert_eq!(
            confidence(
                &q("Live Forever", &["Oasis"]),
                &c("Live Forever", &["Oasis"])
            ),
            High
        );
        assert_eq!(
            confidence(&q("Alive", &["Pearl Jam"]), &c("Alive", &["Pearl Jam"])),
            High
        );
        let s = score(
            &q("Live Forever", &["Oasis"]),
            &c("Live Forever (Live at Knebworth)", &["Oasis"]),
        );
        assert_eq!(s.one_sided, BTreeSet::from([Marker::Live]));
    }

    #[test]
    fn versioni() {
        let remaster = q("Come Together - Remastered 2009", &["The Beatles"]);
        let plain = c("Come Together", &["The Beatles"]);
        assert_eq!(confidence(&remaster, &plain), High);
        let labelled = id("labelled", c("Come Together (2009 Remaster)", &["Beatles"]));
        assert_eq!(
            winner(&remaster, vec![plain, labelled]).unwrap(),
            "labelled"
        );

        let remix = q("Roses - Imanbek Remix", &["SAINt JHN", "Imanbek"]);
        let original = c("Roses", &["SAINt JHN"]);
        assert_ne!(confidence(&remix, &original), High);
        assert_ne!(
            confidence(
                &q("Roses", &["SAINt JHN"]),
                &c("Roses (Imanbek Remix)", &["SAINt JHN"])
            ),
            High
        );
        assert_ne!(
            confidence(&remix, &c("Roses (Different Remix)", &["SAINt JHN"])),
            High
        );
        let same = id("remix", c("Roses (Imanbek Remix)", &["SAINt JHN"]));
        assert_eq!(confidence(&remix, &same), High);
        assert_eq!(
            winner(&remix, vec![original.clone(), same]).unwrap(),
            "remix"
        );
        assert_eq!(
            winner(
                &remix,
                vec![Candidate {
                    duration_ms: Some(160_000),
                    ..original
                }]
            ),
            None
        );

        let edit = q("Blue Monday - Radio Edit", &["New Order"]);
        let radio = id("edit", c("Blue Monday (Radio Edit)", &["New Order"]));
        assert_eq!(
            winner(&edit, vec![c("Blue Monday", &["New Order"]), radio]).unwrap(),
            "edit"
        );
        for title in [
            "Flowers (Karaoke Version)",
            "Flowers (Instrumental)",
            "Flowers - Sped Up",
            "Flowers (Cover)",
            "Flowers [Slowed + Reverb]",
        ] {
            assert_eq!(
                confidence(&q("Flowers", &["Miley Cyrus"]), &c(title, &["Miley Cyrus"])),
                No,
                "{title}"
            );
        }
    }

    #[test]
    fn spareggi() {
        let version = |name: &str, explicit| {
            id(
                name,
                Candidate {
                    explicit: Some(explicit),
                    ..c("WAP", &["Cardi B"])
                },
            )
        };
        let wap = |explicit| Query {
            explicit,
            ..q("WAP", &["Cardi B"])
        };
        let both = || vec![version("clean", false), version("explicit", true)];
        assert_eq!(winner(&wap(Some(true)), both()).unwrap(), "explicit");
        assert_eq!(winner(&wap(Some(false)), both()).unwrap(), "clean");
        assert_eq!(score(&wap(None), &version("explicit", true)).penalty, 0.0);

        let track = q("Bohemian Rhapsody", &["Queen"]);
        let video = id(
            "video",
            Candidate {
                video: true,
                ..c(
                    "Queen – Bohemian Rhapsody (Official Video Remastered)",
                    &["Queen Official"],
                )
            },
        );
        assert_eq!(confidence(&track, &video), High);
        assert_eq!(
            winner(
                &track,
                vec![video, id("song", c("Bohemian Rhapsody", &["Queen"]))]
            )
            .unwrap(),
            "song"
        );
        let oasis = Candidate {
            video: true,
            ..c("Oasis - Live Forever (Official Video)", &["OasisVEVO"])
        };
        assert_eq!(confidence(&q("Live Forever", &["Oasis"]), &oasis), High);

        let track = Query {
            album: Some("Original Album (Deluxe Edition)".into()),
            ..q("Song", &["Artist"])
        };
        let on = |album: &str| {
            id(
                album,
                Candidate {
                    album: Some(album.into()),
                    ..c("Song", &["Artist"])
                },
            )
        };
        assert_eq!(
            winner(&track, vec![on("Greatest Hits"), on("Original Album")]).unwrap(),
            "Original Album"
        );
        assert_eq!(confidence(&track, &on("Greatest Hits")), High);

        let ranked = rank(
            &q("Song", &["Artist"]),
            vec![
                id("wrong", c("Other", &["Artist"])),
                id("first", c("Song", &["Artist"])),
                id("second", c("Song", &["Artist"])),
            ],
        );
        assert_eq!(
            ranked
                .iter()
                .map(|(c, _)| c.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "second", "wrong"]
        );
        assert_eq!(winner(&q("Song", &["Artist"]), vec![]), None);
    }

    #[test]
    fn artisti_in_ogni_ordine() {
        let collab = q("Señorita", &["Shawn Mendes", "Camila Cabello"]);
        assert_eq!(
            score(&collab, &c("Señorita", &["Camila Cabello", "Shawn Mendes"])).artist,
            Some(1.0)
        );
        assert_eq!(
            score(&collab, &c("Señorita", &["Shawn Mendes & Camila Cabello"])).artist,
            Some(1.0)
        );
        assert_eq!(confidence(&collab, &c("Señorita", &["Shawn Mendes"])), High);
        assert_eq!(
            confidence(&collab, &c("Señorita", &["Camila Cabello"])),
            High
        );
        assert_eq!(
            confidence(
                &q("Señorita", &["Shawn Mendes"]),
                &c("Señorita", &["Shawn Mendes", "Camila Cabello"])
            ),
            High
        );
        assert_eq!(
            confidence(
                &q("The Boxer", &["Simon & Garfunkel"]),
                &c("The Boxer", &["Simon & Garfunkel"])
            ),
            High
        );
        let credited = q("Stay", &["The Kid LAROI", "Justin Bieber"]);
        for title in [
            "Stay (feat. Justin Bieber)",
            "Stay (with Justin Bieber)",
            "Stay ft. Justin Bieber",
            "Stay [Feat. Justin Bieber]",
        ] {
            let s = score(&credited, &c(title, &["The Kid LAROI"]));
            assert_eq!((s.title, s.artist), (1.0, Some(1.0)), "{title}");
        }
        let s = score(
            &q("Stay (feat. Justin Bieber)", &["The Kid LAROI"]),
            &c("Stay", &["The Kid LAROI feat. Justin Bieber"]),
        );
        assert_eq!((s.title, s.artist), (1.0, Some(1.0)));
    }

    #[test]
    fn ordine_delle_ricerche() {
        let track = Query {
            isrc: Some("us-jt1-17-00010".into()),
            ..q("Heroes - 2017 Remaster", &["David Bowie", "Brian Eno"])
        };
        let step = |text: &str, videos, isrc| Step {
            text: text.into(),
            videos,
            isrc,
        };
        let exact = "David Bowie Heroes 2017 Remaster";
        assert_eq!(
            plan(&track, true),
            [
                step(exact, false, false),
                step("USJT11700010", false, true),
                step("David Bowie heroes", false, false),
                step(exact, true, false)
            ]
        );
        assert!(plan(&track, false).iter().all(|s| !s.isrc));
        assert!(
            plan(
                &Query {
                    isrc: Some("not-an-isrc".into()),
                    ..track
                },
                true
            )
            .iter()
            .all(|s| !s.isrc)
        );
        assert_eq!(plan(&q("夜に駆ける", &["YOASOBI"]), true).len(), 2);
    }

    #[test]
    fn dal_catalogo() {
        let song = Song {
            id: "id".into(),
            title: "Title".into(),
            artists: vec![ArtistRef {
                id: None,
                name: "A".into(),
            }],
            album: Some(AlbumRef {
                id: None,
                name: "Album".into(),
            }),
            duration: Some(180),
            ..Default::default()
        };
        let candidate = Candidate::from(&song);
        assert_eq!(
            (candidate.duration_ms, candidate.explicit, candidate.video),
            (Some(180_000), Some(false), false)
        );
        let video = Candidate::from(&Song {
            kind: Some(VideoKind::Official),
            ..song
        });
        assert_eq!((video.explicit, video.video), (None, true));
    }
}
