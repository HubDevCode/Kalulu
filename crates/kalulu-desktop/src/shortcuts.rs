//! Le scorciatoie da tastiera di Meld: dal tasto premuto a quello che va fatto.

use kalulu_lang::mark;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Il carattere che scrive, qualunque sia la tastiera. Anche i numeri del tastierino.
    Char(char),
    Space,
    Left,
    Right,
    Up,
    Down,
    Escape,
    F5,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Il tasto con il logo: vale come Ctrl.
    pub logo: bool,
}

/// Una finestra che copre il resto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Modal {
    #[default]
    None,
    Search,
    Help,
    Other,
}

/// Che cosa c'è sullo schermo quando si preme il tasto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    /// Si sta scrivendo in un campo.
    pub typing: bool,
    pub modal: Modal,
    /// Nessun elemento ha la tastiera: le frecce su e giù regolano il volume.
    pub background: bool,
    /// Spazio e frecce comandano la musica e non l'elemento scelto con la tastiera.
    pub media_keys: bool,
    /// Un dispositivo chiede di abbinarsi: un tasto non deve rispondere per sbaglio.
    pub pairing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shortcut {
    /// Apre o chiude la ricerca.
    Search,
    /// Apre o chiude l'elenco delle scorciatoie.
    Help,
    Settings,
    /// I resoconti degli errori.
    Reports,
    /// Chiude quello che è aperto sopra, e alla fine torna alla pagina di prima.
    Back,
    Refresh,
    PlayPause,
    Next,
    Previous,
    /// Avanti e indietro dei secondi scelti nelle impostazioni.
    Forward,
    Rewind,
    /// Decimi della durata, da 0 a 9.
    SeekTenth(u8),
    /// Un decimo in più o in meno.
    VolumeUp,
    VolumeDown,
    /// Muto, o di nuovo il volume di prima.
    Mute,
    Shuffle,
    Repeat,
    /// I testi sopra al video.
    Subtitles,
    Video,
    /// Apre o chiude il player grande.
    Expand,
    Fullscreen,
    Lyrics,
    Queue,
    Devices,
    /// Mette o toglie il brano dai preferiti.
    Like,
    Home,
    Library,
}

/// Per la finestra che le elenca, divise per gruppo.
pub const LIST: &[(&str, &[(&str, &str)])] = &[
    (
        mark("Playback"),
        &[
            (mark("Space"), mark("Play or pause")),
            ("N, Ctrl →", mark("Next song")),
            ("P, Ctrl ←", mark("Previous song")),
            ("→", mark("Forward a few seconds")),
            ("←", mark("Back a few seconds")),
            ("0 – 9", mark("Jump to a tenth of the song")),
            ("S, Ctrl S", mark("Shuffle")),
            ("R, Ctrl R", mark("Repeat")),
            (mark("Alt Shift B"), mark("Like")),
        ],
    ),
    (
        "Volume",
        &[("↑, +, Ctrl ↑", mark("Up")), ("↓, -, Ctrl ↓", mark("Down")), (mark("M, Ctrl Shift ↓"), mark("Mute"))],
    ),
    (
        mark("View"),
        &[
            ("T", mark("Large player")),
            ("F", mark("Full screen")),
            ("L", mark("Lyrics")),
            (mark("Q, Alt Shift Q"), mark("Queue")),
            ("V", "Video"),
            ("C", mark("Lyrics over the video")),
            ("D", mark("Devices")),
        ],
    ),
    (
        mark("General"),
        &[
            ("Ctrl F, Ctrl K, Ctrl L, /", mark("Search")),
            (mark("Alt Shift H"), "Home"),
            (mark("Alt Shift 0"), mark("Library")),
            ("Ctrl ,, Ctrl P", mark("Settings")),
            ("Ctrl /, Ctrl `", mark("Shortcuts")),
            (mark("Ctrl Shift L"), mark("Error reports")),
            ("F5", mark("Refresh")),
            ("Esc, Alt ←", mark("Close or go back")),
        ],
    ),
];

