//! Le scritte: misurarle per andare a capo, farne etichette da attaccare agli oggetti, numeri con lo
//! spessore e il testo delle immagini da condividere.

use crate::space::{Color, Point, Pose, Picture, Scene, lit, shade};
use resvg::tiny_skia::{PathBuilder, Pixmap, Transform};
use resvg::usvg::{FontResolver, Options, Tree, fontdb};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// Quanti pixel per punto hanno le etichette: si guardano anche da vicino.
const SHARP: f32 = 2.5;

/// Il contorno di un carattere alto 1, con la linea di base a zero e la `y` verso il basso.
#[derive(Clone, Default)]
struct Glyph {
    advance: f32,
    contours: Vec<Vec<(f32, f32)>>,
}

/// I caratteri dell'app.
pub struct Lettering {
    fonts: Arc<fontdb::Database>,
    family: String,
    /// Il carattere pieno, per i numeri e per misurare.
    heavy: Option<(Vec<u8>, u32)>,
    glyphs: RefCell<HashMap<char, Glyph>>,
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

pub fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn load(data: &(Vec<u8>, u32)) -> Option<ttf_parser::Face<'_>> {
    let mut face = ttf_parser::Face::parse(&data.0, data.1).ok()?;
    // I font variabili partono magri.
    let heavy = face.variation_axes().into_iter().find(|a| a.tag == ttf_parser::Tag::from_bytes(b"wght")).map(|a| a.max_value.min(900.0));
    if let Some(heavy) = heavy {
        face.set_variation(ttf_parser::Tag::from_bytes(b"wght"), heavy);
    }
    Some(face)
}

/// Raccoglie il contorno spezzando le curve in tratti dritti.
#[derive(Default)]
struct Tracer {
    all: Vec<Vec<(f32, f32)>>,
    now: Vec<(f32, f32)>,
}

impl ttf_parser::OutlineBuilder for Tracer {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        self.now.push((x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.now.push((x, y));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (x0, y0) = self.now.last().copied().unwrap_or_default();
        for i in 1..=4 {
            let (t, u) = (i as f32 / 4.0, 1.0 - i as f32 / 4.0);
            self.now.push((u * u * x0 + 2.0 * u * t * x1 + t * t * x, u * u * y0 + 2.0 * u * t * y1 + t * t * y));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (x0, y0) = self.now.last().copied().unwrap_or_default();
        for i in 1..=6 {
            let (t, u) = (i as f32 / 6.0, 1.0 - i as f32 / 6.0);
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.now.push((a * x0 + b * x1 + c * x2 + d * x, a * y0 + b * y1 + c * y2 + d * y));
        }
    }
    fn close(&mut self) {
        let mut done = std::mem::take(&mut self.now);
        if done.len() > 1 && done.first() == done.last() {
            done.pop();
        }
        if done.len() > 2 {
            self.all.push(done);
        }
    }
}

fn turned(points: &[(f32, f32)]) -> f32 {
    (0..points.len()).map(|i| {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        a.0 * b.1 - b.0 * a.1
    }).sum()
}

/// I caratteri cinesi col font del semplificato, se c'è: senza, varrebbe il primo che li ha, spesso quello giapponese.
pub fn han_first() -> FontResolver<'static> {
    let usual = FontResolver::default_fallback_selector();
    FontResolver {
        select_fallback: Box::new(move |c, used, fonts| {
            let han = matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{323af}');
            let simplified = han.then(|| {
                let families = [fontdb::Family::Name("Noto Sans CJK SC"), fontdb::Family::Name("Microsoft YaHei")];
                let weight = fonts.face(*used.first()?)?.weight;
                fonts.query(&fontdb::Query { families: &families, weight, ..Default::default() })
            });
            simplified.flatten().filter(|id| !used.contains(id) && fonts.with_face_data(*id, |data, index| ttf_parser::Face::parse(data, index).is_ok_and(|f| f.glyph_index(c).is_some())) == Some(true)).or_else(|| usual(c, used, fonts))
        }),
        ..Default::default()
    }
}

impl Lettering {
    /// `family` è il carattere scelto per l'app, vuoto per quello del computer.
    pub fn new(fonts: Arc<fontdb::Database>, family: &str) -> Self {
        let wanted: Vec<fontdb::Family> = [family, "Google Sans", "Roboto", "Inter", "Noto Sans"]
            .into_iter()
            .filter(|f| !f.is_empty())
            .map(fontdb::Family::Name)
            .chain([fontdb::Family::SansSerif])
            .collect();
        let query = fontdb::Query { families: &wanted, weight: fontdb::Weight::BLACK, ..Default::default() };
        let heavy = fonts.query(&query).or_else(|| fonts.faces().next().map(|f| f.id)).and_then(|id| fonts.with_face_data(id, |data, index| (data.to_vec(), index)));
        Self { fonts, family: family.to_owned(), heavy, glyphs: RefCell::default() }
    }

