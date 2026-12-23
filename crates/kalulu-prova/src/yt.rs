//! Prove dal vivo dei client di YouTube.

use kalulu_youtube::pages::{Filter, Item, Section};
use kalulu_youtube::{Hints, Locale, Options, YouTube, catalog::CATALOG};
use std::time::{Duration, Instant};

/// Prova un profilo alla volta: quanto ci mette a partire e a finire.
pub fn clients(id: &str, only: &[&str]) {
    let yt = YouTube::new(Locale::system(), None);
    // Serve anche `cargo build -p kalulu-token`.
    yt.set_token_provider(Some(kalulu_token::PageTokens::beside_app()));
    for profile in CATALOG
        .iter()
        .filter(|p| only.is_empty() || only.contains(&p.id))
    {
        let options = Options {
            hints: Hints {
                force: Some(profile.id.into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let start = Instant::now();
        match yt.open(id, &options) {
            Ok(audio) => {
                let first = start.elapsed().as_millis();
                let end = audio.download.wait_complete(Duration::from_secs(20));
                println!(
                    "{:22} itag {:3} primo {first} ms, {:.0}% in {} ms {}",
                    profile.id,
                    audio.format.itag,
                    audio.download.progress() * 100.0,
                    start.elapsed().as_millis(),
                    end.err().map(|e| e.to_string()).unwrap_or_default(),
                );
            }
            Err(e) => println!("{:22} {} ms: {e}", profile.id, start.elapsed().as_millis()),
        }
    }
}

fn show(items: &[Item]) {
    for item in items.iter().take(3) {
        let more = match item {
            Item::Song(s) | Item::Episode(s) => {
                let album = s.album.as_ref().map_or("-", |a| &a.name);
                format!(
                    "{} | {album} | {:?} s | {:?} {}",
                    s.artist_names(),
                    s.duration,
                    s.kind,
                    s.plays.as_deref().unwrap_or("")
                )
            }
            Item::Album(a) => format!(
                "{:?} {:?} {}",
                a.kind,
                a.year,
                a.artists.first().map_or("-", |a| &a.name)
            ),
            Item::Playlist(p) => format!("{:?} {:?}", p.author.as_ref().map(|a| &a.name), p.count),
            Item::Artist(a) => a.subtitle.clone().unwrap_or_default(),
            _ => String::new(),
        };
        let kind = format!("{item:?}");
        println!(
            "      {:8} {} [{}] {more}",
            kind.split('(').next().unwrap_or(""),
            item.title(),
            item.id()
        );
    }
}

fn sections(sections: &[Section]) {
    for s in sections {
        println!(
            "  - {:?} ({} elementi, tutto: {:?}, altre: {})",
            s.title,
            s.items.len(),
            s.browse_id,
            s.next.is_some()
        );
        show(&s.items);
    }
}

/// Prova il catalogo: `cosa` può essere home, cerca, suggerisci, radio, album, artista, playlist, pagina, testo.
pub fn pages(what: &str, arg: &str) -> Result<(), kalulu_youtube::Error> {
    let yt = YouTube::new(Locale::system(), None);
    match what {
        "home" | "pagina" => {
            let page = if what == "home" {
                yt.home(None)?
            } else {
                yt.page(arg, None)?
            };
            println!(
                "{:?}, filtri: {:?}",
                page.title,
                page.chips.iter().map(|c| &c.title).collect::<Vec<_>>()
            );
            sections(&page.sections);
            println!("  pagina dopo:");
            sections(&yt.more_sections(&page)?.sections);
        }
        "cerca" => {
            for group in yt.search(arg)? {
                println!("  {:?}: {}", group.kind, group.items.len());
                show(&group.items);
            }
            let songs = yt.search_only(arg, Filter::Songs)?;
            println!("  solo brani: {}", songs.items.len());
            if let Some(next) = songs.next {
                println!(
                    "  pagina dopo: {}",
                    yt.search_more(&next, Filter::Songs)?.items.len()
                );
            }
        }
        "suggerisci" => {
            let s = yt.suggestions(arg)?;
            println!("  {:?}", s.queries);
            show(&s.items);
        }
        "radio" => {
            let radio = yt.radio(arg, false)?;
            println!(
                "  {} brani, varianti {:?}",
                radio.songs.len(),
                radio.chips.iter().map(|c| &c.title).collect::<Vec<_>>()
            );
            show(&radio.songs.into_iter().map(Item::Song).collect::<Vec<_>>());
            if let Some(next) = radio.next {
                println!("  pagina dopo: {}", yt.radio_more(&next)?.songs.len());
            }
        }
        "album" => {
            let a = yt.album(arg)?;
            println!(
                "  {:?}\n  {} brani, altre versioni {}, dello stesso artista {}",
                a.album,
                a.songs.len(),
                a.other_versions.len(),
                a.more_from_artist.len()
            );
            show(&a.songs.into_iter().map(Item::Song).collect::<Vec<_>>());
        }
        "artista" => {
            let a = yt.artist(arg)?;
            println!(
                "  {} iscritti {:?} al mese {:?} radio {:?} ultimo {:?}",
                a.name,
                a.subscribers,
                a.monthly_listeners,
                a.radio,
                a.latest.map(|l| l.title)
            );
            sections(&a.sections);
        }
        "playlist" => {
            let p = yt.playlist(arg)?;
            println!("  {:?}\n  primi {} brani", p.playlist, p.songs.len());
            println!("  in tutto {}", yt.playlist_songs(arg, |_| true)?.len());
        }
        "testo" => println!("{:?}", yt.lyrics(arg)?),
        _ => println!("non so cosa sia {what}"),
    }
    Ok(())
}