impl Shortcut {
    /// `None` se il tasto va lasciato a chi ha la tastiera.
    pub fn find(key: Key, modifiers: Modifiers, context: Context) -> Option<Self> {
        let Modifiers {
            ctrl,
            alt,
            shift,
            logo,
        } = modifiers;
        let key = match key {
            Key::Char(c) => Key::Char(c.to_lowercase().next().unwrap_or(c)),
            key => key,
        };
        if context.pairing {
            return None;
        }
        if key == Key::Escape {
            return Some(Self::Back);
        }
        // Dentro alla finestra che hanno aperto, le stesse scorciatoie la chiudono.
        let general = match key {
            Key::Char('k' | 'f') => Some(Self::Search),
            Key::Char('/') if !alt => Some(Self::Help),
            Key::Char('`') => Some(Self::Help),
            Key::Char('l') if shift => Some(Self::Reports),
            Key::Char('l') => Some(Self::Search),
            Key::Char(',' | 'p') => Some(Self::Settings),
            _ => None,
        }
        .filter(|_| ctrl || logo);
        match (context.modal, general) {
            (Modal::None, Some(shortcut)) => return Some(shortcut),
            (Modal::None, None) => {}
            (Modal::Search, Some(Self::Search)) => return general,
            (Modal::Help, Some(Self::Help)) => return general,
            _ => return None,
        }
        if key == Key::F5 {
            return (!ctrl && !logo && !shift).then_some(Self::Refresh);
        }
        if context.typing {
            return None;
        }
        if ctrl || logo {
            return match key {
                Key::Right if !shift && !alt => Some(Self::Next),
                Key::Left if !shift && !alt => Some(Self::Previous),
                Key::Up if !shift && !alt => Some(Self::VolumeUp),
                Key::Down if !shift && !alt => Some(Self::VolumeDown),
                Key::Up | Key::Down if !alt => Some(Self::Mute),
                Key::Char('s') if !shift && !alt => Some(Self::Shuffle),
                Key::Char('r') if !shift && !alt => Some(Self::Repeat),
                _ => None,
            };
        }
        if alt {
            return match key {
                Key::Left if !shift => Some(Self::Back),
                Key::Char('b') if shift => Some(Self::Like),
                Key::Char('h') if shift => Some(Self::Home),
                Key::Char('q') if shift => Some(Self::Queue),
                // Sulla tastiera italiana Maiusc+0 è "=", su quella americana ")".
                Key::Char('0' | '=' | ')') if shift => Some(Self::Library),
                _ => None,
            };
        }
        // Su molte tastiere questi si scrivono con Maiusc.
        let symbol = matches!(key, Key::Char('/' | '+' | '=' | '0'..='9'));
        if shift && !symbol && !matches!(key, Key::Left | Key::Right) {
            return None;
        }
        Some(match key {
            Key::Space if context.media_keys => Self::PlayPause,
            Key::Right if context.media_keys => Self::Forward,
            Key::Left if context.media_keys => Self::Rewind,
            Key::Up if context.background => Self::VolumeUp,
            Key::Down if context.background => Self::VolumeDown,
            Key::Char(c) => match c {
                '/' => Self::Search,
                '=' | '+' => Self::VolumeUp,
                '-' => Self::VolumeDown,
                '0'..='9' => Self::SeekTenth(c as u8 - b'0'),
                'c' => Self::Subtitles,
                'd' => Self::Devices,
                'f' => Self::Fullscreen,
                'l' => Self::Lyrics,
                'm' => Self::Mute,
                'n' => Self::Next,
                'p' => Self::Previous,
                'q' => Self::Queue,
                'r' => Self::Repeat,
                's' => Self::Shuffle,
                't' => Self::Expand,
                'v' => Self::Video,
                _ => return None,
            },
            _ => return None,
        })
    }
}

