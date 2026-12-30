//! Scrive un filmato mp4: H.264 e AAC, con gli encoder che ci sono. Sul telefono l'H.264 lo fa il suo
//! processore video (MediaCodec), su Linux quello che offre la FFmpeg del sistema, su Windows x264.

use kalulu_lang::tr;
use crate::decoder::{EOF, Error, RATE, ff, message};
use kalulu_dj::Frame;
use std::ffi::{CStr, CString, c_int};
use std::path::Path;
use std::ptr;

const AGAIN: c_int = -11;
const BILINEAR: c_int = 2;
/// Quanti istanti tiene un pacchetto AAC.
const BLOCK: usize = 1024;
/// Bit al secondo dell'audio.
const SOUND: i64 = 192_000;

/// Dal più comodo: i primi li può usare chiunque, gli altri vogliono la scheda grafica giusta.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const ENCODERS: [&CStr; 7] = [c"libx264", c"libopenh264", c"h264_nvenc", c"h264_qsv", c"h264_amf", c"h264_videotoolbox", c"h264_mf"];
#[cfg(target_os = "android")]
const ENCODERS: [&CStr; 1] = [c"h264_mediacodec"];
#[cfg(target_os = "ios")]
const ENCODERS: [&CStr; 1] = [c"h264_videotoolbox"];

fn check(code: c_int) -> Result<(), Error> {
    if code >= 0 { Ok(()) } else { Err(Error::Decode(message(code))) }
}

fn missing() -> Error {
    Error::Decode("memoria finita".into())
}

/// Le misure del filmato: pari, come vuole l'H.264.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    /// Immagini al secondo.
    pub rate: u32,
}

/// Ogni puntatore è creato in `create` e liberato una volta sola in `drop`.
pub struct Writer {
    format: *mut ff::AVFormatContext,
    video: *mut ff::AVCodecContext,
    audio: *mut ff::AVCodecContext,
    scaler: *mut ff::SwsContext,
    picture: *mut ff::AVFrame,
    sound: *mut ff::AVFrame,
    packet: *mut ff::AVPacket,
    size: Size,
    pictures: i64,
    heard: i64,
    waiting: Vec<Frame>,
}

// SAFETY: come per `Film`, lo usa un thread alla volta.
unsafe impl Send for Writer {}

/// Prepara un encoder H.264; `None` se qui non funziona.
unsafe fn encoder(name: &CStr, layout: ff::AVPixelFormat, size: Size) -> Option<*mut ff::AVCodecContext> {
    // SAFETY: il contesto è nostro finché non lo si restituisce.
    unsafe {
        let codec = ff::avcodec_find_encoder_by_name(name.as_ptr());
        if codec.is_null() {
            return None;
        }
        let mut context = ff::avcodec_alloc_context3(codec);
        let c = context.as_mut()?;
        (c.width, c.height, c.pix_fmt) = (size.width as c_int, size.height as c_int, layout);
        c.time_base = ff::AVRational { num: 1, den: size.rate as c_int };
        c.framerate = ff::AVRational { num: size.rate as c_int, den: 1 };
        c.gop_size = size.rate as c_int * 2;
        c.max_b_frames = 0;
        // Le storie vengono compresse di nuovo da chi le riceve: meglio partire abbondanti.
        c.bit_rate = i64::from(size.width) * i64::from(size.height) * i64::from(size.rate) / 5;
        c.color_primaries = ff::AVColorPrimaries_AVCOL_PRI_BT709;
        c.color_trc = ff::AVColorTransferCharacteristic_AVCOL_TRC_BT709;
        c.colorspace = ff::AVColorSpace_AVCOL_SPC_BT709;
        c.color_range = ff::AVColorRange_AVCOL_RANGE_MPEG;
        // MediaCodec per averla prima dovrebbe codificare un'immagine finta, e poi può credere d'aver finito:
        // il file la prende dalla prima immagine vera.
        #[cfg(not(target_os = "android"))]
        {
            c.flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
        }
        let mut options = ptr::null_mut();
        if name == c"libx264" {
            c.bit_rate = 0;
            ff::av_dict_set(&mut options, c"preset".as_ptr(), c"veryfast".as_ptr(), 0);
            ff::av_dict_set(&mut options, c"crf".as_ptr(), c"19".as_ptr(), 0);
        }
        let code = ff::avcodec_open2(context, codec, &mut options);
        ff::av_dict_free(&mut options);
        if code < 0 {
            ff::avcodec_free_context(&mut context);
            return None;
        }
        Some(context)
    }
}

