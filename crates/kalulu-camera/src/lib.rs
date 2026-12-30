//! Le immagini della fotocamera, già dritte: una copia a colori da mostrare e la sola luce da leggere.
//! Su Android passa da Camera2, su Linux da V4L2. Su Windows per ora non c'è: si sceglie un'immagine.

#[cfg(any(target_os = "android", target_os = "ios"))]
#[path = "phone.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod system;
#[cfg(not(any(target_os = "android", target_os = "ios", target_os = "linux")))]
mod system {
    pub struct Open;

    impl Open {
        pub fn new(tell: impl Fn(super::News) + Send + Sync + 'static) -> Self {
            tell(super::News::Failed);
            Self
        }

        pub fn torch(&self, _: bool) {}
    }
}

/// Un'immagine: `light` ha un byte per punto, `colour` tre.
pub struct Shot {
    pub width: usize,
    pub height: usize,
    pub light: Vec<u8>,
    pub colour: Vec<u8>,
}

pub enum News {
    /// Si è aperta; vero se si può accendere la luce.
    Open(bool),
    Shot(Shot),
    /// Non c'è, o la sta usando un altro programma.
    Failed,
}

/// La fotocamera resta accesa finché c'è questo.
pub struct Camera(system::Open);

impl Camera {
    /// `tell` viene chiamata da un altro thread, un'immagine dopo l'altra.
    pub fn open(tell: impl Fn(News) + Send + Sync + 'static) -> Self {
        Self(system::Open::new(tell))
    }

    pub fn torch(&self, on: bool) {
        self.0.torch(on);
    }
}

/// Un'immagine come la danno le fotocamere: la luce di ogni punto, e i due colori ogni due punti per lato
/// (`down` è 1 se li danno a ogni riga). `row` e `chroma_row` sono i byte di una riga, `chroma_step` quelli tra
/// un colore e il prossimo.
#[cfg_attr(not(any(target_os = "android", target_os = "ios", target_os = "linux", test)), allow(dead_code))]
struct Planes<'a> {
    y: &'a [u8],
    u: &'a [u8],
    v: &'a [u8],
    width: usize,
    height: usize,
    step: usize,
    row: usize,
    chroma_row: usize,
    chroma_step: usize,
    down: usize,
}

#[cfg_attr(not(any(target_os = "android", target_os = "ios", target_os = "linux", test)), allow(dead_code))]
impl Planes<'_> {
    /// Raddrizza l'immagine girandola in senso orario di `turn` gradi. Con `mirror` i colori escono allo
    /// specchio, come ci si aspetta da una fotocamera che guarda chi la usa; la luce mai, sennò non si legge.
    /// `None` se la fotocamera ha dato meno byte di quelli che dice.
    fn upright(&self, turn: i32, mirror: bool) -> Option<Shot> {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 {
            return None;
        }
        let last = |row: usize, step: usize, x: usize, y: usize| y * row + x * step;
        let (cx, cy) = ((w - 1) / 2, (h - 1) / self.down);
        let chroma = last(self.chroma_row, self.chroma_step, cx, cy);
        if last(self.row, self.step, w - 1, h - 1) >= self.y.len() || chroma >= self.u.len() || chroma >= self.v.len() {
            return None;
        }
        let turn = turn.rem_euclid(360) / 90;
        let (width, height) = if turn % 2 == 0 { (w, h) } else { (h, w) };
        let mut light = Vec::with_capacity(width * height);
        let mut colour = vec![0; width * height * 3];
        for (y, line) in colour.chunks_exact_mut(width * 3).enumerate() {
            for x in 0..width {
                let (sx, sy) = match turn {
                    0 => (x, y),
                    1 => (y, h - 1 - x),
                    2 => (w - 1 - x, h - 1 - y),
                    _ => (w - 1 - y, x),
                };
                let bright = self.y[last(self.row, self.step, sx, sy)];
                light.push(bright);
                let at = last(self.chroma_row, self.chroma_step, sx / 2, sy / self.down);
                let (l, u, v) = (i32::from(bright) << 8, i32::from(self.u[at]) - 128, i32::from(self.v[at]) - 128);
                let to = if mirror { width - 1 - x } else { x } * 3;
                line[to] = ((l + 359 * v) >> 8).clamp(0, 255) as u8;
                line[to + 1] = ((l - 88 * u - 183 * v) >> 8).clamp(0, 255) as u8;
                line[to + 2] = ((l + 454 * u) >> 8).clamp(0, 255) as u8;
            }
        }
        Some(Shot { width, height, light, colour })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turned_and_mirrored() {
        // Quattro per due, grigia, luce da 0 a 7.
        let y: Vec<u8> = (0..8).collect();
        let grey = [128; 2];
        let planes = |y| Planes { y, u: &grey, v: &grey, width: 4, height: 2, step: 1, row: 4, chroma_row: 2, chroma_step: 1, down: 2 };
        let light = |turn| planes(&y).upright(turn, false).map(|s| ((s.width, s.height), s.light)).unwrap();
        assert_eq!(light(0), ((4, 2), vec![0, 1, 2, 3, 4, 5, 6, 7]));
        assert_eq!(light(90), ((2, 4), vec![4, 0, 5, 1, 6, 2, 7, 3]));
        assert_eq!(light(180), ((4, 2), vec![7, 6, 5, 4, 3, 2, 1, 0]));
        assert_eq!(light(-90), light(270));
        assert_eq!(light(270), ((2, 4), vec![3, 7, 2, 6, 1, 5, 0, 4]));
        let shot = planes(&y).upright(0, true).unwrap();
        assert_eq!((shot.light[0], shot.colour[0], shot.colour[9]), (0, 3, 0));
        assert!(planes(&y[..7]).upright(0, false).is_none(), "mancano byte");
    }

    #[test]
    fn colours() {
        let red = Planes { y: &[76; 4], u: &[85], v: &[255], width: 2, height: 2, step: 1, row: 2, chroma_row: 1, chroma_step: 1, down: 2 }.upright(0, false).unwrap();
        assert!(red.colour[0] > 250 && red.colour[1] < 5 && red.colour[2] < 5, "{:?}", &red.colour[..3]);
    }
}
