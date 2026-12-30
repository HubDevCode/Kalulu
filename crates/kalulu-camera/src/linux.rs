//! Le webcam di Linux, con V4L2: le poche richieste che servono, come le descrive `linux/videodev2.h`.

use crate::{News, Planes, Shot};
use std::fs::{File, OpenOptions};
use std::io::{Error, Result};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const CAPTURE: u32 = 1;
const MMAP: u32 = 1;
const STREAMING: u32 = 0x0400_0000;
const OWN_CAPS: u32 = 0x8000_0000;
const BUFFERS: u32 = 3;
const MJPG: u32 = u32::from_le_bytes(*b"MJPG");
const YUYV: u32 = u32::from_le_bytes(*b"YUYV");
const NV12: u32 = u32::from_le_bytes(*b"NV12");
const YU12: u32 = u32::from_le_bytes(*b"YU12");
/// Prima il JPEG, che a questa grandezza arriva fluido anche dalle webcam lente.
const WANTED: [(u32, u32, u32); 4] = [(MJPG, 1280, 720), (YUYV, 640, 480), (NV12, 1280, 720), (YU12, 1280, 720)];

#[repr(C)]
struct Capability {
    names: [u8; 80],
    version: u32,
    all: u32,
    own: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Format {
    kind: u32,
    // L'unione comincia dove cominciano i puntatori che contiene.
    pad: u32,
    width: u32,
    height: u32,
    pixels: u32,
    field: u32,
    row: u32,
    size: u32,
    rest: [u32; 44],
}

#[repr(C)]
struct Request {
    count: u32,
    kind: u32,
    memory: u32,
    reserved: [u32; 2],
}

#[repr(C)]
struct Buffer {
    index: u32,
    kind: u32,
    used: u32,
    flags: u32,
    field: u32,
    time: libc::timeval,
    code: [u32; 4],
    sequence: u32,
    memory: u32,
    offset: usize,
    length: u32,
    reserved: [u32; 2],
}

/// I numeri delle richieste: il verso, quanto è grande ciò che si passa, e quale.
const fn order<T>(way: u64, number: u64) -> u64 {
    way << 30 | (size_of::<T>() as u64) << 16 | (b'V' as u64) << 8 | number
}
const QUERYCAP: u64 = order::<Capability>(2, 0);
const S_FMT: u64 = order::<Format>(3, 5);
const REQBUFS: u64 = order::<Request>(3, 8);
const QUERYBUF: u64 = order::<Buffer>(3, 9);
const QBUF: u64 = order::<Buffer>(3, 15);
const DQBUF: u64 = order::<Buffer>(3, 17);
const STREAMON: u64 = order::<i32>(1, 18);

fn call<T>(file: &File, what: u64, with: &mut T) -> Result<()> {
    loop {
        // SAFETY: `with` è la struttura che questa richiesta si aspetta, e resta viva fino alla risposta.
        if unsafe { libc::ioctl(file.as_raw_fd(), what as _, with as *mut T) } >= 0 {
            return Ok(());
        }
        let error = Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINTR) {
            return Err(error);
        }
    }
}

struct Mapped(*mut libc::c_void, usize);

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: l'ha dato `mmap` con questa lunghezza.
        unsafe { libc::munmap(self.0, self.1) };
    }
}

/// Una webcam che sta già mandando immagini. Chiudendo il file si ferma.
struct Webcam {
    buffers: Vec<Mapped>,
    file: File,
    format: Format,
}

fn buffer(index: u32) -> Buffer {
    // SAFETY: sono tutti numeri, e zero va bene per ognuno.
    Buffer { index, kind: CAPTURE, memory: MMAP, ..unsafe { std::mem::zeroed() } }
}

impl Webcam {
    fn open(path: &std::path::Path) -> Result<Self> {
        let file = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path)?;
        // SAFETY: sono tutti numeri, e zero va bene per ognuno.
        let mut caps: Capability = unsafe { std::mem::zeroed() };
        call(&file, QUERYCAP, &mut caps)?;
        let caps = if caps.all & OWN_CAPS != 0 { caps.own } else { caps.all };
        if caps & CAPTURE == 0 || caps & STREAMING == 0 {
            return Err(Error::other("not a webcam"));
        }
        // Ne dà una vicina a quella chiesta; se è di un tipo che non si sa leggere si chiede la prossima.
        let format = WANTED.iter().find_map(|(pixels, width, height)| {
            let mut format = Format { kind: CAPTURE, pad: 0, width: *width, height: *height, pixels: *pixels, field: 1, row: 0, size: 0, rest: [0; 44] };
            call(&file, S_FMT, &mut format).ok()?;
            WANTED.iter().any(|w| w.0 == format.pixels).then_some(format)
        });
        let format = format.ok_or_else(|| Error::other("unknown pixels"))?;
        let mut request = Request { count: BUFFERS, kind: CAPTURE, memory: MMAP, reserved: [0; 2] };
        call(&file, REQBUFS, &mut request)?;
        let mut buffers = Vec::new();
        for index in 0..request.count {
            let mut one = buffer(index);
            call(&file, QUERYBUF, &mut one)?;
            let length = one.length as usize;
            // SAFETY: posto e lunghezza li ha appena detti il driver.
            let at = unsafe { libc::mmap(std::ptr::null_mut(), length, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file.as_raw_fd(), one.offset as libc::off_t) };
            if at == libc::MAP_FAILED {
                return Err(Error::last_os_error());
            }
            buffers.push(Mapped(at, length));
            call(&file, QBUF, &mut buffer(index))?;
        }
        call(&file, STREAMON, &mut (CAPTURE as i32))?;
        Ok(Self { buffers, file, format })
    }

    /// La prossima immagine; `None` se non è ancora pronta o è arrivata rovinata.
    fn next(&self) -> Result<Option<Shot>> {
        let mut ready = libc::pollfd { fd: self.file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: un solo descrittore, aperto.
        if unsafe { libc::poll(&mut ready, 1, 200) } <= 0 {
            return Ok(None);
        }
        let mut one = buffer(0);
        match call(&self.file, DQBUF, &mut one) {
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => return Ok(None),
            other => other?,
        }
        let shot = self.buffers.get(one.index as usize).and_then(|m| {
            // SAFETY: fino al prossimo QBUF il driver non lo tocca, e `used` non va oltre la mappa.
            let bytes = unsafe { std::slice::from_raw_parts(m.0.cast::<u8>(), (one.used as usize).min(m.1)) };
            shot(&self.format, bytes)
        });
        call(&self.file, QBUF, &mut buffer(one.index))?;
        Ok(shot)
    }
}

