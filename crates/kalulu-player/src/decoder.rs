//! Decodifica con le librerie di FFmpeg: da un file, anche mentre si scarica, a istanti stereo.

#[allow(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    dead_code,
    clippy::all,
    unsafe_op_in_unsafe_fn
)]
pub(crate) mod ff {
    include!(concat!(env!("OUT_DIR"), "/ffmpeg.rs"));
}

use kalulu_dj::Frame;
use std::ffi::{CStr, c_int, c_void};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::ptr;

/// Frequenza interna di tutto il player.
pub const RATE: u32 = 48_000;

pub trait Media: Read + Seek + Send {}
impl<T: Read + Seek + Send> Media for T {}

#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    /// La lettura si è fermata: rete, indirizzo scaduto o scarico annullato.
    #[error("lettura: {0}")]
    Read(String),
    #[error("decodifica: {0}")]
    Decode(String),
}

struct Input {
    media: Box<dyn Media>,
    len: i64,
    error: Option<String>,
}

pub(crate) const EOF: c_int = ff::KALULU_EOF;
/// `AVERROR(EAGAIN)` e `AVERROR(EIO)` su Linux.
const AGAIN: c_int = -11;
const IO: c_int = -5;

unsafe extern "C" fn read(opaque: *mut c_void, buf: *mut u8, size: c_int) -> c_int {
    // SAFETY: `opaque` è l'`Input` di `Decoder::open`, vivo quanto il contesto; FFmpeg garantisce `size` byte.
    let (input, buf) = unsafe {
        (
            &mut *opaque.cast::<Input>(),
            std::slice::from_raw_parts_mut(buf, size as usize),
        )
    };
    match input.media.read(buf) {
        Ok(0) => EOF,
        Ok(n) => n as c_int,
        Err(e) => {
            input.error = Some(e.to_string());
            IO
        }
    }
}

unsafe extern "C" fn seek(opaque: *mut c_void, offset: i64, whence: c_int) -> i64 {
    // SAFETY: come sopra.
    let input = unsafe { &mut *opaque.cast::<Input>() };
    let to = match whence & !(ff::AVSEEK_FORCE as c_int) {
        0 => SeekFrom::Start(offset.max(0) as u64),
        1 => SeekFrom::Current(offset),
        2 => SeekFrom::End(offset),
        w if w == ff::AVSEEK_SIZE as c_int => return input.len,
        _ => return -1,
    };
    input.media.seek(to).map_or(-1, |p| p as i64)
}

