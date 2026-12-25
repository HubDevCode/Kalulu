//! Il racconto dell'anno: i conti sugli ascolti, le schede, le scene in tre dimensioni e le immagini da
//! condividere. Non sa niente di finestre: dà i pixel e le scritte, li mette l'app.

pub mod cards;
pub mod lettering;
pub mod motion;
pub mod scenes;
pub mod shapes;
pub mod show;
pub mod sounds;
pub mod space;
pub mod tale;
pub mod tones;

pub use cards::{Area, Card, Enter, Line, spoken};
pub use lettering::{Lettering, han_first};
pub use resvg::usvg::fontdb;
pub use scenes::{Painter, Rabbit};
pub use show::{Frame, Show, still};
pub use space::Picture;
pub use tale::{Diary, Tale};
