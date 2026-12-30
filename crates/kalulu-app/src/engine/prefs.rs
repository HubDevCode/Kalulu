//! Le impostazioni come in Meld: pagine, gruppi e righe si descrivono qui e la grafica li disegna.
//! Ogni riga porta con sé che cosa fare quando la si tocca, così non c'è un elenco a parte da tenere pari.

use kalulu_lang::{mark, tr};
mod listen;
mod look;
mod rest;
pub(super) use rest::weight;
mod services;
mod famous;
mod setup;
mod thread;
pub(super) use services::service_name;

use super::*;

/// Che cosa ha fatto chi usa l'app su una riga.
pub(super) enum Value {
    On(bool),
    Pick(usize),
    Number(f32),
    Text(String),
    Press,
    /// Una riga spostata su o giù.
    Shift(i32),
}

type Act = Box<dyn Fn(&Rc<Engine>, Value)>;

pub(super) struct Row {
    pub(super) data: Setting,
    act: Act,
}

pub(super) struct Group {
    pub(super) title: &'static str,
    note: &'static str,
    pub(super) rows: Vec<Row>,
}

pub(super) struct Page {
    pub(super) id: &'static str,
    pub(super) title: &'static str,
    /// Da dove ci si arriva; vuoto se sta nell'elenco.
    parent: &'static str,
    pub(super) groups: Vec<Group>,
}

/// L'elenco a sinistra: titolo, pagine con icona e sottotitolo.
const ROOT: [(&str, &[(&str, i32, &str, &str)]); 5] = [
    (mark("Interface"), &[
        ("appearance", 2, mark("Appearance"), mark("Theme, font and player look")),
        ("spots", 22, mark("Side menu and top icons"), mark("Choose the menu items and up to 3 icons on Home")),
        ("content", 3, mark("Content"), mark("Language, feed, browsing")),
    ]),
    (mark("Playback"), &[
        ("player", 4, mark("Player and audio"), mark("Audio, transitions, queue")),
        ("lyrics", 5, mark("Lyrics"), mark("Finding and translating lyrics")),
    ]),
    (mark("Privacy and security"), &[("privacy", 18, mark("Privacy"), mark("History, blocklists"))]),
    (mark("Storage and data"), &[
        ("storage", 13, mark("Storage"), mark("Cache, downloads")),
        ("backup", 7, mark("Backup and restore"), mark("Backups and imports")),
    ]),
    (mark("App and about"), &[("updates", 8, mark("App update"), mark("New versions and changelogs")), ("about", 9, mark("About"), if cfg!(target_os = "android") { mark("Version, diagnostics") } else { mark("Version, shortcuts, diagnostics") })]),
];
const SERVICES: &str = "services";

#[derive(Default)]
pub(super) struct Prefs {
    page: RefCell<String>,
    rows: RefCell<HashMap<String, Act>>,
    shown: RefCell<Vec<Rc<VecModel<Setting>>>>,
    /// Fin dove si era scorsa ogni pagina: tornandoci la si ritrova lì.
    spots: RefCell<HashMap<String, f32>>,
    /// Le righe della configurazione iniziale, un elenco per passo.
    steps: RefCell<Vec<Rc<VecModel<Setting>>>>,
}

impl Row {
    fn new(kind: SettingKind, id: &str, title: &str, note: &str, act: Act) -> Self {
        let data = Setting { id: id.into(), kind, title: title.into(), note: note.into(), enabled: true, ..Default::default() };
        Self { data, act }
    }

    /// Un interruttore che cambia una scelta salvata.
    pub(super) fn toggle(id: &str, title: &str, note: &str, on: bool, set: impl Fn(&mut Saved, bool) + 'static) -> Self {
        Self::switch(id, title, note, on, move |e, on| e.choose(|s| set(s, on)))
    }

    pub(super) fn switch(id: &str, title: &str, note: &str, on: bool, act: impl Fn(&Rc<Engine>, bool) + 'static) -> Self {
        let act = move |e: &Rc<Engine>, v| if let Value::On(on) = v { act(e, on) };
        let mut row = Self::new(SettingKind::Toggle, id, title, note, Box::new(act));
        row.data.on = on;
        row
    }

