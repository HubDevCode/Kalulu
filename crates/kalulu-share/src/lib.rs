//! Ciò che si condivide: le immagini, i video e la firma di Kalulu. Dà i pixel e i file, chi li mostra e li
//! manda sta nell'app.

use kalulu_lang::{mark, tr};
mod export;
mod film;
mod fresh;
mod originals;
mod pages;
mod place;
mod says;
mod pulse;
mod sheet;
mod sign;
mod still;

pub use export::{Job, Progress, export, listen};
pub use film::{Clip, EFFECTS, FILMS, Film, FilmStyle, Need};
pub use kalulu_wrapped::Lettering;
pub use place::{PIECES, Piece, Placed, Spot, resting, spot_for};
pub use pulse::Pulse;
pub use sheet::{Family, PAGES, PageStyle};
pub use sign::{ICONS, icon as icon_file, small as icon};

use kalulu_wrapped::fontdb;
use kalulu_wrapped::space::Color;
use kalulu_wrapped::tones::{Mood, Tones, contrast, tones};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Quadrata, da storia, verticale da post.
pub const FORMATS: [&str; 3] = [mark("Square"), mark("Story"), mark("Vertical")];
pub const BACKS: [&str; 8] = [mark("Blurred cover"), mark("Solid color"), mark("Gradient"), "Aurora", mark("Stripes"), mark("Shapes"), mark("Waves"), mark("Dots")];
pub const FILM_BACKS: [&str; 6] = [mark("Lights"), mark("Blurred cover"), mark("Solid color"), mark("Shapes"), mark("Rays"), mark("Waves")];
pub const MOODS: [&str; 3] = [mark("Night"), mark("Vibrant"), mark("Light")];
/// Le tavolozze già pronte: il colore da cui nascono tutti gli altri. La prima è quella della copertina.
pub const SEEDS: [(&str, &str); 10] = [
    (mark("Cover"), ""),
    ("Kalulu", "7a5af0"),
    (mark("Sunset"), "ff6a3d"),
    (mark("Cherry"), "e0245e"),
    (mark("Lemon"), "e0c020"),
    (mark("Mint"), "1fb57a"),
    (mark("Ocean"), "1787e0"),
    (mark("Lavender"), "a48be0"),
    (mark("Coffee"), "8a5a3c"),
    (mark("Gray"), "808080"),
];
pub const PLACES: [&str; 6] = [mark("Bottom left"), mark("Bottom center"), mark("Bottom right"), mark("Top left"), mark("Top center"), mark("Top right")];

/// Le scelte di chi condivide: si ricordano per la volta dopo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub format: usize,
    pub layout: usize,
    pub back: usize,
    pub mood: usize,
    /// Colori scelti, come `rrggbb`. Vuoti: quelli della copertina.
    pub seed: String,
    pub back_color: String,
    pub ink: String,
    pub second: String,
    /// Vuoto: quello dell'app.
    pub font: String,
    /// 0 a sinistra, 1 in mezzo, 2 a destra.
    pub align: u8,
    pub text: f32,
    pub size: f32,
    pub cover: bool,
    pub title: bool,
    pub artist: bool,
    pub words: bool,
    pub code: bool,
    pub bar: bool,
    // La firma.
    pub logo: bool,
    pub icon: bool,
    /// Quale icona; vuoto: quella scelta per l'app.
    pub icon_name: String,
    pub place: usize,
    pub mark: f32,
    // I video.
    pub film: usize,
    pub film_back: usize,
    /// Come entrano le parole nei video, tra [`EFFECTS`].
    pub effect: usize,
    pub seconds: f32,
    pub strength: f32,
    pub sharp: bool,
    /// Dove si è messo ogni pezzo, nell'ordine di [`Piece`].
    pub spots: [Spot; PIECES.len()],
}

impl Default for Style {
    fn default() -> Self {
        Self {
            format: 1,
            layout: 0,
            back: 0,
            mood: 0,
            seed: String::new(),
            back_color: String::new(),
            ink: String::new(),
            second: String::new(),
            font: String::new(),
            align: 0,
            text: 1.0,
            size: 1.0,
            cover: true,
            title: true,
            artist: true,
            words: true,
            code: false,
            bar: false,
            logo: true,
            icon: true,
            icon_name: String::new(),
            place: 0,
            mark: 1.0,
            film: 1,
            film_back: 0,
            effect: 0,
            seconds: 15.0,
            strength: 1.0,
            sharp: false,
            spots: Default::default(),
        }
    }
}

