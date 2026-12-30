//! Le copie da cui ripartire: quelle nella cartella di Kalulu e quelle nella cartella scelta da chi lo usa,
//! che restano anche disinstallando.

use kalulu_lang::{tr, trf};
use super::*;
use crate::{BackupCopy, Restoring};
use kalulu_data::{COPIES_KEPT, SavedCopy, Way, copy_time, saved_copies};
use std::path::Path;
use std::sync::Mutex;

/// Una copia trovata. Sul telefono quelle della cartella scelta hanno un indirizzo di Android al posto del file.
pub(super) struct Found {
    place: Place,
    name: String,
    at: i64,
    size: u64,
    safety: bool,
    /// Dove sta, detto a chi guarda.
    kind: String,
}

#[derive(Clone)]
enum Place {
    Here(PathBuf),
    #[cfg_attr(target_os = "android", allow(dead_code))]
    There(PathBuf),
}

/// La cartella scelta, vista dal computer.
#[cfg(not(target_os = "android"))]
mod folder {
    use super::*;

    /// La cartella non si crea: se il disco non è collegato si finirebbe per scrivere altrove.
    pub fn put(folder: &str, from: &Path, name: &str) -> Result<(), String> {
        let (part, whole) = (Path::new(folder).join(format!("{name}.part")), Path::new(folder).join(name));
        std::fs::copy(from, &part).and_then(|_| std::fs::rename(&part, whole)).map_err(|e| {
            std::fs::remove_file(&part).ok();
            e.to_string()
        })
    }

    pub fn remove(folder: &str, name: &str) {
        std::fs::remove_file(Path::new(folder).join(name)).ok();
    }

    /// Nome, indirizzo, peso e quando è stato scritto.
    pub fn list(folder: &str) -> Vec<(String, PathBuf, u64, i64)> {
        let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
        files
            .filter_map(|f| {
                let about = f.metadata().ok().filter(|m| m.is_file())?;
                let at = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some((f.file_name().to_string_lossy().into_owned(), f.path(), about.len(), at.as_millis() as i64))
            })
            .collect()
    }

    pub fn bring(place: &Path) -> Option<PathBuf> {
        Some(place.into())
    }

    /// L'indirizzo e il nome da mostrare.
    pub fn pick() -> Option<(String, String)> {
        let folder = crate::FileDialog::new().set_title(tr("Folder for the backups")).pick_folder()?;
        let text = folder.to_string_lossy().into_owned();
        Some((text.clone(), text))
    }

    pub fn forget(_: &str) {}
}

/// La cartella scelta, vista dal telefono: ci si arriva solo chiedendo ad Android.
#[cfg(target_os = "android")]
mod folder {
    use super::*;
    use kalulu_phone::ask;
    use serde_json::{Value, json};

    pub fn put(folder: &str, from: &Path, name: &str) -> Result<(), String> {
        let done = ask("tree-put", &json!({ "tree": folder, "from": from, "name": name }).to_string());
        if done.is_empty() { Err(tr("Android won't let it be written").into()) } else { Ok(()) }
    }

    pub fn remove(folder: &str, name: &str) {
        ask("tree-remove", &json!({ "tree": folder, "name": name }).to_string());
    }

    pub fn list(folder: &str) -> Vec<(String, PathBuf, u64, i64)> {
        let all: Vec<Value> = serde_json::from_str(&ask("tree-list", folder)).unwrap_or_default();
        all.iter().filter_map(|f| Some((f["name"].as_str()?.to_owned(), f["uri"].as_str()?.into(), f["size"].as_u64()?, f["at"].as_i64()?))).collect()
    }