    pub(super) fn choice(id: &str, title: &str, note: &str, options: &[&str], chosen: i32, set: impl Fn(&mut Saved, i32) + 'static) -> Self {
        Self::pick(id, title, note, options, chosen, move |e, i| e.choose(|s| set(s, i as i32)))
    }

    fn pick(id: &str, title: &str, note: &str, options: &[&str], chosen: i32, act: impl Fn(&Rc<Engine>, usize) + 'static) -> Self {
        let act = move |e: &Rc<Engine>, v| if let Value::Pick(i) = v { act(e, i) };
        let mut row = Self::new(SettingKind::Choice, id, title, note, Box::new(act));
        row.data.shown = options.get(chosen.max(0) as usize).copied().unwrap_or_default().into();
        row.data.options = list(options.iter().map(|o| (*o).into()).collect());
        row.data.chosen = chosen;
        row
    }

    /// `range` è da, a, passo.
    pub(super) fn slider(id: &str, title: &str, note: &str, value: f32, initial: f32, range: (f32, f32, f32), shown: String, set: impl Fn(&mut Saved, f32) + 'static) -> Self {
        Self::knob(id, title, note, value, initial, range, shown, move |e, v| e.choose(|s| set(s, v)))
    }

    fn knob(id: &str, title: &str, note: &str, value: f32, initial: f32, range: (f32, f32, f32), shown: String, act: impl Fn(&Rc<Engine>, f32) + 'static) -> Self {
        let act = move |e: &Rc<Engine>, v| if let Value::Number(v) = v { act(e, v) };
        let mut row = Self::new(SettingKind::Slider, id, title, note, Box::new(act));
        (row.data.from, row.data.to, row.data.step) = range;
        (row.data.value, row.data.initial, row.data.shown) = (value, initial, shown.into());
        row
    }

    /// Come toccarla nella finestra.
    pub(super) fn touch(&self, e: &Rc<Engine>, value: Value) {
        (self.act)(e, value);
    }

    fn says(mut self, note: &str) -> Self {
        self.data.note = note.into();
        self
    }

    fn link(page: &str, title: &str, note: &str) -> Self {
        Self::new(SettingKind::Link, page, title, note, Box::new(|_, _| {}))
    }

    pub(super) fn action(id: &str, title: &str, note: &str, act: impl Fn(&Rc<Engine>) + 'static) -> Self {
        Self::new(SettingKind::Action, id, title, note, Box::new(move |e, v| if matches!(v, Value::Press) { act(e) }))
    }

    fn field(id: &str, title: &str, note: &str, text: &str, act: impl Fn(&Rc<Engine>, &str) + 'static) -> Self {
        let act = move |e: &Rc<Engine>, v| if let Value::Text(text) = v { act(e, text.trim()) };
        let mut row = Self::new(SettingKind::Field, id, title, note, Box::new(act));
        row.data.shown = text.into();
        row
    }

    pub(super) fn info(title: &str, note: &str) -> Self {
        Self::new(SettingKind::Info, title, title, note, Box::new(|_, _| {}))
    }

    /// Un pezzo di grafica fatto apposta; il titolo serve alla ricerca.
    pub(super) fn widget(id: &str, title: &str, note: &str) -> Self {
        Self::new(SettingKind::Widget, id, title, note, Box::new(|_, _| {}))
    }

    pub(super) fn icon(mut self, icon: i32) -> Self {
        self.data.icon = icon;
        self
    }

    pub(super) fn when(mut self, enabled: bool) -> Self {
        self.data.enabled = enabled;
        self
    }

    pub(super) fn shows(mut self, text: impl Into<SharedString>) -> Self {
        self.data.shown = text.into();
        self
    }

    /// Prima di fare si chiede.
    pub(super) fn asks(mut self, question: &str) -> Self {
        self.data.confirm = question.into();
        self
    }

    fn shifts(mut self, act: impl Fn(&Rc<Engine>, i32) + 'static) -> Self {
        self.data.movable = true;
        let before = self.act;
        self.act = Box::new(move |e, v| match v {
            Value::Shift(by) => act(e, by),
            v => before(e, v),
        });
        self
    }
}

