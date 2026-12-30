//! La fotocamera di Android: la apre `Eye.java`, che manda qui ogni immagine.

use crate::{News, Planes};
use kalulu_phone::{Frame, ask, on, watch};
use std::sync::Arc;

pub struct Open;

impl Open {
    pub fn new(tell: impl Fn(News) + Send + Sync + 'static) -> Self {
        let tell = Arc::new(tell);
        let news = tell.clone();
        on("eye", move |what| match what {
            "open" => news(News::Open(false)),
            "torch" => news(News::Open(true)),
            _ => news(News::Failed),
        });
        watch(Some(Box::new(move |f: Frame| {
            let planes = Planes {
                y: f.y, u: f.u, v: f.v,
                width: f.width, height: f.height,
                step: 1, row: f.row,
                chroma_row: f.chroma_row, chroma_step: f.chroma_step, down: 2,
            };
            if let Some(shot) = planes.upright(f.turn, f.mirror) {
                tell(News::Shot(shot));
            }
        })));
        ask("eye-open", "");
        Self
    }

    pub fn torch(&self, on: bool) {
        ask("eye-torch", if on { "1" } else { "" });
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        watch(None);
        on("eye", |_| {});
        ask("eye-close", "");
    }
}