    pub fn bring(place: &Path) -> Option<PathBuf> {
        Some(ask("tree-bring", &place.to_string_lossy())).filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    pub fn pick() -> Option<(String, String)> {
        crate::phone::pick_tree()
    }

    pub fn forget(folder: &str) {
        ask("tree-forget", folder);
    }
}

/// Quelle portate da questo Kalulu nella cartella scelta, dalla più vecchia. Si tolgono solo queste: le copie di
/// un'installazione di prima restano, sennò un Kalulu appena rimesso e ancora vuoto le farebbe sparire.
#[derive(Default, Serialize, Deserialize)]
struct Sent {
    folder: String,
    names: Vec<String>,
}

/// Porta una copia nella cartella scelta, se non c'è già.
fn send(data: &Data, copy: &Path, to: &str) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(name) = copy.file_name().map(|n| n.to_string_lossy().into_owned()) else { return Ok(()) };
    let mut sent = data.get::<Sent>("backup", "outside").ok().flatten().filter(|s| s.folder == to).unwrap_or_else(|| Sent { folder: to.into(), names: Vec::new() });
    if sent.names.contains(&name) {
        return Ok(());
    }
    folder::put(to, copy, &name)?;
    sent.names.push(name);
    while sent.names.len() > COPIES_KEPT {
        folder::remove(to, &sent.names.remove(0));
    }
    data.put("backup", "outside", &sent).map_err(|e| e.to_string())
}

/// Dopo ogni copia automatica, e quando si apre Kalulu o si sceglie la cartella. Non va chiamata dalla grafica.
pub(super) fn deliver(data: &Data, copy: Option<&Path>, to: &str) {
    let Some(copy) = copy.filter(|_| !to.is_empty()) else { return };
    let trouble = send(data, copy, to).err();
    on_screen(move |e| {
        let was = e.outside_trouble.replace(trouble.is_some());
        if let Some(why) = &trouble {
            eprintln!("backup folder: {why}");
            e.toast(tr("I couldn't save the backup in your folder. Choose it again in settings"));
        }
        if was != trouble.is_some() {
            e.refresh_prefs();
        }
    });
}

/// L'ultima copia automatica.
pub(super) fn newest(here: &Path) -> Option<PathBuf> {
    saved_copies(here).into_iter().find(|c| !c.safety).map(|c| c.path)
}

/// Le cartelle dove di solito finisce una copia fatta a mano. Android non le lascia guardare: lì si sceglie.
#[cfg(target_os = "android")]
fn usual() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(target_os = "android"))]
fn usual() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from) else { return Vec::new() };
    let mut all: Vec<PathBuf> = ["", "Downloads", "Documents", "Desktop"].iter().map(|f| if f.is_empty() { home.clone() } else { home.join(f) }).collect();
    // Su Linux le cartelle hanno il nome nella lingua di chi le usa.
    let config = std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    let names = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    for line in names.lines() {
        let Some((key, folder)) = line.split_once('=') else { continue };
        if ["XDG_DOWNLOAD_DIR", "XDG_DOCUMENTS_DIR", "XDG_DESKTOP_DIR"].contains(&key.trim()) {
            let folder = folder.trim().trim_matches('"');
            all.push(folder.strip_prefix("$HOME/").map_or_else(|| folder.into(), |f| home.join(f)));
        }
    }
    all.sort();
    all.dedup();
    all
}

/// Vero se il nome è quello di una copia di Kalulu o di Meld. Che lo sia davvero si guarda aprendola.
fn looks_like_one(name: &str) -> bool {
    name.ends_with(".zip") && ["kalulu-", "meld-backup", "metrolist-backup"].iter().any(|p| name.starts_with(p))
}

/// Tutte le copie che si trovano da soli, dalla più recente e senza doppioni. `wide` guarda anche nelle cartelle solite.
fn all(here: &Path, there: &str, wide: bool) -> Vec<Found> {
    let ours = |c: SavedCopy| {
        let name = c.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let kind = if c.safety { tr("Before a restore") } else { tr("Automatic backup") };
        Found { place: Place::Here(c.path), name, at: c.at, size: c.size, safety: c.safety, kind: kind.into() }
    };
    let mut found: Vec<Found> = saved_copies(here).into_iter().map(ours).collect();
    let mut folders = Vec::new();
    if !there.is_empty() {
        folders.push((there.to_owned(), tr("In your folder").to_owned()));
    }
    for folder in if wide { usual() } else { Vec::new() } {
        folders.push((folder.to_string_lossy().into_owned(), folder.file_name().unwrap_or_default().to_string_lossy().into_owned()));
    }
    for (folder, called) in folders {
        for (name, place, size, written) in folder::list(&folder) {
            // Anche quelle fatte a mano, che si chiamano `kalulu-2026-12-30.zip`.
            if !looks_like_one(&name) || found.iter().any(|f| f.name == name) {
                continue;
            }
            let (at, safety) = copy_time(&name).unwrap_or((written, false));
            let kind = if safety { tr("Before a restore") } else if name.starts_with("kalulu-") { called.as_str() } else { "Meld" };
            found.push(Found { place: Place::There(place), at, size, safety, kind: kind.to_owned(), name });
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.at));
    found
}

