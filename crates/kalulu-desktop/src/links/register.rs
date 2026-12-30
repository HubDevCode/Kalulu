//! Dice al computer che i link `kalulu://` li apre questa copia di Kalulu.

/// Il file che dice al computer chi apre i link `kalulu://`. `None` se il percorso non ci si può scrivere.
/// Con `listed` Kalulu sta anche nella lista delle applicazioni, finché il suo file esiste.
fn entry(program: &str, icon: Option<&str>, listed: bool) -> Option<String> {
    if program.is_empty() || program.chars().any(char::is_control) {
        return None;
    }
    // Le regole dei file .desktop: prima le virgolette, poi le barre della stringa.
    let mut quoted = String::new();
    for c in program.chars() {
        match c {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend([r"\\", c.encode_utf8(&mut [0; 4])]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    let icon = icon.filter(|i| !i.chars().any(char::is_control)).map(|i| format!("Icon={}\n", i.replace('\\', r"\\"))).unwrap_or_default();
    let place = if listed {
        let file = program.replace('\\', r"\\");
        format!("GenericName=Music Player\nGenericName[it]=Lettore di musica\nComment=Your Spotify library and YouTube Music in one player\nComment[it]=La tua libreria di Spotify e YouTube Music in un solo lettore\nCategories=AudioVideo;Audio;Player;\nKeywords=music;musica;spotify;youtube;radio;podcast;lyrics;\nTryExec={file}\n{OWN}\n")
    } else {
        "NoDisplay=true\n".into()
    };
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=Kalulu\n{place}Exec=\"{quoted}\" %u\nMimeType=x-scheme-handler/kalulu;\nStartupWMClass=kalulu\n{icon}"
    ))
}

const LINKS: &str = "kalulu-link.desktop";
const LISTED: &str = "kalulu.desktop";
/// Riconosce la voce scritta da noi, che si può riscrivere.
const OWN: &str = "X-Kalulu-Entry=1";

/// Vero se la voce nella lista possiamo scriverla noi: non c'è, è nostra, o apre un programma che non esiste più.
/// Una messa da chi usa il computer, o dal pacchetto di una distribuzione, non si tocca.
fn may_list(folder: &std::path::Path, program: &str) -> bool {
    let read = |file: &std::path::Path| std::fs::read_to_string(file).unwrap_or_default();
    // Strumenti come AppImageLauncher mettono una voce loro: due sarebbero di troppo.
    let others = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
    if others.filter(|f| f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("appimagekit"))).any(|f| read(&f).contains(program)) {
        return false;
    }
    let text = read(&folder.join(LISTED));
    let Some(opens) = text.lines().find_map(|l| l.strip_prefix("Exec=")) else { return true };
    let opens = match opens.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => opens.split_whitespace().next(),
    };
    let opens = opens.unwrap_or_default();
    // Le AppImage di prima scrivevano la cartella provvisoria, che sparisce alla chiusura.
    text.contains(OWN) || opens.starts_with("/tmp/.mount_") || (opens.starts_with('/') && !std::path::Path::new(opens).exists())
}

const ICON: &str = "kalulu/icona.png";

fn data() -> Option<std::path::PathBuf> {
    use std::{env, path::PathBuf};
    let own = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    own.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))
}

/// L'icona scelta, se è già stata messa da parte.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn icon() -> Option<std::path::PathBuf> {
    data().map(|d| d.join(ICON)).filter(|i| i.is_file())
}

/// Mette da parte l'icona scelta: la prossima [`register`] la dà al computer.
pub fn set_icon(png: &[u8]) -> std::io::Result<()> {
    let Some(file) = data().map(|d| d.join(ICON)) else { return Ok(()) };
    if std::fs::read(&file).is_ok_and(|now| now == png) {
        return Ok(());
    }
    std::fs::create_dir_all(file.parent().unwrap_or(&file))?;
    std::fs::write(file, png)
}