impl Style {
    /// Da dove si comincia quando c'è una frase da mandare: è lei la protagonista.
    pub fn phrase() -> Self {
        Self { layout: pages::QUOTE, film: film::PHRASE, ..Default::default() }
    }

    /// Da dove si comincia senza parole: la copertina di sempre.
    pub fn bare() -> Self {
        Self { layout: pages::COVER, ..Default::default() }
    }

    /// Larghezza e altezza in punti: la larghezza è sempre quella.
    pub fn points(&self) -> (f32, f32) {
        match self.format {
            0 => (1080.0, 1080.0),
            2 => (1080.0, 1350.0),
            _ => (1080.0, 1920.0),
        }
    }
}

/// Una riga cantata: quando comincia e finisce nel brano, in secondi, e le sue parole se si sanno.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sung {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub words: Vec<(String, f32, f32)>,
}

/// Di che cosa si parla. Senza righe è la scheda di un brano.
#[derive(Clone, Default)]
pub struct Poster {
    pub lines: Vec<String>,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<image::RgbImage>>,
    pub tint: Color,
    /// Il carattere scelto per l'app, vuoto per quello del computer.
    pub font: String,
    /// L'icona scelta per l'app.
    pub icon: String,
    /// Dove porta il codice da inquadrare, se da qualche parte porta.
    pub address: String,
    /// Dov'è il brano e quanto dura, in secondi. Senza durata la barra non c'è.
    pub at: f32,
    pub length: f32,
}

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Dove stanno i caratteri scaricati dall'app. Va detto prima di disegnare.
pub fn own_fonts(folder: PathBuf) {
    FOLDER.set(folder).ok();
}

/// Tutti i caratteri che ci sono. La prima volta ci vuole un po'.
pub fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut all = fontdb::Database::new();
            all.load_system_fonts();
            // Android non ha un elenco dei font: sono tutti in una cartella.
            #[cfg(target_os = "android")]
            {
                all.load_fonts_dir("/system/fonts");
                all.set_sans_serif_family("Roboto");
            }
            if let Some(folder) = FOLDER.get() {
                all.load_fonts_dir(folder);
            }
            Arc::new(all)
        })
        .clone()
}

/// I caratteri tra cui scegliere, solo quelli che ci sono davvero: il nome da leggere e la famiglia.
pub fn families() -> &'static [(&'static str, &'static str)] {
    const WISHED: [(&str, &[&str]); 9] = [
        ("Google Sans", &["Google Sans", "Google Sans Flex"]),
        ("Inter", &["Inter", "Inter Variable"]),
        ("Roboto", &["Roboto"]),
        (mark("Serif"), &["Playfair Display", "Noto Serif Display", "Noto Serif", "DejaVu Serif", "Liberation Serif"]),
        (mark("Typewriter"), &["JetBrains Mono", "Roboto Mono", "Noto Sans Mono", "Droid Sans Mono", "DejaVu Sans Mono", "Cutive Mono"]),
        (mark("Handwritten"), &["Caveat", "Dancing Script", "Coming Soon"]),
        (mark("Narrow"), &["Oswald", "Bebas Neue", "Roboto Condensed", "Noto Sans Condensed", "DejaVu Sans Condensed"]),
        (mark("Small caps"), &["Carrois Gothic SC"]),
        (mark("Rounded"), &["Nunito", "Comfortaa", "Quicksand", "Source Sans Pro"]),
    ];
    static FOUND: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    let fonts = fonts();
    let has = |name: &str| fonts.faces().any(|f| f.families.iter().any(|(n, _)| n == name));
    let found = WISHED.iter().filter_map(|(label, names)| Some((*label, *names.iter().find(|n| has(n))?)));
    FOUND.get_or_init(|| std::iter::once((tr("App font"), "")).chain(found).collect())
}