fn row(found: &Found) -> BackupCopy {
    let when = chrono::DateTime::from_timestamp_millis(found.at).map(|at| at.with_timezone(&chrono::Local).format("%d/%m/%Y, %H:%M").to_string());
    let size = if found.size < 1 << 20 { format!("{} KB", found.size.div_ceil(1024)) } else { prefs::weight(found.size) };
    BackupCopy { title: when.unwrap_or_default().into(), note: format!("{} · {size}", found.kind).into(), safety: found.safety }
}

pub(super) fn connect(app: &App) {
    let restoring = app.global::<Restoring>();
    restoring.on_choose(|merge| {
        with(|e| {
            if let Some(path) = e.restoring.take() {
                e.restore_from(path, if merge { Way::Merge } else { Way::Replace });
            }
        })
    });
    restoring.on_search(|| with(|e| e.search_backups(false)));
    restoring.on_folder(|| {
        with(|_| {
            work(folder::pick, |e, picked| {
                if let Some((folder, name)) = picked {
                    // Resta la sua cartella: se le copie automatiche sono accese, continuano lì.
                    e.use_backup_folder(folder, name);
                    e.search_backups(true);
                }
            });
        })
    });
    restoring.on_other(|| {
        with(|e| {
            e.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
            e.pick_backup();
        })
    });
    restoring.on_open(|i| {
        with(|e| {
            let Some(place) = e.copies.borrow().get(i as usize).map(|f| f.place.clone()) else { return };
            e.ui(|app| app.global::<Restoring>().set_busy(true));
            e.read_backup(move || match place {
                Place::Here(path) => Some(path),
                Place::There(place) => folder::bring(&place),
            });
        })
    });
}

impl Engine {
    /// Mostra le copie che ci sono; se non ce ne sono si sceglie subito un file.
    pub(super) fn restore(&self) {
        let (here, there) = (self.auto_backup.folder().to_path_buf(), self.saved.borrow().choices.backup_folder.clone());
        work(
            move || all(&here, &there, false),
            |e, found| {
                if found.is_empty() {
                    return e.pick_backup();
                }
                e.ui(|app| {
                    let restoring = app.global::<Restoring>();
                    restoring.set_copies(list(found.iter().map(row).collect()));
                    restoring.set_busy(false);
                    restoring.set_picking(true);
                    app.global::<Nav>().set_dialog(Dialog::Backup);
                });
                e.copies.replace(found);
            },
        );
    }

    /// Per la configurazione iniziale: quelle trovate si vedono nella pagina. `chosen` se si è scelta una cartella.
    fn search_backups(&self, chosen: bool) {
        let (here, there) = (self.auto_backup.folder().to_path_buf(), self.saved.borrow().choices.backup_folder.clone());
        self.ui(|app| app.global::<Restoring>().set_searching(true));
        work(
            move || all(&here, &there, true),
            move |e, found| {
                e.ui(|app| {
                    let restoring = app.global::<Restoring>();
                    restoring.set_copies(list(found.iter().map(row).collect()));
                    restoring.set_busy(false);
                    restoring.set_looked(chosen);
                    restoring.set_searching(false);
                });
                e.copies.replace(found);
            },
        );
    }

    fn pick_backup(&self) {
        work(
            || {
                let files = crate::FileDialog::new().set_title(tr("Restore a backup"));
                files.add_filter(tr("Kalulu and Meld backups"), &["zip", "backup"]).add_filter(tr("All files"), &["*"]).pick_file()
            },
            |e, path| {
                if path.is_some() {
                    e.read_backup(move || path);
                }
            },
        );
    }

