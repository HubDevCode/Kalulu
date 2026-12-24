//! La lista aperta: ordine, ricerca e scelta di più brani insieme. E la finestra piccola.

use super::*;
use kalulu_spotify::model::Track;

/// Il codice con cui il menu parla dei brani scelti.
pub(super) const KEY: &str = "scelti";
const MINI: (f32, f32) = (440.0, 140.0);

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) struct Order {
    /// 0 com'è, 1 titolo, 2 artista, 3 durata.
    by: i32,
    reverse: bool,
}

pub(super) fn connect(app: &App) {
    let catalog = app.global::<Catalog>();
    catalog.on_arrange(|| {
        with(|e| {
            e.ui(|app| {
                let catalog = app.global::<Catalog>();
                let mut o = e.opened.borrow_mut();
                o.query = catalog.get_query().trim().to_lowercase();
                o.sort = Order { by: catalog.get_sort(), reverse: catalog.get_reverse() };
                o.shown = STEP;
            });
            e.show_songs();
        })
    });
    catalog.on_is_picked(|id, _| {
        let mut picked = false;
        with(|e| picked = e.chosen.borrow().contains(id.as_str()));
        picked
    });
    catalog.on_pick(|id| {
        with(|e| {
            let id = id.to_string();
            let mut chosen = e.chosen.borrow_mut();
            if !chosen.remove(&id) {
                chosen.insert(id);
            }
            drop(chosen);
            e.show_chosen();
        })
    });
    catalog.on_pick_all(|| {
        with(|e| {
            let o = e.opened.borrow();
            let (tracks, songs) = o.seen();
            let ids = tracks.iter().map(|t| e.track(&o.tracks[*t]).id.to_string());
            e.chosen.replace(ids.chain(songs.iter().map(|s| o.songs[*s].id.clone())).collect());
            e.show_chosen();
        })
    });
    catalog.on_pick_none(|| {
        with(|e| {
            e.chosen.borrow_mut().clear();
            e.show_chosen();
        })
    });
    catalog.on_picked_to_playlist(|| {
        with(|e| {
            e.speak_of_chosen();
            e.ui(|app| app.global::<Nav>().set_dialog(Dialog::Playlist));
        })
    });
    catalog.on_act_picked(|action| with(|e| e.act_chosen(action)));

    app.global::<Nav>().on_mini(|small| {
        with(|e| {
            e.ui(|app| {
                let window = app.window();
                if small {
                    e.big.set(window.size());
                    window.set_size(slint::LogicalSize::new(MINI.0, MINI.1));
                } else if e.big.get().height > 0 {
                    window.set_size(e.big.get());
                } else {
                    window.set_size(slint::LogicalSize::new(1440.0, 900.0));
                }
            })
        })
    });
    let lyrics = app.global::<Lyrics>();
    lyrics.on_copy_verses(|| {
        with(|e| {
            let mut text = String::new();
            e.ui(|app| {
                let lyrics = app.global::<Lyrics>();
                let (from, count) = (lyrics.get_from().max(0) as usize, lyrics.get_count().max(0) as usize);
                let rows: Vec<String> = lyrics.get_verses().iter().skip(from).take(count).map(|v| v.text.to_string()).collect();
                let song = app.global::<Player>().get_song();
                text = format!("{}\n\n{} · {}", rows.join("\n"), song.title, song.artist);
            });
            e.copy(&text, "Parole copiate");
        })
    });
    lyrics.on_save_card(|x, y, width, height| with(|e| e.save_card([x, y, width, height])));
}

/// I posti di `all` nell'ordine voluto; `key` dà titolo, artista e secondi.
fn arranged<T>(all: &[T], order: Order, key: impl Fn(&T) -> (String, String, u32)) -> Vec<usize> {
    let mut places: Vec<usize> = (0..all.len()).collect();
    if order.by > 0 {
        places.sort_by_cached_key(|i| {
            let (title, artist, seconds) = key(&all[*i]);
            let (title, artist) = (title.to_lowercase(), artist.to_lowercase());
            match order.by {
                1 => (title, artist, 0),
                2 => (artist, title, 0),
                _ => (String::new(), String::new(), seconds),
            }
        });
    }
    if order.reverse {
        places.reverse();
    }
    places
}

fn track_key(t: &Track) -> (String, String, u32) {
    let artists: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
    (t.name.clone(), artists.join(", "), (t.duration_ms / 1000) as u32)
}

fn song_key(s: &yt::Song) -> (String, String, u32) {
    (s.title.clone(), s.artist_names(), s.duration.unwrap_or(0))
}

impl Opened {
    /// Brani di Spotify e di qui nell'ordine scelto, anche quelli che la ricerca nasconde.
    fn ordered(&self) -> (Vec<usize>, Vec<usize>) {
        (arranged(&self.tracks, self.sort, track_key), arranged(&self.songs, self.sort, song_key))
    }

