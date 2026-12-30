//! Le raccolte che si fanno da sole, con le copertine di Meld, e le copertine scelte da chi usa l'app.

use kalulu_lang::{mark, tr, trf};
use super::*;
use crate::covers::BUILT_IN;

pub(super) const CACHED: &str = "cached";
pub(super) const UPLOADED: &str = "uploaded";
/// Nuovi episodi ed episodi per dopo: i codici sono quelli di YouTube.
pub(super) const NEW_EPISODES: &str = "RDPN";
pub(super) const LATER: &str = "SE";

/// Codice, titolo, spiegazione e copertina.
pub(super) const COLLECTIONS: [(&str, &str, &str, &str); 10] = [
    (LIKED, mark("Liked songs"), mark("Your favorite songs"), "liked"),
    (DOWNLOADED, mark("Downloaded"), mark("Offline songs"), "downloaded"),
    (TOP, mark("My top 100"), mark("Your most played songs"), "top100"),
    (CACHED, mark("Cache"), mark("Songs you've already heard, ready to replay"), "cached"),
    (UPLOADED, mark("Uploaded"), mark("The songs you uploaded to YouTube Music"), "uploaded"),
    (NEW_EPISODES, mark("New episodes"), mark("Automatic playlist"), "podcasts"),
    (LATER, mark("Episodes for later"), mark("Automatic playlist"), "episodes_for_later"),
    (places::RADIO, mark("Radio"), mark("A station for every moment"), "radio"),
    (HISTORY, mark("History"), mark("What you've listened to"), "history"),
    (places::LOCAL, if cfg!(target_os = "android") { mark("Music on this phone") } else { mark("Music on this computer") }, mark("The files you already have"), "local"),
];

/// Il lato più lungo di una copertina scelta: di più non si vede.
const SIDE: u32 = 1200;

pub(super) fn collection(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    let id = id.strip_prefix("VL").unwrap_or(id);
    COLLECTIONS.iter().find(|c| c.0 == id)
}

/// L'indirizzo della copertina di una raccolta.
fn built_in(id: &str) -> Option<String> {
    collection(id).map(|c| format!("{BUILT_IN}{}", c.3))
}

/// Le raccolte come schede: `count` è quanti brani, se si sa.
pub(super) fn special(id: &str, count: Option<usize>) -> Found {
    let (id, title, about, _) = collection(id).copied().unwrap_or((LIKED, "", "", ""));
    Found::Playlist(yt::Playlist {
        id: id.into(),
        title: title.into(),
        thumbnail: built_in(id),
        subtitle: Some(match count {
            Some(n) => format!("{} · {}", tr(about), lists::quantity(n)),
            None => tr(about).into(),
        }),
        ..Default::default()
    })
}

/// La scheda di una raccolta per le schermate, dal nome della sua copertina.
pub(super) fn sample(cover: &str) -> Item {
    let (id, title, about, _) = COLLECTIONS.iter().find(|c| c.3 == cover).copied().unwrap_or((LIKED, "", "", ""));
    let (tint, shade) = colors(id);
    Item { kind: Kind::Playlist, song: Song { id: id.into(), title: tr(title).into(), artist: trf!("{about} · 87 songs", about = tr(about)).into(), art: format!("{BUILT_IN}{cover}").into(), tint, shade, ..Default::default() } }
}

impl Engine {
    /// La copertina da mostrare: quella scelta, quella della raccolta o quella di YouTube.
    pub(super) fn art_of(&self, found: &Found) -> Option<String> {
        if let Found::Playlist(p) = found {
            return self.own_cover(&p.id).or_else(|| built_in(&p.id)).or_else(|| p.thumbnail.clone());
        }
        found.thumbnail().map(Into::into)
    }

    /// La copertina scelta da chi usa l'app, se il file c'è ancora.
    pub(super) fn own_cover(&self, id: &str) -> Option<String> {
        self.saved.borrow().library.covers.get(id).filter(|path| std::path::Path::new(path).is_file()).cloned()
    }

    pub(super) fn can_cover(place: &Place) -> bool {
        matches!(place, Place::Here(Found::Playlist(_)) | Place::Spotify(..))
    }