    fn glyph(&self, c: char) -> Glyph {
        if let Some(ready) = self.glyphs.borrow().get(&c) {
            return ready.clone();
        }
        let found = self.heavy.as_ref().and_then(load).and_then(|face| {
            let id = face.glyph_index(c)?;
            let em = f32::from(face.units_per_em());
            let mut tracer = Tracer::default();
            face.outline_glyph(id, &mut tracer);
            ttf_parser::OutlineBuilder::close(&mut tracer);
            let mut contours: Vec<Vec<(f32, f32)>> = tracer.all.into_iter().map(|c| c.into_iter().map(|(x, y)| (x / em, -y / em)).collect()).collect();
            // Il pezzo più grande gira sempre dalla stessa parte: da lì si sa qual è il fuori.
            let outer = contours.iter().map(|c| turned(c)).fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
            if outer < 0.0 {
                contours.iter_mut().for_each(|c| c.reverse());
            }
            Some(Glyph { advance: f32::from(face.glyph_hor_advance(id)?) / em, contours })
        });
        // Un carattere di un altro alfabeto o una faccina: quadrato, quasi sempre.
        let glyph = found.unwrap_or(Glyph { advance: if c.is_alphabetic() || !c.is_ascii() { 1.02 } else { 0.6 }, contours: Vec::new() });
        self.glyphs.borrow_mut().insert(c, glyph.clone());
        glyph
    }

    pub fn fonts(&self) -> Arc<fontdb::Database> {
        self.fonts.clone()
    }

    /// Larghezza di una scritta col carattere pieno, alto 1.
    pub fn width(&self, text: &str) -> f32 {
        text.chars().map(|c| self.glyph(c).advance).sum()
    }

    /// Le righe che stanno in `room`, al massimo `rows`: l'ultima finisce coi puntini se non basta.
    pub fn wrap(&self, text: &str, size: f32, room: f32, rows: usize) -> Vec<String> {
        let fits = |t: &str| self.width(t) * size <= room;
        let mut done: Vec<String> = Vec::new();
        let mut row = String::new();
        for word in text.split_whitespace() {
            let longer = if row.is_empty() { word.to_owned() } else { format!("{row} {word}") };
            if fits(&longer) {
                row = longer;
                continue;
            }
            if !row.is_empty() {
                done.push(std::mem::take(&mut row));
            }
            // Senza spazi, come in giapponese, si taglia dove finisce la riga.
            for c in word.chars() {
                row.push(c);
                if !fits(&row) && row.chars().count() > 1 {
                    row.pop();
                    done.push(std::mem::replace(&mut row, c.to_string()));
                }
            }
        }
        if !row.is_empty() {
            done.push(row);
        }
        if done.len() > rows {
            let rest = done[rows - 1..].join(" ");
            done.truncate(rows - 1);
            done.push(self.cut(&rest, size, room));
        }
        done
    }

    /// Una riga sola, coi puntini se non ci sta.
    pub fn cut(&self, text: &str, size: f32, room: f32) -> String {
        if self.width(text) * size <= room {
            return text.into();
        }
        let mut short: String = text.into();
        while !short.is_empty() && (self.width(&short) + 0.8) * size > room {
            short.pop();
        }
        format!("{}…", short.trim_end())
    }

