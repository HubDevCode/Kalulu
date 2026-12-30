//! I filmati senza audio che si vedono al posto della copertina: da un file o dalla rete.

use kalulu_lang::tr;
use crate::decoder::{EOF, Error, ff, message};
use std::ffi::{CString, c_int};
use std::ptr;

/// `AVERROR(EAGAIN)` su Linux.
const AGAIN: c_int = -11;
/// `SWS_BILINEAR`.
const BILINEAR: c_int = 2;
/// Microsecondi senza ricevere niente prima di rinunciare.
const TIMEOUT: &str = "15000000";

pub struct Picture {
    pub at_ms: u64,
    pub width: u32,
    pub height: u32,
    /// Rosso, verde e blu, riga per riga.
    pub pixels: Vec<u8>,
}

/// Ogni puntatore è creato in `open` e liberato una volta sola in `drop`.
pub struct Film {
    format: *mut ff::AVFormatContext,
    codec: *mut ff::AVCodecContext,
    scaler: *mut ff::SwsContext,
    packet: *mut ff::AVPacket,
    frame: *mut ff::AVFrame,
    stream: c_int,
    time_base: f64,
    side: u32,
    draining: bool,
    skip_to: Option<u64>,
    /// Su Android la rete la legge Kalulu. Si libera dopo `format`, che la usa.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    pipe: Option<crate::decoder::Pipe>,
}

// SAFETY: come per `Decoder`, lo usa un thread alla volta.
unsafe impl Send for Film {}

fn check(code: c_int) -> Result<(), Error> {
    if code >= 0 { Ok(()) } else { Err(Error::Decode(message(code))) }
}

fn text(s: &str) -> Result<CString, Error> {
    CString::new(s).map_err(|_| Error::Decode(tr("invalid address").into()))
}

/// La misura con il lato corto di al massimo `side`, senza ingrandire.
fn fit(width: u32, height: u32, side: u32) -> (u32, u32) {
    let short = width.min(height).max(1);
    if short <= side {
        return (width, height);
    }
    let scale = |v: u32| (u64::from(v) * u64::from(side) / u64::from(short)).max(1) as u32;
    (scale(width), scale(height))
}

impl Film {
    /// `source` è un percorso o un indirizzo; `side` è quanto può essere grande il lato corto.
    pub fn open(source: &str, headers: &[(String, String)], side: u32) -> Result<Self, Error> {
        let mut film = Self {
            format: ptr::null_mut(),
            codec: ptr::null_mut(),
            scaler: ptr::null_mut(),
            packet: ptr::null_mut(),
            frame: ptr::null_mut(),
            stream: 0,
            time_base: 0.0,
            side,
            draining: false,
            skip_to: None,
            #[cfg(any(target_os = "android", target_os = "ios"))]
            pipe: None,
        };
        let address = text(source)?;
        let web = source.starts_with("https://");
        let lines: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let lines = text(&lines)?;
        // SAFETY: i testi vivono fino alla fine della funzione; se qualcosa fallisce `drop` libera il resto.
        unsafe {
            ff::av_log_set_level(ff::AV_LOG_FATAL as c_int);
            let mut options = ptr::null_mut();
            if web {
                ff::av_dict_set(&mut options, c"rw_timeout".as_ptr(), text(TIMEOUT)?.as_ptr(), 0);
                ff::av_dict_set(&mut options, c"headers".as_ptr(), lines.as_ptr(), 0);
            }
            // Un elenco scaricato non deve poter leggere altro.
            let allowed = if web { c"https,tls,tcp,crypto" } else { c"file" };
            ff::av_dict_set(&mut options, c"protocol_whitelist".as_ptr(), allowed.as_ptr(), 0);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            if web {
                let media = crate::web::Web::open(source, headers).map_err(|e| Error::Read(e.to_string()))?;
                let len = media.len();
                let pipe = crate::decoder::Pipe::new(Box::new(media), len);
                film.format = ff::avformat_alloc_context();
                if pipe.io.is_null() || film.format.is_null() {
                    return Err(Error::Decode("memoria finita".into()));
                }
                (*film.format).pb = pipe.io;
                (*film.format).flags |= ff::AVFMT_FLAG_CUSTOM_IO as c_int;
                film.pipe = Some(pipe);
            }
            let code = ff::avformat_open_input(&mut film.format, address.as_ptr(), ptr::null(), &mut options);
            ff::av_dict_free(&mut options);
            check(code)?;
            check(ff::avformat_find_stream_info(film.format, ptr::null_mut()))?;
            let mut codec = ptr::null();
            film.stream =
                ff::av_find_best_stream(film.format, ff::AVMediaType_AVMEDIA_TYPE_VIDEO, -1, -1, &mut codec, 0);
            check(film.stream)?;
            let stream = *(*film.format).streams.add(film.stream as usize);
            film.time_base = f64::from((*stream).time_base.num) / f64::from((*stream).time_base.den);
            film.codec = ff::avcodec_alloc_context3(codec);
            film.packet = ff::av_packet_alloc();
            film.frame = ff::av_frame_alloc();
            if film.codec.is_null() || film.packet.is_null() || film.frame.is_null() {
                return Err(Error::Decode("memoria finita".into()));
            }
            check(ff::avcodec_parameters_to_context(film.codec, (*stream).codecpar))?;
            (*film.codec).pkt_timebase = (*stream).time_base;
            // Un filmato piccolo non deve occupare tutto il processore.
            (*film.codec).thread_count = 2;
            check(ff::avcodec_open2(film.codec, codec, ptr::null_mut()))?;
        }
        Ok(film)
    }

