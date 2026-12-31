//! Aspetto: tema, font, disposizione, lettore e copertina.

use kalulu_lang::{mark, tr, trf};
use super::*;
use crate::engine::mini::Mini;
use kalulu_share::ICONS;
use kalulu_visuals::{Settings as Films, Size, Source};

const DENSITIES: [f32; 10] = [2.0, 1.75, 1.5, 1.25, 1.15, 1.0, 0.85, 0.75, 0.65, 0.55];
const SIZES: [Size; 4] = [Size::Low, Size::Medium, Size::High, Size::Original];
const SIZE_NAMES: [&str; 4] = ["360p", "720p", "1080p", mark("Original")];
/// Zero è automatica.
const HEIGHTS: [u32; 6] = [0, 2160, 1440, 1080, 720, 480];
const HEIGHT_NAMES: [&str; 6] = [mark("Automatic"), "2160p", "1440p", "1080p", "720p", "480p"];

fn height_at(height: u32) -> i32 {
    HEIGHTS.iter().position(|h| *h == height).unwrap_or(5) as i32
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::MusicVideo => tr("Music video from YouTube"),
        Source::SpotifyCanvas => tr("Spotify Canvas"),
        Source::AppleMusic => "Apple Music",
    }
}

/// Le fonti in ordine, comprese quelle spente.
fn order(films: &Films) -> Vec<Source> {
    let mut all = films.order.clone();
    all.extend(Films::default().order.into_iter().filter(|s| !films.order.contains(s)));
    all
}

fn size_at(size: Size) -> i32 {
    SIZES.iter().position(|s| *s == size).unwrap_or(1) as i32
}

/// Sposta un elemento di un posto, se c'è spazio.
pub(super) fn shift<T>(all: &mut [T], at: usize, by: i32) {
    if let Some(to) = at.checked_add_signed(by as isize).filter(|to| *to < all.len()) {
        all.swap(at, to);
    }
}

/// La pagina «Mini lettore» di Meld: ogni tipo ha le sue voci.
fn mini_page(m: &Mini) -> Page {
    const SHOW: &str = mark("Show this control in the mini player");
    // Nella finestra grande del computer i comandi del brano stanno già al centro della barra.
    const MOVE: &str = if cfg!(phone) { SHOW } else { mark("In the small and narrow windows: in the large one it's already in the middle of the bar") };
    fn key(id: &str, title: &str, on: bool, at: fn(&mut Mini) -> &mut bool) -> Row {
        Row::toggle(id, title, tr(SHOW), on, move |s, on| *at(&mut s.choices.mini) = on)
    }
    let mut style = vec![Row::choice("mini-kind", tr("Mini player type"), tr("Change the layout of covers and playback controls"), &[tr("Expressive"), tr("Modern"), "Vintage"], m.kind, |s, i| s.choices.mini.kind = i)];
    if m.kind != 0 {
        style.push(Row::choice("mini-back", tr("Background"), "", &[tr("Themed"), tr("Blurred cover"), tr("Gradient"), tr("Solid black")], m.back, |s, i| s.choices.mini.back = i));
    }
    let mut groups = vec![group(tr("Style"), style)];
    if m.kind == 0 {
        let mut rows = vec![Row::toggle("mini-cookie", tr("Cookie-shaped cover"), "", m.scalloped, |s, on| s.choices.mini.scalloped = on)];
        if m.scalloped {
            rows.push(Row::toggle("mini-spin", tr("Spin the cookie shape while playing"), "", m.spin, |s, on| s.choices.mini.spin = on));
        }
        rows.extend([
            Row::toggle("mini-ring", tr("Progress ring on the cover"), tr("Show playback progress around the cover in the mini player"), m.ring, |s, on| s.choices.mini.ring = on),
            Row::toggle("mini-tap", tr("Tap the cover to play or pause"), "", m.tap_cover, |s, on| s.choices.mini.tap_cover = on),
            key("mini-key-previous", tr("Back"), m.key_previous, |m| &mut m.key_previous).says(tr(MOVE)),
            key("mini-key-play", tr("Play/Pause button"), m.key_play, |m| &mut m.key_play).says(tr(MOVE)),
            key("mini-key-next", tr("Next"), m.key_next, |m| &mut m.key_next).says(tr(MOVE)),
            key("mini-key-add", tr("Add to playlist"), m.key_add, |m| &mut m.key_add),
            key("mini-key-follow", tr("Follow"), m.key_follow, |m| &mut m.key_follow),
            key("mini-key-like", tr("Like"), m.key_like, |m| &mut m.key_like),
        ]);
        groups.push(group(tr("Controls"), rows));
    }
    if m.kind == 1 {
        groups.push(group(tr("Controls"), vec![
            key("mini-add", tr("Add to playlist"), m.add, |m| &mut m.add),
            key("mini-like", tr("Like"), m.like, |m| &mut m.like),
            key("mini-follow", tr("Follow"), m.follow, |m| &mut m.follow),
        ]));
    }
    page("mini-player", tr("Mini player"), "appearance", groups)
}