/// Fa aprire a questa copia di Kalulu i link `kalulu://`, e se è una AppImage la mette nella lista delle applicazioni.
/// Non tocca niente se è già così; se il file è stato spostato corregge la voce.
pub fn register() -> std::io::Result<()> {
    use std::{env, fs, process::Command, sync::Mutex};
    // All'avvio la chiamano in due, uno con l'icona.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    #[cfg(target_os = "linux")]
    let image = crate::appimage::file();
    #[cfg(not(target_os = "linux"))]
    let image: Option<std::path::PathBuf> = None;
    let single = image.is_some();
    // Dentro una AppImage il programma sta in una cartella che sparisce: conta il file vero.
    let program = match image {
        Some(file) => file,
        None => env::current_exe()?,
    };
    let Some(data) = data() else { return Ok(()) };
    let icon = data.join(ICON);
    let icon = icon.to_str().filter(|_| icon.is_file());
    let folder = data.join("applications");
    let listed = single && program.to_str().is_some_and(|p| may_list(&folder, p));
    let Some(text) = program.to_str().and_then(|p| entry(p, icon, listed)) else { return Ok(()) };
    let name = if listed { LISTED } else { LINKS };
    let file = folder.join(name);
    if fs::read_to_string(&file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    fs::write(&file, text)?;
    if listed {
        fs::remove_file(folder.join(LINKS)).ok();
    }
    Command::new("xdg-mime").args(["default", name, "x-scheme-handler/kalulu"]).status()?;
    // Non c'è dappertutto, e senza funziona lo stesso.
    Command::new("update-desktop-database").arg(&folder).status().ok();
    Ok(())
}

/// Toglie Kalulu dalla lista delle applicazioni, se la voce è nostra.
#[cfg(target_os = "linux")]
pub(crate) fn unlist() -> std::io::Result<()> {
    let Some(folder) = data().map(|d| d.join("applications")) else { return Ok(()) };
    let file = folder.join(LISTED);
    if std::fs::read_to_string(&file).is_ok_and(|text| text.contains(OWN)) {
        std::fs::remove_file(file)?;
    }
    std::fs::remove_file(folder.join(LINKS)).ok();
    std::process::Command::new("update-desktop-database").arg(&folder).status().ok();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_path_is_quoted() {
        assert!(entry("/opt/Il mio/kalulu", None, false).unwrap().contains("\nExec=\"/opt/Il mio/kalulu\" %u\n"));
        assert!(entry("/a%b$c", None, false).unwrap().contains(r#"Exec="/a%%b\\$c" %u"#));
        assert_eq!(entry("/a\nExec=altro", None, false), None);
    }

    #[test]
    fn the_list_shows_only_the_single_file() {
        let listed = entry("/home/a/Il mio.AppImage", None, true).unwrap();
        assert!(!listed.contains("NoDisplay") && listed.contains("\nTryExec=/home/a/Il mio.AppImage\n") && listed.contains(OWN));
        assert!(entry("/a", None, false).unwrap().contains("\nNoDisplay=true\n"));
    }

    #[test]
    fn only_our_entry_or_a_dead_one_is_rewritten() {
        let folder = std::env::temp_dir().join(format!("kalulu-voci-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mine = "/home/a/k.AppImage";
        let with = |text: &str| {
            std::fs::write(folder.join(LISTED), text).unwrap();
            may_list(&folder, mine)
        };
        assert!(may_list(&folder, mine));
        assert!(with(&entry("/bin/sh", None, true).unwrap()));
        assert!(with("Exec=/tmp/.mount_KaluluX/usr/bin/kalulu %U") && with("Exec=\"/non/esiste piu\" %u"));
        assert!(!with("Exec=/bin/sh %u") && !with("Exec=kalulu %u"));
        std::fs::remove_file(folder.join(LISTED)).unwrap();
        std::fs::write(folder.join("appimagekit_1-Kalulu.desktop"), format!("Exec={mine} %u")).unwrap();
        assert!(!may_list(&folder, mine));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    #[ignore = "scrive nelle cartelle dell'utente: va lanciata con HOME e XDG finti"]
    fn register_dal_vivo() {
        register().unwrap();
        register().unwrap();
    }
}