unsafe fn sounder() -> Result<*mut ff::AVCodecContext, Error> {
    // SAFETY: come sopra.
    unsafe {
        let codec = ff::avcodec_find_encoder_by_name(c"aac".as_ptr());
        if codec.is_null() {
            return Err(Error::Decode(tr("the AAC encoder is missing").into()));
        }
        let mut context = ff::avcodec_alloc_context3(codec);
        let c = context.as_mut().ok_or_else(missing)?;
        c.sample_rate = RATE as c_int;
        c.sample_fmt = ff::AVSampleFormat_AV_SAMPLE_FMT_FLTP;
        c.bit_rate = SOUND;
        c.time_base = ff::AVRational { num: 1, den: RATE as c_int };
        ff::av_channel_layout_default(&mut c.ch_layout, 2);
        c.flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
        if let Err(e) = check(ff::avcodec_open2(context, codec, ptr::null_mut())) {
            ff::avcodec_free_context(&mut context);
            return Err(e);
        }
        Ok(context)
    }
}

impl Writer {
    pub fn create(path: &Path, size: Size) -> Result<Self, Error> {
        let mut w = Self {
            format: ptr::null_mut(),
            video: ptr::null_mut(),
            audio: ptr::null_mut(),
            scaler: ptr::null_mut(),
            picture: ptr::null_mut(),
            sound: ptr::null_mut(),
            packet: ptr::null_mut(),
            size,
            pictures: 0,
            heard: 0,
            waiting: Vec::new(),
        };
        let place = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| Error::Decode(tr("invalid path").into()))?;
        // SAFETY: tutto ciò che si crea resta in `w`, che lo libera anche se qualcosa fallisce.
        unsafe {
            ff::av_log_set_level(ff::AV_LOG_FATAL as c_int);
            // Quasi tutti vogliono il colore intrecciato, qualcuno solo separato.
            let layouts = [ff::AVPixelFormat_AV_PIX_FMT_NV12, ff::AVPixelFormat_AV_PIX_FMT_YUV420P];
            let ready = ENCODERS.iter().find_map(|name| layouts.iter().find_map(|layout| encoder(name, *layout, size)));
            w.video = ready.ok_or_else(|| Error::Decode(tr("there's no H.264 encoder here").into()))?;
            w.audio = sounder()?;
            check(ff::avformat_alloc_output_context2(&mut w.format, ptr::null(), c"mp4".as_ptr(), place.as_ptr()))?;
            for codec in [w.video, w.audio] {
                let stream = ff::avformat_new_stream(w.format, ptr::null()).as_mut().ok_or_else(missing)?;
                stream.time_base = (*codec).time_base;
                check(ff::avcodec_parameters_from_context(stream.codecpar, codec))?;
            }
            check(ff::avio_open(&mut (*w.format).pb, place.as_ptr(), ff::AVIO_FLAG_WRITE as c_int))?;
            // L'indice va all'inizio: così si comincia a guardarlo mentre arriva.
            let mut options = ptr::null_mut();
            ff::av_dict_set(&mut options, c"movflags".as_ptr(), c"+faststart".as_ptr(), 0);
            let code = ff::avformat_write_header(w.format, &mut options);
            ff::av_dict_free(&mut options);
            check(code)?;
            (w.picture, w.sound, w.packet) = (ff::av_frame_alloc(), ff::av_frame_alloc(), ff::av_packet_alloc());
            if w.picture.is_null() || w.sound.is_null() || w.packet.is_null() {
                return Err(missing());
            }
            let p = &mut *w.picture;
            (p.width, p.height, p.format) = (size.width as c_int, size.height as c_int, (*w.video).pix_fmt);
            (p.color_range, p.colorspace) = (ff::AVColorRange_AVCOL_RANGE_MPEG, ff::AVColorSpace_AVCOL_SPC_BT709);
            check(ff::av_frame_get_buffer(p, 0))?;
            let s = &mut *w.sound;
            (s.nb_samples, s.sample_rate, s.format) = (BLOCK as c_int, RATE as c_int, ff::AVSampleFormat_AV_SAMPLE_FMT_FLTP);
            ff::av_channel_layout_default(&mut s.ch_layout, 2);
            check(ff::av_frame_get_buffer(s, 0))?;
            w.scaler = ff::sws_getCachedContext(
                ptr::null_mut(),
                p.width,
                p.height,
                ff::AVPixelFormat_AV_PIX_FMT_RGBA,
                p.width,
                p.height,
                p.format,
                BILINEAR,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if w.scaler.is_null() {
                return Err(missing());
            }
            let colors = ff::sws_getCoefficients(ff::SWS_CS_ITU709 as c_int);
            ff::sws_setColorspaceDetails(w.scaler, colors, 1, colors, 0, 0, 1 << 16, 1 << 16);
        }
        Ok(w)
    }

