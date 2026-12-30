//! Menu, playlist, coda, scarichi e avvisi.

use kalulu_lang::{tr, trf};
use super::*;
use kalulu_core::{Duplicates, PlaylistError, Playlists, Undo as Change};
use kalulu_files::downloads::State as Kept;
use kalulu_home::filter::{self, Hidden};

pub(super) type Undo = Box<dyn FnOnce(&Rc<Engine>)>;

pub(super) fn connect(app: &App) {
    let (player, nav, lists) = (app.global::<Player>(), app.global::<Nav>(), app.global::<Lists>());
    player.on_jump(|by| {
        with(|e| {
            let at = e.position();
            let to = at.ms.saturating_add_signed(i64::from(by) * 1000).min(at.duration_ms);
            e.deck.seek(to);
        })
    });
    player.on_move(|from, to| with(|e| e.deck.move_song(from.max(0) as usize, to.max(0) as usize)));
    player.on_remove(|at| {
        with(|e| {
            if e.deck.remove_elsewhere(at.max(0) as usize) {
                return;
            }
            let removed = e.player.remove(vec![at.max(0) as usize]);
            e.toast_with(tr("Removed from the queue"), tr("Undo"), move |e| {
                if let Ok(removal) = removed.recv_timeout(Duration::from_secs(1)) {
                    e.player.restore(removal);
                }
            });
        })
    });
    player.on_close(|| with(|e| e.deck.close()));
    player.on_clear(|| with(|e| e.deck.clear_upcoming()));

    nav.on_menu_opened(|| with(|e| e.menu_opened()));
    nav.on_act(|action| with(|e| e.act(action)));
    nav.on_undo(|| {
        with(|e| {
            let undo = e.undo.take();
            if let Some(undo) = undo {
                undo(e);
            }
        })
    });

    lists.on_add_to(|id| with(|e| e.add_to(&id)));
    lists.on_create(|name| {
        with(|e| {
            let name = name.trim().to_owned();
            if let (false, Some(item)) = (name.is_empty(), e.subject()) {
                e.gather(&item, move |e, songs| e.create_playlist(name, songs));
            }
        })
    });
    lists.on_rename(|name| with(|e| e.rename(name.trim())));
    lists.on_play(|at| {
        with(|e| {
            let songs = e.data.downloaded_songs(Sort::Added).unwrap_or_default();
            e.deck.play(songs.into_iter().map(|s| s.song).collect(), at.max(0) as usize, None);
        })
    });
    lists.on_cancel(|id| with(|e| e.downloads.remove(&id)));
    lists.on_retry(|| with(|e| e.downloads.retry(None)));
    lists.on_pause(|| {
        with(|e| {
            e.ui(|app| {
                let lists = app.global::<Lists>();
                lists.set_paused(!lists.get_paused());
                e.downloads.pause(lists.get_paused());
            })
        })
    });
    lists.on_save_opened(|| with(|e| e.keep_opened()));
}

pub(super) fn quantity(songs: usize) -> String {
    if songs == 1 { tr("1 song").into() } else { trf!("{songs} songs", songs = songs) }
}

fn size(bytes: u64) -> String {
    let mega = bytes as f64 / 1e6;
    if mega >= 1000.0 { kalulu_lang::decimal(format!("{:.1} GB", mega / 1000.0)) } else { format!("{mega:.0} MB") }
}

/// L'indirizzo da mandare a qualcuno.
fn address(place: &Place) -> Option<String> {
    use kalulu_spotify::Source as From;
    const MUSIC: &str = "https://music.youtube.com";
    const SPOTIFY: &str = "https://open.spotify.com";
    Some(match place {
        Place::Here(Found::Song(s) | Found::Episode(s)) => return kalulu_youtube::elsewhere::song_page(&s.id),
        Place::Here(found) if kalulu_cina::Service::of(found.id()).is_some() => return kalulu_cina::address(found),
        Place::Here(Found::Album(a)) => match &a.playlist_id {
            Some(list) => format!("{MUSIC}/playlist?list={list}"),
            None => format!("{MUSIC}/browse/{}", a.id),
        },
        Place::Here(Found::Artist(a)) => format!("{MUSIC}/channel/{}", a.id),
        Place::Here(Found::Playlist(yt::Playlist { id, .. }) | Found::Podcast(yt::Podcast { id, .. })) => {
            format!("{MUSIC}/playlist?list={}", id.strip_prefix("VL").unwrap_or(id))
        }
        Place::Track(t) => format!("{SPOTIFY}/track/{}", t.id),
        Place::Spotify(From::Playlist(id), _) => format!("{SPOTIFY}/playlist/{id}"),
        Place::Spotify(From::Album(id), _) => format!("{SPOTIFY}/album/{id}"),
        Place::Spotify(From::Artist(id), _) => format!("{SPOTIFY}/artist/{id}"),
        Place::Here(Found::Link(_)) | Place::Spotify(..) | Place::Folder(_) | Place::Shelf(_) => return None,
    })
}

