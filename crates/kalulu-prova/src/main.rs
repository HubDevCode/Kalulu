//! Prove da terminale dei motori di Kalulu, prima che esista l'interfaccia.
//!
//! La decodifica passa dal comando `ffmpeg`: nell'app vera userà la libreria.

use kalulu_dj::{ANALYSIS_RATE, Analysis, Frame, Mixer, Mode, Parts, Preset, Settings, Source, Style, VecSource, analyze, plan};
use kalulu_player::Splitter;
use kalulu_stems::Model;
use kalulu_youtube::{Locale, Options, YouTube, video_id};
use std::{
    error::Error,
    io::Write,
    path::Path,
    process::{Command, ExitCode, Stdio},
    sync::Arc,
    time::Instant,
};

mod play;
mod yt;

type Res<T> = Result<T, Box<dyn Error>>;
const RATE: u32 = 48_000;
/// Secondi da tenere prima e dopo la transizione nel file di prova; dopo servono a sentire il drop.
const MARGIN: f64 = 15.0;
const AFTER: f64 = 35.0;

const USAGE: &str = "Uso:
  kalulu-prova scarica <brano> <file>
  kalulu-prova analizza <brano>
  kalulu-prova client <brano> [PROFILO…]
  kalulu-prova catalogo home|cerca|radio|album|artista|playlist|pagina|testo [COSA]
  kalulu-prova suona niente|dissolvenza|dj <nodo PipeWire>|-|muto <brano…>
  kalulu-prova mixa <brano A> <brano B> <uscita.wav> [dissolvenza|smooth|beat|long|quick|club|drop|mashup] [cartella del modello]

<brano> è un link di YouTube o un file audio.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["scarica", song, file] => load(song).and_then(|d| Ok(std::fs::write(file, d)?)),
        ["analizza", song] => load(song).and_then(|d| study(&d)).map(|a| describe(&a)),
        ["mixa", a, b, out] => mix(a, b, out, "long", None),
        ["mixa", a, b, out, style] => mix(a, b, out, style, None),
        ["mixa", a, b, out, style, model] => mix(a, b, out, style, Some(model)),
        ["client", song, ref only @ ..] => video_id(song).map(|id| yt::clients(id, only)).map_err(Into::into),
        ["catalogo", what] => yt::pages(what, "").map_err(Into::into),
        ["catalogo", what, arg] => yt::pages(what, arg).map_err(Into::into),
        ["suona", mode, output, ref songs @ ..] if !songs.is_empty() => {
            play::run(mode, output, songs)
        }
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn load(song: &str) -> Res<Vec<u8>> {
    if Path::new(song).is_file() {
        return Ok(std::fs::read(song)?);
    }
    let start = Instant::now();
    let audio = YouTube::new(Locale::system(), None).open(video_id(song)?, &Options::default())?;
    let first = start.elapsed();
    audio
        .download
        .wait_complete(std::time::Duration::from_secs(60))
        .map_err(|e| e.to_string())?;
    let data = audio.download.bytes().ok_or("audio incompleto")?;
    println!(
        "{} – {}\n  client {}, itag {}, {} kbps, {:.1} MB\n  primi byte {} ms, tutto {} ms",
        audio.author,
        audio.title,
        audio.profile,
        audio.format.itag,
        audio.format.bitrate / 1000,
        data.len() as f64 / 1e6,
        first.as_millis(),
        start.elapsed().as_millis(),
    );
    Ok(data)
}

