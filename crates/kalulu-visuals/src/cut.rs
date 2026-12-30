//! Ritaglia un MP4 al centro senza rifarne le immagini: si scrive soltanto quale parte se ne vede (`clap`).
//! Non serve comprimere, che iOS a schermo spento può negare.

/// Quanto è lunga la nota col ritaglio.
const NOTE: usize = 40;

#[derive(Clone, Copy)]
struct Part {
    kind: [u8; 4],
    start: usize,
    end: usize,
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// Le parti che stanno tra due punti. Niente se una non torna.
fn parts(data: &[u8], mut at: usize, end: usize) -> Option<Vec<Part>> {
    let mut all = Vec::new();
    while at + 8 <= end {
        let size = match number(data, at)? {
            0 => end - at,
            1 => usize::try_from(u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?)).ok()?,
            size => size as usize,
        };
        let part = Part { kind: data[at + 4..at + 8].try_into().ok()?, start: at, end: at.checked_add(size)? };
        if size < 8 || part.end > end {
            return None;
        }
        at = part.end;
        all.push(part);
    }
    Some(all)
}

fn inside(data: &[u8], part: Part, kind: &[u8; 4]) -> Option<Part> {
    parts(data, part.start + 8, part.end)?.into_iter().find(|p| p.kind == *kind)
}

/// La parte al centro con queste proporzioni (larghezza diviso altezza), in numeri pari.
pub fn middle(width: u32, height: u32, shape: f64) -> (u32, u32) {
    let even = |n: f64| (n.round() as u32) & !1;
    let (w, h) = (f64::from(width), f64::from(height));
    (even(w.min(h * shape)), even(h.min(w / shape)))
}