pub(crate) fn message(code: c_int) -> String {
    let mut buf = [0; 128];
    // SAFETY: il testo scritto sta nel buffer e finisce con zero.
    unsafe {
        ff::av_strerror(code, buf.as_mut_ptr(), buf.len());
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

/// Ogni puntatore è creato in `open` e liberato una volta sola in `drop`.
pub struct Decoder {
    input: *mut Input,
    io: *mut ff::AVIOContext,
    format: *mut ff::AVFormatContext,
    codec: *mut ff::AVCodecContext,
    swr: *mut ff::SwrContext,
    packet: *mut ff::AVPacket,
    frame: *mut ff::AVFrame,
    /// Formato con cui è preparato il convertitore: può cambiare a metà brano.
    shape: (c_int, c_int, c_int),
    stream: c_int,
    time_base: f64,
    rate: u32,
    mono: bool,
    /// Istante da raggiungere dopo un salto: quelli prima si buttano.
    skip_to: Option<f64>,
    draining: bool,
    seekable: bool,
}

// SAFETY: il decoder è usato da un solo thread alla volta e FFmpeg non lega i contesti al thread.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn open(media: Box<dyn Media>) -> Result<Self, Error> {
        Self::with(media, RATE, false)
    }

    /// Due canali alla frequenza chiesta.
    pub fn stereo(media: Box<dyn Media>, rate: u32) -> Result<Self, Error> {
        Self::with(media, rate, false)
    }

    /// Un solo canale a frequenza bassa, per l'analisi.
    pub fn mono(media: Box<dyn Media>, rate: u32) -> Result<Self, Error> {
        Self::with(media, rate, true)
    }

    fn with(mut media: Box<dyn Media>, rate: u32, mono: bool) -> Result<Self, Error> {
        let io_error = |e: std::io::Error| Error::Read(e.to_string());
        // In una diretta si può solo andare avanti.
        let seekable = match media.seek(SeekFrom::End(0)) {
            Err(e) if e.kind() == ErrorKind::Unsupported => None,
            len => Some(len.map_err(io_error)? as i64),
        };
        if seekable.is_some() {
            media.seek(SeekFrom::Start(0)).map_err(io_error)?;
        }
        let len = seekable.unwrap_or(-1);
        let mut d = Self {
            input: Box::into_raw(Box::new(Input {
                media,
                len,
                error: None,
            })),
            io: ptr::null_mut(),
            format: ptr::null_mut(),
            codec: ptr::null_mut(),
            swr: ptr::null_mut(),
            packet: ptr::null_mut(),
            frame: ptr::null_mut(),
            shape: (0, 0, 0),
            stream: -1,
            time_base: 0.0,
            rate,
            mono,
            skip_to: None,
            draining: false,
            seekable: seekable.is_some(),
        };
        // SAFETY: i contesti sono controllati prima dell'uso; se qualcosa fallisce `drop` libera quello che c'è.
        unsafe {
            ff::av_log_set_level(ff::AV_LOG_FATAL as c_int);
            const BUFFER: usize = 32 << 10;
            let buffer = ff::av_malloc(BUFFER).cast();
            d.io = ff::avio_alloc_context(
                buffer,
                BUFFER as c_int,
                0,
                d.input.cast(),
                Some(read),
                None,
                seekable.map(|_| seek as _),
            );
            d.format = ff::avformat_alloc_context();
            if d.io.is_null() || d.format.is_null() {
                return Err(Error::Decode("memoria finita".into()));
            }
            (*d.format).pb = d.io;
            (*d.format).flags |= ff::AVFMT_FLAG_CUSTOM_IO as c_int;
            // Basta poco per riconoscere un file di YouTube: leggere di più ritarda la partenza.
            (*d.format).probesize = 128 << 10;
            // Se fallisce, `avformat_open_input` libera il contesto e azzera il puntatore.
            let code =
                ff::avformat_open_input(&mut d.format, ptr::null(), ptr::null(), ptr::null_mut());
            d.check(code)?;
            let code = ff::avformat_find_stream_info(d.format, ptr::null_mut());
            d.check(code)?;
            let mut codec = ptr::null();
            d.stream = ff::av_find_best_stream(
                d.format,
                ff::AVMediaType_AVMEDIA_TYPE_AUDIO,
                -1,
                -1,
                &mut codec,
                0,
            );
            d.check(d.stream)?;
            for i in 0..(*d.format).nb_streams as usize {
                let stream = *(*d.format).streams.add(i);
                if i != d.stream as usize {
                    (*stream).discard = ff::AVDiscard_AVDISCARD_ALL;
                }
            }
            let stream = *(*d.format).streams.add(d.stream as usize);
            d.time_base = f64::from((*stream).time_base.num) / f64::from((*stream).time_base.den);
            d.codec = ff::avcodec_alloc_context3(codec);
            d.packet = ff::av_packet_alloc();
            d.frame = ff::av_frame_alloc();
            if d.codec.is_null() || d.packet.is_null() || d.frame.is_null() {
                return Err(Error::Decode("memoria finita".into()));
            }
            d.check(ff::avcodec_parameters_to_context(
                d.codec,
                (*stream).codecpar,
            ))?;
            (*d.codec).pkt_timebase = (*stream).time_base;
            d.check(ff::avcodec_open2(d.codec, codec, ptr::null_mut()))?;
        }
        Ok(d)
    }

    fn check(&self, code: c_int) -> Result<(), Error> {
        if code >= 0 {
            return Ok(());
        }
        // SAFETY: `input` vive quanto il decoder.
        let read = unsafe { (*self.input).error.take() };
        Err(read.map_or_else(|| Error::Decode(message(code)), Error::Read))
    }

    pub fn duration_ms(&self) -> Option<u64> {
        // SAFETY: il contesto è aperto.
        let duration = unsafe { (*self.format).duration };
        (duration > 0).then_some(duration as u64 / 1000)
    }

    /// Aggiunge a `out` il prossimo pezzo. `false` alla fine del brano.
    pub fn next(&mut self, out: &mut Vec<Frame>) -> Result<bool, Error> {
        let channels = if self.mono { 1 } else { 2 };
        // SAFETY: contesti validi per tutta la vita di `self`; la conversione scrive al massimo gli istanti riservati.
        unsafe {
            loop {
                let code = ff::avcodec_receive_frame(self.codec, self.frame);
                if code == EOF {
                    return Ok(false);
                }
                if code == AGAIN {
                    self.feed()?;
                    continue;
                }
                self.check(code)?;
                let frame = &*self.frame;
                self.prepare_converter()?;
                let base = out.len();
                let room = ff::swr_get_out_samples(self.swr, frame.nb_samples).max(0) as usize;
                let mut mono = vec![0f32; if channels == 1 { room } else { 0 }];
                out.resize(base + room, [0.0; 2]);
                let target: *mut u8 = if channels == 1 {
                    mono.as_mut_ptr().cast()
                } else {
                    out[base..].as_mut_ptr().cast()
                };
                let input = frame.extended_data as *mut *const u8;
                let got =
                    ff::swr_convert(self.swr, &target, room as c_int, input, frame.nb_samples);
                let got = got.max(0) as usize;
                for (frame, sample) in out[base..].iter_mut().zip(&mono) {
                    *frame = [*sample; 2];
                }
                out.truncate(base + got);
                if let Some(target) = self.skip_to {
                    let at = if frame.pts == i64::MIN {
                        target
                    } else {
                        frame.pts as f64 * self.time_base - self.start()
                    };
                    let early = ((target - at) * f64::from(self.rate)).round().max(0.0) as usize;
                    out.drain(base..base + early.min(got));
                    if early >= got {
                        continue;
                    }
                    self.skip_to = None;
                }
                return Ok(true);
            }
        }
    }

    unsafe fn start(&self) -> f64 {
        // SAFETY: il flusso scelto esiste.
        let start = unsafe { (**(*self.format).streams.add(self.stream as usize)).start_time };
        // Un inizio negativo è il ritardo del codec, che FFmpeg toglie già da sé.
        if start <= 0 {
            0.0
        } else {
            start as f64 * self.time_base
        }
    }

    /// Dà al codec il prossimo pacchetto del brano.
    unsafe fn feed(&mut self) -> Result<(), Error> {
        // SAFETY: chiamata solo da `next`, con i contesti aperti.
        unsafe {
            loop {
                if self.draining {
                    return Err(Error::Decode("fine inattesa".into()));
                }
                let code = ff::av_read_frame(self.format, self.packet);
                if code == EOF && (*self.input).error.is_none() {
                    self.draining = true;
                    return self.check(ff::avcodec_send_packet(self.codec, ptr::null()));
                }
                self.check(code)?;
                let ours = (*self.packet).stream_index == self.stream;
                let code = if ours {
                    ff::avcodec_send_packet(self.codec, self.packet)
                } else {
                    0
                };
                ff::av_packet_unref(self.packet);
                if !ours {
                    continue;
                }
                // Un pacchetto rovinato si salta: è un attimo di silenzio, non la fine del brano.
                if code == ff::KALULU_INVALID {
                    continue;
                }
                return self.check(code);
            }
        }
    }

    unsafe fn prepare_converter(&mut self) -> Result<(), Error> {
        // SAFETY: `frame` contiene l'ultimo pezzo decodificato.
        unsafe {
            let frame = &mut *self.frame;
            let shape = (frame.sample_rate, frame.format, frame.ch_layout.nb_channels);
            if !self.swr.is_null() && shape == self.shape {
                return Ok(());
            }
            ff::swr_free(&mut self.swr);
            let mut layout = std::mem::zeroed();
            ff::av_channel_layout_default(&mut layout, if self.mono { 1 } else { 2 });
            let code = ff::swr_alloc_set_opts2(
                &mut self.swr,
                &layout,
                ff::AVSampleFormat_AV_SAMPLE_FMT_FLT,
                self.rate as c_int,
                &frame.ch_layout,
                frame.format as ff::AVSampleFormat,
                frame.sample_rate,
                0,
                ptr::null_mut(),
            );
            self.check(code)?;
            self.shape = shape;
            self.check(ff::swr_init(self.swr))
        }
    }

    /// Va al millisecondo esatto.
    pub fn seek(&mut self, ms: u64) -> Result<(), Error> {
        if !self.seekable {
            return Ok(());
        }
        let target = ms as f64 / 1000.0;
        // SAFETY: contesti aperti; dopo il salto si svuota tutto quello che era in coda.
        unsafe {
            (*self.input).error = None;
            // L'Opus ha bisogno di un po' di audio prima per assestarsi.
            let from = (target - 0.08).max(0.0) + self.start();
            let ts = (from / self.time_base) as i64;
            let code = ff::av_seek_frame(
                self.format,
                self.stream,
                ts,
                ff::AVSEEK_FLAG_BACKWARD as c_int,
            );
            self.check(code)?;
            ff::avcodec_flush_buffers(self.codec);
            ff::swr_free(&mut self.swr);
        }
        self.draining = false;
        self.skip_to = Some(target);
        Ok(())
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: le funzioni di FFmpeg accettano puntatori nulli e li azzerano; `io` e `input` sono nostri.
        unsafe {
            ff::swr_free(&mut self.swr);
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.codec);
            ff::avformat_close_input(&mut self.format);
            if !self.io.is_null() {
                ff::av_freep(ptr::addr_of_mut!((*self.io).buffer).cast());
                ff::avio_context_free(&mut self.io);
            }
            drop(Box::from_raw(self.input));
        }
    }
}

