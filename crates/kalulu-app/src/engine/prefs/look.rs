//! Aspetto: tema, font, disposizione, lettore e copertina.

use super::*;
use crate::engine::mini::Mini;
use kalulu_share::ICONS;
use kalulu_visuals::{Settings as Films, Size, Source};

const DENSITIES: [f32; 10] = [2.0, 1.75, 1.5, 1.25, 1.15, 1.0, 0.85, 0.75, 0.65, 0.55];
const SIZES: [Size; 4] = [Size::Low, Size::Medium, Size::High, Size::Original];
const SIZE_NAMES: [&str; 4] = ["360p", "720p", "1080p", "Originale"];
/// Zero è automatica.
const HEIGHTS: [u32; 6] = [0, 2160, 1440, 1080, 720, 480];
const HEIGHT_NAMES: [&str; 6] = ["Automatica", "2160p", "1440p", "1080p", "720p", "480p"];

fn height_at(height: u32) -> i32 {
    HEIGHTS.iter().position(|h| *h == height).unwrap_or(5) as i32
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::MusicVideo => "Video musicale da YouTube",
        Source::SpotifyCanvas => "Canvas di Spotify",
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
    const SHOW: &str = "Mostra questo controllo nel mini lettore";
    // Nella finestra grande del computer i comandi del brano stanno già al centro della barra.
    const MOVE: &str = if cfg!(target_os = "android") { SHOW } else { "Nella finestra piccola e in quella stretta: in quella grande sta già al centro della barra" };
    fn key(id: &str, title: &str, on: bool, at: fn(&mut Mini) -> &mut bool) -> Row {
        Row::toggle(id, title, SHOW, on, move |s, on| *at(&mut s.choices.mini) = on)
    }
    let mut style = vec![Row::choice("mini-kind", "Tipo di mini lettore", "Cambia la disposizione delle copertine e dei controlli di riproduzione", &["Espressivo", "Moderno", "Vintage"], m.kind, |s, i| s.choices.mini.kind = i)];
    if m.kind != 0 {
        style.push(Row::choice("mini-back", "Sfondo", "", &["A tema", "Copertina sfocata", "Gradiente", "Nero tinta unita"], m.back, |s, i| s.choices.mini.back = i));
    }
    let mut groups = vec![group("Stile", style)];
    if m.kind == 0 {
        let mut rows = vec![Row::toggle("mini-cookie", "Copertina a forma di biscotto", "", m.scalloped, |s, on| s.choices.mini.scalloped = on)];
        if m.scalloped {
            rows.push(Row::toggle("mini-spin", "Ruota la forma a biscotto quando è in riproduzione", "", m.spin, |s, on| s.choices.mini.spin = on));
        }
        rows.extend([
            Row::toggle("mini-ring", "Cerchio di avanzamento sulla copertina", "Mostra l'avanzamento della riproduzione intorno alla copertina nel mini lettore", m.ring, |s, on| s.choices.mini.ring = on),
            Row::toggle("mini-tap", "Tocca la copertina per riprodurre o mettere in pausa", "", m.tap_cover, |s, on| s.choices.mini.tap_cover = on),
            key("mini-key-previous", "Indietro", m.key_previous, |m| &mut m.key_previous).says(MOVE),
            key("mini-key-play", "Pulsante Riproduci/Pausa", m.key_play, |m| &mut m.key_play).says(MOVE),
            key("mini-key-next", "Avanti", m.key_next, |m| &mut m.key_next).says(MOVE),
            key("mini-key-add", "Aggiungi alla playlist", m.key_add, |m| &mut m.key_add),
            key("mini-key-follow", "Iscriviti", m.key_follow, |m| &mut m.key_follow),
            key("mini-key-like", "Mi piace", m.key_like, |m| &mut m.key_like),
        ]);
        groups.push(group("Controlli", rows));
    }
    if m.kind == 1 {
        groups.push(group("Controlli", vec![
            key("mini-add", "Aggiungi alla playlist", m.add, |m| &mut m.add),
            key("mini-like", "Mi piace", m.like, |m| &mut m.like),
            key("mini-follow", "Iscriviti", m.follow, |m| &mut m.follow),
        ]));
    }
    page("mini-player", "Mini lettore", "appearance", groups)
}