/// Lo stesso filmato, muto e ritagliato. Niente se non è fatto nel modo più comune.
pub fn cut(film: &[u8], shape: f64) -> Option<Vec<u8>> {
    let top = parts(film, 0, film.len())?;
    if top.iter().any(|p| &p.kind == b"moof") {
        return None;
    }
    let moov = *top.iter().find(|p| &p.kind == b"moov")?;
    let mut out = film.to_vec();
    let mut place = None;
    for trak in parts(film, moov.start + 8, moov.end)?.into_iter().filter(|p| &p.kind == b"trak") {
        let mdia = inside(film, trak, b"mdia")?;
        let hdlr = inside(film, mdia, b"hdlr")?;
        if film.get(hdlr.start + 16..hdlr.start + 20)? != b"vide" || place.is_some() {
            // Ciò che non si vede si toglie: chi legge salta le parti libere.
            out[trak.start + 4..trak.start + 8].copy_from_slice(b"free");
            continue;
        }
        let minf = inside(film, mdia, b"minf")?;
        let stbl = inside(film, minf, b"stbl")?;
        let stsd = inside(film, stbl, b"stsd")?;
        let entry = *parts(film, stsd.start + 16, stsd.end)?.first()?;
        let size = number(film, entry.start + 32)?;
        let (w, h) = middle(size >> 16, size & 0xffff, shape);
        if w == 0 || h == 0 || parts(film, entry.start + 86, entry.end)?.iter().any(|p| &p.kind == b"clap") {
            return None;
        }
        let tkhd = inside(film, trak, b"tkhd")?;
        out[tkhd.end - 8..tkhd.end - 4].copy_from_slice(&(w << 16).to_be_bytes());
        out[tkhd.end - 4..tkhd.end].copy_from_slice(&(h << 16).to_be_bytes());
        for part in [moov, trak, mdia, minf, stbl, stsd, entry] {
            let grown = number(film, part.start).filter(|s| *s > 1)? + NOTE as u32;
            out[part.start..part.start + 4].copy_from_slice(&grown.to_be_bytes());
        }
        // Le immagini che stanno dopo si spostano.
        let moved = |at: u64| if at >= moov.end as u64 { at + NOTE as u64 } else { at };
        for table in parts(film, stbl.start + 8, stbl.end)? {
            let wide = match &table.kind {
                b"stco" => 4,
                b"co64" => 8,
                _ => continue,
            };
            let all = out.get_mut(table.start + 16..table.end)?;
            for at in all.chunks_exact_mut(wide).take(number(film, table.start + 12)? as usize) {
                let old = at.iter().fold(0, |n, b| n << 8 | u64::from(*b));
                at.copy_from_slice(&moved(old).to_be_bytes()[8 - wide..]);
            }
        }
        place = Some((entry.end, w, h));
    }
    let (at, w, h) = place?;
    let note = [w, 1, h, 1, 0, 1, 0, 1].into_iter().flat_map(u32::to_be_bytes);
    let note: Vec<u8> = (NOTE as u32).to_be_bytes().into_iter().chain(*b"clap").chain(note).collect();
    out.splice(at..at, note);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes(), &kind[..], body].concat()
    }

    fn track(kind: &[u8; 4], offset: u32) -> Vec<u8> {
        let mut entry = vec![0; 78];
        entry[24..28].copy_from_slice(&(720 << 16 | 1280u32).to_be_bytes());
        let stsd = part(b"stsd", &[&[0, 0, 0, 0, 0, 0, 0, 1], &part(b"avc1", &entry)[..]].concat());
        let stco = part(b"stco", &[0u32, 1, offset].map(u32::to_be_bytes).concat());
        let minf = part(b"minf", &part(b"stbl", &[stsd, stco].concat()));
        let hdlr = part(b"hdlr", &[&[0; 8], &kind[..], &[0; 13]].concat());
        part(b"trak", &[part(b"tkhd", &[0; 84]), part(b"mdia", &[hdlr, minf].concat())].concat())
    }

    #[test]
    fn the_middle_has_the_right_shape() {
        assert_eq!((middle(720, 1280, 0.75), middle(1080, 1080, 0.75), middle(720, 1280, 1.0)), ((720, 960), (810, 1080), (720, 720)));
    }

    #[test]
    fn a_cut_film_is_silent_and_its_pictures_are_still_found() {
        let film = |offset| [part(b"moov", &[track(b"vide", offset), track(b"soun", offset)].concat()), part(b"mdat", b"immagini")].concat();
        let end = film(0).len() as u32 - 8;
        let made = cut(&film(end), 0.75).unwrap();
        assert_eq!(made.len(), film(0).len() + NOTE);
        let top = parts(&made, 0, made.len()).unwrap();
        assert_eq!(&made[top[1].start + 8..], b"immagini");
        let tracks = parts(&made, 8, top[0].end).unwrap();
        assert_eq!(tracks.iter().map(|t| &t.kind).collect::<Vec<_>>(), [b"trak", b"free"]);
        let stbl = [b"mdia", b"minf", b"stbl"].iter().fold(tracks[0], |p, kind| inside(&made, p, kind).unwrap());
        let stco = inside(&made, stbl, b"stco").unwrap();
        assert_eq!(number(&made, stco.start + 16), Some(end + NOTE as u32));
        // Una volta basta, e ciò che non è un filmato non si tocca.
        assert!(cut(&made, 0.75).is_none() && cut(b"non sono un filmato", 0.75).is_none() && cut(&[], 0.75).is_none());
    }

    /// Con filmati veri, da guardare poi con ffprobe: KALULU_FILMS=cartella KALULU_CUT=cartella
    #[test]
    #[ignore = "vuole una cartella di filmati"]
    fn real_films() {
        let [from, to] = ["KALULU_FILMS", "KALULU_CUT"].map(|v| std::path::PathBuf::from(std::env::var(v).unwrap()));
        for film in std::fs::read_dir(from).unwrap().flatten().map(|e| e.path()) {
            match cut(&std::fs::read(&film).unwrap(), 0.75) {
                Some(made) => std::fs::write(to.join(film.file_name().unwrap()), made).unwrap(),
                None => println!("no: {}", film.display()),
            }
        }
    }
}
