//! Dice a Windows che i link `kalulu://` li apre questa copia di Kalulu, e con che nome e icona mostrarla.

use kalulu_windows::{Folder, folder, registry};
use std::io;
use std::path::{Path, PathBuf};

const LINKS: &str = r"Software\Classes\kalulu";
/// Il nome che `kalulu-app` dà al suo processo.
const IDENTITY: &str = r"Software\Classes\AppUserModelId\Kalulu";

fn icon() -> Option<PathBuf> {
    // Come su Linux: le prove la spostano con XDG_DATA_HOME.
    let own = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    Some(own.map(|d| d.join("kalulu")).or_else(|| Some(folder(Folder::Local)?.join("Kalulu")))?.join("icona.ico"))
}

/// Un file `.ico` con dentro un PNG così com'è: Windows li legge da Vista.
fn wrapped(png: &[u8]) -> Vec<u8> {
    let side = |at: usize| png.get(at..at + 4).and_then(|b| b.try_into().ok()).map_or(0, u32::from_be_bytes);
    // Zero vuol dire 256 o più.
    let short = |n: u32| u8::try_from(n).unwrap_or(0);
    let mut out = vec![0, 0, 1, 0, 1, 0, short(side(16)), short(side(20)), 0, 0, 1, 0, 32, 0];
    out.extend((png.len() as u32).to_le_bytes());
    out.extend(22_u32.to_le_bytes());
    out.extend(png);
    out
}

/// Mette da parte l'icona scelta: la prossima [`register`] la dà al computer.
pub fn set_icon(png: &[u8]) -> io::Result<()> {
    let (Some(file), new) = (icon(), wrapped(png)) else { return Ok(()) };
    if std::fs::read(&file).is_ok_and(|now| now == new) {
        return Ok(());
    }
    std::fs::create_dir_all(file.parent().unwrap_or(&file))?;
    std::fs::write(file, new)
}

/// Fa aprire a questa copia di Kalulu i link `kalulu://`. Non tocca niente se è già così.
pub fn register() -> io::Result<()> {
    register_at(LINKS, IDENTITY, &std::env::current_exe()?, icon().filter(|i| i.is_file()).as_deref())
}

fn register_at(links: &str, identity: &str, program: &Path, icon: Option<&Path>) -> io::Result<()> {
    let program = program.display();
    let picture = icon.map_or_else(|| format!("{program},0"), |i| i.display().to_string());
    let command = format!(r"{links}\shell\open\command");
    let mut wanted = vec![
        (links, "", "URL:Kalulu".to_string()),
        (links, "URL Protocol", String::new()),
        (command.as_str(), "", format!("\"{program}\" \"%1\"")),
        (identity, "DisplayName", "Kalulu".into()),
    ];
    let default = format!(r"{links}\DefaultIcon");
    wanted.push((&default, "", picture));
    if let Some(icon) = icon {
        wanted.push((identity, "IconUri", icon.display().to_string()));
    }
    for (key, name, value) in wanted {
        if registry::text(key, name).as_deref() != Some(value.as_str()) {
            registry::set(key, name, &value)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_open_this_program() {
        let base = format!(r"Software\Kalulu-prova-link-{}", std::process::id());
        let (links, identity) = (format!(r"{base}\kalulu"), format!(r"{base}\Kalulu"));
        let program = Path::new(r"C:\Il mio\Però\kalulu.exe");
        for _ in 0..2 {
            register_at(&links, &identity, program, None).unwrap();
        }
        let read = |key: &str, name: &str| registry::text(&format!(r"{links}{key}"), name);
        assert_eq!(read("", "URL Protocol").as_deref(), Some(""));
        assert_eq!(read(r"\shell\open\command", "").as_deref(), Some("\"C:\\Il mio\\Però\\kalulu.exe\" \"%1\""));
        assert_eq!(read(r"\DefaultIcon", "").as_deref(), Some(r"C:\Il mio\Però\kalulu.exe,0"));
        register_at(&links, &identity, program, Some(Path::new(r"C:\icona.ico"))).unwrap();
        assert_eq!(read(r"\DefaultIcon", "").as_deref(), Some(r"C:\icona.ico"));
        registry::remove(&base).unwrap();
    }

    #[test]
    fn a_png_becomes_an_icon() {
        let mut png = vec![0; 24];
        (png[19], png[22]) = (48, 1);
        let ico = wrapped(&png);
        assert_eq!((ico.len(), ico[6], ico[7], ico[14], ico[18]), (46, 48, 0, 24, 22));
        assert_eq!(&ico[22..], &png);
    }
}