/// Tiene il conto dei tasti già premuti: tenendoli giù si ripetono solo le frecce e il volume.
#[derive(Debug, Default)]
pub struct Shortcuts {
    held: HashSet<Key>,
}

impl Shortcuts {
    /// `Some(None)` vuol dire che il tasto è nostro ma adesso non fa niente. `again` se è la tastiera che lo ripete.
    pub fn pressed(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        context: Context,
        again: bool,
    ) -> Option<Option<Shortcut>> {
        // Il rilascio può essersi perso, se intanto la tastiera era passata altrove: una pressione nuova vale sempre.
        if !again {
            self.held.remove(&key);
        }
        if self.held.contains(&key) {
            return Some(None);
        }
        let found = Shortcut::find(key, modifiers, context)?;
        let repeats = matches!(
            key,
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Char('+' | '=' | '-')
        );
        if !repeats {
            self.held.insert(key);
        }
        Some(Some(found))
    }

    /// Vero se la pressione era stata nostra.
    pub fn released(&mut self, key: Key) -> bool {
        self.held.remove(&key)
    }

    /// Quando la finestra perde la tastiera i rilasci non arrivano più.
    pub fn clear(&mut self) {
        self.held.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers {
        ctrl: false,
        alt: false,
        shift: false,
        logo: false,
    };
    const CTRL: Modifiers = Modifiers { ctrl: true, ..NONE };
    const SHIFT: Modifiers = Modifiers {
        shift: true,
        ..NONE
    };

    fn free() -> Context {
        Context {
            background: true,
            media_keys: true,
            ..Default::default()
        }
    }

    fn find(key: Key, modifiers: Modifiers) -> Option<Shortcut> {
        Shortcut::find(key, modifiers, free())
    }

    #[test]
    fn tasti_semplici() {
        for (key, shortcut) in [
            (Key::Space, Shortcut::PlayPause),
            (Key::Right, Shortcut::Forward),
            (Key::Up, Shortcut::VolumeUp),
            (Key::Char('N'), Shortcut::Next),
            (Key::Char('p'), Shortcut::Previous),
            (Key::Char('0'), Shortcut::SeekTenth(0)),
            (Key::Char('9'), Shortcut::SeekTenth(9)),
            (Key::Char('/'), Shortcut::Search),
            (Key::F5, Shortcut::Refresh),
        ] {
            assert_eq!(find(key, NONE), Some(shortcut), "{key:?}");
        }
        assert_eq!(find(Key::Char('z'), NONE), None);
        // Sulla tastiera italiana "/" è Maiusc+7 e "=" Maiusc+0.
        assert_eq!(find(Key::Char('/'), SHIFT), Some(Shortcut::Search));
        assert_eq!(find(Key::Char('='), SHIFT), Some(Shortcut::VolumeUp));
        assert_eq!(find(Key::Char('S'), SHIFT), None);
        assert_eq!(find(Key::Space, Modifiers { alt: true, ..NONE }), None);
    }

    #[test]
    fn con_ctrl() {
        for (key, shortcut) in [
            (Key::Char('k'), Shortcut::Search),
            (Key::Char('f'), Shortcut::Search),
            (Key::Char(','), Shortcut::Settings),
            (Key::Char('/'), Shortcut::Help),
            (Key::Char('`'), Shortcut::Help),
            (Key::Right, Shortcut::Next),
            (Key::Left, Shortcut::Previous),
        ] {
            assert_eq!(find(key, CTRL), Some(shortcut), "{key:?}");
            let logo = Modifiers { logo: true, ..NONE };
            assert_eq!(find(key, logo), Some(shortcut), "{key:?}");
        }
        let both = Modifiers {
            ctrl: true,
            ..SHIFT
        };
        assert_eq!(find(Key::Char('L'), both), Some(Shortcut::Reports));
        assert_eq!(find(Key::Right, both), None);
        assert_eq!(find(Key::Char('l'), CTRL), Some(Shortcut::Search));
        assert_eq!(find(Key::Char('s'), CTRL), Some(Shortcut::Shuffle));
        assert_eq!(find(Key::Char('r'), CTRL), Some(Shortcut::Repeat));
        assert_eq!(find(Key::Up, CTRL), Some(Shortcut::VolumeUp));
        assert_eq!(find(Key::Down, both), Some(Shortcut::Mute));
        assert_eq!(find(Key::Char('z'), CTRL), None);
        let alt = Modifiers { alt: true, ..NONE };
        let alt_shift = Modifiers { alt: true, ..SHIFT };
        assert_eq!(find(Key::Left, alt), Some(Shortcut::Back));
        assert_eq!(find(Key::Char('B'), alt_shift), Some(Shortcut::Like));
        assert_eq!(find(Key::Char('='), alt_shift), Some(Shortcut::Library));
        assert_eq!(find(Key::Char('b'), alt), None);
        assert_eq!(find(Key::F5, CTRL), None);
    }

    #[test]
    fn mentre_si_scrive_o_con_una_finestra() {
        let typing = Context {
            typing: true,
            ..free()
        };
        let find = Shortcut::find;
        assert_eq!(find(Key::Char('n'), NONE, typing), None);
        assert_eq!(find(Key::Right, CTRL, typing), None);
        assert_eq!(find(Key::Char('k'), CTRL, typing), Some(Shortcut::Search));
        assert_eq!(find(Key::F5, NONE, typing), Some(Shortcut::Refresh));
        let modal = |modal| Context { modal, ..free() };
        let (search, help) = (Key::Char('k'), Key::Char('`'));
        assert_eq!(
            find(search, CTRL, modal(Modal::Search)),
            Some(Shortcut::Search)
        );
        assert_eq!(find(help, CTRL, modal(Modal::Help)), Some(Shortcut::Help));
        assert_eq!(find(help, CTRL, modal(Modal::Search)), None);
        assert_eq!(find(search, CTRL, modal(Modal::Other)), None);
        assert_eq!(find(Key::Space, NONE, modal(Modal::Other)), None);
        assert_eq!(find(Key::F5, NONE, modal(Modal::Other)), None);
        assert_eq!(
            find(Key::Escape, NONE, modal(Modal::Other)),
            Some(Shortcut::Back)
        );
        let pairing = Context {
            pairing: true,
            ..free()
        };
        assert_eq!(find(Key::Escape, NONE, pairing), None);
    }

    #[test]
    fn con_un_elemento_scelto() {
        let chosen = Context::default();
        let find = |key| Shortcut::find(key, NONE, chosen);
        assert_eq!(find(Key::Space), None);
        assert_eq!(find(Key::Up), None);
        assert_eq!(find(Key::Char('m')), Some(Shortcut::Mute));
    }

    #[test]
    fn tenendo_premuto() {
        let mut keys = Shortcuts::default();
        let (m, up) = (Key::Char('m'), Key::Up);
        assert_eq!(keys.pressed(m, NONE, free(), false), Some(Some(Shortcut::Mute)));
        assert_eq!(keys.pressed(m, NONE, free(), true), Some(None));
        assert!(keys.released(m) && !keys.released(m));
        // Il secondo rilascio non è mai arrivato: la pressione dopo vale lo stesso.
        for _ in 0..2 {
            assert_eq!(keys.pressed(m, NONE, free(), false), Some(Some(Shortcut::Mute)));
        }
        keys.clear();
        for _ in 0..2 {
            let louder = Some(Some(Shortcut::VolumeUp));
            assert_eq!(keys.pressed(up, NONE, free(), true), louder);
        }
        assert_eq!(keys.pressed(Key::Char('z'), NONE, free(), false), None);
    }
}
