//! Dice al computer che i link `kalulu://` li apre questa copia di Kalulu.

/// Il file che dice al computer chi apre i link `kalulu://`. `None` se il percorso non ci si può scrivere.
fn entry(program: &str, icon: Option<&str>) -> Option<String> {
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
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=Kalulu\nNoDisplay=true\nExec=\"{quoted}\" %u\nMimeType=x-scheme-handler/kalulu;\nStartupWMClass=kalulu\n{icon}"
    ))
}

const ICON: &str = "kalulu/icona.png";

fn data() -> Option<std::path::PathBuf> {
    use std::{env, path::PathBuf};
    let own = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    own.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")))
}

/// L'icona scelta, se è già stata messa da parte.
#[cfg(not(target_os = "android"))]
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

/// Fa aprire a questa copia di Kalulu i link `kalulu://`. Non tocca niente se è già così.
pub fn register() -> std::io::Result<()> {
    use std::{env, fs, path::PathBuf, process::Command};
    const NAME: &str = "kalulu-link.desktop";
    // Dentro una AppImage il programma sta in una cartella che sparisce: conta il file vero.
    let program = match env::var_os("APPIMAGE") {
        Some(file) => PathBuf::from(file),
        None => env::current_exe()?,
    };
    let Some(data) = data() else { return Ok(()) };
    let icon = data.join(ICON);
    let icon = icon.to_str().filter(|_| icon.is_file());
    let Some(text) = program.to_str().and_then(|p| entry(p, icon)) else { return Ok(()) };
    let folder = data.join("applications");
    let file = folder.join(NAME);
    if fs::read_to_string(&file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    fs::write(&file, text)?;
    Command::new("xdg-mime").args(["default", NAME, "x-scheme-handler/kalulu"]).status()?;
    // Non c'è dappertutto, e senza funziona lo stesso.
    Command::new("update-desktop-database").arg(&folder).status().ok();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_path_is_quoted() {
        assert!(entry("/opt/Il mio/kalulu", None).unwrap().contains("\nExec=\"/opt/Il mio/kalulu\" %u\n"));
        assert!(entry("/a%b$c", None).unwrap().contains(r#"Exec="/a%%b\\$c" %u"#));
        assert_eq!(entry("/a\nExec=altro", None), None);
    }

    #[test]
    #[ignore = "scrive nelle cartelle dell'utente: va lanciata con HOME e XDG finti"]
    fn register_dal_vivo() {
        register().unwrap();
        register().unwrap();
    }
}