impl Engine {
    pub(super) fn look_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let system = self.app.upgrade().is_some_and(|app| app.global::<Look>().get_has_system());
        let matugen = c.matugen && system;

        let mut theme = vec![Row::choice("mode", "Modalità tema", "", &["Automatica", "Chiaro", "Scuro", "Nero puro"], c.mode, |s, i| s.choices.mode = i)];
        {
            let note = if cfg!(target_os = "android") { "Il telefono può metterci qualche secondo a cambiarla" } else if cfg!(windows) { "Accanto all'orologio e nella barra delle applicazioni" } else { "Accanto all'orologio e nella finestra, dove il desktop la mostra" };
            let chosen = ICONS.iter().position(|i| i.0 == c.phone.icon).unwrap_or(0);
            let names = ICONS.map(|i| i.1);
            theme.push(Row::choice("app-icon", "Icona dell'app", note, &names, chosen as i32, |s, i| s.choices.phone.icon = ICONS[(i as usize).min(ICONS.len() - 1)].0.into()));
        }
        if system {
            theme.push(Row::toggle("matugen", "Colori Matugen", "Usa la palette dello sfondo che Matugen salva in ~/.config/kalulu/matugen.properties", c.matugen, |s, on| s.choices.matugen = on));
        }
        theme.extend([
            Row::toggle("material-you", "Material You", "Usa una combinazione di colori Material generata", c.material_you, |s, on| s.choices.material_you = on).when(!matugen),
            Row::toggle("rounder", "Miglioramenti dell'interfaccia", "Copertine più arrotondate", c.rounder, |s, on| s.choices.rounder = on),
        ]);
        if !c.material_you && !matugen {
            let mut row = Row::choice("seed", "Colore tema", "Scegli il colore utilizzato per generare la palette dell'app", &[], c.seed, |s, i| s.choices.seed = i);
            row.data.kind = SettingKind::Colors;
            theme.push(row);
        }
        theme.extend([
            Row::toggle("dynamic", "Colori dalla copertina del brano", "Sostituisci i colori dell'app con quelli della copertina del brano attuale, se disponibile", c.dynamic, |s, on| s.choices.dynamic = on)
                .when(c.material_you && !matugen),
            Row::choice(
                "palette",
                "Stile tavolozza",
                "Cambia come l'app combina i colori generati per il tema",
                &["Dinamico", "Tenue", "Vivace", "Espressivo", "Arcobaleno", "Macedonia", "Monocromatico", "Neutrale", "Contenuto"],
                c.palette,
                |s, i| s.choices.palette = i,
            )
            .when(!matugen),
            Row::link("fonts", "Font", "Scelta e importazione dei font").shows(if c.font.is_empty() { "Sistema" } else { &c.font }),
        ]);