/// Ciò che ha senso solo con una finestra, una tastiera o le cartelle di un computer.
const DESKTOP_ROWS: [&str; 5] = ["matugen", "bottom-bar", "swapped", "visualizer", "shortcuts"];

/// La stessa pagina per il telefono: senza le righe del computer, che non si nomina più.
fn for_phone(page: &mut Page) {
    for group in &mut page.groups {
        group.rows.retain(|r| !DESKTOP_ROWS.contains(&r.data.id.as_str()));
        for row in &mut group.rows {
            for text in [&mut row.data.note, &mut row.data.confirm] {
                if text.contains("computer") {
                    *text = [(tr("from your computer"), tr("from your phone")), (tr("this computer"), tr("this phone"))].iter().fold(text.to_string(), |t, (from, to)| t.replace(from, to)).into();
                }
            }
        }
    }
    page.groups.retain(|g| !g.rows.is_empty());
}

pub(super) fn group(title: &'static str, rows: Vec<Row>) -> Group {
    Group { title, note: "", rows }
}

pub(super) fn noted(title: &'static str, note: &'static str, rows: Vec<Row>) -> Group {
    Group { title, note, rows }
}

pub(super) fn page(id: &'static str, title: &'static str, parent: &'static str, groups: Vec<Group>) -> Page {
    Page { id, title, parent, groups }
}

/// Le parole cercate ci sono tutte, senza badare a maiuscole e accenti.
pub(super) fn matches(query: &str, texts: &[&str]) -> bool {
    let plain = |text: &str| -> String {
        let bare = |c| match c {
            'à' | 'á' => 'a',
            'è' | 'é' => 'e',
            'ì' | 'í' => 'i',
            'ò' | 'ó' => 'o',
            'ù' | 'ú' => 'u',
            c => c,
        };
        text.to_lowercase().chars().map(bare).collect()
    };
    let texts = plain(&texts.join(" "));
    plain(query).split_whitespace().all(|word| texts.contains(word))
}

/// L'elenco a sinistra non cambia mai.
pub(super) fn show_root(app: &App) {
    app.global::<crate::Prefs>().set_root(list(
        ROOT.iter()
            .map(|(title, pages)| {
                let rows = pages.iter().map(|(id, icon, title, note)| Row::link(id, tr(title), tr(note)).icon(*icon).data);
                SettingGroup { title: tr(title).into(), note: SharedString::new(), rows: list(rows.collect()) }
            })
            .collect(),
    ));
}

/// Qualche riga d'esempio, per le schermate senza motore.
pub(super) fn sample(app: &App) {
    show_root(app);
    let rows = |all: Vec<Row>| list(all.into_iter().map(|r| r.data).collect::<Vec<_>>());
    let mut seeds = Row::choice("seed", tr("Theme color"), tr("Choose the color used to generate the app's palette"), &[], 3, |_, _| {});
    seeds.data.kind = SettingKind::Colors;
    let theme = vec![
        Row::choice("mode", tr("Theme mode"), "", &[tr("Automatic"), tr("Light"), tr("Dark"), tr("Pure black")], 2, |_, _| {}),
        Row::toggle("material-you", "Material You", tr("Use a generated Material color scheme"), true, |_, _| {}),
        seeds,
        Row::link("fonts", tr("Font"), tr("Choose and import fonts")).shows(tr("System")),
    ];
    let more = vec![
        Row::slider("thickness", tr("Slider thickness"), "", 6.0, 4.0, (2.0, 10.0, 1.0), "6".into(), |_, _| {}),
        Row::toggle("source", "Spotify Canvas", "", false, |_, _| {}).shifts(|_, _| {}),
        Row::field("name", tr("Device name"), tr("How others see it"), tr("Laptop"), |_, _| {}),
        Row::action("clear", tr("Clear song cache"), "", |_| {}).shows("120 MB").asks(tr("Songs you played recently will have to be downloaded again.")),
    ];
    setup::sample(app);
    let prefs = app.global::<crate::Prefs>();
    prefs.set_page("appearance".into());
    prefs.set_title(tr("Appearance").into());
    prefs.set_groups(list(vec![
        SettingGroup { title: tr("Theme").into(), note: SharedString::new(), rows: rows(theme) },
        SettingGroup { title: tr("More").into(), note: tr("An explanation below the group.").into(), rows: rows(more) },
    ]));
}