    /// La prossima immagine; `None` alla fine.
    pub fn next(&mut self) -> Result<Option<Picture>, Error> {
        // SAFETY: contesti validi per tutta la vita di `self`.
        unsafe {
            loop {
                match ff::avcodec_receive_frame(self.codec, self.frame) {
                    EOF => return Ok(None),
                    AGAIN => {
                        self.feed()?;
                        continue;
                    }
                    code => check(code)?,
                }
                let start = (**(*self.format).streams.add(self.stream as usize)).start_time.max(0);
                let at = ((*self.frame).best_effort_timestamp.max(start) - start) as f64 * self.time_base * 1000.0;
                let at = at.max(0.0) as u64;
                if self.skip_to.is_some_and(|to| at < to) {
                    continue;
                }
                self.skip_to = None;
                return self.picture(at).map(Some);
            }
        }
    }

    unsafe fn feed(&mut self) -> Result<(), Error> {
        // SAFETY: chiamata solo da `next`, con i contesti aperti.
        unsafe {
            loop {
                let code = ff::av_read_frame(self.format, self.packet);
                if code == EOF && !self.draining {
                    self.draining = true;
                    return check(ff::avcodec_send_packet(self.codec, ptr::null()));
                }
                check(code)?;
                let ours = (*self.packet).stream_index == self.stream;
                let code = if ours { ff::avcodec_send_packet(self.codec, self.packet) } else { 0 };
                ff::av_packet_unref(self.packet);
                if ours && code != ff::KALULU_INVALID {
                    return check(code);
                }
            }
        }
    }