    /// Guarda di chi è la copia, poi chiede che cosa farne se c'è da scegliere.
    fn read_backup(&self, find: impl FnOnce() -> Option<PathBuf> + Send + 'static) {
        work(
            move || {
                let path = find().ok_or_else(|| tr("the file isn't there anymore").to_owned())?;
                kalulu_data::is_kalulu_backup(&path).map(|ours| (path, ours)).map_err(|e| e.to_string())
            },
            |e, read: Result<(PathBuf, bool), String>| {
                e.ui(|app| app.global::<Restoring>().set_busy(false));
                match read {
                    // Alla prima apertura non c'è ancora niente da unire.
                    Ok((path, true)) if e.saved.borrow().setup_done => {
                        e.restoring.replace(Some(path));
                        e.ui(|app| {
                            app.global::<Restoring>().set_picking(false);
                            app.global::<Nav>().set_dialog(Dialog::Backup);
                        });
                    }
                    // Una copia di Meld si aggiunge sempre: non c'è niente da scegliere.
                    Ok((path, _)) => {
                        e.ui(|app| app.global::<Nav>().set_dialog(Dialog::None));
                        e.restore_from(path, Way::Replace);
                    }
                    Err(why) => e.toast(&trf!("Couldn't read the backup: {why}", why = why)),
                }
            },
        );
    }

    /// Fa scegliere dove portare anche le copie automatiche. Chi la sceglie le vuole: se erano spente si accendono.
    pub(super) fn choose_backup_folder(self: &Rc<Self>) {
        work(folder::pick, |e, picked| {
            let Some((folder, name)) = picked else { return };
            let off = e.saved.borrow().choices.auto_backup == 0;
            e.use_backup_folder(folder.clone(), name);
            if off {
                e.choose(|s| s.choices.auto_backup = 1);
                e.toast(tr("Automatic backup is on: one copy a day, in your folder too"));
            }
            // Quella che c'è già ci va subito.
            let (data, here) = (e.data.clone(), e.auto_backup.folder().to_path_buf());
            std::thread::spawn(move || deliver(&data, newest(&here).as_deref(), &folder));
        });
    }

    /// Vuota, le copie restano solo nella cartella di Kalulu.
    pub(super) fn use_backup_folder(self: &Rc<Self>, folder: String, name: String) {
        let old = std::mem::replace(&mut *self.outside.lock().unwrap(), folder.clone());
        if !old.is_empty() && old != folder {
            std::thread::spawn(move || folder::forget(&old));
        }
        self.outside_trouble.set(false);
        self.choose(|s| (s.choices.backup_folder, s.choices.backup_folder_name) = (folder, name));
        self.refresh_prefs();
    }
}

#[cfg(all(test, not(target_os = "android")))]
mod tests {
    use super::*;
    use kalulu_data::backup_name;

    const DAY: i64 = 86_400_000;

    #[test]
    fn the_folder_keeps_the_last_ones_and_never_touches_the_others() {
        let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (data, to) = (Data::in_memory().unwrap(), there.path().to_string_lossy().into_owned());
        // Le copie di un'installazione di prima, una fatta a mano e un file che non c'entra.
        let before = format!("{}.zip", backup_name("kalulu-backup", 5 * DAY));
        for name in [before.as_str(), "kalulu-2026-12-30.zip", "foto.zip"] {
            std::fs::write(there.path().join(name), "x").unwrap();
        }
        let name = |day: i64| format!("{}.zip", backup_name("kalulu-backup", (100 + day) * DAY));
        for day in 0..13 {
            let path = here.path().join(name(day));
            std::fs::write(&path, "copia").unwrap();
            send(&data, &path, &to).unwrap();
            send(&data, &path, &to).unwrap();
        }
        let there_is = |name: &str| there.path().join(name).exists();
        assert!(!there_is(&name(2)) && there_is(&name(3)) && there_is(&name(12)));
        assert!(there_is(&before) && there_is("kalulu-2026-12-30.zip") && there_is("foto.zip"));
        assert!(std::fs::read_dir(there.path()).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().ends_with(".part")));

        // Dieci portate più le due di prima; quelle che stanno in tutti e due i posti si vedono una volta.
        let found = all(here.path(), &to, false);
        assert_eq!(found.len(), 13 + 2);
        assert!(found.windows(2).all(|w| w[0].at >= w[1].at) && !found.iter().any(|f| f.name == "foto.zip"));
        assert_eq!(newest(here.path()), Some(here.path().join(name(12))));

        // Un disco staccato non si inventa.
        let gone = there.path().join("staccato").to_string_lossy().into_owned();
        assert!(send(&data, &here.path().join(name(12)), &gone).is_err() && !Path::new(&gone).exists());
    }
}