    /// Solo quelli che si vedono.
    fn seen(&self) -> (Vec<usize>, Vec<usize>) {
        let (mut tracks, mut songs) = self.ordered();
        if !self.query.is_empty() {
            let has = |(title, artist, _): (String, String, u32)| {
                let all = format!("{title} {artist}").to_lowercase();
                self.query.split_whitespace().all(|word| all.contains(word))
            };
            tracks.retain(|i| has(track_key(&self.tracks[*i])));
            songs.retain(|i| has(song_key(&self.songs[*i])));
        }
        (tracks, songs)
    }
}

impl Engine {
    /// Una pagina nuova si guarda com'è.
    pub(super) fn forget_order(&self) {
        self.chosen.borrow_mut().clear();
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_query(SharedString::new());
            catalog.set_sort(0);
            catalog.set_reverse(false);
            catalog.set_picking(false);
            catalog.set_own(self.opened.borrow().place.as_ref().is_some_and(|p| self.own_playlist(p).is_some()));
        });
        self.show_chosen();
    }

    /// Prima i brani di Spotify, poi quelli aggiunti da qui.
    pub(super) fn show_songs(&self) {
        let o = self.opened.borrow();
        let (tracks, songs) = o.seen();
        let total = tracks.len() + songs.len();
        let shown = o.shown.min(total);
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            let own = &songs[..shown.saturating_sub(tracks.len())];
            own.iter().for_each(|i| self.ask(&o.songs[*i]));
            let tracks = tracks.iter().take(shown).map(|i| self.track(&o.tracks[*i]));
            catalog.set_songs(list(tracks.chain(own.iter().map(|i| self.song(&o.songs[*i]))).collect()));
            catalog.set_has_more(shown < total);
        });
    }

    /// Parte dal brano toccato e tiene in coda tutta la lista, nell'ordine in cui la si vede.
    pub(super) fn play_opened(&self, at: usize) {
        let o = self.opened.borrow();
        let ((seen_tracks, seen_songs), (tracks, songs)) = (o.seen(), o.ordered());
        let own: Vec<yt::Song> = songs.iter().map(|i| o.songs[*i].clone()).collect();
        if let (Some(chosen), Some(Place::Spotify(source, card))) = (seen_tracks.get(at), &o.place) {
            let start = tracks.iter().position(|i| i == chosen).unwrap_or(0);
            let tracks = tracks.iter().map(|i| o.tracks[*i].clone()).collect();
            let c = Contents { tracks, songs: own, unfinished: o.unfinished, ..Default::default() };
            return self.play_spotify(source, &card.name, c, start);
        }
        if let Some(chosen) = seen_songs.get(at - seen_tracks.len().min(at)) {
            let start = songs.iter().position(|i| i == chosen).unwrap_or(0);
            self.player.play(own, start, o.more.clone());
        }
    }

    fn show_chosen(&self) {
        self.ui(|app| {
            let catalog = app.global::<Catalog>();
            catalog.set_picked(self.chosen.borrow().len() as i32);
            catalog.set_picks_made(catalog.get_picks_made().wrapping_add(1));
        });
    }

    /// I brani scelti, nell'ordine della lista.
    pub(super) fn gather_chosen(self: &Rc<Self>, done: impl FnOnce(&Rc<Engine>, Vec<yt::Song>) + Send + 'static) {
        let o = self.opened.borrow();
        let chosen = self.chosen.borrow();
        let (tracks, songs) = o.ordered();
        let tracks: Vec<Track> = tracks.iter().map(|i| &o.tracks[*i]).filter(|t| chosen.contains(self.track(t).id.as_str())).cloned().collect();
        let songs: Vec<yt::Song> = songs.iter().map(|i| &o.songs[*i]).filter(|s| chosen.contains(&s.id)).cloned().collect();
        drop((o, chosen));
        if tracks.is_empty() {
            return done(self, songs);
        }
        let reader = self.reader.clone();
        work(
            move || {
                let found = tracks.into_iter().filter_map(|t| reader.all_songs(&Place::Track(t)).ok());
                found.flatten().chain(songs).collect::<Vec<_>>()
            },
            |e, songs| if songs.is_empty() { e.toast("Su YouTube Music non li trovo") } else { done(e, songs) },
        );
    }

    /// Da qui il menu e le playlist lavorano sui brani scelti.
    fn speak_of_chosen(&self) {
        let song = Song { id: KEY.into(), title: lists::quantity(self.chosen.borrow().len()).into(), ..Default::default() };
        self.ui(|app| app.global::<Nav>().set_subject(Item { kind: Kind::Playlist, song }));
        self.menu_opened();
    }

    fn act_chosen(self: &Rc<Self>, action: Action) {
        match action {
            Action::Like => self.gather_chosen(|e, songs| {
                for song in songs.iter().filter(|s| !e.data.is_liked(&s.id).unwrap_or(false)) {
                    log("mi piace", e.votes.set_liked(song, true));
                }
                e.load_library();
                e.toast("Aggiunti ai brani che ti piacciono");
            }),
            Action::Download => self.gather_chosen(|e, songs| {
                e.downloads.add(&songs);
                e.toast(&format!("Scarico {}", lists::quantity(songs.len())));
            }),
            Action::Remove => self.remove_chosen(),
            _ => {
                self.speak_of_chosen();
                self.act(action);
            }
        }
        self.chosen.borrow_mut().clear();
        self.show_chosen();
        self.ui(|app| app.global::<Catalog>().set_picking(false));
    }

    fn remove_chosen(self: &Rc<Self>) {
        let Some(playlist) = self.opened.borrow().place.as_ref().and_then(|p| self.own_playlist(p)) else { return };
        let chosen = self.chosen.borrow().clone();
        let entries = self.data.playlist_songs(&playlist).unwrap_or_default();
        let (ids, songs): (Vec<_>, Vec<_>) =
            entries.into_iter().filter(|e| chosen.contains(&e.song.id)).map(|e| (e.entry, e.song)).unzip();
        log("playlist", self.data.remove_from_playlist(&playlist, &ids));
        self.playlists_changed();
        self.reopen();
        self.toast_with(&format!("Tolti {}", lists::quantity(songs.len())), "Annulla", move |e| {
            log("playlist", e.data.add_to_playlist(&playlist, &songs, false));
            e.playlists_changed();
            e.reopen();
        });
    }

    /// Salva come immagine il riquadro delle parole, preso dalla finestra così com'è disegnato.
    fn save_card(&self, place: [f32; 4]) {
        let Some(app) = self.app.upgrade() else { return };
        let window = app.window();
        let shot = match window.take_snapshot() {
            Ok(shot) => shot,
            Err(e) => return self.toast(&format!("Non riesco a fare l'immagine: {e}")),
        };
        let scale = window.scale_factor();
        let [x, y, width, height] = place.map(|v| (v.max(0.0) * scale).round() as u32);
        let Some(all) = image::RgbaImage::from_raw(shot.width(), shot.height(), shot.as_bytes().to_vec()) else { return };
        let mut card = image::imageops::crop_imm(&all, x, y, width, height).to_image();
        round_corners(&mut card, 28.0 * scale);
        let name = format!("{}.png", app.global::<Player>().get_song().title.replace('/', "-"));
        work(
            move || {
                let path = rfd::FileDialog::new().set_title("Salva l'immagine").set_file_name(name).save_file()?;
                Some(card.save_with_format(path, image::ImageFormat::Png).map_err(|e| e.to_string()))
            },
            |e, saved| match saved {
                Some(Ok(())) => {
                    e.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
                    e.toast("Immagine salvata");
                }
                Some(Err(why)) => e.toast(&format!("Non riesco a salvarla: {why}")),
                None => {}
            },
        );
    }
}

