//! Le immagini con un oggetto in tre dimensioni: un fotogramma dei video, nella posa migliore.

use crate::film::{Film, card, sleeve, tunnel};
use crate::place::{Piece, Placed};
use crate::pulse::Pulse;
use crate::sheet::{Area, Sheet, fit};
use crate::{Poster, Style};
use kalulu_wrapped::Lettering;
use kalulu_wrapped::space::Scene;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Object {
    Cover,
    Disc,
    Tale,
}

/// Quanti thread lavorano a un'immagine.
const HANDS: usize = 4;

pub(crate) fn draw(p: &Poster, style: &Style, letters: &Lettering, object: Object, width: u32) -> Option<(image::RgbaImage, Vec<Placed>)> {
    // Lo sfondo scelto per le immagini, con quello che gli somiglia di più tra i video.
    let back = [1, 2, 0, 0, 4, 3, 5, 2][style.back.min(7)];
    let mut still = Style { film: if object == Object::Tale { 6 } else { 2 }, film_back: back, strength: 1.0, words: true, title: true, artist: true, code: true, bar: true, ..style.clone() };
    still.spots[Piece::Cover as usize].size *= style.size.clamp(0.6, 1.2);
    // Con le parole il video lascia già il loro posto sotto all'oggetto: qui sono ferme e ognuna ha la sua riga.
    let mut film = Film::new(p, &still, Vec::new(), None, Pulse::default(), p.at, width);
    let mut later = None;
    if !p.lines.is_empty() {
        let at = film.words_room();
        let place = Area { x: at.x * 2.0, y: at.y * 2.0, w: at.w * 2.0, h: at.h * 2.0 };
        let mut sheet = Sheet::new(p, style, letters);
        let rows = fit(letters, &p.lines, (place.w, place.h), 80.0 * style.text, 26.0);
        let y = place.y + (place.h - rows.tall()) / 2.0;
        let ink = sheet.c.ink;
        sheet.rows(&rows, Area { y, ..place }, 800, ink, style.align);
        let part = Area { x: 0.0, y: 0.0, w: sheet.w, h: sheet.h };
        film.forget_words();
        for one in &sheet.boxes {
            film.placed(*one);
        }
        later = Some((sheet.picture(part, width as f32 / style.points().0), part));
    }
    let (play, pose): (fn(&mut Film, &mut Scene, f32), f32) = match object {
        Object::Cover => (card, 0.35),
        Object::Disc => (sleeve, 0.4),
        Object::Tale => (tunnel, 0.6),
    };
    film.pose(play, later);
    let (w, h) = film.size();
    let mut pixels = vec![0; (w * h * 4) as usize];
    film.draw(pose, &mut pixels, HANDS);
    Some((image::RgbaImage::from_raw(w, h, pixels)?, film.boxes().to_vec()))
}
