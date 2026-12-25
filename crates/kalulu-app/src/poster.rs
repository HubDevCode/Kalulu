//! Le immagini da condividere: parole o copertina di un brano, quadrate o alte come una storia.
//! Si disegnano qui, sempre nitide, qualunque sia la finestra.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree, fontdb};
use serde::{Deserialize, Serialize};
use slint::Color;
use std::fmt::Write;
use std::sync::{Arc, OnceLock};

pub const SQUARE: (f32, f32) = (1080.0, 1080.0);
pub const STORY: (f32, f32) = (1080.0, 1920.0);
const LARGEST: f32 = 104.0;
const SMALLEST: f32 = 26.0;
const LINE: f32 = 1.28;

/// Come si compone l'immagine.
pub const LAYOUTS: [&str; 5] = ["Scheda", "Pagina", "Copertina", "Vinile", "Nota"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub story: bool,
    pub layout: usize,
    pub back: usize,
    /// Colori scelti, come `rrggbb`. Vuoto: quello della copertina.
    pub back_color: String,
    pub ink: String,
    pub second: String,
    /// 0 a sinistra, 1 in mezzo, 2 a destra.
    pub align: u8,
    pub text: f32,
    pub size: f32,
    pub logo: bool,
    pub cover: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            story: true,
            layout: 0,
            back: 0,
            back_color: String::new(),
            ink: String::new(),
            second: String::new(),
            align: 0,
            text: 1.0,
            size: 1.0,
            logo: true,
            cover: true,
        }
    }
}

/// Che cosa c'è scritto. Senza righe è la scheda di un brano.
#[derive(Clone, Default)]
pub struct Poster {
    pub lines: Vec<String>,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<image::RgbImage>>,
    pub tint: [u8; 3],
    pub shade: [u8; 3],
    /// Il carattere scelto per l'app, vuoto per quello del computer.
    pub font: String,
}

pub(crate) fn fonts() -> Arc<fontdb::Database> {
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
            all.load_fonts_dir(crate::fonts::folder());
            Arc::new(all)
        })
        .clone()
}

/// Misura le parole per andare a capo.
struct Ruler<'a> {
    faces: Vec<ttf_parser::Face<'a>>,
}

impl Ruler<'_> {
    /// Larghezza con un carattere alto 1.
    fn width(&self, text: &str) -> f32 {
        let one = |c: char| {
            self.faces
                .iter()
                .find_map(|f| Some(f32::from(f.glyph_hor_advance(f.glyph_index(c)?)?) / f32::from(f.units_per_em())))
                // Un carattere di un altro alfabeto o una faccina: quadrato.
                .unwrap_or(if c.is_alphabetic() || !c.is_ascii() { 1.05 } else { 0.6 })
        };
        // I font variabili in grassetto sono un po' più larghi di come li dà la tabella.
        text.chars().map(one).sum::<f32>() * 1.05
    }

    fn wrap(&self, text: &str, size: f32, room: f32) -> Vec<String> {
        let fits = |t: &str| self.width(t) * size <= room;
        let mut rows = Vec::new();
        let mut row = String::new();
        for word in text.split_whitespace() {
            let longer = if row.is_empty() { word.to_owned() } else { format!("{row} {word}") };
            if fits(&longer) {
                row = longer;
                continue;
            }
            if !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            // Senza spazi, come in giapponese, si taglia dove finisce la riga.
            for c in word.chars() {
                row.push(c);
                if !fits(&row) && row.chars().count() > 1 {
                    row.pop();
                    rows.push(std::mem::replace(&mut row, c.to_string()));
                }
            }
        }
        if !row.is_empty() {
            rows.push(row);
        }
        rows
    }

    /// Le righe col carattere più grande che sta nello spazio.
    fn fit(&self, lines: &[String], room: (f32, f32), wish: f32) -> (f32, Vec<Vec<String>>) {
        let mut size = (LARGEST * wish).max(SMALLEST);
        loop {
            let rows: Vec<_> = lines.iter().map(|l| self.wrap(l, size, room.0)).collect();
            let count: usize = rows.iter().map(Vec::len).sum();
            let tall = count as f32 * size * LINE + rows.len().saturating_sub(1) as f32 * size * 0.32;
            // Una parola sola spezzata a metà si legge male.
            let broken = lines.iter().flat_map(|l| l.split_whitespace()).any(|w| w.is_ascii() && self.width(w) * size > room.0);
            if (tall <= room.1 && !broken) || size <= SMALLEST {
                return (size, rows);
            }
            size = (size - 3.0).max(SMALLEST);
        }
    }
}

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            c => c.to_string(),
        })
        .collect()
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn parse(text: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(text.trim_start_matches('#'), 16).ok().filter(|_| text.trim_start_matches('#').len() == 6)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn code(c: Color) -> String {
    hex([c.red(), c.green(), c.blue()])[1..].into()
}

fn mix(a: [u8; 3], b: [u8; 3], part: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - part) + f32::from(b[i]) * part) as u8)
}