impl Engine {
    /// Un brano si può mandare con song.link, che porta anche agli altri servizi.
    fn shared(&self, place: &Place, address: String) -> String {
        match place {
            Place::Here(Found::Song(s)) if self.saved.borrow().choices.song_link && !kalulu_youtube::elsewhere::is_unknown(&s.id) => kalulu_desktop::song_link(&s.id),
            _ => address,
        }
    }

    pub(super) fn song_address(&self, id: &str) -> String {
        if self.saved.borrow().choices.song_link && !kalulu_youtube::elsewhere::is_unknown(id) {
            kalulu_desktop::song_link(id)
        } else {
            kalulu_youtube::elsewhere::song_page(id).unwrap_or_default()
        }
    }

    // Avvisi

    pub(super) fn toast(&self, text: &str) {
        self.undo.take();
        self.show_toast(text, "");
    }

    pub(super) fn toast_with(&self, text: &str, action: &str, job: impl FnOnce(&Rc<Engine>) + 'static) {
        self.undo.replace(Some(Box::new(job)));
        self.show_toast(text, action);
    }

    fn show_toast(&self, text: &str, action: &str) {
        if text.is_empty() {
            return;
        }
        self.ui(|app| {
            let nav = app.global::<Nav>();
            nav.set_toast(text.into());
            nav.set_toast_action(action.into());
            nav.set_toasts(nav.get_toasts().wrapping_add(1));
        });
    }

    pub(super) fn copy(&self, text: &str, done: &str) {
        self.ui(|app| app.invoke_copy_text(text.into()));
        self.toast(done);
    }

    // Menu

    fn subject(&self) -> Option<Item> {
        Some(self.app.upgrade()?.global::<Nav>().get_subject())
    }