        let density = DENSITIES.iter().position(|d| (d - c.density).abs() < 0.01).unwrap_or(5);
        let densities: Vec<String> = DENSITIES.iter().map(|d| format!("{:.0}%", d * 100.0)).collect();
        let densities: Vec<&str> = densities.iter().map(String::as_str).collect();
        let appearance = page("appearance", "Aspetto", "", vec![
            group("Tema", theme),
            group("Varie", vec![Row::toggle(
                "long-titles",
                "Titoli dei brani su più righe",
                "Consenti ai titoli dei brani lunghi negli elenchi di andare a capo fino a 3 righe invece di venire troncati",
                c.long_titles,
                |s, on| s.choices.long_titles = on,
            )]),
            group("Libreria", vec![Row::choice(
                "columns",
                "Colonne griglia libreria",
                "Numero di colonne nella griglia della libreria",
                &["Automatico", "2", "3", "4", "5", "6", "7", "8"],
                if c.columns == 0 { 0 } else { c.columns - 1 },
                |s, i| s.choices.columns = if i == 0 { 0 } else { i + 1 },
            ), Row::link("collections", "Copertine delle raccolte", "Metti le tue immagini al posto di quelle di Brani che ti piacciono, Scaricati, Radio e altre")]),
            group("Display", vec![Row::choice(
                "density",
                "Densità display",
                "Dimensioni di testo, icone e controlli in tutta l'app",
                &densities,
                density as i32,
                |s, i| s.choices.density = DENSITIES[(i as usize).min(DENSITIES.len() - 1)],
            )]),
            group("Schede di navigazione", vec![
                Row::choice("first-page", "Scheda iniziale predefinita", "Scegli la scheda da aprire all'avvio dell'app", &["Home", "Cerca", "Libreria"], c.first_page, |s, i| s.choices.first_page = i),
                Row::toggle("bottom-bar", "Forza la barra di navigazione inferiore", "", c.bottom_bar, |s, on| s.choices.bottom_bar = on),
            ]),
            group("Layout", vec![Row::switch(
                "tray",
                "Riduci a icona nella barra delle applicazioni",
                "Chiudendo la finestra Kalulu resta nella barra delle applicazioni e la musica continua",
                c.tray,
                |e, on| {
                    e.choose(|s| s.choices.tray = on);
                    e.show_tray();
                },
            )]),
            group("Lettore", vec![
                Row::link("player-style", "Stile lettore", "Lettore, copertina, sfondi, cursore, colore dei pulsanti"),
                Row::link("artwork", "Copertina", "Canvas, copertine animate, fonti e qualità video"),
                Row::link("mini-player", "Mini lettore", "Disposizione, copertine e pulsanti di riproduzione"),
                Row::toggle("mini-videos", "Riproduci video nel mini lettore", if saved.motion.videos { "Mostra i video musicali quando il mini lettore è ridotto" } else { "Attiva prima Riproduci video musicali nelle impostazioni della copertina" }, c.mini.videos, |s, on| s.choices.mini.videos = on)
                    .when(saved.motion.videos),
            ]),
            group("Gesti sui brani", vec![
                Row::slider("swipe", "Sensibilità di scorrimento", "Regola la facilità con cui uno scorrimento cambia brano", c.mini.swipe, 73.0, (0.0, 100.0, 1.0), format!("{:.0}%", c.mini.swipe), |s, v| s.choices.mini.swipe = v),
                Row::toggle("swipe-cover", "Scorri la copertina per cambiare brano", "", c.mini.swipe_cover, |s, on| s.choices.mini.swipe_cover = on),
            ]),
        ]);