fn light(c: [u8; 3]) -> f32 {
    (0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])) / 255.0
}

fn png(image: &image::RgbImage) -> Option<Arc<Vec<u8>>> {
    let mut data = std::io::Cursor::new(Vec::new());
    // Resta in memoria e si rilegge subito: conta la velocità, non il peso.
    let quick = image::codecs::png::PngEncoder::new_with_quality(&mut data, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter);
    image.write_with_encoder(quick).ok()?;
    Some(Arc::new(data.into_inner()))
}

type Picture = Option<Arc<Vec<u8>>>;

/// La copertina e quella sfocata, pronte da mettere nella pagina. Cambiando stile restano le stesse: si preparano una volta.
fn prepared(cover: &Arc<image::RgbImage>) -> (Picture, Picture) {
    type Last = Option<(Arc<image::RgbImage>, (Picture, Picture))>;
    static LAST: std::sync::Mutex<Last> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((of, ready)) = &*last
        && Arc::ptr_eq(of, cover)
    {
        return ready.clone();
    }
    use image::imageops::{FilterType::Triangle, blur, resize};
    let face = square(cover);
    // Così sfocata bastano pochi punti: li ingrandisce chi disegna.
    let soft = resize(&blur(&resize(&face, 48, 48, Triangle), 3.6), 270, 270, Triangle);
    let ready = (png(&face), png(&soft));
    *last = Some((cover.clone(), ready.clone()));
    ready
}

/// Legge i font in anticipo: la prima volta ci vuole un po'.
pub fn warm() {
    fonts();
}

fn square(image: &image::RgbImage) -> image::RgbImage {
    let side = image.width().min(image.height());
    image::imageops::crop_imm(image, (image.width() - side) / 2, (image.height() - side) / 2, side, side).to_image()
}

/// Un blocco di testo: ritorna quanto è alto.
struct Page {
    svg: String,
    font: String,
}

impl Page {
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, at: (f32, f32), size: f32, weight: u32, ink: [u8; 3], alpha: f32, align: u8) {
        let anchor = ["start", "middle", "end"][usize::from(align.min(2))];
        let _ = write!(
            self.svg,
            r#"<text x="{}" y="{}" font-family="{}, 'Noto Sans', sans-serif" font-size="{size}" font-weight="{weight}" fill="{}" fill-opacity="{alpha}" text-anchor="{anchor}">{}</text>"#,
            at.0,
            at.1,
            self.font,
            hex(ink),
            escape(text)
        );
    }
}