impl Engine {
    pub(super) fn look_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let system = self.app.upgrade().is_some_and(|app| app.global::<Look>().get_has_system());
        let matugen = c.matugen && system;

        let mut theme = vec![Row::choice("mode", tr("Theme mode"), "", &[tr("Automatic"), tr("Light"), tr("Dark"), tr("Pure black")], c.mode, |s, i| s.choices.mode = i)];
        {
            let note = if cfg!(phone) { tr("Your phone may take a few seconds to change it") } else if cfg!(windows) { tr("Next to the clock and in the taskbar") } else { tr("Next to the clock and in the window, where the desktop shows it") };
            let chosen = ICONS.iter().position(|i| i.0 == c.phone.icon).unwrap_or(0);
            let names = ICONS.map(|i| tr(i.1));
            theme.push(Row::choice("app-icon", tr("App icon"), note, &names, chosen as i32, |s, i| s.choices.phone.icon = ICONS[(i as usize).min(ICONS.len() - 1)].0.into()));
        }
        if system {
            theme.push(Row::toggle("matugen", tr("Matugen colors"), tr("Use the wallpaper palette Matugen saves in ~/.config/kalulu/matugen.properties"), c.matugen, |s, on| s.choices.matugen = on));
        }
        theme.extend([
            Row::toggle("material-you", "Material You", tr("Use a generated Material color scheme"), c.material_you, |s, on| s.choices.material_you = on).when(!matugen),
            Row::toggle("rounder", tr("Interface improvements"), tr("Rounder covers"), c.rounder, |s, on| s.choices.rounder = on),
        ]);
        if !c.material_you && !matugen {
            let mut row = Row::choice("seed", tr("Theme color"), tr("Choose the color used to generate the app's palette"), &[], c.seed, |s, i| s.choices.seed = i);
            row.data.kind = SettingKind::Colors;
            theme.push(row);
        }
        theme.extend([
            Row::toggle("dynamic", tr("Colors from the song's cover"), tr("Replace the app's colors with those of the current song's cover, when available"), c.dynamic, |s, on| s.choices.dynamic = on)
                .when(c.material_you && !matugen),
            Row::choice(
                "palette",
                tr("Palette style"),
                tr("Change how the app combines the colors generated for the theme"),
                &[tr("Dynamic"), tr("Soft"), tr("Vibrant"), tr("Expressive"), tr("Rainbow"), tr("Fruit salad"), tr("Monochrome"), tr("Neutral"), tr("Content")],
                c.palette,
                |s, i| s.choices.palette = i,
            )
            .when(!matugen),
            Row::link("fonts", tr("Font"), tr("Choose and import fonts")).shows(if c.font.is_empty() { tr("System") } else { &c.font }),
        ]);

