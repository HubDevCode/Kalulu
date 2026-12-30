//! I codici QR: li trova e li legge `rqrr`, qui gli si dà solo la luce.

use crate::Look;

/// Che cosa c'è scritto nel primo QR che si legge.
pub fn find(look: Look) -> Option<String> {
    if look.width < 21 || look.height < 21 || look.light.len() < look.width * look.height {
        return None;
    }
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(look.width, look.height, |x, y| look.light[y * look.width + x]);
    picture.detect_grids().iter().find_map(|grid| grid.decode().ok()).map(|(_, text)| text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://metrolist.cc/listen?code=ROOM1234";

    /// Un QR girato e un po' in ombra, con `cell` pixel per quadretto.
    fn drawn(cell: f32, turn: f32) -> (Vec<u8>, usize) {
        let code = qrcode::QrCode::new(LINK).unwrap();
        let (cells, colors) = (code.width() as i32, code.to_colors());
        let side = (cells as f32 * cell * 1.7) as usize;
        let (sin, cos) = turn.to_radians().sin_cos();
        let light = (0..side * side).map(|i| {
            let (x, y) = ((i % side) as f32 - side as f32 / 2.0, (i / side) as f32 - side as f32 / 2.0);
            let at = |v: f32| (v / cell + cells as f32 / 2.0).floor() as i32;
            let (column, row) = (at(x * cos + y * sin), at(y * cos - x * sin));
            let within = (0..cells).contains(&column) && (0..cells).contains(&row);
            let dark = within && colors[(row * cells + column) as usize] == qrcode::Color::Dark;
            (if dark { 40 } else { 200 }) + (i % side * 40 / side) as u8
        });
        (light.collect(), side)
    }

    #[test]
    fn at_any_angle_and_size() {
        for (cell, turn) in [(3.0, 0.0), (4.0, 20.0), (8.0, 45.0), (6.0, 180.0)] {
            let (light, side) = drawn(cell, turn);
            assert_eq!(find(Look { light: &light, width: side, height: side }).as_deref(), Some(LINK), "{cell} {turn}");
        }
    }

    #[test]
    fn noise_is_not_a_code() {
        let mut dice = 7u64;
        for _ in 0..40 {
            let light: Vec<u8> = (0..200 * 150).map(|_| {
                dice = dice.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                (dice >> 56) as u8
            }).collect();
            assert_eq!(find(Look { light: &light, width: 200, height: 150 }), None);
        }
        assert_eq!(find(Look { light: &[], width: 200, height: 150 }), None);
    }
}