    unsafe fn picture(&mut self, at_ms: u64) -> Result<Picture, Error> {
        // SAFETY: `frame` contiene un'immagine; `pixels` è grande quanto si dichiara a FFmpeg.
        unsafe {
            let frame = &*self.frame;
            let (width, height) = fit(frame.width.max(1) as u32, frame.height.max(1) as u32, self.side);
            self.scaler = ff::sws_getCachedContext(
                self.scaler,
                frame.width,
                frame.height,
                frame.format as ff::AVPixelFormat,
                width as c_int,
                height as c_int,
                ff::AVPixelFormat_AV_PIX_FMT_RGB24,
                BILINEAR,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if self.scaler.is_null() {
                return Err(Error::Decode(tr("unknown clip format").into()));
            }
            // I filmati di oggi usano i colori dell'alta definizione: senza dirlo tirerebbero al verde.
            if frame.colorspace == ff::SWS_CS_ITU709 as ff::AVColorSpace {
                let colors = ff::sws_getCoefficients(ff::SWS_CS_ITU709 as c_int);
                let full = c_int::from(frame.color_range == 2);
                ff::sws_setColorspaceDetails(self.scaler, colors, full, colors, 1, 0, 1 << 16, 1 << 16);
            }
            let size = (width * height * 3) as usize;
            // Lo scaler lavora a blocchi e può scrivere un po' oltre la fine.
            let mut pixels = vec![0u8; size + 64];
            let (target, row) = ([pixels.as_mut_ptr()], [width as c_int * 3]);
            check(ff::sws_scale(
                self.scaler,
                frame.data.as_ptr().cast(),
                frame.linesize.as_ptr(),
                0,
                frame.height,
                target.as_ptr(),
                row.as_ptr(),
            ))?;
            pixels.truncate(size);
            Ok(Picture { at_ms, width, height, pixels })
        }
    }

    pub fn seek(&mut self, ms: u64) -> Result<(), Error> {
        // SAFETY: contesti aperti; dopo il salto si svuota ciò che era in coda.
        unsafe {
            let start = (**(*self.format).streams.add(self.stream as usize)).start_time.max(0);
            let to = (ms as f64 / 1000.0 / self.time_base) as i64 + start;
            check(ff::av_seek_frame(self.format, self.stream, to, ff::AVSEEK_FLAG_BACKWARD as c_int))?;
            ff::avcodec_flush_buffers(self.codec);
        }
        self.draining = false;
        self.skip_to = Some(ms);
        Ok(())
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        // SAFETY: le funzioni di FFmpeg accettano puntatori nulli.
        unsafe {
            ff::sws_freeContext(self.scaler);
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.codec);
            ff::avformat_close_input(&mut self.format);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tre immagini 4×2 in formato YUV4MPEG, ognuna più chiara, a dieci al secondo.
    fn sample() -> tempfile::TempPath {
        let mut y4m = b"YUV4MPEG2 W4 H2 F10:1 Ip A1:1 C420jpeg\n".to_vec();
        for level in [40u8, 120, 200] {
            y4m.extend(b"FRAME\n");
            y4m.extend([level; 8]);
            y4m.extend([128u8; 4]);
        }
        let file = tempfile::Builder::new().suffix(".y4m").tempfile().unwrap();
        std::fs::write(file.path(), y4m).unwrap();
        file.into_temp_path()
    }

    #[test]
    fn legge_le_immagini_e_torna_indietro() {
        let path = sample();
        let mut film = Film::open(path.to_str().unwrap(), &[], 640).unwrap();
        let mut seen = Vec::new();
        while let Some(p) = film.next().unwrap() {
            assert_eq!((p.width, p.height, p.pixels.len()), (4, 2, 24));
            seen.push((p.at_ms, p.pixels[0]));
        }
        assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 100, 200]);
        assert!(seen[0].1 < seen[1].1 && seen[1].1 < seen[2].1);
        film.seek(0).unwrap();
        assert_eq!(film.next().unwrap().unwrap().at_ms, 0);
    }

    #[test]
    fn un_file_che_non_e_un_filmato_e_un_errore() {
        assert!(Film::open("/dev/null", &[], 640).is_err());
        assert!(Film::open("/non/esiste", &[], 640).is_err());
    }

    #[test]
    fn rimpicciolisce_senza_ingrandire() {
        assert_eq!(fit(1920, 1080, 540), (960, 540));
        assert_eq!(fit(720, 1280, 360), (360, 640));
        assert_eq!(fit(200, 100, 640), (200, 100));
    }
}