pub fn parse(text: &str) -> Option<Color> {
    let text = text.trim_start_matches('#');
    let n = u32::from_str_radix(text, 16).ok().filter(|_| text.len() == 6)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn code([r, g, b]: Color) -> String {
    format!("{r:02x}{g:02x}{b:02x}")
}

pub(crate) fn mix(a: Color, b: Color, part: f32) -> Color {
    kalulu_wrapped::space::blend(a, b, part)
}

/// Il bianco o il quasi nero, quello che si legge meglio lì sopra.
pub(crate) fn readable(on: Color) -> Color {
    let (dark, light) = ([20, 18, 24], [255, 255, 255]);
    if contrast(dark, on) > contrast(light, on) { dark } else { light }
}

/// I colori di Material 3 nati dalla copertina o dalla tavolozza, coi ritocchi scelti a mano.
pub fn palette(style: &Style, tint: Color) -> Tones {
    let mood = [Mood::Night, Mood::Bold, Mood::Day][style.mood.min(2)];
    let mut t = tones(parse(&style.seed).unwrap_or(tint), mood);
    if let Some(back) = parse(&style.back_color) {
        (t.top, t.low) = (back, mix(back, [0; 3], 0.18));
        (t.glow, t.glow2) = (mix(back, [255; 3], 0.1), mix(back, t.primary, 0.16));
        t.ink = readable(back);
        t.quiet = mix(t.ink, back, 0.25);
        if contrast(t.primary, back) < 2.2 {
            (t.primary, t.on_primary) = (t.ink, back);
        }
    }
    if let Some(ink) = parse(&style.ink) {
        t.ink = ink;
    }
    if let Some(second) = parse(&style.second) {
        t.quiet = second;
        (t.primary, t.on_primary) = (second, readable(second));
    }
    t
}

impl Poster {
    /// Lo stesso, senza ciò che si è scelto di non mostrare.
    fn shown(&self, style: &Style) -> Self {
        let mut p = self.clone();
        if !style.title {
            p.title.clear();
        }
        if !style.artist {
            p.artist.clear();
        }
        if !style.words {
            p.lines.clear();
        }
        if !style.code {
            p.address.clear();
        }
        if !style.bar {
            p.length = 0.0;
        }
        p
    }

    fn letters(&self, style: &Style) -> Lettering {
        Lettering::new(fonts(), if style.font.is_empty() { &self.font } else { &style.font })
    }

    /// La copertina quadrata, o un disegno coi colori scelti se non c'è.
    fn face(&self, letters: &Lettering, c: &Tones) -> Arc<image::RgbImage> {
        match &self.cover {
            Some(cover) if cover.width() == cover.height() => cover.clone(),
            Some(cover) => {
                let side = cover.width().min(cover.height()).max(1);
                Arc::new(image::imageops::crop_imm(&**cover, (cover.width() - side) / 2, (cover.height() - side) / 2, side, side).to_image())
            }
            None => Arc::new(sheet::blank(letters, c)),
        }
    }

    /// L'immagine larga `width` pixel, in RGBA.
    pub fn draw(&self, style: &Style, width: u32) -> Option<image::RgbaImage> {
        Some(self.compose(style, width)?.0)
    }

    /// L'immagine, e dov'è finito ogni suo pezzo.
    pub fn compose(&self, style: &Style, width: u32) -> Option<(image::RgbaImage, Vec<Placed>)> {
        pages::draw(&self.shown(style), style, width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_styles_are_the_right_ones() {
        assert_eq!((PAGES[Style::phrase().layout].name, FILMS[Style::phrase().film].name), ("Quote", "Big phrase"));
        assert_eq!(PAGES[Style::bare().layout].name, "Classic cover");
        assert!(PAGES[Style::phrase().layout].family == Family::Words && FILMS[Style::phrase().film].is_words());
    }

    #[test]
    fn every_style_says_where_its_pieces_are() {
        let poster = Poster { lines: vec!["Conto i passi sulla strada".into()], title: "Luci".into(), artist: "Vera Nova".into(), ..Default::default() };
        for layout in 0..PAGES.len() {
            let style = Style { layout, ..Default::default() };
            let (_, boxes) = poster.compose(&style, 120).unwrap();
            assert_eq!(boxes.iter().any(|b| b.piece == Piece::Words), PAGES[layout].family != Family::Cover, "{}", PAGES[layout].name);
            assert!(boxes.iter().any(|b| b.piece == Piece::Sign), "{}", PAGES[layout].name);
        }
        for film in (0..FILMS.len()).filter(|f| FILMS[*f].need != Need::Clip) {
            let reel = Film::new(&poster, &Style { film, ..Default::default() }, Vec::new(), None, Default::default(), 0.0, 120);
            assert!(reel.boxes().iter().any(|b| b.piece == Piece::Words), "{}", FILMS[film].name);
        }
    }
}
