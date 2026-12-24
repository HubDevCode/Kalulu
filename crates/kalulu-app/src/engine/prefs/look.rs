//! Aspetto: tema, font, disposizione, lettore e copertina.

use super::*;
use kalulu_visuals::{Settings as Films, Size, Source};

const DENSITIES: [f32; 10] = [2.0, 1.75, 1.5, 1.25, 1.15, 1.0, 0.85, 0.75, 0.65, 0.55];
const SIZES: [Size; 4] = [Size::Low, Size::Medium, Size::High, Size::Original];
const SIZE_NAMES: [&str; 4] = ["360p", "720p", "1080p", "Originale"];
const HEIGHTS: [u32; 4] = [360, 480, 720, 1080];

fn size_at(size: Size) -> i32 {
    SIZES.iter().position(|s| *s == size).unwrap_or(1) as i32
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::MusicVideo => "Video musicali di YouTube",
        Source::SpotifyCanvas => "Spotify Canvas",
        Source::AppleMusic => "Apple Music",
    }
}

/// Le fonti in ordine, comprese quelle spente.
fn order(films: &Films) -> Vec<Source> {
    let mut all = films.order.clone();
    all.extend(Films::default().order.into_iter().filter(|s| !films.order.contains(s)));
    all
}

/// Sposta un elemento di un posto, se c'è spazio.
pub(super) fn shift<T>(all: &mut [T], at: usize, by: i32) {
    if let Some(to) = at.checked_add_signed(by as isize).filter(|to| *to < all.len()) {
        all.swap(at, to);
    }
}

impl Engine {
    pub(super) fn look_pages(&self) -> Vec<Page> {
        let saved = self.saved.borrow();
        let c = &saved.choices;
        let system = self.app.upgrade().is_some_and(|app| app.global::<Look>().get_has_system());
        let matugen = c.matugen && system;

        let mut theme = vec![Row::choice("mode", "Modalità tema", "", &["Automatica", "Chiaro", "Scuro", "Nero puro"], c.mode, |s, i| s.choices.mode = i)];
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
            )]),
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
                Row::link("artwork", "Copertina", "Copertine animate, fonti delle immagini e qualità video"),
            ]),
        ]);

        let style = page("player-style", "Stile lettore", "appearance", vec![
            group("Layout", vec![
                Row::widget("w:cover", "Copertina o vinile", "Come si vede il brano in ascolto"),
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
        let sources = order(films);
        let rows = sources.iter().enumerate().map(|(i, source)| {
            let source = *source;
            // Apple Music segue l'interruttore delle copertine animate.
            let apple = source == Source::AppleMusic;
            let on = if apple { films.covers } else { !films.off.contains(&source) };
            Row::switch(&format!("film:{}", source_name(source)), source_name(source), "", on, move |e, on| {
                e.film(|f| {
                    f.off.retain(|s| *s != source);
                    if !on && !apple {
                        f.off.push(source);
                    }
                    if apple {
                        f.covers = on;
                    }
                })
            })
            .when(apple || films.canvas)
            .shifts(move |e, by| {
                e.film(|f| {
                    let mut all = order(f);
                    shift(&mut all, i, by);
                    f.order = all;
                })
            })
        });
        let artwork = page("artwork", "Copertina", "appearance", vec![
            group("Riproduzione", vec![
                Row::switch("canvas", "Canvas", "Riproduci i video Canvas di Spotify e YouTube al posto della copertina quando disponibili. Richiede più spazio di archiviazione e dati", films.canvas, |e, on| e.film(|f| f.canvas = on)),
                Row::switch("covers", "Copertine animate", "Mostra le copertine animate da Apple Music, quando disponibili. Richiede più spazio di archiviazione e dati", films.covers, |e, on| e.film(|f| f.covers = on)),
                Row::pick("cover-size", "Qualità copertine animate", "Le clip a risoluzione singola usano la risoluzione originale", &SIZE_NAMES, size_at(films.cover_size), |e, i| e.film(|f| f.cover_size = SIZES[i.min(3)])).when(films.covers),
            ]),
            noted("Fonti copertine", "Scegli la priorità delle fonti per le copertine animate: vince la prima che ha il brano.", rows.collect()),
            group("Artisti", vec![
                Row::switch("artist-images", "Immagini artista Apple Music", "Usa immagini profilo ad alta risoluzione di Apple Music nelle pagine degli artisti", films.artist_images, |e, on| e.film(|f| f.artist_images = on)),
                Row::switch("artist-videos", "Video profili artista Apple Music", "Riproduci i video profilo animati di Apple Music nelle pagine degli artisti quando disponibili", films.artist_videos, |e, on| e.film(|f| f.artist_videos = on)),
                Row::pick("artist-size", "Qualità video profilo artista", "Scegli la risoluzione massima per i video animati del profilo artista", &SIZE_NAMES, size_at(films.artist_video_size), |e, i| e.film(|f| f.artist_video_size = SIZES[i.min(3)])).when(films.artist_videos),
            ]),
            group("Canvas video di YouTube", vec![Row::pick(
                "video-height",
                "Qualità canvas di YouTube",
                "Risoluzione per i video musicali di YouTube usati al posto della copertina",
                &["360p", "480p", "720p", "1080p"],
                HEIGHTS.iter().position(|h| *h == films.video_height).unwrap_or(1) as i32,
                |e, i| e.film(|f| f.video_height = HEIGHTS[i.min(3)]),
            )
            .when(films.canvas)]),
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
        vec![appearance, style, artwork, fonts_page]
    }

    fn film(self: &Rc<Self>, change: impl FnOnce(&mut Films)) {
        change(&mut self.saved.borrow_mut().motion);
        self.visuals.set_settings(self.saved.borrow().motion.clone());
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
                let path = rfd::FileDialog::new().set_title("Importa font").add_filter("Font", &["ttf", "otf"]).pick_file()?;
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
    fn rows_move_only_where_there_is_room() {
        let mut all = [1, 2, 3];
        shift(&mut all, 0, -1);
        shift(&mut all, 2, 1);
        assert_eq!(all, [1, 2, 3]);
        shift(&mut all, 0, 1);
        assert_eq!(all, [2, 1, 3]);
    }

    #[test]
    fn missing_sources_go_last() {
        let films = Films { order: vec![Source::AppleMusic], ..Default::default() };
        assert_eq!(order(&films), [Source::AppleMusic, Source::MusicVideo, Source::SpotifyCanvas]);
    }
}
