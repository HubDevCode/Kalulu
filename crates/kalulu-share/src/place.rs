//! Dove stanno i pezzi: ogni stile ha il suo posto per ognuno, e chi condivide può spostarlo.

use crate::Style;
use crate::sheet::Area;
use kalulu_lang::mark;
use serde::{Deserialize, Serialize};

/// Ciò che si può spostare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Il foglio con tutto quello che ci sta sopra.
    Card,
    Cover,
    Words,
    Names,
    Sign,
    Code,
    Bar,
}

/// I nomi, nell'ordine di [`Piece`].
pub const PIECES: [&str; 7] = [mark("Card"), mark("Cover"), mark("Phrase"), mark("Title and artist"), mark("Signature"), mark("Code"), mark("Song bar")];

/// Il posto scelto: 0 è un bordo dello spazio sicuro, 1 l'altro, 0,5 il centro. Oltre si va verso i bordi veri.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    /// Falso: il posto lo decide lo stile.
    pub moved: bool,
    pub x: f32,
    pub y: f32,
    /// Quanto è più grande di com'è nello stile.
    pub size: f32,
}

impl Default for Spot {
    fn default() -> Self {
        Self { moved: false, x: 0.5, y: 0.5, size: 1.0 }
    }
}

/// Un pezzo disegnato: il centro e le misure, in parti della pagina.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub piece: Piece,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Lo spazio dove i pezzi stanno bene. Sulle storie i bordi alti e bassi li copre l'app che le mostra.
pub(crate) fn safe(style: &Style) -> Area {
    let (w, h) = style.points();
    let (side, top, low) = match style.format {
        0 => (72.0, 62.0, 58.0),
        2 => (76.0, 70.0, 64.0),
        _ => (84.0, 170.0, 190.0),
    };
    Area { x: side, y: top, w: w - side * 2.0, h: h - top - low }
}

/// Quanto può camminare un pezzo largo `long` in uno spazio largo `room`.
fn free(room: f32, long: f32) -> f32 {
    (room - long).max(60.0)
}

/// Il centro e la grandezza di un pezzo che di suo starebbe in `b`. `grow` è quanto può crescere da solo.
pub(crate) fn settle(style: &Style, piece: Piece, b: Area, grow: f32) -> ((f32, f32), f32) {
    let spot = style.spots[piece as usize];
    let size = grow * if piece == Piece::Words { 1.0 } else { spot.size.clamp(0.3, 3.0) };
    if !spot.moved {
        return (b.middle(), size);
    }
    let (page, room) = (style.points(), safe(style));
    let at = |part: f32, long: f32, from: f32, room: f32, page: f32| {
        let middle = from + room / 2.0 + (part - 0.5) * free(room, long);
        // Ciò che ci sta non esce dalla pagina.
        let edge = 16.0 + long / 2.0;
        if edge * 2.0 < page { middle.clamp(edge, page - edge) } else { middle.clamp(0.0, page) }
    };
    ((at(spot.x, b.w * size, room.x, room.w, page.0), at(spot.y, b.h * size, room.y, room.h, page.1)), size)
}

/// Il posto da scegliere perché il centro del pezzo stia in `to`, in parti della pagina.
pub fn spot_for(style: &Style, placed: &Placed, to: (f32, f32)) -> Spot {
    let (page, room) = (style.points(), safe(style));
    let part = |to: f32, long: f32, from: f32, room: f32, page: f32| 0.5 + (to * page - from - room / 2.0) / free(room, long * page);
    Spot { moved: true, x: part(to.0, placed.w, room.x, room.w, page.0), y: part(to.1, placed.h, room.y, room.h, page.1), size: style.spots[placed.piece as usize].size }
}

/// Dove finirebbe il centro di un pezzo già disegnato, col posto che ha adesso in `style`.
pub fn resting(style: &Style, placed: &Placed) -> (f32, f32) {
    let page = style.points();
    let b = Area { x: (placed.x - placed.w / 2.0) * page.0, y: (placed.y - placed.h / 2.0) * page.1, w: placed.w * page.0, h: placed.h * page.1 };
    let mut still = style.clone();
    still.spots[placed.piece as usize].size = 1.0;
    let (at, _) = settle(&still, placed.piece, b, 1.0);
    (at.0 / page.0, at.1 / page.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_goes_where_the_finger_leaves_it() {
        for format in 0..3 {
            let mut style = Style { format, ..Default::default() };
            let placed = Placed { piece: Piece::Cover, x: 0.5, y: 0.3, w: 0.4, h: 0.2 };
            for to in [(0.3, 0.25), (0.5, 0.5), (0.72, 0.8)] {
                style.spots[Piece::Cover as usize] = spot_for(&style, &placed, to);
                let at = resting(&style, &placed);
                assert!((at.0 - to.0).abs() < 0.001 && (at.1 - to.1).abs() < 0.001, "{at:?} {to:?}");
            }
            // Fuori non ci va.
            style.spots[Piece::Cover as usize] = spot_for(&style, &placed, (1.4, -0.2));
            let at = resting(&style, &placed);
            assert!(at.0 + 0.2 <= 1.0 && at.1 - 0.1 >= 0.0, "{at:?}");
        }
    }

    #[test]
    fn left_to_itself_nothing_moves() {
        let b = Area { x: 100.0, y: 200.0, w: 300.0, h: 100.0 };
        assert_eq!(settle(&Style::default(), Piece::Names, b, 1.0), (b.middle(), 1.0));
    }
}