pub(super) fn connect(app: &App) {
    show_root(app);
    setup::connect(app);
    let prefs = app.global::<crate::Prefs>();
    prefs.on_show(|page| with(|e| e.open_prefs(&page)));
    prefs.on_find(|spot| with(|e| e.go_to_row(&spot)));
    prefs.on_back(|| with(|e| e.prefs_back()));
    prefs.on_close(|| with(|e| e.close_prefs()));
    prefs.on_search(|query| with(|e| e.search_prefs(&query)));
    prefs.on_toggled(|id, on| with(|e| e.touch_row(&id, Value::On(on))));
    prefs.on_picked(|id, i| {
        with(|e| {
            e.ui(|app| app.global::<crate::Prefs>().set_opened(SharedString::new()));
            e.touch_row(&id, Value::Pick(i.max(0) as usize));
        })
    });
    prefs.on_moved(|id, v| with(|e| e.touch_row(&id, Value::Number(v))));
    prefs.on_pressed(|id| with(|e| e.touch_row(&id, Value::Press)));
    prefs.on_typed(|id, text| with(|e| e.touch_row(&id, Value::Text(text.into()))));
    prefs.on_shifted(|id, by| with(|e| e.touch_row(&id, Value::Shift(by))));
}

impl Engine {
    pub(super) fn pages(&self) -> Vec<Page> {
        let mut all = self.look_pages();
        all.extend(self.listen_pages());
        all.extend(self.rest_pages());
        all.push(self.update_page());
        all.extend(self.service_pages());
        if cfg!(target_os = "android") {
            all.iter_mut().for_each(for_phone);
        }
        if self.minimal() {
            minimal::quiet(&mut all);
        }
        all
    }

    /// Cambia una scelta salvata e la fa valere subito.
    pub(super) fn choose(self: &Rc<Self>, change: impl FnOnce(&mut Saved)) {
        change(&mut self.saved.borrow_mut());
        self.use_choices();
        self.ui(|app| {
            self.fill_options(app);
            self.fill_words(app);
        });
        self.apply_soon(250);
    }

    fn touch_row(self: &Rc<Self>, id: &str, value: Value) {
        self.ui(|app| app.global::<crate::Prefs>().set_marked(SharedString::new()));
        // L'azione può ricostruire le righe: intanto la sua resta fuori dall'elenco.
        let Some(act) = self.prefs.rows.borrow_mut().remove(id) else { return };
        act(self, value);
        self.prefs.rows.borrow_mut().entry(id.into()).or_insert(act);
        self.refresh_prefs();
        self.show_setup();
    }

    /// Apre le impostazioni a una pagina; vuota vuol dire dall'inizio.
    pub(super) fn open_prefs(self: &Rc<Self>, page: &str) {
        self.ui(|app| {
            let prefs = app.global::<crate::Prefs>();
            // Sul telefono si parte dall'elenco, sul computer dalla prima pagina.
            let page = if page.is_empty() && !app.global::<Look>().get_compact() { ROOT[0].1[0].0 } else { page };
            prefs.set_opened(SharedString::new());
            prefs.set_asking(SharedString::new());
            prefs.set_query(SharedString::new());
            prefs.set_marked(SharedString::new());
            self.prefs.page.replace(page.into());
            // Appena aperte non arrivano da nessun'altra pagina.
            if !prefs.get_open() {
                self.prefs.spots.borrow_mut().clear();
                prefs.set_starts(0.0);
                prefs.set_page(page.into());
            }
            prefs.set_open(true);
        });
        self.show_cache();
        self.refresh_prefs();
    }

    pub(super) fn close_prefs(&self) {
        self.ui(|app| app.global::<crate::Prefs>().set_open(false));
    }

