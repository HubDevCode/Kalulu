//! Trova su YouTube Music il brano giusto per uno di Spotify, con pesi, soglie e penalità di Meld.

mod score;
mod text;
mod title;

pub use score::{ACCEPT, Candidate, Confidence, LOW, Query, Reject, Score, VERSION, best, rank};
pub use text::normalize;
pub use title::Marker;

use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    /// Cerca tra i video invece che tra i brani.
    pub videos: bool,
    pub isrc: bool,
}

static ISRC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Z]{2}[A-Z0-9]{3}[0-9]{7}$").unwrap());
static DASH_OR_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+-\s+|\s+").unwrap());

/// Le ricerche da provare in ordine, fermandosi alla prima che dà un abbinamento buono.
pub fn plan(query: &Query, with_isrc: bool) -> Vec<Step> {
    let artist = query.artists.first().map_or("", String::as_str);
    let joined = format!("{artist} {}", query.title);
    let exact = DASH_OR_SPACES.replace_all(&joined, " ").trim().to_owned();
    let bare = format!("{artist} {}", title::parse(&query.title, &[]).primary)
        .trim()
        .to_owned();
    let isrc = query.isrc.as_ref().filter(|_| with_isrc);
    let isrc = isrc.map(|i| {
        i.to_uppercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    });
    let step = |text: &str, videos, isrc| Step {
        text: text.into(),
        videos,
        isrc,
    };
    let mut steps = vec![step(&exact, false, false)];
    steps.extend(
        isrc.filter(|i| ISRC.is_match(i))
            .map(|i| step(&i, false, true)),
    );
    if normalize(&bare) != normalize(&exact) {
        steps.push(step(&bare, false, false));
    }
    steps.push(step(&exact, true, false));
    steps.retain(|s| !s.text.is_empty());
    steps
}
