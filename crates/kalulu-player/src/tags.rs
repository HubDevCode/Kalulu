//! Titolo, artista e copertina scritti dentro ai file, e copie con le informazioni giuste.

use kalulu_lang::tr;
use crate::decoder::{EOF, ff, message};
use std::ffi::{CStr, CString, c_int};
use std::path::Path;
use std::ptr;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<String>,
    pub duration_ms: u64,
}

struct Input(*mut ff::AVFormatContext);

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: il contesto è stato aperto da `Input::open` e si chiude una volta sola.
        unsafe { ff::avformat_close_input(&mut self.0) };
    }
}

fn c_path(path: &Path) -> Option<CString> {
    // Su Windows FFmpeg vuole UTF-8, altrove i byte così come sono.
    #[cfg(windows)]
    let name = path.to_str()?.as_bytes();
    #[cfg(unix)]
    let name = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str());
    // `file:` evita che un nome strano venga preso per un indirizzo.
    CString::new([b"file:", name].concat()).ok()
}

fn check(code: c_int) -> Result<c_int, String> {
    if code < 0 {
        Err(message(code))
    } else {
        Ok(code)
    }
}

impl Input {
    fn open(path: &Path) -> Result<Self, String> {
        let path = c_path(path).ok_or(tr("invalid name"))?;
        let mut context = ptr::null_mut();
        // SAFETY: se l'apertura fallisce FFmpeg libera tutto; altrimenti ci pensa `drop`.
        unsafe {
            ff::av_log_set_level(ff::AV_LOG_QUIET);
            check(ff::avformat_open_input(
                &mut context,
                path.as_ptr(),
                ptr::null(),
                ptr::null_mut(),
            ))?;
            let input = Self(context);
            check(ff::avformat_find_stream_info(input.0, ptr::null_mut()))?;
            Ok(input)
        }
    }

    fn streams(&self) -> &[*mut ff::AVStream] {
        // SAFETY: il contesto è aperto e l'elenco è lungo `nb_streams`.
        unsafe {
            let context = &*self.0;
            if context.nb_streams == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(context.streams, context.nb_streams as usize)
            }
        }
    }

    fn tag(&self, name: &CStr) -> Option<String> {
        // SAFETY: le raccolte di FFmpeg possono essere nulle; il testo trovato finisce con zero.
        unsafe {
            let own = std::iter::once((*self.0).metadata)
                .chain(self.streams().iter().map(|s| (**s).metadata));
            own.into_iter().find_map(|tags| {
                let entry = ff::av_dict_get(tags, name.as_ptr(), ptr::null(), 0);
                let value = CStr::from_ptr(entry.as_ref()?.value).to_string_lossy();
                Some(value.trim().to_string()).filter(|v| !v.is_empty())
            })
        }
    }
}

/// `None` se non è un file audio.
pub fn read(path: &Path) -> Option<Tags> {
    let input = Input::open(path).ok()?;
    // SAFETY: il contesto è aperto.
    let (audio, duration) = unsafe {
        let audio = ff::av_find_best_stream(
            input.0,
            ff::AVMediaType_AVMEDIA_TYPE_AUDIO,
            -1,
            -1,
            ptr::null_mut(),
            0,
        );
        (audio, (*input.0).duration)
    };
    (audio >= 0).then(|| Tags {
        title: input.tag(c"title"),
        artist: input.tag(c"artist").or_else(|| input.tag(c"album_artist")),
        album: input.tag(c"album"),
        year: input.tag(c"date").map(|d| d.chars().take(4).collect()),
        duration_ms: duration.max(0) as u64 / 1000,
    })
}

/// L'immagine dentro al file, di solito JPEG o PNG.
pub fn cover(path: &Path) -> Option<Vec<u8>> {
    let input = Input::open(path).ok()?;
    // SAFETY: la copertina resta nel flusso finché il contesto è aperto.
    input.streams().iter().find_map(|stream| unsafe {
        let stream = &**stream;
        let picture = &stream.attached_pic;
        let has = stream.disposition & ff::AV_DISPOSITION_ATTACHED_PIC as c_int != 0
            && !picture.data.is_null()
            && picture.size > 0;
        has.then(|| std::slice::from_raw_parts(picture.data, picture.size as usize).to_vec())
    })
}

/// Contenitore, estensione e tipo adatti all'audio di un file; `None` se va tenuto com'è.
pub fn container(path: &Path) -> Option<(&'static str, &'static str)> {
    let input = Input::open(path).ok()?;
    // SAFETY: l'indice viene da FFmpeg e il contesto è aperto.
    let codec = unsafe {
        let index = ff::av_find_best_stream(
            input.0,
            ff::AVMediaType_AVMEDIA_TYPE_AUDIO,
            -1,
            -1,
            ptr::null_mut(),
            0,
        );
        let stream = *input.streams().get(usize::try_from(index).ok()?)?;
        (*(*stream).codecpar).codec_id
    };
    match codec {
        ff::AVCodecID_AV_CODEC_ID_OPUS => Some(("opus", "audio/ogg")),
        ff::AVCodecID_AV_CODEC_ID_AAC => Some(("m4a", "audio/mp4")),
        _ => None,
    }
}