    pub(super) fn prefs_back(self: &Rc<Self>) {
        let now = self.prefs.page.borrow().clone();
        let parent = self.pages().into_iter().find(|p| p.id == now).map(|p| p.parent).unwrap_or_default();
        let compact = self.app.upgrade().is_some_and(|app| app.global::<Look>().get_compact());
        let searching = self.app.upgrade().is_some_and(|app| !app.global::<crate::Prefs>().get_query().is_empty());
        if searching && compact && !now.is_empty() {
            // Dalla pagina si torna ai risultati.
            self.prefs.page.replace(String::new());
            self.ui(|app| app.global::<crate::Prefs>().set_marked(SharedString::new()));
            self.refresh_prefs();
        } else if searching {
            self.open_prefs(&now);
        } else if !parent.is_empty() || (compact && !now.is_empty() && now != SERVICES) {
            self.open_prefs(parent);
        } else {
            self.close_prefs();
        }
    }

    /// Sul computer la pagina a destra segue il primo risultato; sul telefono ci si va toccandolo.
    fn search_prefs(self: &Rc<Self>, query: &str) {
        let found = self.find_rows(query);
        let compact = self.app.upgrade().is_some_and(|app| app.global::<Look>().get_compact());
        let first = found.iter().flat_map(|(_, rows)| rows).map(|r| r.data.id.to_string()).next();
        self.ui(|app| {
            let prefs = app.global::<crate::Prefs>();
            prefs.set_query(query.into());
            prefs.set_marked(SharedString::new());
            let groups = found.into_iter().map(|(title, rows)| SettingGroup {
                title: title.into(),
                note: SharedString::new(),
                rows: list(rows.into_iter().map(|r| r.data).collect()),
            });
            prefs.set_found(list(groups.collect()));
        });
        if compact {
            self.prefs.page.replace(String::new());
            self.refresh_prefs();
        } else if let Some(first) = first {
            self.go_to_row(&first);
        } else {
            self.refresh_prefs();
        }
    }