    /// Che cosa si può fare con ciò su cui si è aperto il menu.
    pub(super) fn menu_opened(&self) {
        let Some(item) = self.subject() else { return };
        let place = self.place(&item);
        let found = if let Place::Here(found) = &place { Some(found) } else { None };
        let song = found.and_then(Found::song);
        let id = song.map(|s| s.id.as_str()).unwrap_or_default();
        let own = self.own_playlist(&place);
        let saved = found.and_then(saved_item);
        let opened = self.opened.borrow();
        let about = About {
            liked: self.data.is_liked(id).unwrap_or(false),
            downloaded: match (song, &place) {
                (Some(_), _) => self.downloads.state(id) != Kept::None,
                (None, Place::Spotify(source, _)) => self.spotify_downloads.is_kept(source),
                _ => self.downloads.is_kept(&item.song.id),
            },
            pinned: found.is_some_and(|f| self.data.is_pinned(f.id()).unwrap_or(false)),
            saved: saved.as_ref().is_some_and(|i| self.data.is_saved(i).unwrap_or(false)),
            can_save: saved.is_some(),
            own: own.is_some(),
            convertible: matches!(&place, Place::Spotify(kalulu_spotify::Source::Playlist(_) | kalulu_spotify::Source::Liked, _)),
            updatable: own.as_ref().is_some_and(|id| self.importer.origin(id).is_some()),
            inside: song.is_some()
                && opened.place.as_ref().is_some_and(|p| self.own_playlist(p).is_some())
                && opened.songs.iter().any(|s| s.id == id),
            has_artist: song.is_some_and(|s| s.artists.iter().any(|a| a.id.is_some()))
                || matches!(found, Some(Found::Album(a)) if a.artists.iter().any(|a| a.id.is_some())),
            has_album: song.and_then(|s| s.album.as_ref()).is_some_and(|a| a.id.is_some()),
            can_cover: Self::can_cover(&place),
            covered: self.own_cover(&item.song.id).is_some(),
            episode: song.is_some_and(yt::Song::is_podcast),
            later: song.is_some_and(|s| self.is_for_later(s)),
            played: song.is_some_and(|s| self.progress_of(s).1),
            has_podcast: song.is_some_and(|s| s.podcast_id.is_some()),
            versioned: match &place {
                Place::Track(track) => !track.id.is_empty(),
                _ => song.is_some_and(|s| self.came_from_spotify(&s.id)),
            },
        };
        let has = self.data.playlists_with(id).unwrap_or_default();
        let choices = self.data.playlists(false).unwrap_or_default().into_iter().map(|p| Choice {
            has: has.contains(&p.id),
            id: p.id.into(),
            name: p.name.into(),
            note: quantity(p.song_count as usize).into(),
        });
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let library = nav.get_page() == Page::Library;
            let asked = crate::menu::Asked { kind: item.kind, about: &about, player: nav.get_menu_player(), library };
            let (tiles, groups) = crate::menu::models(crate::menu::build(&asked));
            nav.set_menu_tiles(tiles);
            nav.set_menu_groups(groups);
            nav.set_about(about);
            app.global::<Lists>().set_playlists(list(choices.collect()));
        });
    }

    /// Il codice, se è una playlist fatta qui.
    pub(super) fn own_playlist(&self, place: &Place) -> Option<String> {
        let Place::Here(Found::Playlist(p)) = place else { return None };
        self.data.playlist(&p.id).ok().flatten().map(|p| p.id)
    }

    pub(super) fn act(self: &Rc<Self>, action: Action) {
        let Some(item) = self.subject() else { return };
        let place = self.place(&item);
        let found = if let Place::Here(found) = &place { Some(found.clone()) } else { None };
        let song = found.as_ref().and_then(Found::song).cloned();
        match action {
            Action::Play => self.start_item(&item),
            Action::Shuffle => {
                let source = if let Place::Spotify(source, _) = &place { Some(source.clone()) } else { None };
                self.gather(&item, move |e, songs| {
                    source.iter().for_each(|s| e.list_started(s));
                    e.play_shuffled(songs);
                })
            }
            Action::Radio => self.gather(&item, |e, songs| {
                if let Some(song) = songs.into_iter().next() {
                    e.deck.play_radio(song);
                }
            }),
            Action::PlayNext => self.gather(&item, |e, songs| {
                e.toast(&trf!("After this one: {}", quantity(songs.len())));
                e.deck.play_next(songs);
            }),
            Action::Enqueue => self.gather(&item, |e, songs| {
                e.toast(&trf!("Queued: {}", quantity(songs.len())));
                e.deck.add_to_queue(songs);
            }),
            Action::Like => self.gather(&item, |e, songs| songs.first().into_iter().for_each(|s| e.like(s))),
            Action::Download => self.download(&item, &place),
            Action::Share => match address(&place).map(|a| self.shared(&place, a)) {
                Some(address) => self.share(&item, address),
                None => self.toast(tr("This has no link")),
            },
            Action::Artist => {
                let artists = match &found {
                    Some(Found::Album(a)) => a.artists.clone(),
                    _ => song.map(|s| s.artists).unwrap_or_default(),
                };
                if let Some(yt::ArtistRef { id: Some(id), name }) = artists.into_iter().find(|a| a.id.is_some()) {
                    self.show(Found::Artist(yt::Artist { id, title: name, ..Default::default() }));
                }
            }
            Action::Album => {
                if let Some(yt::AlbumRef { id: Some(id), name }) = song.as_ref().and_then(|s| s.album.clone()) {
                    let thumbnail = song.and_then(|s| s.thumbnail);
                    self.show(Found::Album(yt::Album { id, title: name, thumbnail, ..Default::default() }));
                }
            }
            Action::Pin => match found {
                Some(found) if self.data.is_pinned(found.id()).unwrap_or(false) => {
                    log("quick access", self.home.unpin(found.id()));
                    self.toast(tr("Removed from quick access"));
                }
                Some(found) => {
                    log("quick access", self.home.pin(&found));
                    self.toast(tr("You'll find it at the top of home"));
                }
                None => self.toast(tr("Spotify items can't be pinned")),
            },
            Action::Hide if self.app.upgrade().is_some_and(|app| app.global::<Nav>().get_page() == Page::Library) => self.hide_from_library(&item),
            Action::Hide => {
                let hidden = found.is_some_and(|f| filter::hide_from_home(&self.data, &f).unwrap_or(false));
                self.home.contents_changed();
                self.toast(if hidden { tr("It won't show on home anymore") } else { tr("Only artists and podcasts can be hidden") });
            }
            Action::BlockSong => {
                let Some(song) = song else { return };
                log("dislike", self.votes.set_disliked(&song, true));
                self.blocks_changed();
                self.toast_with(tr("I won't recommend it again"), tr("Undo"), move |e| {
                    log("dislike", e.votes.set_disliked(&song, false));
                    e.blocks_changed();
                });
            }
            Action::BlockArtist => {
                let artist = match (found, song) {
                    (_, Some(song)) => song.artists.into_iter().find_map(|a| Some((a.id?, a.name))),
                    (Some(Found::Artist(a)), _) => Some((a.id, a.title)),
                    (Some(Found::Album(a)), _) => a.artists.into_iter().find_map(|a| Some((a.id?, a.name))),
                    _ => None,
                };
                let Some((id, name)) = artist else { return };
                log("artist", filter::block_artist(&self.data, &Hidden { id: id.clone(), name: name.clone(), ..Default::default() }));
                self.blocks_changed();
                self.toast_with(&trf!("I won't recommend {name} again", name = name), tr("Undo"), move |e| {
                    log("artist", filter::unblock_artist(&e.data, &id));
                    e.blocks_changed();
                });
            }
            Action::Save => {
                if let Some(item) = found.as_ref().and_then(saved_item) {
                    self.switch_saved(&item);
                }
            }
            Action::Delete => self.delete_playlist(&place),
            Action::Remove => {
                let list = self.opened.borrow().place.as_ref().and_then(|p| self.own_playlist(p));
                let (Some(list), Some(song)) = (list, song) else { return };
                let entries = self.data.playlist_songs(&list).unwrap_or_default();
                if let Some(entry) = entries.iter().find(|e| e.song.id == song.id) {
                    self.remove_from(list, vec![entry.entry], tr("Removed from the playlist").into());
                }
            }
            Action::Export => self.export(&item),
            Action::Convert => {
                let name = item.song.title.to_string();
                self.toast(tr("Looking for the songs on YouTube Music"));
                self.gather(&item, move |e, songs| e.create_playlist(name, songs));
            }
            Action::Refresh => {
                if let Some(id) = self.own_playlist(&place) {
                    self.refresh_import(id);
                }
            }
            Action::Details => self.show_details(song),
            Action::Version => match (place, song) {
                (Place::Track(track), _) => self.open_versions(track),
                (_, Some(song)) => self.open_versions_of(song.id),
                _ => {}
            },
            Action::Cover => self.choose_cover(item.song.id.to_string()),
            Action::Uncover => self.use_cover(&item.song.id, None),
            Action::Later | Action::Played | Action::Podcast => {
                if let Some(song) = song {
                    self.act_episode(action, song);
                }
            }
            // Questi li apre la finestra.
            Action::Add | Action::Rename | Action::Tempo | Action::Sleep | Action::Equalizer | Action::Together | Action::Visualizer => {}
        }
    }

    pub(super) fn show(&self, found: Found) {
        let item = self.item(&found);
        self.ui(|app| app.global::<Nav>().invoke_show(item));
    }

    pub(super) fn play_shuffled(&self, songs: Vec<yt::Song>) {
        // Se il casuale resta acceso da una coda all'altra lo è già.
        let kept = self.saved.borrow().player.keep_shuffle && self.state.borrow().queue.is_shuffled();
        let start = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize);
        let start = start % songs.len().max(1);
        self.deck.play(songs, start, None);
        if !kept {
            self.deck.toggle_shuffle();
        }
    }

    pub(super) fn like(&self, song: &yt::Song) {
        let liked = !self.data.is_liked(&song.id).unwrap_or(false);
        log("likes", self.votes.set_liked(song, liked));
        if *self.playing.borrow() == song.id {
            self.ui(|app| app.global::<Player>().set_liked(liked));
            #[cfg(not(target_os = "android"))]
            self.tell_tray();
        }
        if liked && self.saved.borrow().download_likes {
            self.downloads.add(std::slice::from_ref(song));
        }
        self.load_library();
        self.toast(if liked { tr("Added to your liked songs") } else { tr("Removed from your liked songs") });
    }

    pub(super) fn blocks_changed(&self) {
        self.home.contents_changed();
    }

    fn show_details(&self, song: Option<yt::Song>) {
        let Some(song) = song else { return };
        let mut facts = vec![(tr("Title"), song.title.clone()), (tr("Artist"), song.artist_names())];
        let mut add = |name, value: Option<String>| facts.extend(value.filter(|v| !v.is_empty()).map(|v| (name, v)));
        add(tr("Album"), song.album.as_ref().map(|a| a.name.clone()));
        add(tr("Duration"), song.duration.map(|d| tone::clock(d.into())));
        add(tr("Plays"), song.plays.clone());
        let file = self.data.local_audio(&song.id).ok().flatten();
        if *self.playing.borrow() == song.id {
            add(tr("Quality"), self.state.borrow().quality.as_ref().map(|(kind, bits)| format!("{kind} · {} kbps", bits / 1000)));
        }
        add(tr("File"), file.map(|f| f.path.display().to_string()));
        add(tr("Code"), Some(song.id));
        let facts = facts.into_iter().map(|(name, value)| Fact { name: name.into(), value: value.into() });
        self.ui(|app| {
            app.global::<Lists>().set_facts(list(facts.collect()));
            app.global::<Nav>().set_dialog(Dialog::Details);
        });
    }

    // Playlist

    fn playlist_songs(&self, id: &str) -> Vec<yt::Song> {
        self.data.playlist_songs(id).unwrap_or_default().into_iter().map(|e| e.song).collect()
    }

    /// Fa una modifica alle playlist, che può voler dire aspettare YouTube.
    fn edit_playlists<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Playlists) -> Result<T, PlaylistError> + Send + 'static,
        done: impl FnOnce(&Rc<Engine>, T) + Send + 'static,
    ) {
        let playlists = self.playlists.clone();
        work(
            move || job(&playlists),
            |e, result| {
                e.playlists_changed();
                match result {
                    Ok(made) => done(e, made),
                    Err(why) => e.toast(&trf!("That didn't work: {why}", why = why)),
                }
            },
        );
    }

    /// Un avviso con cui tornare indietro.
    fn toast_undo(&self, text: &str, undo: Change) {
        self.toast_with(text, tr("Undo"), move |e| {
            e.edit_playlists(move |p| p.undo(&undo), |e, ()| e.reopen());
        });
    }

    pub(super) fn create_playlist(&self, name: String, songs: Vec<yt::Song>) {
        let online = self.youtube.is_authenticated()
            && self.app.upgrade().is_some_and(|app| app.global::<Lists>().get_online());
        let text = format!("{name}: {}", quantity(songs.len()));
        self.edit_playlists(move |p| p.create(&name, &songs, online), move |e, _| e.toast(&text));
    }

    fn add_to(self: &Rc<Self>, id: &str) {
        let Some(item) = self.subject() else { return };
        let id = id.to_owned();
        self.gather(&item, move |e, songs| {
            let name = e.data.playlist(&id).ok().flatten().map(|p| p.name).unwrap_or_default();
            e.edit_playlists(
                move |p| p.add(&id, &songs, Duplicates::Skip, |_, _| true),
                move |e, added| {
                    if added.entries.is_empty() {
                        return e.toast(&trf!("It's already in {name}", name = name));
                    }
                    let wait = if added.waiting > 0 { tr(", on YouTube as soon as the network is back") } else { "" };
                    e.toast_undo(&trf!("Added to {name}: {}{wait}", name = name, quantity(added.entries.len()), wait = wait), added.undo());
                },
            );
        });
    }

    pub(super) fn remove_from(&self, playlist: String, entries: Vec<i64>, text: String) {
        self.edit_playlists(
            move |p| p.remove(&playlist, &entries),
            move |e, undo| {
                e.reopen();
                e.toast_undo(&text, undo);
            },
        );
    }

    fn delete_playlist(self: &Rc<Self>, place: &Place) {
        let Some(id) = self.own_playlist(place) else { return };
        let (kept, songs) = (self.data.playlist(&id).ok().flatten(), self.playlist_songs(&id));
        if self.opened.borrow().place.as_ref() == Some(place) {
            on_screen(|e| e.ui(|app| app.global::<Nav>().invoke_back()));
        }
        self.edit_playlists(
            move |p| p.delete(&id),
            |e, ()| match kept {
                // Da YouTube non si torna indietro.
                Some(kept) if kept.remote_id.is_none() => e.toast_with(tr("Playlist deleted"), tr("Undo"), move |e| {
                    log("playlist", e.data.put_playlist(&kept, Some(&songs)));
                    e.playlists_changed();
                }),
                _ => e.toast(tr("Playlist deleted")),
            },
        );
    }

    fn rename(&self, name: &str) {
        let Some(item) = self.subject() else { return };
        if let Place::Here(Found::Artist(a)) = self.place(&item) {
            return self.rename_artist(&a, &item, name);
        }
        if name.is_empty() {
            return;
        }
        let Some(id) = self.own_playlist(&self.place(&item)) else { return };
        let (new, name) = (name.to_owned(), name.to_owned());
        self.edit_playlists(
            move |p| p.rename(&id, &new),
            move |e, _| {
                e.ui(|app| {
                    let nav = app.global::<Nav>();
                    let mut open = nav.get_item();
                    if open.song.id == item.song.id {
                        open.song.title = name.into();
                        nav.set_item(open);
                    }
                })
            },
        );
    }

    /// Il nome scelto si vede dappertutto; vuoto rimette quello vero.
    fn rename_artist(&self, artist: &yt::Artist, item: &Item, name: &str) {
        let shown = {
            let mut aliases = self.aliases.borrow_mut();
            let now = aliases.resolve(Some(&artist.id), &artist.title);
            if name.is_empty() {
                aliases.clear(&artist.id, &now);
            } else {
                aliases.rename(&artist.id, &now, name);
            }
            log("artist name", self.data.set_aliases(&aliases));
            aliases.resolve(Some(&artist.id), &artist.title)
        };
        self.ui(|app| {
            let nav = app.global::<Nav>();
            let mut open = nav.get_item();
            if open.song.id == item.song.id {
                open.song.title = shown.into();
                nav.set_item(open);
            }
        });
        self.show_cells();
        self.show_songs();
        self.home.contents_changed();
        self.toast(if name.is_empty() { tr("Original name restored") } else { tr("Name changed") });
    }

    pub(super) fn playlists_changed(&self) {
        self.load_library();
        // Una playlist tenuta scaricata prende anche i brani nuovi.
        for (id, kept) in self.downloads.kept_lists() {
            if self.data.playlist(&id).ok().flatten().is_some() {
                self.downloads.keep_list(&id, &kept.title, &self.playlist_songs(&id));
            }
        }
    }

    // Scarichi

    fn download(self: &Rc<Self>, item: &Item, place: &Place) {
        if let Place::Here(found) = place
            && let Some(song) = found.song()
        {
            if self.downloads.state(&song.id) == Kept::None {
                self.downloads.add(std::slice::from_ref(song));
                self.toast(tr("Downloading it"));
            } else {
                self.downloads.remove(&song.id);
                self.toast(tr("Download removed"));
            }
            return;
        }
        if let Place::Track(_) = place {
            return self.gather(item, |e, songs| {
                e.downloads.add(&songs);
                e.toast(tr("Downloading it"));
            });
        }
        self.keep(place, &item.song.title);
    }

    pub(super) fn keep(self: &Rc<Self>, place: &Place, title: &str) {
        if let Place::Spotify(source, _) = place {
            let (all, source, title) = (self.spotify_downloads.clone(), source.clone(), title.to_owned());
            let kept = all.is_kept(&source);
            self.toast(if kept { tr("Downloads removed") } else { tr("Finding the songs and downloading them") });
            return work(
                move || {
                    if kept {
                        all.release(&source, true);
                    } else {
                        log("scarichi", all.keep(&source, &title));
                    }
                },
                |e, ()| {
                    e.show_kept();
                    e.show_downloads();
                },
            );
        }
        let Place::Here(found) = place else { return };
        let (id, title) = (key(found), title.to_owned());
        if self.downloads.is_kept(&id) {
            self.downloads.drop_list(&id);
            self.show_kept();
            return self.toast(tr("Downloads removed"));
        }
        self.gather_place(place.clone(), move |e, songs| {
            e.downloads.keep_list(&id, &title, &songs);
            e.show_kept();
            e.toast(&trf!("Downloading {}", quantity(songs.len())));
        });
    }

    fn keep_opened(self: &Rc<Self>) {
        let place = self.opened.borrow().place.clone();
        let title = self.app.upgrade().map(|app| app.global::<Nav>().get_item().song.title).unwrap_or_default();
        if let Some(place) = place {
            self.keep(&place, &title);
        }
    }

    /// Se la pagina aperta si tiene scaricata, e a che punto è.
    pub(super) fn show_kept(&self) {
        let opened = self.opened.borrow();
        let kept = match &opened.place {
            Some(Place::Spotify(source, _)) => self.spotify_downloads.is_kept(source),
            Some(Place::Here(found)) => self.downloads.is_kept(&key(found)),
            _ => false,
        };
        let progress = if kept { self.downloads.progress_of(&opened.songs) } else { 0.0 };
        self.ui(|app| {
            let lists = app.global::<Lists>();
            lists.set_opened_kept(kept);
            lists.set_opened_progress(progress);
        });
    }

    pub(super) fn follow_downloads(&self) {
        let changes = self.downloads.subscribe();
        std::thread::spawn(move || {
            while changes.recv().is_ok() {
                // Mentre si scarica ne arrivano tante: si ridisegna ogni tanto.
                std::thread::sleep(Duration::from_millis(400));
                while changes.try_recv().is_ok() {}
                on_screen(|e| {
                    e.show_downloads();
                    e.show_kept();
                });
            }
        });
    }

    pub(super) fn show_downloads(&self) {
        let (downloads, data) = (self.downloads.clone(), self.data.clone());
        work(
            move || (downloads.active(), data.downloaded_songs(Sort::Added).unwrap_or_default(), downloads.size()),
            |e, (active, ready, bytes)| {
                let loading = active.into_iter().map(|(song, state)| {
                    e.ask(&song);
                    let (progress, failed) = match state {
                        Kept::Running(part) => (part, String::new()),
                        Kept::Failed(why) => (0.0, why),
                        _ => (0.0, String::new()),
                    };
                    Loading { song: e.song(&song), progress, failed: failed.into() }
                });
                let loading = list(loading.collect());
                let ready: Vec<yt::Song> = ready.into_iter().map(|s| s.song).collect();
                e.ui(|app| {
                    let lists = app.global::<Lists>();
                    lists.set_loading(loading);
                    if lists.get_ready().row_count() != ready.len() {
                        e.load_library();
                    }
                    lists.set_ready(e.songs(&ready));
                    lists.set_space(size(bytes).into());
                });
            },
        );
    }
}

