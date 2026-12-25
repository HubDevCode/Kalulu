//! La firma: la scritta KALULU, che è il disegno dell'app e non un carattere, e una delle sue icone.

use kalulu_lang::mark;
use kalulu_wrapped::space::Color;
use std::sync::{Arc, OnceLock};

/// Le icone dell'app: il nome dell'ingresso nel manifesto e quello da leggere. La prima è quella di serie.
pub const ICONS: [(&str, &str); 10] = [
    ("natale", mark("Default (Christmas)")),
    ("ritratto", mark("Portrait")),
    ("fedele", mark("Faithful")),
    ("cuffie", mark("Headphones")),
    ("equalizzatore", mark("Equalizer")),
    ("biscotto", mark("Cookie")),
    ("kappa", "Kappa"),
    ("nota", mark("Note")),
    ("primopiano", mark("Close-up")),
    ("classica", mark("Classic")),
];

macro_rules! icon {
    ($name:literal) => {
        include_bytes!(concat!("../../kalulu-app/assets/app-icons/", $name, ".png"))
    };
}

/// L'icona da mostrare tra quelle da scegliere.
pub fn small(name: &str) -> image::RgbaImage {
    let icon = image::load_from_memory(&icon(name)).map(image::DynamicImage::into_rgba8).unwrap_or_default();
    image::imageops::thumbnail(&icon, 120, 120)
}

/// Nello stesso ordine di [`ICONS`].
const DRAWN: [&[u8]; 10] = [
    icon!("natale"),
    icon!("ritratto"),
    icon!("fedele"),
    icon!("cuffie"),
    icon!("equalizzatore"),
    icon!("biscotto"),
    icon!("kappa"),
    icon!("nota"),
    icon!("primopiano"),
    icon!("classica"),
];

/// Quante volte è più larga che alta la scritta.
pub const LOGO_WIDE: f32 = 237.0 / 33.0;

/// Il file dell'icona; un nome sconosciuto dà quella di serie.
pub fn icon(name: &str) -> Arc<Vec<u8>> {
    let at = ICONS.iter().position(|i| i.0 == name).unwrap_or(0);
    Arc::new(DRAWN[at].to_vec())
}

/// La forma della scritta, quattro volte più grande del disegno e coi bordi netti anche in grande.
fn mask() -> &'static image::GrayImage {
    static MASK: OnceLock<image::GrayImage> = OnceLock::new();
    MASK.get_or_init(|| {
        let drawn = image::load_from_memory(include_bytes!("../../kalulu-app/assets/logo.png")).expect("il logo è un PNG").into_rgba8();
        let alpha = image::GrayImage::from_fn(drawn.width(), drawn.height(), |x, y| image::Luma([drawn.get_pixel(x, y)[3]]));
        let mut big = image::imageops::resize(&alpha, drawn.width() * 4, drawn.height() * 4, image::imageops::FilterType::CatmullRom);
        // Ingrandendo il bordo si sfuma su quattro pixel: lo si riporta a uno e mezzo.
        big.pixels_mut().for_each(|p| p[0] = ((f32::from(p[0]) - 127.5) * 2.6 + 127.5).clamp(0.0, 255.0) as u8);
        big
    })
}

/// La scritta di un colore.
pub fn logo(ink: Color) -> image::RgbaImage {
    let mask = mask();
    image::RgbaImage::from_fn(mask.width(), mask.height(), |x, y| image::Rgba([ink[0], ink[1], ink[2], mask.get_pixel(x, y)[0]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signature_is_the_drawing_of_the_app() {
        let red = logo([200, 10, 20]);
        assert_eq!((red.width(), red.height()), (948, 132));
        let full = red.pixels().filter(|p| p[3] > 200).count() as f32 / (948.0 * 132.0);
        assert!((0.4..0.75).contains(&full), "{full}");
        assert!(red.pixels().all(|p| p.0[..3] == [200, 10, 20]));
        for (i, (name, _)) in ICONS.iter().enumerate() {
            assert!(image::load_from_memory(&icon(name)).is_ok_and(|p| p.width() == 168));
            assert_eq!(*icon(name), DRAWN[i]);
        }
        assert_eq!(icon("boh"), icon("natale"));
    }
}
