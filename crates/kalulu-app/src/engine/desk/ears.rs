//! Il riconoscimento: ascoltare la musica attorno o quella del computer, e leggere un codice di Spotify da un'immagine.

use super::*;
use kalulu_services::Recognized;
use kalulu_spotify::{Source, Target};
use std::io::Cursor;

/// Ascoltare e cercare finisce di solito entro questo tempo.
const HEAR: Duration = Duration::from_secs(40);
/// Un'immagine mandata da fuori: quanti byte scritta in base64, e quanto grande una volta aperta.
const IMAGE: usize = 3_900_000;
const SIDE: u32 = 8000;
const MEMORY: u64 = 256 << 20;

pub(super) fn tool() -> Tool {
    Tool::new(
        "recognize",
        "Identify music. listen: source microphone (music, singing or humming; pauses Kalulu) or computer; needs permission, takes up to 40 s and returns the song. status: the last result. stop. read_code: a Spotify code, or the QR of a room or music link, from a base64 PNG/JPEG/WebP image. history: past results.",
        &["listen", "status", "stop", "read_code", "history"],
        &[("source", "string"), ("image", "string"), ("offset", "integer"), ("limit", "integer")],
        run,
    )
}

/// Un'immagine scritta in base64, con o senza `data:…;base64,` davanti.
fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.split_once(";base64,").map_or(text, |(_, rest)| rest);
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut have) = (0u32, 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
        }
    }
    Some(out)
}

/// L'immagine, se si apre e non è enorme.
fn picture(text: &str) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(decode(text)?)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(SIDE), Some(SIDE), Some(MEMORY));
    reader.limits(limits);
    reader.decode().ok()
}

fn recognized_json(found: &Recognized) -> Value {
    json!({ "id": found.video_id, "title": found.title, "artists": found.artist, "album": found.album, "sure_percent": found.sure })
}

/// Com'è andata: `None` finché ascolta o cerca.
fn outcome(e: &Engine) -> Option<Value> {
    let app = e.app.upgrade()?;
    let page = app.global::<Match>();
    if e.hearing.borrow().is_some() || page.get_resolving() {
        return None;
    }
    if let Some(found) = &*e.matched.borrow() {
        return Some(json!({ "state": "found", "song": recognized_json(found) }));
    }
    Some(match page.get_state() {
        1 => {
            let hummed = e.hummed.borrow();
            let guesses = hummed.iter().take(5).map(|(song, sure)| {
                let mut out = song_json(song);
                out["sure_percent"] = json!(sure);
                out
            });
            json!({ "state": "unsure", "guesses": guesses.collect::<Vec<_>>() })
        }
        2 => json!({ "state": "unknown", "message": page.get_message().as_str() }),
        3 => json!({ "state": "failed", "message": page.get_message().as_str() }),
        _ => json!({ "state": "idle" }),
    })
}

fn run(call: &Call) -> Outcome {
    match call.action() {
        "listen" => {
            call.permits.may_hear()?;
            let computer = match call.text("source")?.as_deref() {
                None | Some("microphone") => false,
                Some("computer") => true,
                Some(_) => return Err(Fault::rejected("source must be microphone or computer.")),
            };
            ask(move |e| {
                if e.hearing.borrow().is_some() {
                    return Err(Fault::rejected("Kalulu is already listening. See status."));
                }
                e.close_match();
                e.ui(|app| {
                    // La scelta di chi usa l'app resta la sua.
                    let catalog = app.global::<Catalog>();
                    let before = catalog.get_hear_computer();
                    catalog.set_hear_computer(computer);
                    e.recognize();
                    catalog.set_hear_computer(before);
                });
                Ok(())
            })??;
            let heard = until(HEAR, |e| outcome(e))?;
            Ok(heard.unwrap_or_else(|| json!({ "state": "listening" })))
        }
        "status" => ask(|e| outcome(e).unwrap_or_else(|| json!({ "state": "listening" }))),
        "stop" => {
            ask(|e| {
                if e.hearing.borrow().is_some() {
                    e.recognize();
                }
            })?;
            done()
        }
        "read_code" => read_code(call),
        "history" => {
            let data = ask(|e| e.data.clone())?;
            let all = data.recognitions::<Recognized>().map_err(internal)?;
            Ok(call.slice(&all, 0, |(_, _, found)| recognized_json(found)))
        }
        _ => Err(call.unknown()),
    }
}

fn read_code(call: &Call) -> Outcome {
    let text = call.long("image", IMAGE)?.ok_or_else(|| missing("image"))?;
    let picture = picture(&text).ok_or_else(|| Fault::rejected("image must be a base64 PNG, JPEG or WebP picture of a reasonable size."))?;
    let seen = scanning::code_in(&picture).ok_or_else(|| Fault::rejected("There is no readable code in this image."))?;
    let number = match seen {
        scanning::Seen::Bars(number) => number,
        // Il QR di una stanza o di un altro link: aprirlo tocca a chi ha chiesto.
        scanning::Seen::Link(link) => return Ok(json!({ "kind": "link", "link": link.share() })),
    };
    let (library, resolver) = ask(|e| (e.reader.library.clone(), e.reader.resolver.clone()))?;
    match library.scanned(number).map_err(failed)? {
        Some(Target::Track(id)) => {
            let track = library.track(&id).map_err(failed)?;
            let mut out = match resolver.resolve(&track).song() {
                Some(song) => song_json(song),
                None => json!({ "title": track.name, "artists": track.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ") }),
            };
            out["kind"] = json!("song");
            Ok(out)
        }
        Some(Target::List(source)) => {
            let kind = match source {
                Source::Album(_) => "album",
                Source::Artist(_) => "artist",
                _ => "playlist",
            };
            Ok(json!({ "kind": kind, "id": format!("spotify:{source}") }))
        }
        Some(Target::Other) => Err(Fault::rejected("This code doesn't lead to music.")),
        None => Err(Fault::rejected("Spotify doesn't know this code.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_from_outside_are_not_trusted() {
        assert_eq!(decode("Q2lhbyE=").unwrap(), b"Ciao!");
        assert_eq!(decode("data:image/png;base64,Q2lh\nbw").unwrap(), b"Ciao");
        assert!(decode("C:\\foto.png").is_none() && picture("Q2lhbyE=").is_none() && picture("/etc/passwd").is_none());
        // Un pixel solo, scritto da un altro programma.
        let one = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        assert_eq!(picture(one).map(|p| (p.width(), p.height())), Some((1, 1)));
    }
}