    /// Il carattere più grande, fino a `size`, con cui le parole stanno in `room` in poche righe intere.
    pub fn fit(&self, text: &str, size: f32, least: f32, room: f32, rows: usize) -> (f32, Vec<String>) {
        let mut size = size;
        loop {
            let done = self.wrap(text, size, room, 99);
            let broken = text.split_whitespace().any(|w| self.width(w) * size > room);
            if (done.len() <= rows && !broken) || size <= least {
                return (size, self.wrap(text, size, room, rows));
            }
            size = (size * 0.94).max(least);
        }
    }

    /// I caratteri da scrivere in `font-family`.
    pub fn style(&self) -> String {
        if self.family.is_empty() { "'Google Sans', Roboto, Inter, 'Noto Sans', sans-serif".into() } else { format!("'{}', 'Noto Sans', sans-serif", escape(&self.family)) }
    }

    pub fn text(&self, svg: &mut String, text: &str, at: (f32, f32), size: f32, weight: u32, ink: Color, alpha: f32, align: u8) {
        let anchor = ["start", "middle", "end"][usize::from(align.min(2))];
        let _ = write!(
            svg,
            r#"<text x="{}" y="{}" font-family="{}" font-size="{size}" font-weight="{weight}" fill="{}" fill-opacity="{alpha}" text-anchor="{anchor}">{}</text>"#,
            at.0,
            at.1,
            self.style(),
            hex(ink),
            escape(text)
        );
    }

    /// Disegna un foglio SVG largo `w` e alto `h`, `scale` pixel per punto.
    pub fn sheet(&self, inside: &str, (w, h): (f32, f32), scale: f32) -> Option<Pixmap> {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}">{inside}</svg>"#);
        let options = Options { fontdb: self.fonts.clone(), font_family: "Noto Sans".into(), font_resolver: han_first(), ..Default::default() };
        let tree = Tree::from_str(&svg, &options).map_err(|e| eprintln!("racconto: {e}")).ok()?;
        let mut pixels = Pixmap::new(((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1))?;
        resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
        Some(pixels)
    }

    pub fn picture(&self, inside: &str, size: (f32, f32), scale: f32) -> Picture {
        match self.sheet(inside, size, scale) {
            Some(map) => Picture::new(map.width(), map.height(), map.data().chunks_exact(4).map(|p| [p[0], p[1], p[2], p[3]]).collect()),
            None => Picture::new(1, 1, vec![[0; 4]]),
        }
    }

    /// Una scritta da appoggiare nello spazio, e quanto è grande in punti.
    pub fn label(&self, text: &str, size: f32, weight: u32, ink: Color, room: f32) -> (Arc<Picture>, (f32, f32)) {
        let text = self.cut(text, size, room);
        let (w, h) = (self.width(&text) * size + size * 0.3, size * 1.4);
        let mut svg = String::new();
        self.text(&mut svg, &text, (w / 2.0, size * 1.02), size, weight, ink, 1.0, 1);
        (Arc::new(self.picture(&svg, (w, h), SHARP)), (w, h))
    }