    /// La prossima immagine, in RGBA senza trasparenze.
    pub fn picture(&mut self, pixels: &[u8]) -> Result<(), Error> {
        let (w, h) = (self.size.width as usize, self.size.height as usize);
        assert_eq!(pixels.len(), w * h * 4);
        // SAFETY: `pixels` è grande quanto si dichiara; l'encoder può tenere l'immagine di prima, quindi la si
        // rende di nuovo nostra prima di scriverci.
        unsafe {
            check(ff::av_frame_make_writable(self.picture))?;
            let to = &mut *self.picture;
            let (from, row) = ([pixels.as_ptr()], [w as c_int * 4]);
            check(ff::sws_scale(self.scaler, from.as_ptr(), row.as_ptr(), 0, h as c_int, to.data.as_ptr(), to.linesize.as_ptr()))?;
            to.pts = self.pictures;
            self.pictures += 1;
            self.send(self.video, self.picture, 0)
        }
    }

    /// Il suono che accompagna le immagini, a [`RATE`]. Va dato insieme a loro, un pezzo alla volta.
    pub fn sound(&mut self, frames: &[Frame]) -> Result<(), Error> {
        self.waiting.extend_from_slice(frames);
        while self.waiting.len() >= BLOCK {
            self.block(BLOCK)?;
        }
        Ok(())
    }

    fn block(&mut self, count: usize) -> Result<(), Error> {
        // SAFETY: i due canali del frame hanno posto per `BLOCK` istanti e `count` non lo supera.
        unsafe {
            check(ff::av_frame_make_writable(self.sound))?;
            let to = &mut *self.sound;
            for (channel, data) in to.data.iter().take(2).enumerate() {
                let data = std::slice::from_raw_parts_mut(data.cast::<f32>(), count);
                data.iter_mut().zip(&self.waiting).for_each(|(to, from)| *to = from[channel].clamp(-1.0, 1.0));
            }
            to.nb_samples = count as c_int;
            to.pts = self.heard;
            self.heard += count as i64;
            self.waiting.drain(..count);
            self.send(self.audio, self.sound, 1)
        }
    }

    /// Dà un frame all'encoder e scrive ciò che è pronto; un frame nullo chiede tutto il resto.
    unsafe fn send(&mut self, codec: *mut ff::AVCodecContext, frame: *const ff::AVFrame, stream: c_int) -> Result<(), Error> {
        // SAFETY: contesti aperti in `create`.
        unsafe {
            loop {
                let code = ff::avcodec_send_frame(codec, frame);
                let full = code == AGAIN;
                if !full {
                    check(code)?;
                }
                loop {
                    match ff::avcodec_receive_packet(codec, self.packet) {
                        EOF if frame.is_null() => return Ok(()),
                        EOF => return Err(Error::Decode(tr("the encoder stopped before the end").into())),
                        AGAIN => break,
                        code => check(code)?,
                    }
                    self.write(codec, stream)?;
                }
                if full {
                    // L'encoder del telefono lavora per conto suo: gli si lascia un attimo.
                    std::thread::sleep(std::time::Duration::from_millis(2));
                } else if !frame.is_null() {
                    return Ok(());
                } else {
                    return self.rest(codec, stream);
                }
            }
        }
    }