impl Poster {
    fn svg(&self, style: &Style, ruler: &Ruler) -> String {
        let (w, h) = if style.story { STORY } else { SQUARE };
        let layout = style.layout.min(LAYOUTS.len() - 1);
        let deep = mix(self.tint, self.shade, 0.72);
        let back = parse(&style.back_color).unwrap_or(match style.back {
            1 => mix(self.tint, self.shade, 0.35),
            _ => deep,
        });
        // Sulla scheda e sulla nota le parole stanno sopra a un foglio, non sullo sfondo.
        let sheet = match layout {
            0 => Some(if light(back) > 0.6 { [255, 255, 255] } else { mix(back, [12, 12, 14], 0.55) }),
            4 => Some([255, 250, 240]),
            _ => None,
        };
        let under = sheet.unwrap_or(if style.back == 0 { [30, 30, 30] } else { back });
        let ink = parse(&style.ink).unwrap_or(if light(under) > 0.55 { [20, 18, 24] } else { [255, 255, 255] });
        let second = parse(&style.second).unwrap_or(mix(ink, under, 0.28));
        let mut page = Page { svg: String::new(), font: if self.font.is_empty() { "'Inter'".into() } else { format!("'{}'", escape(&self.font)) } };
        let _ = write!(page.svg, r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {w} {h}" width="{w}" height="{h}">"#);
        self.back(&mut page, style, (w, h), back);

        let zoom = style.size.clamp(0.6, 1.2);
        let inner = w * 0.86 * zoom;
        let x = (w - inner) / 2.0;
        // Sulle storie i bordi alti e bassi li copre l'app che le mostra.
        let safe = if style.story { 230.0 } else { 70.0 };
        let room = (h - safe * 2.0) * zoom.min(1.0);
        let top = (h - room) / 2.0;
        let words = !self.lines.is_empty();
        let foot = if style.logo { 74.0 } else { 0.0 };
        match layout {
            2 | 3 => self.big_cover(&mut page, style, ruler, (x, top, inner, room), foot, layout == 3, ink, second),
            _ => {
                let pad = if sheet.is_some() { 64.0 } else { 20.0 };
                let face = if style.cover { 132.0 } else { 0.0 };
                let head = if style.cover { face + 44.0 } else { 0.0 };
                // Senza copertina titolo e artista vanno in fondo.
                let tail = if style.cover { 0.0 } else { 120.0 };
                let space = (inner - pad * 2.0, room - pad * 2.0 - head - tail - foot);
                let (size, rows) = if words {
                    ruler.fit(&self.lines, space, 0.78 * style.text)
                } else {
                    ruler.fit(std::slice::from_ref(&self.title), space, 1.0 * style.text)
                };
                let count: usize = rows.iter().map(Vec::len).sum();
                let tall = count as f32 * size * LINE + rows.len().saturating_sub(1) as f32 * size * 0.32;
                let whole = pad * 2.0 + head + tall + tail + foot;
                let y = (h - whole) / 2.0;
                if let Some(sheet) = sheet {
                    let round = if layout == 4 { 10.0 } else { 56.0 };
                    let lean = if layout == 4 { format!(r#" transform="rotate(-2 {} {})""#, w / 2.0, h / 2.0) } else { String::new() };
                    let _ = write!(page.svg, r##"<rect x="{x}" y="{}" width="{inner}" height="{whole}" rx="{round}" fill="#000" fill-opacity="0.28"{lean}/>"##, y + 16.0);
                    let _ = write!(page.svg, r#"<rect x="{x}" y="{y}" width="{inner}" height="{whole}" rx="{round}" fill="{}"{lean}/>"#, hex(sheet));
                }
                let left = x + pad;
                if style.cover {
                    self.face(&mut page, (left, y + pad, face), 24.0, "one");
                    let room = inner - pad * 2.0 - face - 32.0;
                    page.text(&cut(ruler, &self.title, 42.0, room), (left + face + 32.0, y + pad + 58.0), 42.0, 700, ink, 1.0, 0);
                    page.text(&cut(ruler, &self.artist, 34.0, room), (left + face + 32.0, y + pad + 106.0), 34.0, 500, second, 1.0, 0);
                }
                let side = match style.align {
                    0 => left,
                    1 => x + inner / 2.0,
                    _ => x + inner - pad,
                };
                let mut line = y + pad + head;
                self.rows(&mut page, &rows, size, side, &mut line, ink, style.align);
                if !style.cover {
                    page.text(&cut(ruler, &self.title, 38.0, space.0), (side, line + 62.0), 38.0, 700, ink, 1.0, style.align);
                    page.text(&cut(ruler, &self.artist, 32.0, space.0), (side, line + 104.0), 32.0, 500, second, 1.0, style.align);
                    line += tail;
                }
                if style.logo {
                    page.text("KALULU", (left, line + 62.0), 30.0, 900, second, 0.9, 0);
                }
            }
        }
        page.svg.push_str("</svg>");
        page.svg
    }

    fn rows(&self, page: &mut Page, rows: &[Vec<String>], size: f32, x: f32, line: &mut f32, ink: [u8; 3], align: u8) {
        for (i, verse) in rows.iter().enumerate() {
            if i > 0 {
                *line += size * 0.32;
            }
            for row in verse {
                page.text(row, (x, *line + size * 0.98), size, 800, ink, 1.0, align);
                *line += size * LINE;
            }
        }
    }

    fn face(&self, page: &mut Page, (x, y, side): (f32, f32, f32), round: f32, id: &str) {
        let _ = write!(page.svg, r#"<clipPath id="{id}"><rect x="{x}" y="{y}" width="{side}" height="{side}" rx="{round}"/></clipPath>"#);
        if self.cover.is_some() {
            let _ = write!(page.svg, r##"<image x="{x}" y="{y}" width="{side}" height="{side}" clip-path="url(#{id})" preserveAspectRatio="xMidYMid slice" xlink:href="copertina"/>"##);
        } else {
            let _ = write!(page.svg, r#"<rect x="{x}" y="{y}" width="{side}" height="{side}" rx="{round}" fill="{}"/>"#, hex(self.tint));
        }
    }

    /// La copertina grande in alto, o un vinile, e sotto le parole.
    #[allow(clippy::too_many_arguments)]
    fn big_cover(&self, page: &mut Page, style: &Style, ruler: &Ruler, (x, top, w, h): (f32, f32, f32, f32), foot: f32, vinyl: bool, ink: [u8; 3], second: [u8; 3]) {
        let words = !self.lines.is_empty();
        let part = if words { 0.4 } else { 0.68 };
        let side = (h * part).min(w * if words && !style.story { 0.5 } else { 0.92 });
        let names = 130.0;
        let space = (w, h - side - names - foot - 60.0);
        let (size, rows) = if words { ruler.fit(&self.lines, space, 0.66 * style.text) } else { (0.0, Vec::new()) };
        let count: usize = rows.iter().map(Vec::len).sum();
        let tall = count as f32 * size * LINE + rows.len().saturating_sub(1) as f32 * size * 0.32;
        let whole = side + names + foot + if words { tall + 60.0 } else { 0.0 };
        let mut y = top + (h - whole) / 2.0;
        let middle = x + w / 2.0;
        if vinyl {
            let r = side / 2.0;
            let cy = y + r;
            let _ = write!(page.svg, r##"<circle cx="{middle}" cy="{}" r="{r}" fill="#000" fill-opacity="0.35"/><circle cx="{middle}" cy="{cy}" r="{r}" fill="#0d0c0e"/>"##, cy + 14.0);
            for i in 0..9 {
                let _ = write!(page.svg, r##"<circle cx="{middle}" cy="{cy}" r="{}" fill="none" stroke="#fff" stroke-opacity="0.07" stroke-width="2"/>"##, r * (0.56 + i as f32 * 0.047));
            }
            // Il riflesso della luce sui solchi.
            let _ = write!(
                page.svg,
                r##"<path d="M{middle} {cy} L{} {} A{r} {r} 0 0 1 {} {} Z M{middle} {cy} L{} {} A{r} {r} 0 0 1 {} {} Z" fill="#fff" fill-opacity="0.06"/>"##,
                middle - r * 0.8,
                cy - r * 0.6,
                middle - r * 0.45,
                cy - r * 0.893,
                middle + r * 0.8,
                cy + r * 0.6,
                middle + r * 0.45,
                cy + r * 0.893
            );
            self.face(page, (middle - r * 0.48, cy - r * 0.48, r * 0.96), r * 0.48, "disc");
            let _ = write!(page.svg, r##"<circle cx="{middle}" cy="{cy}" r="{}" fill="#0d0c0e"/>"##, r * 0.045);
        } else {
            let _ = write!(page.svg, r##"<rect x="{}" y="{}" width="{side}" height="{side}" rx="48" fill="#000" fill-opacity="0.3"/>"##, middle - side / 2.0, y + 18.0);
            self.face(page, (middle - side / 2.0, y, side), 48.0, "big");
        }
        y += side;
        page.text(&cut(ruler, &self.title, 50.0, w), (middle, y + 74.0), 50.0, 800, ink, 1.0, 1);
        page.text(&cut(ruler, &self.artist, 36.0, w), (middle, y + 124.0), 36.0, 500, second, 1.0, 1);
        y += names;
        if words {
            y += 60.0;
            let side = [x, middle, x + w][usize::from(style.align.min(2))];
            self.rows(page, &rows, size, side, &mut y, ink, style.align);
        }
        if style.logo {
            page.text("KALULU", (middle, y + 62.0), 30.0, 900, second, 0.9, 1);
        }
    }

    fn back(&self, page: &mut Page, style: &Style, (w, h): (f32, f32), back: [u8; 3]) {
        let svg = &mut page.svg;
        let bright = mix(self.tint, back, if style.back_color.is_empty() { 0.0 } else { 0.55 });
        match style.back {
            0 if self.cover.is_some() => {
                let _ = write!(svg, r##"<image x="0" y="0" width="{w}" height="{h}" preserveAspectRatio="xMidYMid slice" xlink:href="sfocata"/><rect width="{w}" height="{h}" fill="{}" fill-opacity="{}"/>"##, if style.back_color.is_empty() { "#000000".into() } else { hex(back) }, if style.back_color.is_empty() { 0.42 } else { 0.55 });
            }
            2 => {
                let _ = write!(svg, r##"<linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient><rect width="{w}" height="{h}" fill="url(#g)"/>"##, hex(bright), hex(mix(back, [0, 0, 0], 0.25)));
            }
            // Macchie morbide di colore.
            3 => {
                let _ = write!(svg, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(mix(back, [0, 0, 0], 0.35)));
                let turned = [bright[2], bright[0], bright[1]];
                for (i, (cx, cy, r, c)) in
                    [(0.12, 0.1, 0.8, bright), (0.95, 0.3, 0.7, mix(turned, bright, 0.7)), (0.2, 0.95, 0.75, mix(mix(turned, bright, 0.6), back, 0.3)), (0.9, 0.92, 0.6, bright)].into_iter().enumerate()
                {
                    let _ = write!(svg, r##"<radialGradient id="a{i}"><stop offset="0" stop-color="{0}" stop-opacity="0.85"/><stop offset="1" stop-color="{0}" stop-opacity="0"/></radialGradient><circle cx="{1}" cy="{2}" r="{3}" fill="url(#a{i})"/>"##, hex(c), cx * w, cy * h, r * w);
                }
            }
            4 => {
                let _ = write!(svg, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(back));
                let step = 150.0;
                let mut at = -h;
                while at < w {
                    let _ = write!(svg, r#"<path d="M{at} {h} L{} 0 L{} 0 L{} {h} Z" fill="{}" fill-opacity="0.5"/>"#, at + h, at + h + step / 2.0, at + step / 2.0, hex(mix(back, bright, 0.5)));
                    at += step;
                }
            }
            _ => {
                let _ = write!(svg, r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(back));
            }
        }
    }

    /// L'immagine larga `width` pixel, in rgba.
    pub fn draw(&self, style: &Style, width: u32) -> Option<image::RgbaImage> {
        let fonts = fonts();
        let wanted: Vec<fontdb::Family> = [self.font.as_str(), "Inter", "Noto Sans"].into_iter().filter(|f| !f.is_empty()).map(fontdb::Family::Name).chain([fontdb::Family::SansSerif]).collect();
        let query = fontdb::Query { families: &wanted, weight: fontdb::Weight(800), ..Default::default() };
        let face = fonts.query(&query).and_then(|id| fonts.with_face_data(id, |data, index| (data.to_vec(), index)));
        let ruler = Ruler { faces: face.iter().filter_map(|(data, index)| ttf_parser::Face::parse(data, *index).ok()).collect() };
        let svg = self.svg(style, &ruler);

        let (cover, blurred) = self.cover.as_ref().map(prepared).unwrap_or_default();
        let options = Options {
            fontdb: fonts,
            font_family: "Noto Sans".into(),
            image_href_resolver: ImageHrefResolver {
                resolve_data: ImageHrefResolver::default_data_resolver(),
                // Mai file o indirizzi: solo le due immagini fatte qui.
                resolve_string: Box::new(move |name, _| match name {
                    "copertina" => cover.clone().map(ImageKind::PNG),
                    "sfocata" => blurred.clone().map(ImageKind::PNG),
                    _ => None,
                }),
            },
            ..Default::default()
        };
        let tree = Tree::from_str(&svg, &options).map_err(|e| eprintln!("immagine: {e}")).ok()?;
        let scale = width as f32 / tree.size().width();
        let mut pixels = Pixmap::new(width, (tree.size().height() * scale).round() as u32)?;
        resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
        // Lo sfondo copre tutto: i colori non hanno trasparenza da togliere.
        image::RgbaImage::from_raw(pixels.width(), pixels.height(), pixels.take())
    }
}

/// Una riga sola, coi puntini se non ci sta.
fn cut(ruler: &Ruler, text: &str, size: f32, room: f32) -> String {
    if ruler.width(text) * size <= room {
        return text.into();
    }
    let mut short: String = text.into();
    while !short.is_empty() && ruler.width(&short) * size > room - size {
        short.pop();
    }
    format!("{}…", short.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poster(lines: &[&str]) -> Poster {
        let cover = image::RgbImage::from_fn(120, 120, |x, y| image::Rgb([200, (x * 2) as u8, (y * 2) as u8]));
        Poster {
            lines: lines.iter().map(|l| (*l).into()).collect(),
            title: "Luci <di> mezzanotte & altre storie molto lunghe".into(),
            artist: "Vera Nova".into(),
            cover: Some(Arc::new(cover)),
            tint: [230, 90, 60],
            shade: [40, 12, 30],
            font: String::new(),
        }
    }

    #[test]
    fn every_style_draws_something() {
        let words = poster(&["Conto i passi sulla strada", "e la notte mi risponde"]);
        for (layout, back) in (0..LAYOUTS.len()).zip([0, 1, 2, 3, 4]) {
            for story in [true, false] {
                let picture = words.draw(&Style { layout, back, story, ..Default::default() }, 216).unwrap();
                assert_eq!((picture.width(), picture.height()), (216, if story { 384 } else { 216 }));
                assert!(picture.pixels().all(|p| p[3] == 255), "{layout} {back}");
                assert!(picture.pixels().any(|p| p != picture.get_pixel(0, 0)));
            }
        }
        assert!(poster(&[]).draw(&Style { layout: 3, ..Default::default() }, 100).is_some());
    }

    #[test]
    fn long_words_go_to_a_new_line() {
        let ruler = Ruler { faces: Vec::new() };
        let rows = ruler.wrap("uno due tre quattro", 10.0, 80.0);
        assert!(rows.len() > 1 && rows.iter().all(|r| ruler.width(r) * 10.0 <= 80.0), "{rows:?}");
        assert_eq!(rows.join(" "), "uno due tre quattro");
        assert!(ruler.wrap("これは長い歌の歌詞です", 10.0, 50.0).len() > 2);
        let (size, _) = ruler.fit(&["parola ".repeat(80)], (300.0, 300.0), 1.0);
        assert!(size < LARGEST);
        assert_eq!((parse("ff8000"), parse("#zz"), parse("")), (Some([255, 128, 0]), None, None));
    }

    #[test]
    #[ignore = "disegna le immagini nella cartella DISEGNI"]
    fn poster_pictures() {
        let dir = std::path::PathBuf::from(std::env::var("DISEGNI").unwrap());
        let words = poster(&["Conto i passi sulla strada", "e la notte mi risponde", "Resta ancora un altro giro"]);
        for (i, story) in [true, true, true, true, true, false, false, false, false, false].into_iter().enumerate() {
            let n = i % 5;
            words.draw(&Style { layout: n, back: [0, 3, 2, 0, 4][n], story, align: [0, 0, 1, 1, 0][n], cover: n != 1, ..Default::default() }, 400).unwrap().save(dir.join(format!("p{i}.png"))).unwrap();
        }
        poster(&[]).draw(&Style { layout: 3, ..Default::default() }, 400).unwrap().save(dir.join("p10.png")).unwrap();
    }

    /// Quanto si aspetta cambiando stile: `cargo test -p kalulu-app --lib how_long_a_poster -- --ignored --nocapture`.
    #[test]
    #[ignore = "misura i tempi"]
    fn how_long_a_poster_takes() {
        let mut p = poster(&["Una riga da cantare insieme", "e un'altra che va a capo perché è lunga"]);
        p.cover = Some(Arc::new(image::RgbImage::from_fn(640, 640, |x, y| image::Rgb([(x * y % 251) as u8, (x / 3) as u8, (y / 3) as u8]))));
        for turn in 0..3 {
            for back in 0..5 {
                let start = std::time::Instant::now();
                assert!(p.draw(&Style { back, ..Default::default() }, 420).is_some());
                println!("giro {turn} sfondo {back}: {:.0} ms", start.elapsed().as_secs_f32() * 1000.0);
            }
        }
    }
}
