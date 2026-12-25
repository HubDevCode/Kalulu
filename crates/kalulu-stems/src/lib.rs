//! Separa batteria, basso, strumenti e voce sul computer, con il modello aperto HT-Demucs.
//!
//! Il modello (MIT, 166 MB) si scarica una volta sola, quando si accende la funzione. L'audio non esce mai dal computer.

use kalulu_lang::tr;
use kalulu_dj::Frame;
use kalulu_player::Splitter;
use ort::{session::Session, value::Tensor};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

const URL: &str = "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/d54ed9eb60e258ea82131c6ee14578628816456a/htdemucs_fp16weights.onnx";
const SHA256: &str = "d05c269d0178d2a72ad484b10b11dd370193fc923201c3b27a99f848745db70a";
pub const SIZE: u64 = 165_612_636;

/// Istanti che il modello vuole alla volta, a 44,1 kHz.
const SEGMENT: usize = 343_980;
const HOP: usize = SEGMENT / 4 * 3;

/// Il modello aperto resta pronto per questo tempo: riaprirlo costa otto secondi, tenerlo mezzo GB.
const KEEP: Duration = Duration::from_secs(30);

pub struct Model {
    path: PathBuf,
    /// Si separa un pezzo alla volta: due insieme chiedono il doppio della memoria.
    open: Arc<Mutex<Option<Open>>>,
}

struct Open {
    session: Session,
    used: Instant,
}

impl Model {
    fn at(path: PathBuf) -> Self {
        Self { path, open: Arc::default() }
    }
}

/// Chiude il modello quando nessuno lo usa da un po'.
fn close_later(open: &Arc<Mutex<Option<Open>>>) {
    let open = Arc::downgrade(open);
    std::thread::spawn(move || {
        std::thread::sleep(KEEP);
        if let Some(open) = open.upgrade() {
            // Se in quel momento lavora, ci penserà il prossimo.
            if let Ok(mut open) = open.try_lock() {
                open.take_if(|o| o.used.elapsed() >= KEEP);
            }
        }
    });
}

impl Model {
    /// Il modello già scaricato in `dir`, se c'è.
    pub fn find(dir: &Path) -> Option<Self> {
        let path = dir.join("htdemucs.onnx");
        // L'impronta si controlla quando si scarica; qui basta che non sia a metà.
        (fs::metadata(&path).ok()?.len() == SIZE).then(|| Self::at(path))
    }

    /// Scarica il modello in `dir`. `progress` riceve la parte fatta, da 0 a 1; se risponde `false` ci si ferma.
    pub fn download(dir: &Path, mut progress: impl FnMut(f32) -> bool) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let part = dir.join("htdemucs.parte");
        let result = Self::fetch(&part, &mut progress);
        if let Err(e) = result {
            fs::remove_file(&part).ok();
            return Err(e);
        }
        let path = dir.join("htdemucs.onnx");
        fs::rename(&part, &path)?;
        Ok(Self::at(path))
    }

    fn fetch(part: &Path, progress: &mut dyn FnMut(f32) -> bool) -> io::Result<()> {
        let mut body = ureq::get(URL).call().map_err(io::Error::other)?.into_body().into_reader();
        let (mut file, mut hash) = (File::create(part)?, Sha256::new());
        let (mut done, mut buffer) = (0u64, vec![0; 256 << 10]);
        loop {
            let n = body.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > SIZE || !progress(done as f32 / SIZE as f32) {
                return Err(io::Error::other("scaricamento interrotto"));
            }
            hash.update(&buffer[..n]);
            file.write_all(&buffer[..n])?;
        }
        file.sync_all()?;
        let found: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if found != SHA256 {
            return Err(io::Error::other(tr("the downloaded model is damaged")));
        }
        Ok(())
    }
}