/// Un file letto da Rust e dato a FFmpeg.
#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) struct Pipe {
    input: *mut Input,
    pub io: *mut ff::AVIOContext,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
impl Pipe {
    pub fn new(media: Box<dyn Media>, len: u64) -> Self {
        const BUFFER: usize = 32 << 10;
        let input = Box::into_raw(Box::new(Input { media, len: len as i64, error: None }));
        // SAFETY: `input` vive fino a `drop`; se la memoria manca `io` resta nullo.
        let io = unsafe { ff::avio_alloc_context(ff::av_malloc(BUFFER).cast(), BUFFER as c_int, 0, input.cast(), Some(read), None, Some(seek)) };
        Self { input, io }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: creati in `new` e liberati una volta sola, dopo chi li usa.
        unsafe {
            if !self.io.is_null() {
                ff::av_freep(ptr::addr_of_mut!((*self.io).buffer).cast());
                ff::avio_context_free(&mut self.io);
            }
            drop(Box::from_raw(self.input));
        }
    }
}

/// Un canale solo di tutto il brano, alla frequenza dell'analisi.
pub fn decode_mono(
    media: Box<dyn Media>,
    rate: u32,
    mut go: impl FnMut() -> bool,
) -> Result<Vec<f32>, Error> {
    let mut decoder = Decoder::mono(media, rate)?;
    let (mut frames, mut samples) = (Vec::new(), Vec::new());
    while go() && decoder.next(&mut frames)? {
        samples.extend(frames.drain(..).map(|f| f[0]));
    }
    Ok(samples)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    /// Un WAV con un tono che cambia di valore ogni secondo.
    pub fn wav(seconds: u32, rate: u32) -> Vec<u8> {
        let frames = seconds * rate;
        let mut w = b"RIFF".to_vec();
        w.extend((36 + frames * 4).to_le_bytes());
        w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        w.extend(rate.to_le_bytes());
        w.extend((rate * 4).to_le_bytes());
        w.extend(b"\x04\0\x10\0data");
        w.extend((frames * 4).to_le_bytes());
        for i in 0..frames {
            let v = ((i / rate + 1) * 1000) as i16;
            w.extend(v.to_le_bytes());
            w.extend((-v).to_le_bytes());
        }
        w
    }

    fn all(d: &mut Decoder) -> Vec<Frame> {
        let mut out = Vec::new();
        while d.next(&mut out).unwrap() {}
        out
    }

    #[test]
    fn decodifica_e_salta_al_punto_giusto() {
        let mut d = Decoder::open(Box::new(Cursor::new(wav(5, RATE)))).unwrap();
        assert_eq!(d.duration_ms(), Some(5000));
        let whole = all(&mut d);
        assert_eq!(whole.len(), 5 * RATE as usize);
        assert!((whole[0][0] - 1000.0 / 32768.0).abs() < 1e-4 && whole[0][1] < 0.0);
        d.seek(3000).unwrap();
        let rest = all(&mut d);
        assert_eq!(rest.len(), 2 * RATE as usize);
        assert_eq!(rest[0], whole[3 * RATE as usize]);
    }

    #[test]
    fn cambia_frequenza() {
        let mut d = Decoder::open(Box::new(Cursor::new(wav(2, 44_100)))).unwrap();
        let n = all(&mut d).len() as i64;
        assert!((n - 2 * i64::from(RATE)).abs() < 64, "{n}");
        let mono = decode_mono(Box::new(Cursor::new(wav(2, 44_100))), 11_025, || true).unwrap();
        assert!((mono.len() as i64 - 22_050).abs() < 64);
    }

    #[test]
    fn un_file_rovinato_e_un_errore() {
        assert!(Decoder::open(Box::new(Cursor::new(vec![7; 5000]))).is_err());
    }

    #[test]
    fn l_errore_di_lettura_resta_riconoscibile() {
        struct Broken(Cursor<Vec<u8>>);
        impl Read for Broken {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0.position() > 100_000 {
                    Err(std::io::Error::other("rete caduta"))
                } else {
                    self.0.read(buf)
                }
            }
        }
        impl Seek for Broken {
            fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
                self.0.seek(to)
            }
        }
        let mut d = Decoder::open(Box::new(Broken(Cursor::new(wav(5, RATE))))).unwrap();
        let mut out = Vec::new();
        let error = loop {
            match d.next(&mut out) {
                Ok(true) => {}
                Ok(false) => panic!("doveva fallire"),
                Err(e) => break e,
            }
        };
        assert!(matches!(error, Error::Read(m) if m == "rete caduta"));
    }

    /// `KALULU_SONG=brano.webm cargo test -p kalulu-player -- --ignored brano_vero --nocapture`
    #[test]
    #[ignore = "vuole un brano vero"]
    fn brano_vero() {
        let data = std::fs::read(std::env::var("KALULU_SONG").unwrap()).unwrap();
        let start = std::time::Instant::now();
        let mut d = Decoder::open(Box::new(Cursor::new(data.clone()))).unwrap();
        let mut first = Vec::new();
        d.next(&mut first).unwrap();
        println!(
            "primo pezzo in {:?}, durata {:?}",
            start.elapsed(),
            d.duration_ms()
        );
        let mut whole = first;
        whole.extend(all(&mut d));
        println!("tutto in {:?}, {} istanti", start.elapsed(), whole.len());
        for ms in [30_000, 90_500, 1000] {
            let start = std::time::Instant::now();
            d.seek(ms).unwrap();
            let mut out = Vec::new();
            while out.len() < 9600 {
                d.next(&mut out).unwrap();
            }
            let at = ms as usize * RATE as usize / 1000;
            // Il contenitore segna i tempi al millisecondo: si accetta quello scarto e non di più.
            let difference = |lag: i64| {
                let at = (at as i64 + 4800 + lag) as usize;
                out[4800..9600]
                    .iter()
                    .zip(&whole[at..])
                    .map(|(a, b)| f64::from((a[0] - b[0]).abs()))
                    .sum::<f64>()
            };
            let lag = (-3000..3000)
                .min_by(|a, b| difference(*a).total_cmp(&difference(*b)))
                .unwrap();
            println!("salto a {ms}: {:?}, scarto {lag} istanti", start.elapsed());
            assert!(lag.abs() <= 48);
        }
        let start = std::time::Instant::now();
        println!(
            "mono: {} campioni in {:?}",
            decode_mono(Box::new(Cursor::new(data)), 11_025, || true)
                .unwrap()
                .len(),
            start.elapsed()
        );
    }
}