pub(super) fn saved_item(found: &Found) -> Option<SavedItem> {
    match found {
        Found::Album(a) => Some(SavedItem::Album(a.clone())),
        Found::Artist(a) => Some(SavedItem::Artist(a.clone())),
        Found::Podcast(p) => Some(SavedItem::Podcast(p.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_open_the_right_page() {
        let song = |id: &str| Place::Here(Found::Song(yt::Song { id: id.into(), ..Default::default() }));
        assert_eq!(address(&song("abc")).unwrap(), "https://music.youtube.com/watch?v=abc");
        assert_eq!(address(&song("local_12")), None);
        let list = Place::Here(Found::Playlist(yt::Playlist { id: "VLPL1".into(), ..Default::default() }));
        assert_eq!(address(&list).unwrap(), "https://music.youtube.com/playlist?list=PL1");
        let album = Place::Spotify(kalulu_spotify::Source::Album("x".into()), Default::default());
        assert_eq!(address(&album).unwrap(), "https://open.spotify.com/album/x");
    }

    #[test]
    fn sizes_and_quantities_in_words() {
        assert_eq!([size(4_200_000), size(2_340_000_000)], ["4 MB", "2.3 GB"]);
        assert_eq!([quantity(1), quantity(3)], ["1 song", "3 songs"]);
    }
}