    /// Una parola con lo spessore. `place` dà la posa di ogni lettera, dato il suo posto e il centro.
    pub fn carve(&self, scene: &mut Scene, text: &str, size: f32, deep: f32, front: Color, side: Color, alpha: f32, place: impl Fn(usize, f32) -> Pose) {
        let whole = self.width(text) * size;
        let mut x = -whole / 2.0;
        for (i, c) in text.chars().enumerate() {
            let glyph = self.glyph(c);
            let wide = glyph.advance * size;
            let pose = place(i, x + wide / 2.0);
            x += wide;
            if !glyph.contours.is_empty() {
                letter(scene, &glyph, &pose, size, deep, front, side, alpha);
            }
        }
    }
}

/// Una lettera scolpita, centrata nella posa: il retro, i fianchi che si vedono e la faccia davanti.
#[allow(clippy::too_many_arguments)]
fn letter(scene: &mut Scene, glyph: &Glyph, pose: &Pose, size: f32, deep: f32, front: Color, side: Color, alpha: f32) {
    let place = |(x, y): (f32, f32), z: f32| pose.point([(x - glyph.advance / 2.0) * size, (y + 0.36) * size, z]);
    let middle = pose.depth();
    let normal = pose.direction([0.0, 0.0, -1.0]);
    let on = pose.point([0.0; 3]);
    let look = scene.look;
    let sees = |normal: Point, on: Point| normal[0] * (look.0 - on[0]) + normal[1] * (look.1 - on[1]) - normal[2] * (crate::space::EYE + on[2]) > 0.0;
    let facing = sees(normal, on);
    let (far, near) = if facing { (deep / 2.0, -deep / 2.0) } else { (-deep / 2.0, deep / 2.0) };
    let outline = |scene: &Scene, z: f32| {
        let mut path = PathBuilder::new();
        for contour in &glyph.contours {
            for (i, p) in contour.iter().enumerate() {
                let (x, y, _) = scene.see(place(*p, z));
                if i == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
            }
            path.close();
        }
        path.finish()
    };
    if [far, near].iter().any(|z| place((0.5, -0.4), *z)[2] < -crate::space::EYE * 0.7) {
        return;
    }
    if let Some(path) = outline(scene, far) {
        scene.fill(path, middle, shade(side, 0.6), alpha);
    }
    let mut walls: Vec<([Point; 4], f32, f32)> = Vec::with_capacity(48);
    for contour in &glyph.contours {
        for i in 0..contour.len() {
            let (a, b) = (contour[i], contour[(i + 1) % contour.len()]);
            let normal = pose.direction([b.1 - a.1, a.0 - b.0, 0.0]);
            let corners = [place(a, far), place(b, far), place(b, near), place(a, near)];
            if sees(normal, corners[0]) {
                walls.push((corners, lit(normal), corners.iter().map(|p| p[2]).sum::<f32>() / 4.0));
            }
        }
    }
    walls.sort_by(|a, b| b.2.total_cmp(&a.2));
    let keep = scene.bias;
    for (corners, light, depth) in walls {
        scene.bias = keep + depth - middle + 0.01;
        scene.patch(corners, side, light, alpha);
    }
    scene.bias = keep + 0.02;
    if let Some(path) = outline(scene, near) {
        let light = if facing { lit(normal) } else { lit(normal.map(|n| -n)) };
        scene.fill(path, middle, shade(front, light), alpha);
    }
    scene.bias = keep;
}

#[cfg(test)]
pub(crate) fn test_fonts() -> Arc<fontdb::Database> {
    static FONTS: std::sync::OnceLock<Arc<fontdb::Database>> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut all = fontdb::Database::new();
        all.load_system_fonts();
        Arc::new(all)
    }).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_wrap_and_end_with_dots() {
        let l = Lettering::new(test_fonts(), "");
        let rows = l.wrap("uno due tre quattro cinque sei", 20.0, 120.0, 9);
        assert!(rows.len() > 1 && rows.iter().all(|r| l.width(r) * 20.0 <= 120.0), "{rows:?}");
        assert_eq!(rows.join(" "), "uno due tre quattro cinque sei");
        let two = l.wrap("uno due tre quattro cinque sei sette otto nove dieci", 20.0, 120.0, 2);
        assert!(two.len() == 2 && two[1].ends_with('…') && l.width(&two[1]) * 20.0 <= 124.0, "{two:?}");
        let (size, rows) = l.fit("Supercalifragilistichespiralidoso", 60.0, 8.0, 200.0, 1);
        assert!(size < 60.0 && rows.len() == 1 && !rows[0].ends_with('…'), "{size} {rows:?}");
        assert!(l.wrap("これは長い歌の歌詞です", 20.0, 80.0, 9).len() > 2);
    }

    #[test]
    fn digits_have_thickness_and_strange_names_do_not_break_the_page() {
        let l = Lettering::new(test_fonts(), "");
        let mut scene = Scene::new((50.0, 50.0));
        l.carve(&mut scene, "8", 60.0, 20.0, [250, 250, 250], [120, 0, 0], 1.0, |_, x| Pose::at(50.0 + x, 50.0, 0.0).yaw(0.5));
        assert!(scene.len() > 10, "{}", scene.len());
        let (picture, (w, _)) = l.label("Tom & <Jerry> \"\u{1}", 20.0, 700, [255; 3], 400.0);
        assert!(picture.size().0 >= w * 2.0);
    }
}