        let density = DENSITIES.iter().position(|d| (d - c.density).abs() < 0.01).unwrap_or(5);
        let densities: Vec<String> = DENSITIES.iter().map(|d| format!("{:.0}%", d * 100.0)).collect();
        let densities: Vec<&str> = densities.iter().map(String::as_str).collect();
        #[cfg_attr(phone, allow(unused_mut))]
        let mut appearance = page("appearance", tr("Appearance"), "", vec![
            group("", vec![Row::switch("minimal", tr("Minimal app"), tr("No animations, effects, videos, visualizer or DJ Mixer: Kalulu uses as little processor and memory as it can. Your other choices come back when you turn it off"), c.minimal, |e, on| e.switch_minimal(on))]),
            group(tr("Theme"), theme),
            group(tr("Miscellaneous"), vec![Row::toggle(
                "long-titles",
                tr("Multi-line song titles"),
                tr("Let long song titles in lists wrap up to 3 lines instead of being cut off"),
                c.long_titles,
                |s, on| s.choices.long_titles = on,
            ), Row::choice(
                "sheets",
                tr("Panels from the bottom"),
                tr("Menus, queue, lyrics, dialogs and messages that rise from the bottom of the screen: detached from the edges or right up against them"),
                &[tr("Detached"), tr("Aligned to the edges")],
                i32::from(c.flush),
                |s, i| s.choices.flush = i == 1,
            )]),
            group(tr("Library"), vec![Row::choice(
                "columns",
                tr("Library grid columns"),
                tr("Number of columns in the library grid"),
                &[tr("Automatic"), "2", "3", "4", "5", "6", "7", "8"],
                if c.columns == 0 { 0 } else { c.columns - 1 },
                |s, i| s.choices.columns = if i == 0 { 0 } else { i + 1 },
            ), Row::link("collections", tr("Collection covers"), tr("Use your own images for Liked songs, Downloaded, Radio and more"))]),
            group(tr("Display"), vec![Row::choice(
                "density",
                tr("Display density"),
                tr("Size of text, icons and controls across the app"),
                &densities,
                density as i32,
                |s, i| s.choices.density = DENSITIES[(i as usize).min(DENSITIES.len() - 1)],
            )]),
            group(tr("Navigation tabs"), vec![
                Row::choice("first-page", tr("Default start tab"), tr("Choose the tab that opens with the app"), &[tr("Home"), tr("Search"), tr("Library")], c.first_page, |s, i| s.choices.first_page = i),
                Row::toggle("bottom-bar", tr("Force the bottom navigation bar"), "", c.bottom_bar, |s, on| s.choices.bottom_bar = on),
            ]),
            group(tr("Player"), vec![
                Row::link("player-style", tr("Player style"), tr("Player, cover, backgrounds, slider, button colors")),
                Row::link("artwork", tr("Cover"), tr("Canvas, animated covers, video sources and quality")),
                Row::link("mini-player", tr("Mini player"), tr("Layout, covers and playback buttons")),
                Row::toggle("mini-videos", tr("Play videos in the mini player"), if saved.motion.videos { tr("Show music videos when the mini player is collapsed") } else { tr("Turn on Play music videos in the cover settings first") }, c.mini.videos, |s, on| s.choices.mini.videos = on)
                    .when(saved.motion.videos),
            ]),
            group(tr("Gestures on songs"), vec![
                Row::slider("swipe", tr("Swipe sensitivity"), tr("Adjust how easily a swipe changes song"), c.mini.swipe, 73.0, (0.0, 100.0, 1.0), format!("{:.0}%", c.mini.swipe), |s, v| s.choices.mini.swipe = v),
                Row::toggle("swipe-cover", tr("Swipe the cover to change song"), "", c.mini.swipe_cover, |s, on| s.choices.mini.swipe_cover = on),
            ]),
        ]);

        #[cfg(not(phone))]
        appearance.groups.insert(2, self.corner_rows());