/// Decodifica in campioni a 32 bit con la frequenza e i canali chiesti.
fn decode(data: &[u8], rate: u32, channels: u32) -> Res<Vec<f32>> {
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-v", "error", "-i", "pipe:0", "-vn", "-f", "f32le"])
        .args([
            "-ar",
            &rate.to_string(),
            "-ac",
            &channels.to_string(),
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = ffmpeg.stdin.take().ok_or("ffmpeg senza ingresso")?;
    let output = std::thread::scope(|s| {
        // ffmpeg può chiudere l'ingresso prima della fine: conta il suo esito, non questa scrittura.
        s.spawn(move || stdin.write_all(data).ok());
        ffmpeg.wait_with_output()
    })?;
    if !output.status.success() {
        return Err("ffmpeg non riesce a leggere questo audio".into());
    }
    Ok(output
        .stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

fn study(data: &[u8]) -> Res<Analysis> {
    Ok(analyze(&decode(data, ANALYSIS_RATE as u32, 1)?))
}

fn describe(a: &Analysis) {
    println!(
        "  {:.2} BPM (sicurezza {:.0}%), {} {}, energia {:.0}%, {:.1} dB\n  suono {:.1}–{:.1} s, intro fino a {:.1} s, outro da {:.1} s, drop {:.1?}",
        a.bpm, a.beat_confidence * 100.0, a.camelot().unwrap_or_default(), a.key_name(), a.mean_energy * 100.0,
        a.loudness_db, a.first_sound, a.last_sound, a.intro_end, a.outro_start, a.drops,
    );
}

fn mix(a: &str, b: &str, out: &str, style: &str, model: Option<&str>) -> Res<()> {
    let mut settings = Settings { mode: Mode::Dj, ..Default::default() };
    match style {
        "dissolvenza" => settings.mode = Mode::Crossfade,
        "smooth" => settings.apply_preset(Preset::Smooth),
        "beat" => settings.apply_preset(Preset::BeatMatch),
        "long" => settings.apply_preset(Preset::LongMix),
        "quick" => settings.apply_preset(Preset::QuickMix),
        "club" | "drop" | "mashup" => settings.apply_preset(Preset::Club),
        _ => return Err(USAGE.into()),
    }
    settings.technique = match style {
        "drop" => Some(Style::Drop),
        "mashup" => Some(Style::Mashup),
        _ => None,
    };
    let model = model.map(|dir| Model::find(Path::new(dir)).ok_or("modello non trovato")).transpose()?;
    settings.parts = model.is_some();
    let (data_a, data_b) = (load(a)?, load(b)?);
    let start = Instant::now();
    let (info_a, info_b) = (study(&data_a)?, study(&data_b)?);
    describe(&info_a);
    describe(&info_b);
    let t = plan(Some(&info_a), Some(&info_b), &settings).ok_or("nessuna transizione")?;
    println!("  analisi {} ms\n  {t:?}", start.elapsed().as_millis());

    let frames =
        |data: &[u8]| -> Res<Vec<Frame>> { Ok(decode(data, RATE, 2)?.as_chunks::<2>().0.to_vec()) };
    let (mut one, mut two) = (frames(&data_a)?, frames(&data_b)?);
    let at = |secs: f64| (secs.max(0.0) * f64::from(RATE)) as usize;
    let mix_at = t.out_start.map_or(one.len().saturating_sub(at(t.length)), at).min(one.len());
    let parts = match &model {
        Some(model) if t.parts => {
            let start = Instant::now();
            let piece = |song: &[Frame], from: usize, len: f64| -> Res<Parts> {
                // Qui la frequenza è già quella del player: il modello regge lo stesso lo scarto dell'8 %.
                let song = &song[from.min(song.len())..(from + at(len)).min(song.len())];
                Ok(Parts::new(song, model.split(song, &|| true)?))
            };
            let first = piece(&one, mix_at, t.length + 0.5)?;
            let second = piece(&two, at(t.in_offset), t.in_end() - t.in_offset + 1.0)?;
            println!("  voce e base separate in {:.1} s", start.elapsed().as_secs_f64());
            [Some((Arc::new(first), 1.0)), Some((Arc::new(second), 1.0))]
        }
        _ => [None, None],
    };
    let before = at(MARGIN).min(mix_at);
    one.drain(..mix_at - before);
    two.drain(..at(t.in_offset).min(two.len()));
    let [first, second] = parts;
    let mut result = vec![[0.0; 2]; before + at(t.length + t.ramp + AFTER)];
    let n = Mixer::with_parts(t, (VecSource::new(one), first), (VecSource::new(two), second), RATE, before, 0).read(&mut result);
    write_wav(out, &result[..n])?;
    println!(
        "  scritto {out}: il mix comincia a {:.0} s",
        before as f64 / f64::from(RATE)
    );
    Ok(())
}

fn write_wav(path: &str, frames: &[Frame]) -> Res<()> {
    let size = (frames.len() * 4) as u32;
    let mut w = Vec::with_capacity(size as usize + 44);
    w.extend(b"RIFF");
    w.extend((size + 36).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 4).to_le_bytes());
    w.extend(b"\x04\0\x10\0data");
    w.extend(size.to_le_bytes());
    for s in frames.iter().flatten() {
        w.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    Ok(std::fs::write(path, w)?)
}
