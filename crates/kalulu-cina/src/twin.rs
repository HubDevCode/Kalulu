//! Lo stesso brano su YouTube Music. I punteggi sono quelli di Spotify; qui si toglie ciò che cambia solo
//! nello scrivere: caratteri tradizionali o semplificati, nomi d'arte in due alfabeti, traduzioni accanto al titolo.

use crate::*;
use kalulu_spotify::matching::{self, Candidate, Query, Step, normalize};
use kalulu_youtube::pages::Filter;

const SPACE: &str = "abbinamenti-cina";
const VERSION: u32 = 1;
const MISS_MS: i64 = 7 * 24 * 3_600_000;
/// Con nomi scritti in due alfabeti diversi la durata deve dare la conferma.
const SAME_MS: u64 = 2_000;
/// Parole che dicono di quale versione si tratta: non sono traduzioni.
const VERSIONS: [&str; 24] = [
    "live", "remix", "mix", "cover", "acoustic", "instrumental", "inst", "karaoke", "demo", "version", "ver", "dj", "edit", "piano", "feat", "ft",
    "with", "remaster", "remastered", "sped", "slowed", "reverb", "nightcore", "concert",
];

#[derive(Serialize, Deserialize)]
struct Known {
    song: Option<Song>,
    version: u32,
}

fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

fn has_han(text: &str) -> bool {
    text.chars().any(is_han)
}

fn simple(text: &str) -> String {
    fast2s::convert(text)
}

/// «晴天 Sunny Day» → «晴天», se il titolo cercato è tutto in cinese. Le parole che dicono la versione restano.
pub(crate) fn untranslated(title: &str, wanted: &str) -> String {
    if !has_han(wanted) || !has_han(title) || wanted.chars().any(|c| c.is_ascii_alphabetic()) {
        return title.into();
    }
    let word = |c: char| c.is_ascii_alphanumeric() || "'’.-".contains(c);
    let (mut out, mut rest) = (String::new(), title);
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_alphabetic() {
            let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
            if VERSIONS.contains(&rest[..end].trim_matches(['.', '-']).to_lowercase().as_str()) {
                out += &rest[..end];
            }
            rest = &rest[end..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    let out = out.replace("()", " ").replace("( )", " ");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Un nome sta dentro all'altro: «G.E.M.» e «G.E.M.邓紫棋».
fn inside(a: &str, b: &str) -> bool {
    let (a, b) = (normalize(a).replace(' ', ""), normalize(b).replace(' ', ""));
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let enough = if has_han(&short) { 2 } else { 3 };
    short.chars().count() >= enough && long.contains(&short)
}

/// Riscrive un candidato come lo scriverebbe il servizio, per poterli confrontare.
pub(crate) fn alike(query: &Query, song: &Song) -> Candidate {
    let mut c = Candidate::from(song);
    c.title = untranslated(&simple(&c.title), &query.title);
    c.album = c.album.map(|a| simple(&a));
    let same_length = query.duration_ms.zip(c.duration_ms).is_some_and(|(a, b)| a.abs_diff(b) <= SAME_MS);
    let same_title = normalize(&c.title) == normalize(&query.title);
    for name in &mut c.artists {
        *name = simple(name);
        let ours = query.artists.iter().find(|a| inside(a, name)).or_else(|| {
            // «周杰伦» e «Jay Chou» non si somigliano: lo dicono titolo e durata.
            query.artists.iter().find(|a| same_length && same_title && has_han(a) != has_han(name))
        });
        if let Some(ours) = ours {
            *name = ours.clone();
        }
    }
    c
}

pub(crate) fn query(song: &Song) -> Query {
    Query {
        title: simple(&song.title),
        artists: song.artists.iter().map(|a| simple(&a.name)).collect(),
        album: song.album.as_ref().map(|a| simple(&a.name)),
        duration_ms: song.duration.map(|s| u64::from(s) * 1000),
        ..Default::default()
    }
}

/// «甲乙丙丁 (你我怎么两清)» → «甲乙丙丁»: tra parentesi c'è spesso un verso. Le versioni non si toccano.
pub(crate) fn bare(title: &str) -> Option<String> {
    let title = title.replace('（', "(").replace('）', ")");
    let (name, rest) = title.split_once('(')?;
    let words = rest.to_lowercase();
    let version = words.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| VERSIONS.contains(&w)) || words.contains(['版', '伴', '奏']);
    let name = name.trim();
    (!version && !name.is_empty() && rest.trim_end().ends_with(')')).then(|| name.into())
}

impl China {
    /// Cerca una volta sola e se lo ricorda. `None` se su YouTube Music non c'è.
    pub fn find_twin(&self, song: &Song) -> std::result::Result<Option<Song>, kalulu_youtube::Error> {
        let known: Option<(Known, i64)> = self.0.data.get_with_age(SPACE, &song.id).ok().flatten();
        if let Some((known, age)) = known.filter(|k| k.0.version == VERSION)
            && (known.song.is_some() || age < MISS_MS)
        {
            return Ok(known.song);
        }
        let mut query = query(song);
        let mut found = self.look_for(&query)?;
        if found.is_none()
            && let Some(title) = bare(&query.title)
        {
            query.title = title;
            found = self.look_for(&query)?;
        }
        // Se il disco non va si cerca di nuovo la prossima volta.
        self.0.data.put(SPACE, &song.id, &Known { song: found.clone(), version: VERSION }).ok();
        Ok(found)
    }

    fn look_for(&self, query: &Query) -> std::result::Result<Option<Song>, kalulu_youtube::Error> {
        let mut steps = matching::plan(query, false);
        // Certi artisti di là hanno solo il nome in lettere latine: col solo titolo si trovano lo stesso.
        if let Some(album) = &query.album {
            steps.insert(steps.len() - 1, Step { text: format!("{} {album}", query.title), videos: false, isrc: false });
        }
        for step in steps {
            let filter = if step.videos { Filter::Videos } else { Filter::Songs };
            let page = self.0.youtube.search_only(&step.text, filter)?;
            let songs: Vec<Song> = page.items.into_iter().filter_map(|i| if let Item::Song(s) = i { Some(s) } else { None }).filter(|s| !s.unavailable).collect();
            if let Some((best, _)) = matching::best(query, songs.iter().map(|s| alike(query, s)).collect()) {
                return Ok(songs.into_iter().find(|s| s.id == best.id));
            }
        }
        Ok(None)
    }
}
