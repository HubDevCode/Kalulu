//! Le immagini con un oggetto in tre dimensioni: un fotogramma dei video, nella posa migliore.

use crate::film::{Film, card, sleeve, tunnel};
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

pub(crate) fn draw(p: &Poster, style: &Style, letters: &Lettering, object: Object, width: u32) -> Option<image::RgbaImage> {
    // Lo sfondo scelto per le immagini, con quello che gli somiglia di più tra i video.
    let back = [1, 2, 0, 0, 4, 3, 5, 2][style.back.min(7)];
    let still = Style { film: if object == Object::Tale { 6 } else { 2 }, film_back: back, strength: 1.0, title: true, artist: true, code: true, bar: true, ..style.clone() };
    let words = !p.lines.is_empty();
    let mut film = Film::new(p, &still, Vec::new(), None, Pulse::default(), p.at, width);
    let mut later = None;
    if words {
        // L'oggetto va in alto, le parole nello spazio che resta.
        let room = film.room;
        let high = room.h * if object == Object::Tale { 0.5 } else { 0.44 };
        let place = Area { x: room.x * 2.0, y: (room.y + high + 14.0) * 2.0, w: room.w * 2.0, h: (room.h - high - 18.0) * 2.0 };
        film.room.h = high;
        let mut sheet = Sheet::new(p, style, letters);
        let rows = fit(letters, &p.lines, (place.w, place.h), 80.0 * style.text, 26.0);
        let y = place.y + (place.h - rows.tall()) / 2.0;
        let ink = sheet.c.ink;
        sheet.rows(&rows, Area { y, ..place }, 800, ink, style.align);
        let part = Area { x: 0.0, y: place.y - 10.0, w: sheet.w, h: place.h + 20.0 };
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
    image::RgbaImage::from_raw(w, h, pixels)
}