    /// Chiede un'immagine e la mette al posto della copertina.
    pub(super) fn choose_cover(&self, id: String) {
        let folder = data_folder().join("copertine-scelte");
        work(
            move || {
                let path = crate::FileDialog::new().set_title(tr("Choose the cover")).add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp"]).pick_file()?;
                Some(keep(&path, &folder).map(|file| (id, file)))
            },
            |e, chosen| match chosen {
                Some(Ok((id, file))) => {
                    e.use_cover(&id, Some(file));
                    e.toast_with(tr("Cover changed"), tr("Put the old one back"), move |e| e.use_cover(&id, None));
                }
                Some(Err(why)) => {
                    eprintln!("cover: {why}");
                    e.toast(tr("Couldn't read this image"));
                }
                None => {}
            },
        );
    }

    /// `None` rimette quella originale.
    pub(super) fn use_cover(&self, id: &str, file: Option<PathBuf>) {
        let old = {
            let covers = &mut self.saved.borrow_mut().library.covers;
            match file {
                Some(file) => covers.insert(id.into(), file.to_string_lossy().into_owned()),
                None => covers.remove(id),
            }
        };
        if let Some(old) = old {
            std::fs::remove_file(old).ok();
        }
        self.save_settings();
        self.refresh_prefs();
        self.show_cells();
        self.home.contents_changed();
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let open = nav.get_item();
            if open.song.id == id {
                let item = self.dressed(&open);
                self.forget_portrait();
                self.show_hero(Some(&item.song.art));
                nav.set_item(item);
            }
        });
    }

    /// La scheda con la sua copertina: chi apre una pagina fissa non la sa.
    pub(super) fn dressed(&self, item: &Item) -> Item {
        let mut item = item.clone();
        let art = match self.place(&item) {
            Place::Here(found @ Found::Playlist(_)) => self.art_of(&found),
            Place::Spotify(_, card) => self.own_cover(&item.song.id).or(card.image),
            _ => None,
        };
        if let Some(art) = art
            && art != item.song.art.as_str()
        {
            self.covers.borrow_mut().ask(&art, self.card_side(), true);
            (item.song.art, item.song.cover, item.song.sharp) = (art.into(), Default::default(), Default::default());
            self.paint(&mut item.song);
        }
        item
    }
}

/// I brani già sentiti, dall'ultimo. Di quelli che non si conoscono resta il titolo del file.
pub(super) fn cached(data: &Data, cache: &AudioCache) -> Vec<yt::Song> {
    let known = |id: String| {
        if let Ok(Some(song)) = data.song(&id) {
            return Some(song.song);
        }
        let meta = cache.meta(&id)?;
        let artists = vec![yt::ArtistRef { id: None, name: meta.author }];
        let thumbnail = Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"));
        Some(yt::Song { id, title: meta.title, artists, thumbnail, duration: Some((meta.duration_ms / 1000) as u32), ..Default::default() })
    };
    cache.ids().into_iter().filter_map(known).collect()
}

/// Copia l'immagine tra le cose dell'app: l'originale si può spostare o cancellare.
fn keep(path: &std::path::Path, folder: &std::path::Path) -> Result<PathBuf, String> {
    let picture = image::open(path).map_err(|e| e.to_string())?;
    let picture = if picture.width().max(picture.height()) > SIDE { picture.thumbnail(SIDE, SIDE) } else { picture };
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    // Un nome nuovo ogni volta: le copertine già lette si ricordano per nome.
    let file = folder.join(format!("{}.jpg", kalulu_data::now_ms()));
    picture.into_rgb8().save(&file).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_collection_has_its_picture() {
        for (id, title, about, _) in COLLECTIONS {
            let Found::Playlist(p) = special(id, Some(3)) else { panic!() };
            assert!(!title.is_empty() && p.subtitle.unwrap().starts_with(about));
            let bytes = crate::covers::built_in(p.thumbnail.as_deref().unwrap()).unwrap_or_else(|| panic!("{id}"));
            assert_eq!(image::load_from_memory(bytes).unwrap().width(), 512, "{id}");
        }
        assert!(collection("VLSE").is_some() && collection("PLx").is_none());
    }

    #[test]
    fn a_chosen_picture_is_copied_and_made_smaller() {
        let folder = std::env::temp_dir().join(format!("kalulu-copertina-scelta-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let source = folder.join("a.png");
        image::RgbaImage::from_pixel(2400, 1200, image::Rgba([200, 10, 10, 255])).save(&source).unwrap();
        let kept = keep(&source, &folder.join("scelte")).unwrap();
        assert_eq!(image::image_dimensions(&kept).unwrap(), (1200, 600));
        assert!(keep(&folder.join("manca.png"), &folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