        let style = page("player-style", tr("Player style"), "appearance", vec![
            group(tr("Layout"), vec![
                Row::widget("w:cover", tr("Cover or vinyl"), tr("How the current song looks")),
                Row::toggle("cover-zoom", tr("Enlarge the cover on tap"), tr("Tap it and it opens large in the center, tilting with the light moving across it"), c.cover_zoom, |s, on| s.choices.cover_zoom = on),
                Row::toggle("cover-live", tr("3D cover in the player"), if cfg!(phone) { tr("It tilts and reflects light as you move the phone, even without enlarging it. Uses a little more battery") } else { tr("Reflects light even without enlarging it") }, c.cover_live, |s, on| s.choices.cover_live = on),
                Row::toggle("cast-button", tr("Cast button"), tr("Show the devices button in the player"), c.cast_button, |s, on| s.choices.cast_button = on),
                Row::toggle("square-play", tr("Rounded rectangular Play button"), "", c.square_play, |s, on| s.choices.square_play = on),
                Row::toggle("mono", tr("Monochrome player controls"), tr("Use white buttons in dark mode and black ones in light mode instead of the theme colors"), c.mono_controls, |s, on| s.choices.mono_controls = on),
                Row::toggle("swapped", tr("Swap the player buttons and song info"), tr("Puts the controls on the left and the song info in the center"), c.swap_controls, |s, on| s.choices.swap_controls = on),
            ]),
            group(tr("Background"), vec![
                Row::choice("backdrop", tr("Background"), "", &[tr("Gradient"), tr("Blurred cover"), tr("Liquid"), tr("Solid color")], c.backdrop, |s, i| s.choices.backdrop = i),
                Row::choice("show-style", tr("Visualizer style"), "", &crate::visualizer::STYLES.map(tr), c.show_style, |s, i| s.choices.show_style = i),
                Row::choice("show-palette", tr("Visualizer colors"), "", &crate::visualizer::PALETTES.map(tr), c.show_palette, |s, i| s.choices.show_palette = i),
                Row::choice("visualizer", tr("Real-time visualizer"), "", &[tr("Everywhere"), tr("Full screen only"), tr("Never")], c.visualizer, |s, i| s.choices.visualizer = i),
            ]),
            group(tr("Progress bar"), vec![
                Row::choice("slider", tr("Slider style"), "", &[tr("Wavy"), tr("Straight")], i32::from(!saved.wavy), |s, i| s.wavy = i == 0),
                Row::toggle("rise-fade", tr("Fade the color while the player opens"), tr("The mini player's color slowly blends into the player's as it rises"), c.rise_fade, |s, on| s.choices.rise_fade = on),
                Row::slider("thickness", tr("Slider thickness"), "", c.thickness, 4.0, (2.0, 10.0, 1.0), format!("{:.0}", c.thickness), |s, v| s.choices.thickness = v),
            ]),
        ]);