struct Output(*mut ff::AVFormatContext);

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: `pb` è nullo o aperto da `copy`.
        unsafe {
            if !self.0.is_null() {
                ff::avio_closep(&mut (*self.0).pb);
                ff::avformat_free_context(self.0);
            }
        }
    }
}

struct Packet(*mut ff::AVPacket);

impl Drop for Packet {
    fn drop(&mut self) {
        // SAFETY: creato da `av_packet_alloc`.
        unsafe { ff::av_packet_free(&mut self.0) };
    }
}

/// Copia l'audio così com'è in un file con questi dati. L'estensione di `to` viene da [`container`].
pub fn copy(from: &Path, to: &Path, tags: &[(&str, String)]) -> Result<(), String> {
    let input = Input::open(from)?;
    let ogg = to.extension().is_some_and(|e| e == "opus");
    let muxer = if ogg { c"ogg" } else { c"ipod" };
    let path = c_path(to).ok_or(tr("invalid name"))?;
    // SAFETY: ogni contesto ha il suo `Drop`; i puntatori di FFmpeg valgono finché quelli sono aperti.
    unsafe {
        let index = check(ff::av_find_best_stream(
            input.0,
            ff::AVMediaType_AVMEDIA_TYPE_AUDIO,
            -1,
            -1,
            ptr::null_mut(),
            0,
        ))?;
        let source = input.streams()[index as usize];
        let mut output = Output(ptr::null_mut());
        check(ff::avformat_alloc_output_context2(
            &mut output.0,
            ptr::null(),
            muxer.as_ptr(),
            path.as_ptr(),
        ))?;
        let target = ff::avformat_new_stream(output.0, ptr::null());
        if target.is_null() {
            return Err("memoria finita".into());
        }
        check(ff::avcodec_parameters_copy(
            (*target).codecpar,
            (*source).codecpar,
        ))?;
        (*(*target).codecpar).codec_tag = 0;
        (*target).time_base = (*source).time_base;
        let written = if ogg {
            &mut (*target).metadata
        } else {
            &mut (*output.0).metadata
        };
        for (name, value) in tags {
            if let (Ok(name), Ok(value)) = (CString::new(*name), CString::new(value.as_str())) {
                ff::av_dict_set(written, name.as_ptr(), value.as_ptr(), 0);
            }
        }
        check(ff::avio_open(
            &mut (*output.0).pb,
            path.as_ptr(),
            ff::AVIO_FLAG_WRITE as c_int,
        ))?;
        check(ff::avformat_write_header(output.0, ptr::null_mut()))?;
        let packet = Packet(ff::av_packet_alloc());
        if packet.0.is_null() {
            return Err("memoria finita".into());
        }
        loop {
            match ff::av_read_frame(input.0, packet.0) {
                EOF => break,
                code => check(code)?,
            };
            if (*packet.0).stream_index != index {
                ff::av_packet_unref(packet.0);
                continue;
            }
            ff::av_packet_rescale_ts(packet.0, (*source).time_base, (*target).time_base);
            (*packet.0).stream_index = 0;
            (*packet.0).pos = -1;
            check(ff::av_interleaved_write_frame(output.0, packet.0))?;
        }
        check(ff::av_write_trailer(output.0))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::Decoder;

    /// Un brano vero, se c'è: `KALULU_BRANO=file.webm`.
    #[test]
    fn copia_con_i_dati() {
        let Some(from) = std::env::var_os("KALULU_BRANO") else {
            return;
        };
        let from = Path::new(&from);
        let dir = tempfile::tempdir().unwrap();
        let (extension, _) = container(from).unwrap();
        let to = dir.path().join(format!("a.{extension}"));
        copy(
            from,
            &to,
            &[
                ("title", "Titolo è".into()),
                ("artist", "Uno".into()),
                ("album", "Disco".into()),
                ("date", "1999".into()),
            ],
        )
        .unwrap();
        let tags = read(&to).unwrap();
        assert_eq!(
            (
                tags.title.as_deref(),
                tags.artist.as_deref(),
                tags.year.as_deref()
            ),
            (Some("Titolo è"), Some("Uno"), Some("1999"))
        );
        let length = |p: &Path| {
            let mut decoder = Decoder::open(Box::new(std::fs::File::open(p).unwrap())).unwrap();
            let (mut total, mut out) = (0, Vec::new());
            while decoder.next(&mut out).unwrap() {
                total += out.len();
                out.clear();
            }
            total + out.len()
        };
        assert!(length(from).abs_diff(length(&to)) < 2000);
    }

    #[test]
    fn senza_dati() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        std::fs::write(&path, crate::decoder::tests::wav(2, 44_100)).unwrap();
        let tags = read(&path).unwrap();
        assert_eq!((tags.title.clone(), tags.duration_ms), (None, 2000));
        assert_eq!((container(&path), cover(&path)), (None, None));
        std::fs::write(&path, "non è musica").unwrap();
        assert_eq!(read(&path), None);
    }
}
