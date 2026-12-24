//! Una lista di brani come file CSV o M3U, che altre app e Kalulu stesso sanno rileggere.

use crate::text::{ARTIST_LENGTH, SEPARATOR, TITLE_ONLY, split_artist};
use kalulu_data::Data;
use kalulu_youtube::pages::Song;
use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Csv,
    M3u,
}

/// Una cella che i fogli di calcolo non possono scambiare per una formula.
fn cell(value: &str) -> String {
    let danger = value.starts_with(['\t', '\r', '\n'])
        || value.trim_start().starts_with(['=', '+', '-', '@']);
    let value = value.replace('"', "\"\"");
    format!("\"{}{value}\"", if danger { "'" } else { "" })
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Csv => "csv",
            Format::M3u => "m3u",
        }
    }

    /// `uri` dà il link o il percorso di un brano.
    pub fn render(self, songs: &[Song], uri: impl Fn(&Song) -> String) -> String {
        let mut out = String::new();
        if self == Format::Csv {
            out.push_str("Title,Artist,Album,URL\n");
            for song in songs {
                let album = song.album.as_ref().map_or("", |a| a.name.as_str());
                let row = [&song.title, &song.artist_names(), album, &uri(song)].map(cell);
                out += &(row.join(",") + "\n");
            }
            return out;
        }
        out.push_str("#EXTM3U\n");
        let one_line = |t: &str| {
            t.split(['\r', '\n'])
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        for song in songs {
            let names: Vec<&str> = song
                .artists
                .iter()
                .map(|a| a.name.trim())
                .filter(|n| !n.is_empty())
                .collect();
            let artists = one_line(&names.join(", "));
            let title = one_line(&song.title);
            let label = if artists.is_empty() {
                title
            } else {
                format!("{artists}{SEPARATOR}{title}")
            };
            if artists.is_empty() {
                if split_artist(&label) != (String::new(), label.trim().into()) {
                    let _ = writeln!(out, "{TITLE_ONLY}");
                }
            } else if artists.contains(SEPARATOR) {
                let _ = writeln!(out, "{ARTIST_LENGTH}{}", artists.encode_utf16().count());
            }
            let seconds = song.duration.map_or(-1, i64::from);
            let _ = writeln!(out, "#EXTINF:{seconds},{label}\n{}", uri(song));
        }
        out
    }
}

/// Scrive il file in un colpo solo. I brani del computer ci vanno con il loro percorso.
pub fn export(data: &Data, songs: &[Song], format: Format, to: &Path) -> io::Result<()> {
    let uri = |song: &Song| {
        let file = song
            .id
            .starts_with("local_")
            .then(|| data.local_audio(&song.id).ok()?);
        file.flatten().map_or_else(
            || format!("https://music.youtube.com/watch?v={}", song.id),
            |f| f.path.display().to_string(),
        )
    };
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let part = to.with_file_name(format!(".{name}.part"));
    let mut file = std::fs::File::create(&part)?;
    let written = file
        .write_all(format.render(songs, uri).as_bytes())
        .and_then(|()| std::fs::rename(&part, to));
    if written.is_err() {
        std::fs::remove_file(&part).ok();
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use kalulu_youtube::pages::ArtistRef;

    fn song(title: &str, artist: &str) -> Song {
        let artists = (!artist.is_empty()).then(|| ArtistRef {
            id: None,
            name: artist.into(),
        });
        Song {
            id: "abcdefghijk".into(),
            title: title.into(),
            artists: artists.into_iter().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn si_rilegge_quello_che_si_scrive() {
        let songs = [
            song("Alexander", "Mina"),
            song("Uno - due", "Tizio - Caio"),
            song("Solo - titolo", ""),
            song("=SOMMA(1)", "Virgolette \" qui"),
        ];
        let link = |s: &Song| format!("https://music.youtube.com/watch?v={}", s.id);
        let text = Format::M3u.render(&songs, link);
        let read = parse(&text, &|_| None).unwrap();
        for (track, song) in read.iter().zip(&songs) {
            assert_eq!(
                (&track.title, &track.artist),
                (&song.title, &song.artist_names())
            );
        }
        let read = parse(&Format::Csv.render(&songs, link), &|_| None).unwrap();
        assert_eq!(read[3].title, "'=SOMMA(1)");
        assert_eq!(read[3].artist, "Virgolette \" qui");
        assert_eq!(read[0].video_id.as_deref(), Some("abcdefghijk"));
    }

    #[test]
    fn scrive_il_file() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("lista.csv");
        export(
            &Data::in_memory().unwrap(),
            &[song("A", "B")],
            Format::Csv,
            &to,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&to).unwrap().lines().count(), 2);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