impl Splitter for Model {
    fn split(&self, mix: &[Frame], go: &dyn Fn() -> bool) -> Result<[Vec<Frame>; 3], String> {
        let mut held = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        // Intanto che si aspettava il turno può non servire più.
        if !go() {
            return Err("annullato".into());
        }
        let ready = match held.take() {
            Some(open) => open,
            None => Open { session: open(&self.path).map_err(|e| e.to_string())?, used: Instant::now() },
        };
        let ready = held.insert(ready);
        let result = separate(&mut ready.session, mix, go);
        ready.used = Instant::now();
        drop(held);
        close_later(&self.open);
        result
    }
}

fn separate(session: &mut Session, mix: &[Frame], go: &dyn Fn() -> bool) -> Result<[Vec<Frame>; 3], String> {
    let mut out: [Vec<Frame>; 3] = std::array::from_fn(|_| vec![[0.0; 2]; mix.len()]);
    let mut weights = vec![0.0f32; mix.len()];
    let mut from = 0;
    while from < mix.len() {
        if !go() {
            return Err("annullato".into());
        }
        let piece = &mix[from..(from + SEGMENT).min(mix.len())];
        let mut input = vec![0.0f32; SEGMENT * 2];
        for (i, f) in piece.iter().enumerate() {
            input[i] = f[0];
            input[SEGMENT + i] = f[1];
        }
        let input = Tensor::from_array(([1usize, 2, SEGMENT], input)).map_err(|e| e.to_string())?;
        let result = session.run(ort::inputs!["mix" => input]).map_err(|e| e.to_string())?;
        let (_, stems) = result["stems"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if stems.len() != 4 * 2 * SEGMENT {
            return Err(tr("the model answered unexpectedly").into());
        }
        for i in 0..piece.len() {
            // Finestra a triangolo: i pezzi si sovrappongono senza giunture.
            let w = (i + 1).min(SEGMENT - i) as f32 / (SEGMENT / 2) as f32;
            weights[from + i] += w;
            // Il modello risponde batteria, basso, strumenti, voce.
            for (part, stem) in out.iter_mut().zip([0, 1, 3]) {
                for c in 0..2 {
                    part[from + i][c] += w * stems[(stem * 2 + c) * SEGMENT + i];
                }
            }
        }
        if from + SEGMENT >= mix.len() {
            break;
        }
        from += HOP;
    }
    for part in &mut out {
        for (f, w) in part.iter_mut().zip(&weights) {
            *f = f.map(|v| v / w.max(1e-6));
        }
    }
    Ok(out)
}

#[cfg(not(windows))]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, String> {
    Ok(ort::init())
}

/// La libreria sta accanto al programma, ma le servono quelle di Visual C++, che non tutti i Windows hanno.
#[cfg(windows)]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, String> {
    let library = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("onnxruntime.dll");
    if !library.is_file() {
        return Err(tr("onnxruntime.dll is missing next to Kalulu").into());
    }
    ort::init_from(&library).map_err(|_| tr("Visual C++ Redistributable is missing: it's a free download from Microsoft's site").into())
}

fn open(path: &Path) -> ort::Result<Session> {
    // Al massimo un terzo dei processori: la musica e il resto del computer vengono prima.
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 3).clamp(1, 6);
    // Una sola per programma, condivisa da tutte le sessioni.
    static ENVIRONMENT: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();
    let environment = ENVIRONMENT
        .get_or_init(|| runtime().and_then(|r| r.with_name("kalulu").with_telemetry(false).build().map_err(|e| e.to_string())));
    let environment = environment.as_ref().map_err(ort::Error::new)?;
    // Preparare in anticipo i conti fissi porta la memoria da 1,4 a 8 GB: Linux arrivava a chiudere Kalulu.
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_disabled_optimizers("ConstantFolding")?
        .with_memory_pattern(false)?
        .commit_from_file(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_modello_a_meta_non_vale() {
        let dir = std::env::temp_dir().join(format!("kalulu-stems-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(Model::find(&dir).is_none());
        fs::write(dir.join("htdemucs.onnx"), b"meta").unwrap();
        assert!(Model::find(&dir).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