fn round_corners(image: &mut image::RgbaImage, radius: f32) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let out = |at: f32, size: f32| (radius - at).max(at - (size - radius)).max(0.0);
        let inside = (radius + 0.5 - out(x, width).hypot(out(y, height))).clamp(0.0, 1.0);
        pixel[3] = (f32::from(pixel[3]) * inside) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, seconds: u32) -> yt::Song {
        yt::Song { id: id.into(), title: title.into(), duration: Some(seconds), ..Default::default() }
    }

    #[test]
    fn a_search_hides_songs_without_losing_their_place() {
        let mut o = Opened { songs: vec![song("a", "Zeta", 10), song("b", "alfa", 30), song("c", "Beta", 20)], ..Default::default() };
        assert_eq!(o.seen().1, [0, 1, 2]);
        o.sort = Order { by: 1, reverse: false };
        assert_eq!(o.seen().1, [1, 2, 0]);
        o.sort = Order { by: 3, reverse: true };
        assert_eq!(o.seen().1, [1, 2, 0]);
        o.query = "eta".into();
        assert_eq!((o.seen().1, o.ordered().1), (vec![2, 0], vec![1, 2, 0]));
    }

    #[test]
    fn cards_have_round_corners() {
        let mut card = image::RgbaImage::from_pixel(60, 40, image::Rgba([9, 9, 9, 255]));
        round_corners(&mut card, 12.0);
        assert_eq!((card.get_pixel(0, 0)[3], card.get_pixel(30, 0)[3], card.get_pixel(30, 20)[3]), (0, 255, 255));
    }
}