        let style = page("player-style", "Stile lettore", "appearance", vec![
            group("Layout", vec![
                Row::widget("w:cover", "Copertina o vinile", "Come si vede il brano in ascolto"),
                Row::toggle("cover-zoom", "Ingrandisci la copertina al tocco", "Toccandola si apre grande al centro, e si inclina con la luce che ci scorre sopra", c.cover_zoom, |s, on| s.choices.cover_zoom = on),
                Row::toggle("cover-live", "Copertina 3D nel lettore", if cfg!(target_os = "android") { "Si inclina e riflette la luce muovendo il telefono, anche senza ingrandirla. Usa un po' più di batteria" } else { "Riflette la luce anche senza ingrandirla" }, c.cover_live, |s, on| s.choices.cover_live = on),
                Row::toggle("cast-button", "Pulsante di trasmissione", "Mostra nel lettore il pulsante dei dispositivi", c.cast_button, |s, on| s.choices.cast_button = on),
                Row::toggle("square-play", "Pulsante Riproduci rettangolare arrotondato", "", c.square_play, |s, on| s.choices.square_play = on),
                Row::toggle("mono", "Controlli lettore monocromatico", "Utilizza i pulsanti bianchi in modalità scura e quelli neri in modalità chiara al posto dei colori del tema", c.mono_controls, |s, on| s.choices.mono_controls = on),
                Row::toggle("swapped", "Inverti i pulsanti del lettore e le informazioni del brano", "Mette i controlli a sinistra e le informazioni del brano al centro", c.swap_controls, |s, on| s.choices.swap_controls = on),
            ]),
            group("Sfondo", vec![
                Row::choice("backdrop", "Sfondo", "", &["Gradiente", "Copertina sfocata", "Liquido", "Tinta unita"], c.backdrop, |s, i| s.choices.backdrop = i),
                Row::choice("show-style", "Stile del visualizer", "", &crate::visualizer::STYLES, c.show_style, |s, i| s.choices.show_style = i),
                Row::choice("show-palette", "Colori del visualizer", "", &crate::visualizer::PALETTES, c.show_palette, |s, i| s.choices.show_palette = i),
                Row::choice("visualizer", "Visualizer in tempo reale", "", &["Ovunque", "Solo a schermo intero", "Mai"], c.visualizer, |s, i| s.choices.visualizer = i),
            ]),
            group("Barra di avanzamento", vec![
                Row::choice("slider", "Stile cursore", "", &["Ondulato", "Dritto"], i32::from(!saved.wavy), |s, i| s.wavy = i == 0),
                Row::slider("thickness", "Spessore cursore", "", c.thickness, 4.0, (2.0, 10.0, 1.0), format!("{:.0}", c.thickness), |s, v| s.choices.thickness = v),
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
        let artwork = page("artwork", "Copertina", "appearance", vec![
            group("Riproduzione", vec![
                Row::switch("canvas", "Canvas", "Riproduci i video Canvas di Spotify e YouTube sullo sfondo del lettore aperto quando disponibili. Richiede più spazio di archiviazione e dati", films.canvas, |e, on| e.film(|f| f.canvas = on)),
                Row::switch("covers", "Copertine animate", "Mostra le copertine animate da Apple Music, quando disponibili. Richiede più spazio di archiviazione e dati", films.covers, |e, on| e.film(|f| f.covers = on)),
                Row::pick("cover-size", "Qualità copertine animate", "Le clip a risoluzione singola usano la risoluzione originale", &SIZE_NAMES, size_at(films.cover_size), |e, i| e.film(|f| f.cover_size = SIZES[i.min(3)])).when(films.covers),
            ]),
            noted("Ordine fonti Canvas", "Scegli la priorità delle fonti: si vede la prima che ha qualcosa per il brano. Quelle di Spotify e YouTube fanno da sfondo, quella di Apple Music anima la copertina.", sources),
            group("Canvas video di YouTube", vec![
                Row::pick("canvas-height", "Qualità canvas di YouTube", "Risoluzione per i video musicali di YouTube usati come sfondo canvas", &HEIGHT_NAMES, height_at(films.canvas_height), |e, i| e.film(|f| f.canvas_height = HEIGHTS[i.min(5)])).when(films.canvas && films.videos),
            ]),
            group("Artisti", vec![
                Row::switch("artist-images", "Immagini artista Apple Music", "Usa immagini profilo ad alta risoluzione di Apple Music nelle pagine degli artisti", films.artist_images, |e, on| e.film(|f| f.artist_images = on)),
                Row::switch("artist-videos", "Video profili artista Apple Music", "Riproduci i video profilo animati di Apple Music nelle pagine degli artisti quando disponibili", films.artist_videos, |e, on| e.film(|f| f.artist_videos = on)),
                Row::pick("artist-size", "Qualità video profilo artista", "Scegli la risoluzione massima per i video animati del profilo artista", &SIZE_NAMES, size_at(films.artist_video_size), |e, i| e.film(|f| f.artist_video_size = SIZES[i.min(3)])).when(films.artist_videos),
            ]),
            group("Video musicali", vec![
                Row::switch("videos", "Riproduci video musicali", "Mostra il video per i brani che ne hanno uno (consuma più dati)", films.videos, |e, on| {
                    e.film(|f| f.videos = on);
                    if !on {
                        e.set_video(false);
                    }
                }),
                Row::pick("video-height", "Qualità video musicale", "Risoluzione predefinita per i video musicali", &HEIGHT_NAMES, height_at(films.video_height), |e, i| e.film(|f| f.video_height = HEIGHTS[i.min(5)])).when(films.videos),
            ]),
        ]);

        let fonts = self.fonts.borrow().clone();
        let mut names = vec!["Sistema"];
        names.extend(fonts.iter().map(String::as_str));
        let chosen = fonts.iter().position(|f| *f == c.font).map_or(0, |i| i as i32 + 1);
        let mut downloads: Vec<Row> = crate::fonts::DOWNLOADS
            .iter()
            .filter(|d| !fonts.iter().any(|f| f == d.name))
            .map(|d| Row::action(&format!("font:{}", d.name), d.name, "Scarica e usa", move |e| e.download_font(d)))
            .collect();
        downloads.push(Row::action("font-import", "Importa font", "Scegli un file TTF o OTF dal computer", |e| e.import_font()));
        let fonts_page = page("fonts", "Font", "appearance", vec![
            group("Font", vec![{
                let fonts = fonts.clone();
                Row::choice("font", "Font dell'app", "", &names, chosen, move |s, i| {
                    s.choices.font = (i as usize).checked_sub(1).and_then(|i| fonts.get(i)).cloned().unwrap_or_default()
                })
            }]),
            group("Download rapido font", downloads),
        ]);
        let mut covers: Vec<Row> = covered::COLLECTIONS
            .iter()
            .map(|(id, title, ..)| {
                let own = self.own_cover(id).is_some();
                Row::action(&format!("cover:{id}"), title, if own { "Immagine scelta da te" } else { "Copertina originale" }, move |e| e.choose_cover((*id).into()))
            })
            .collect();
        covers.push(
            Row::action("covers-back", "Rimetti tutte le copertine originali", "", |e| {
                let ids: Vec<String> = e.saved.borrow().library.covers.keys().cloned().collect();
                ids.iter().for_each(|id| e.use_cover(id, None));
                e.toast("Copertine rimesse");
            })
            .asks("Le immagini che hai scelto vengono tolte dalla libreria.")
            .when(!saved.library.covers.is_empty()),
        );
        let covers = page("collections", "Copertine delle raccolte", "appearance", vec![noted("Raccolte", "Tocca una raccolta per scegliere un'immagine. Per le tue playlist usa «Cambia copertina» nel menu coi tre puntini.", covers)]);
        let names: Vec<&str> = std::iter::once("Nessuna").chain(spots::ALL.iter().map(|s| s.1)).collect();
        let icons = ["Prima icona", "Seconda icona", "Terza icona"].iter().enumerate().map(|(at, title)| {
            let chosen = c.top_icons.get(at).and_then(|id| spots::ALL.iter().position(|s| s.0 == id)).map_or(0, |i| i as i32 + 1);
            Row::choice(&format!("icon:{at}"), title, "", &names, chosen, move |s, i| {
                let id = (i as usize).checked_sub(1).and_then(|i| spots::ALL.get(i)).map(|s| s.0);
                spots::place(&mut s.choices.top_icons, at, id);
            })
        });
        let menu = spots::ALL.iter().map(|(id, title, _)| {
            let on = spots::shown(&c.spots, id);
            Row::toggle(&format!("spot:{id}"), title, "", on, move |s, on| {
                s.choices.spots.insert((*id).into(), on);
            })
        });
        let spots = page("spots", "Menu laterale e icone in alto", "", vec![
            noted("Icone in alto", if cfg!(target_os = "android") { "Stanno a destra del logo, nella Home." } else { "Stanno in cima alla Home, a destra del saluto." }, icons.collect()),
            noted("Menu laterale", "Impostazioni e Servizi collegati si aprono sempre anche toccando il profilo in cima al menu.", menu.collect()),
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
                let Some(name) = names.into_iter().next() else { return self.toast("In questo file non c'è un font") };
                let mut fonts = self.fonts.borrow_mut();
                if !fonts.contains(&name) {
                    fonts.push(name.clone());
                }
                drop(fonts);
                self.choose(|s| s.choices.font = name);
                self.refresh_prefs();
            }
            Err(why) => self.toast(&format!("Non riesco a usare il font: {why}")),
        }
    }

    fn download_font(self: &Rc<Self>, font: &'static crate::fonts::Download) {
        self.toast(&format!("Scarico {}…", font.name));
        work(move || crate::fonts::download(font), |e, files| {
            e.use_font(files.map(|files| files.iter().flat_map(|f| crate::fonts::register(f)).collect()));
        });
    }

    fn import_font(self: &Rc<Self>) {
        work(
            || {
                let path = crate::FileDialog::new().set_title("Importa font").add_filter("Font", &["ttf", "otf"]).pick_file()?;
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