    /// Le righe trovate, raccolte per pagina. Il loro id dice dove portano: `pagina#riga`.
    fn find_rows(&self, query: &str) -> Vec<(&'static str, Vec<Row>)> {
        if query.trim().is_empty() {
            return Vec::new();
        }
        let icon = |id: &str| ROOT.iter().flat_map(|(_, pages)| *pages).find(|p| p.0 == id).map(|p| p.1);
        let mut all: Vec<(&'static str, Vec<Row>)> = Vec::new();
        for page in self.pages() {
            let icon = icon(page.id).or_else(|| icon(page.parent)).unwrap_or(1);
            let mut rows = Vec::new();
            for g in &page.groups {
                let found = |r: &&Row| r.data.kind != SettingKind::Info && matches(query, &[&r.data.title, &r.data.note, page.title, g.title]);
                rows.extend(g.rows.iter().filter(found).map(|r| Row::link(&format!("{}#{}", page.id, r.data.id), &r.data.title, &r.data.note).icon(icon)));
            }
            // Prima quelle che hanno la parola nel nome.
            rows.sort_by_key(|r| !matches(query, &[&r.data.title]));
            if !rows.is_empty() {
                all.push((page.title, rows));
            }
        }
        all.sort_by_key(|(_, rows)| !matches(query, &[&rows[0].data.title]));
        all
    }

    /// Apre la pagina di un risultato, con la sua riga accesa in mezzo alle altre.
    fn go_to_row(self: &Rc<Self>, spot: &str) {
        let Some((page, row)) = spot.split_once('#') else { return };
        self.prefs.page.replace(page.into());
        self.ui(|app| {
            let prefs = app.global::<crate::Prefs>();
            prefs.set_opened(SharedString::new());
            prefs.set_asking(SharedString::new());
            prefs.set_marked(SharedString::new());
        });
        self.refresh_prefs();
        self.ui(|app| {
            let prefs = app.global::<crate::Prefs>();
            prefs.set_picked_spot(spot.into());
            prefs.set_marked(row.into());
        });
    }

    /// Ridisegna la pagina aperta. Se le righe sono le stesse le cambia dove stanno, così chi trascina
    /// un cursore non lo perde.
    pub(super) fn refresh_prefs(&self) {
        let Some(app) = self.app.upgrade() else { return };
        let prefs = app.global::<crate::Prefs>();
        if !prefs.get_open() {
            return;
        }
        self.show_presence();
        let now = self.prefs.page.borrow().clone();
        let mut groups: Vec<(SharedString, SharedString, Vec<Row>)> = Vec::new();
        let (mut title, mut nested, mut services, mut back) = ("", false, false, now.is_empty());
        for page in self.pages() {
            let own = page.id == now;
            if prefs.get_page() == page.id && page.parent == now {
                back = true;
            }
            if own {
                (title, nested) = (page.title, !page.parent.is_empty());
                services = page.id == SERVICES || page.id.starts_with("s:");
            }
            for g in page.groups {
                if own && !g.rows.is_empty() {
                    groups.push((g.title.into(), g.note.into(), g.rows));
                }
            }
        }
        let mut acts = self.prefs.rows.borrow_mut();
        acts.clear();
        let mut fresh = Vec::new();
        for (title, note, rows) in groups {
            let mut data = Vec::new();
            for row in rows {
                acts.insert(row.data.id.to_string(), row.act);
                data.push(row.data);
            }
            fresh.push((title, note, data));
        }
        let old = prefs.get_page();
        if old != now.as_str() {
            let mut spots = self.prefs.spots.borrow_mut();
            spots.insert(old.to_string(), prefs.get_scrolled());
            prefs.set_old_title(prefs.get_title());
            prefs.set_old_groups(prefs.get_groups());
            prefs.set_old_y(prefs.get_scrolled());
            prefs.set_old_page(old);
            let starts = if back { spots.get(&now).copied().unwrap_or(0.0) } else { 0.0 };
            prefs.set_starts(starts);
            prefs.set_scrolled(starts);
            prefs.set_way(if back { -1 } else { 1 });
            prefs.set_turns(prefs.get_turns() + 1);
            // Le righe di prima restano a quella che se ne va.
            self.prefs.shown.borrow_mut().clear();
        }
        prefs.set_page(now.into());
        prefs.set_title(title.into());
        prefs.set_nested(nested);
        prefs.set_services(services);
        let mut shown = self.prefs.shown.borrow_mut();
        let same = shown.len() == fresh.len()
            && shown.iter().zip(&fresh).all(|(old, (.., new))| {
                old.row_count() == new.len() && old.iter().zip(new).all(|(a, b)| a.id == b.id && a.kind == b.kind)
            });
        if same {
            for (old, (.., new)) in shown.iter().zip(fresh) {
                for (i, row) in new.into_iter().enumerate() {
                    old.set_row_data(i, row);
                }
            }
            return;
        }
        shown.clear();
        let mut all = Vec::new();
        for (title, note, rows) in fresh {
            let rows = Rc::new(VecModel::from(rows));
            shown.push(rows.clone());
            all.push(SettingGroup { title, note, rows: rows.into() });
        }
        prefs.set_groups(list(all));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_accents_and_order() {
        assert!(matches("qualita AUDIO", &["Qualità audio", "Più dati"]));
        assert!(matches("dati qualità", &["Qualità audio", "Più dati"]));
        assert!(!matches("testi", &["Audio quality"]));
    }

    #[test]
    fn the_phone_has_no_desktop_rows() {
        let row = |id| Row::action(id, "", "It stays on this computer", |_| {});
        let mut one = page("x", "", "", vec![group("", vec![row("matugen"), row("altro")]), group("", vec![row("shortcuts")])]);
        for_phone(&mut one);
        assert_eq!((one.groups.len(), one.groups[0].rows.len()), (1, 1));
        assert_eq!(one.groups[0].rows[0].data.note, "It stays on this phone");
    }

    #[test]
    fn rows_carry_what_they_do() {
        let row = Row::slider("x", "Title", "", 1.5, 1.0, (0.5, 2.0, 0.05), "1,5×".into(), |s, v| s.volume = v).asks("Sicuro?");
        assert_eq!((row.data.kind, row.data.value, row.data.initial), (SettingKind::Slider, 1.5, 1.0));
        assert_eq!(row.data.confirm, "Sicuro?");
        let row = Row::choice("y", "Scelta", "", &["Uno", "Due"], 1, |_, _| {});
        assert_eq!((row.data.shown.as_str(), row.data.options.row_count()), ("Due", 2));
    }
}