fn shot(format: &Format, bytes: &[u8]) -> Option<Shot> {
    let (width, height) = (format.width as usize, format.height as usize);
    if format.pixels == MJPG {
        let picture = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).ok()?;
        let (light, mut colour) = (picture.to_luma8().into_raw(), picture.into_rgb8());
        image::imageops::flip_horizontal_in_place(&mut colour);
        let (width, height) = (colour.width() as usize, colour.height() as usize);
        return Some(Shot { width, height, light, colour: colour.into_raw() });
    }
    let row = (format.row as usize).max(width);
    let colours = bytes.get(row * height..).unwrap_or_default();
    let flat = Planes { y: bytes, u: colours, v: colours, width, height, step: 1, row, chroma_row: row, chroma_step: 2, down: 2 };
    match format.pixels {
        YUYV => Planes { u: bytes.get(1..)?, v: bytes.get(3..)?, step: 2, row: row.max(width * 2), chroma_row: row.max(width * 2), chroma_step: 4, down: 1, ..flat },
        NV12 => Planes { v: colours.get(1..)?, ..flat },
        _ => Planes { v: colours.get(row / 2 * height.div_ceil(2)..)?, chroma_row: row / 2, chroma_step: 1, ..flat },
    }
    .upright(0, true)
}

/// Le webcam collegate, dalla prima.
fn all() -> Vec<std::path::PathBuf> {
    let mut found: Vec<(u32, std::path::PathBuf)> = std::fs::read_dir("/dev").into_iter().flatten().flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.strip_prefix("video")?.parse().ok()?, e.path())))
        .collect();
    found.sort();
    found.into_iter().map(|f| f.1).collect()
}

pub struct Open(Arc<AtomicBool>);

impl Open {
    pub fn new(tell: impl Fn(News) + Send + Sync + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let Some(webcam) = all().iter().find_map(|path| Webcam::open(path).map_err(|e| eprintln!("{}: {e}", path.display())).ok()) else {
                return tell(News::Failed);
            };
            tell(News::Open(false));
            while !stopped.load(Relaxed) {
                match webcam.next() {
                    Ok(Some(shot)) => tell(News::Shot(shot)),
                    Ok(None) => {}
                    Err(error) => {
                        eprintln!("webcam: {error}");
                        return tell(News::Failed);
                    }
                }
            }
        });
        Self(stop)
    }

    pub fn torch(&self, _: bool) {}
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// I numeri di `linux/videodev2.h` su un computer a 64 bit.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn same_orders_as_the_kernel() {
        assert_eq!([QUERYCAP, S_FMT, REQBUFS, QUERYBUF, QBUF, DQBUF, STREAMON], [0x80685600, 0xc0d05605, 0xc0145608, 0xc0585609, 0xc058560f, 0xc0585611, 0x40045612]);
    }

    #[test]
    fn every_kind_of_pixels() {
        let format = |pixels, row| Format { kind: CAPTURE, pad: 0, width: 4, height: 2, pixels, field: 1, row, size: 0, rest: [0; 44] };
        let same = |pixels, row, bytes: &[u8]| {
            let shot = shot(&format(pixels, row), bytes).unwrap();
            assert_eq!(shot.light, [10, 20, 30, 40, 50, 60, 70, 80]);
            assert_eq!(shot.colour[9..12], [10, 10, 10]);
        };
        same(YUYV, 8, &[10, 128, 20, 128, 30, 128, 40, 128, 50, 128, 60, 128, 70, 128, 80, 128]);
        same(NV12, 4, &[10, 20, 30, 40, 50, 60, 70, 80, 128, 128, 128, 128]);
        same(YU12, 4, &[10, 20, 30, 40, 50, 60, 70, 80, 128, 128, 128, 128]);
        assert!(shot(&format(YUYV, 8), &[0; 5]).is_none());
        assert!(shot(&format(MJPG, 0), &[0; 5]).is_none());
    }
}