        let films = &saved.motion;
        let all = order(films);
        let sources = all
            .iter()
            .enumerate()
            .map(|(i, source)| {
                let source = *source;
                let able = match source {
                    Source::AppleMusic => films.covers,
                    Source::SpotifyCanvas => films.canvas,
                    Source::MusicVideo => films.canvas && films.videos,
                };
                Row::switch(&format!("canvas-source:{source:?}"), source_name(source), "", !films.off.contains(&source), move |e, on| {
                    e.film(|f| {
                        f.off.retain(|s| *s != source);
                        if !on {
                            f.off.push(source);
                        }
                    })
                })
                .shifts(move |e, by| {
                    e.film(|f| {
                        f.order = order(f);
                        shift(&mut f.order, i, by);
                    })
                })
                .when(able)
            })
            .collect();
        let artwork = page("artwork", tr("Cover"), "appearance", vec![
            group(tr("Playback"), vec![
                Row::switch("canvas", "Canvas", tr("Play Spotify and YouTube Canvas videos behind the open player when available. Needs more storage and data"), films.canvas, |e, on| e.film(|f| f.canvas = on)),
                Row::switch("covers", tr("Animated covers"), tr("Show animated covers from Apple Music when available. Needs more storage and data"), films.covers, |e, on| e.film(|f| f.covers = on)),
                #[cfg(feature = "vetro")]
                Row::switch("lock-film", tr("Video on the lock screen"), tr("While a song plays, its Canvas or animated cover fills the lock screen when available. Uses more data"), films.lock, |e, on| e.film(|f| f.lock = on)),
                Row::pick("cover-size", tr("Animated cover quality"), tr("Single-resolution clips use their original resolution"), &SIZE_NAMES.map(tr), size_at(films.cover_size), |e, i| e.film(|f| f.cover_size = SIZES[i.min(3)])).when(films.covers),
            ]),
            noted(tr("Canvas source order"), tr("Choose the priority of the sources: the first one with something for the song is shown. Spotify's and YouTube's go in the background, Apple Music's animates the cover."), sources),
            group(tr("YouTube video canvas"), vec![
                Row::pick("canvas-height", tr("YouTube canvas quality"), tr("Resolution for YouTube music videos used as canvas background"), &HEIGHT_NAMES.map(tr), height_at(films.canvas_height), |e, i| e.film(|f| f.canvas_height = HEIGHTS[i.min(5)])).when(films.canvas && films.videos),
            ]),
            group(tr("Artists"), vec![
                Row::switch("artist-images", tr("Apple Music artist images"), tr("Use high-resolution Apple Music profile images on artist pages"), films.artist_images, |e, on| e.film(|f| f.artist_images = on)),
                Row::switch("artist-videos", tr("Apple Music artist profile videos"), tr("Play animated Apple Music profile videos on artist pages when available"), films.artist_videos, |e, on| e.film(|f| f.artist_videos = on)),
                Row::pick("artist-size", tr("Artist profile video quality"), tr("Choose the maximum resolution for animated artist profile videos"), &SIZE_NAMES.map(tr), size_at(films.artist_video_size), |e, i| e.film(|f| f.artist_video_size = SIZES[i.min(3)])).when(films.artist_videos),
            ]),
            group(tr("Music videos"), vec![
                Row::switch("videos", tr("Play music videos"), tr("Show the video for songs that have one (uses more data)"), films.videos, |e, on| {
                    e.film(|f| f.videos = on);
                    if !on {
                        e.set_video(false);
                    }
                }),
                Row::pick("video-height", tr("Music video quality"), tr("Default resolution for music videos"), &HEIGHT_NAMES.map(tr), height_at(films.video_height), |e, i| e.film(|f| f.video_height = HEIGHTS[i.min(5)])).when(films.videos),
            ]),
        ]);