    unsafe fn write(&mut self, codec: *mut ff::AVCodecContext, stream: c_int) -> Result<(), Error> {
        // SAFETY: come sopra; `packet` contiene l'ultimo pacchetto uscito.
        unsafe {
            let packet = &mut *self.packet;
            // Senza durata l'ultima immagine andrebbe persa.
            if stream == 0 && packet.duration == 0 {
                packet.duration = 1;
            }
            let to = &**(*self.format).streams.add(stream as usize);
            ff::av_packet_rescale_ts(packet, (*codec).time_base, to.time_base);
            packet.stream_index = stream;
            check(ff::av_interleaved_write_frame(self.format, packet))
        }
    }

    /// Gli ultimi pacchetti, che possono arrivare dopo un po'.
    unsafe fn rest(&mut self, codec: *mut ff::AVCodecContext, stream: c_int) -> Result<(), Error> {
        // SAFETY: come sopra.
        unsafe {
            for _ in 0..2_000 {
                match ff::avcodec_receive_packet(codec, self.packet) {
                    EOF => return Ok(()),
                    AGAIN => std::thread::sleep(std::time::Duration::from_millis(2)),
                    code => {
                        check(code)?;
                        self.write(codec, stream)?;
                    }
                }
            }
        }
        Err(Error::Decode(tr("the encoder won't finish").into()))
    }

    /// Scrive ciò che resta e chiude il file.
    pub fn finish(mut self) -> Result<(), Error> {
        let left = self.waiting.len();
        if left > 0 {
            self.block(left)?;
        }
        // SAFETY: contesti aperti; il file si chiude qui, `drop` libera il resto.
        unsafe {
            self.send(self.video, ptr::null(), 0)?;
            self.send(self.audio, ptr::null(), 1)?;
            check(ff::av_write_trailer(self.format))?;
            check(ff::avio_closep(&mut (*self.format).pb))
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // SAFETY: le funzioni di FFmpeg accettano puntatori nulli; `format` si guarda prima di usarlo.
        unsafe {
            ff::sws_freeContext(self.scaler);
            ff::av_frame_free(&mut self.picture);
            ff::av_frame_free(&mut self.sound);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.video);
            ff::avcodec_free_context(&mut self.audio);
            if !self.format.is_null() {
                ff::avio_closep(&mut (*self.format).pb);
                ff::avformat_free_context(self.format);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decoder::Decoder, film::Film};

    #[test]
    fn un_filmato_si_scrive_e_si_rilegge() {
        let file = tempfile::Builder::new().suffix(".mp4").tempfile().unwrap();
        let size = Size { width: 180, height: 320, rate: 30 };
        let Ok(mut writer) = Writer::create(file.path(), size) else {
            return eprintln!("there's no H.264 encoder here");
        };
        for n in 0..45u32 {
            let shade = if n < 15 { [220, 30, 30, 255] } else { [30, 30, 220, 255] };
            writer.picture(&shade.repeat((size.width * size.height) as usize)).unwrap();
            let sound: Vec<Frame> = (0..RATE / 30).map(|i| [((n * RATE / 30 + i) as f32 * 0.06).sin() * 0.4; 2]).collect();
            writer.sound(&sound).unwrap();
        }
        writer.finish().unwrap();
        let mut film = Film::open(file.path().to_str().unwrap(), &[], 640).unwrap();
        let (mut count, mut first, mut last) = (0, None, None);
        while let Some(p) = film.next().unwrap() {
            assert_eq!((p.width, p.height), (180, 320));
            count += 1;
            let middle = p.pixels[(160 * 180 + 90) * 3..][..3].to_vec();
            first.get_or_insert(middle.clone());
            last = Some(middle);
        }
        let near = |a: Option<Vec<u8>>, b: [u8; 3]| a.unwrap().iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14);
        assert_eq!(count, 45);
        assert!(near(first, [220, 30, 30]) && near(last, [30, 30, 220]));
        let mut decoder = Decoder::open(Box::new(std::fs::File::open(file.path()).unwrap())).unwrap();
        let mut heard = Vec::new();
        while decoder.next(&mut heard).unwrap() {}
        assert!(heard.len().abs_diff(RATE as usize * 3 / 2) < 3_000, "{}", heard.len());
        assert!(heard.iter().any(|f| f[0] > 0.3));
    }
}
