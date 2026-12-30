//! Le immagini dei generi. YouTube Music dà solo il nome: la copertina è quella della prima playlist
//! che c'è dentro, tenuta da parte per un mese.

use super::*;

const SPACE: &str = "genere";
const KEEP_MS: i64 = 30 * 86_400_000;
/// Tra una pagina e l'altra, per non pesare su YouTube.
const PAUSE: Duration = Duration::from_millis(400);

/// Mette le immagini già trovate.
pub(super) fn dress(data: &Data, items: &mut [Found]) {
    for item in items {
        let id = key(item);
        if let Found::Link(link) = item
            && link.thumbnail.is_none()
        {
            link.thumbnail = data.get(SPACE, &id).ok().flatten();
        }
    }
}

/// Le copertine di una pagina, dalla prima.
fn pictures(page: &yt::Page) -> impl Iterator<Item = String> {
    page.sections.iter().flat_map(|s| &s.items).filter_map(|i| i.thumbnail().map(str::to_owned))
}

impl Engine {
    pub(super) fn load_genres(&self) {
        let (youtube, data) = (self.youtube.clone(), self.data.clone());
        std::thread::spawn(move || {
            let Some(page) = log("generi", youtube.page("FEmusic_moods_and_genres", None)) else { return };
            let mut all: Vec<Found> = page.sections.into_iter().flat_map(|s| s.items).collect();
            dress(&data, &mut all);
            let shown = all.clone();
            on_screen(move |e| e.ui(|app| app.global::<Catalog>().set_genres(e.items(&shown))));
            // Sono decine di pagine da aprire: nell'app minimale i generi restano col loro colore.
            if crate::still() {
                return;
            }
            let mut used: HashSet<String> = all.iter().filter_map(|g| g.thumbnail().map(str::to_owned)).collect();
            for genre in &all {
                let Found::Link(link) = genre else { continue };
                let id = key(genre);
                if matches!(data.get_with_age::<String>(SPACE, &id), Ok(Some((_, age))) if age < KEEP_MS) {
                    continue;
                }
                std::thread::sleep(PAUSE);
                let page = match youtube.page(&link.id, link.params.as_deref()) {
                    Ok(page) => page,
                    Err(e) if e.is_network() => return,
                    Err(_) => continue,
                };
                // Due generi vicini hanno spesso la stessa playlist in cima.
                let new = pictures(&page).find(|p| !used.contains(p)).or_else(|| pictures(&page).next());
                let Some(picture) = new else { continue };
                used.insert(picture.clone());
                log("generi", data.put(SPACE, &id, &picture));
                on_screen(move |e| e.show_genre(&id, &picture));
            }
        });
    }

    fn show_genre(&self, id: &str, picture: &str) {
        self.covers.borrow_mut().ask(picture, self.card_side(), false);
        self.ui(|app| {
            let genres = app.global::<Catalog>().get_genres();
            for i in 0..genres.row_count() {
                if let Some(mut item) = genres.row_data(i).filter(|g| g.song.id == id) {
                    item.song.art = picture.into();
                    (item.song.cover, item.song.sharp) = Default::default();
                    self.paint(&mut item.song);
                    genres.set_row_data(i, item);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_wear_the_pictures_found_before() {
        let data = Data::in_memory().unwrap();
        let link = |p: &str| Found::Link(yt::Link { id: "x".into(), params: Some(p.into()), ..Default::default() });
        let mut all = [link("a"), link("b")];
        data.put(SPACE, &key(&all[1]), &"https://immagine".to_owned()).unwrap();
        dress(&data, &mut all);
        assert_eq!((all[0].thumbnail(), all[1].thumbnail()), (None, Some("https://immagine")));
    }
}