        let fonts = self.fonts.borrow().clone();
        let mut names = vec![tr("System")];
        names.extend(fonts.iter().map(String::as_str));
        let chosen = fonts.iter().position(|f| *f == c.font).map_or(0, |i| i as i32 + 1);
        let mut downloads: Vec<Row> = crate::fonts::DOWNLOADS
            .iter()
            .filter(|d| !fonts.iter().any(|f| f == d.name))
            .map(|d| Row::action(&format!("font:{}", d.name), d.name, tr("Download and use"), move |e| e.download_font(d)))
            .collect();
        downloads.push(Row::action("font-import", tr("Import font"), tr("Choose a TTF or OTF file from your computer"), |e| e.import_font()));
        let fonts_page = page("fonts", tr("Font"), "appearance", vec![
            group(tr("Font"), vec![{
                let fonts = fonts.clone();
                Row::choice("font", tr("App font"), "", &names, chosen, move |s, i| {
                    s.choices.font = (i as usize).checked_sub(1).and_then(|i| fonts.get(i)).cloned().unwrap_or_default()
                })
            }]),
            group(tr("Quick font download"), downloads),
        ]);
        let mut covers: Vec<Row> = covered::COLLECTIONS
            .iter()
            .map(|(id, title, ..)| {
                let own = self.own_cover(id).is_some();
                Row::action(&format!("cover:{id}"), tr(title), if own { tr("Image you chose") } else { tr("Original cover") }, move |e| e.choose_cover((*id).into()))
            })
            .collect();
        covers.push(
            Row::action("covers-back", tr("Restore all the original covers"), "", |e| {
                let ids: Vec<String> = e.saved.borrow().library.covers.keys().cloned().collect();
                ids.iter().for_each(|id| e.use_cover(id, None));
                e.toast(tr("Covers restored"));
            })
            .asks(tr("The images you chose are removed from the library."))
            .when(!saved.library.covers.is_empty()),
        );
        let covers = page("collections", tr("Collection covers"), "appearance", vec![noted(tr("Collections"), tr("Tap a collection to choose an image. For your playlists use “Change cover” in the three-dot menu."), covers)]);
        let names: Vec<&str> = std::iter::once(tr("None")).chain(spots::ALL.iter().map(|s| tr(s.1))).collect();
        let icons = [tr("First icon"), tr("Second icon"), tr("Third icon")].into_iter().enumerate().map(|(at, title)| {
            let chosen = c.top_icons.get(at).and_then(|id| spots::ALL.iter().position(|s| s.0 == id)).map_or(0, |i| i as i32 + 1);
            Row::choice(&format!("icon:{at}"), title, "", &names, chosen, move |s, i| {
                let id = (i as usize).checked_sub(1).and_then(|i| spots::ALL.get(i)).map(|s| s.0);
                spots::place(&mut s.choices.top_icons, at, id);
            })
        });
        let menu = spots::ALL.iter().map(|(id, title, _)| {
            let on = spots::shown(&c.spots, id);
            Row::toggle(&format!("spot:{id}"), tr(title), "", on, move |s, on| {
                s.choices.spots.insert((*id).into(), on);
            })
        });
        let spots = page("spots", tr("Side menu and top icons"), "", vec![
            noted(tr("Top icons"), if cfg!(phone) { tr("They sit to the right of the logo, on Home.") } else { tr("They sit at the top of Home, to the right of the greeting.") }, icons.collect()),
            noted(tr("Side menu"), tr("Settings and Connected services also open by tapping the profile at the top of the menu."), menu.collect()),
        ]);
        vec![appearance, style, mini_page(&c.mini), artwork, covers, spots, fonts_page]
    }

    pub(crate) fn film(self: &Rc<Self>, change: impl FnOnce(&mut Films)) {
        change(&mut self.saved.borrow_mut().motion);
        self.ui(|app| self.fill_motion(app));
        self.save_settings();
        self.show_motion();
    }

    fn use_font(self: &Rc<Self>, found: Result<Vec<String>, String>) {
        match found {
            Ok(names) => {
                let Some(name) = names.into_iter().next() else { return self.toast(tr("There's no font in this file")) };
                let mut fonts = self.fonts.borrow_mut();
                if !fonts.contains(&name) {
                    fonts.push(name.clone());
                }
                drop(fonts);
                self.choose(|s| s.choices.font = name);
                self.refresh_prefs();
            }
            Err(why) => self.toast(&trf!("Couldn't use the font: {why}", why = why)),
        }
    }

    fn download_font(self: &Rc<Self>, font: &'static crate::fonts::Download) {
        self.toast(&trf!("Downloading {}…", font.name));
        work(move || crate::fonts::download(font), |e, files| {
            e.use_font(files.map(|files| files.iter().flat_map(|f| crate::fonts::register(f)).collect()));
        });
    }

    fn import_font(self: &Rc<Self>) {
        work(
            || {
                let path = crate::FileDialog::new().set_title(tr("Import font")).add_filter(tr("Font"), &["ttf", "otf"]).pick_file()?;
                Some(crate::fonts::import(&path))
            },
            |e, file| {
                if let Some(file) = file {
                    e.use_font(file.map(|f| crate::fonts::register(&f)));
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sources_go_last() {
        let films = Films { order: vec![Source::AppleMusic], ..Default::default() };
        assert_eq!(order(&films), [Source::AppleMusic, Source::MusicVideo, Source::SpotifyCanvas]);
    }

    #[test]
    fn rows_move_only_where_there_is_room() {
        let mut all = [1, 2, 3];
        shift(&mut all, 0, -1);
        shift(&mut all, 2, 1);
        assert_eq!(all, [1, 2, 3]);
        shift(&mut all, 0, 1);
        assert_eq!(all, [2, 1, 3]);
    }
}
