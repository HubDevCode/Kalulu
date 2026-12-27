//! Riconosce un brano canticchiato, con lo stesso servizio della ricerca col suono di YouTube Music.
//! Non serve un account. Il servizio non è documentato (ricostruito dall'app Android 9.51.51) e può
//! smettere di funzionare: chi usa questo modulo deve cavarsela anche senza.

mod proto;

use bytes::{Buf, BufMut, Bytes};
use proto::Msg;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_stream::wrappers::ReceiverStream;
use tonic::client::Grpc;
use tonic::codec::{Codec, DecodeBuf, Decoder, EncodeBuf, Encoder};
use tonic::metadata::MetadataValue;
use tonic::transport::{ClientTlsConfig, Endpoint};
use tonic::{Code, Request, Status};

const HOST: &str = "https://embeddedassistant.googleapis.com";
const METHOD: &str = "/google.assistant.embedded.v1.EmbeddedAssistant/YTAssist";
/// La chiave che YouTube Music usa per chi non ha fatto l'accesso.
const KEY: &str = "AIzaSyAOghZGza2MQSZkY_zfZ370N-PUdXEo8AI";

/// Istanti al secondo dell'audio, a un canale.
pub const RATE: u32 = 16_000;
/// Quanto ascoltare al massimo. Di solito la risposta arriva prima, dopo una decina di secondi.
pub const LISTEN: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Il brano su YouTube Music.
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Quanto somiglia, da 0 a 100, secondo il servizio. Niente se non è una somiglianza: ha riconosciuto
    /// proprio la registrazione.
    pub sure: Option<u8>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum Error {
    #[error("network: {0}")]
    Network(String),
    #[error("refused: {0}")]
    Refused(String),
    #[error("no answer in time")]
    Late,
}

impl From<Status> for Error {
    fn from(s: Status) -> Self {
        let text = format!("{:?}: {}", s.code(), s.message());
        match s.code() {
            Code::Unavailable | Code::Unknown | Code::Cancelled => Self::Network(text),
            Code::DeadlineExceeded => Self::Late,
            _ => Self::Refused(text),
        }
    }
}

/// I messaggi sono già serializzati: il codec passa i byte così come sono.
#[derive(Default)]
struct Raw;
impl Codec for Raw {
    type Encode = Bytes;
    type Decode = Bytes;
    type Encoder = Self;
    type Decoder = Self;
    fn encoder(&mut self) -> Self {
        Self
    }
    fn decoder(&mut self) -> Self {
        Self
    }
}
impl Encoder for Raw {
    type Item = Bytes;
    type Error = Status;
    fn encode(&mut self, item: Bytes, dst: &mut EncodeBuf<'_>) -> Result<(), Status> {
        dst.put(item);
        Ok(())
    }
}
impl Decoder for Raw {
    type Item = Bytes;
    type Error = Status;
    fn decode(&mut self, src: &mut DecodeBuf<'_>) -> Result<Option<Bytes>, Status> {
        Ok(Some(src.copy_to_bytes(src.remaining())))
    }
}

/// Primo messaggio dello stream, ricostruito da YouTube Music 9.51.51.
fn opening(language: &str, country: &str) -> Bytes {
    let short = language.split('-').next().unwrap_or(language);
    let client = Msg::new()
        .str(1, short)
        .str(2, country)
        .int(16, 21) // ANDROID_MUSIC
        .str(17, "9.51.51")
        .str(18, "Android")
        .str(19, "13");
    let search = Msg::new()
        .msg(1, Msg::new().int(13, 0))
        .msg(3, Msg::new())
        .msg(8, Msg::new().int(2, 0).int(4, 0))
        .msg(13, Msg::new().int(1, 0));
    let request = Msg::new()
        .msg(1, Msg::new().msg(1, client))
        .int(4, 0)
        .msg(10, search)
        .int(11, 0)
        .float(13, 1.0)
        .msg(19, Msg::new().str(2, language).int(4, 1))
        .msg(
            24,
            Msg::new().int(1, 0).msg(2, Msg::new().int(1, 0).int(2, 0)),
        );
    // Presente solo nella modalità humming.
    let humming = Msg::new()
        .msg(
            1,
            Msg::new()
                .int(2, 0)
                .str(4, language)
                .str(7, country)
                .int(13, 10),
        )
        .msg(2, Msg::new().int(1, 5).int(2, 0));
    let both = Msg::new().msg(1, request).msg(4, humming);
    let settings = Msg::new()
        .msg(1, Msg::new().int(1, 1).int(2, 16000)) // LINEAR16
        .msg(2, Msg::new().int(1, 1).int(2, 16000).int(3, 100))
        .msg(3, Msg::new().str(2, language))
        .msg(4, Msg::new().str(1, "PLACEHOLDER").str(2, "PLACEHOLDER"))
        .msg(10, Msg::new().msg(15, both));
    Msg::new().msg(2, settings).0.into()
}

/// I brani trovati, dal più probabile.
fn hits(reply: &[u8]) -> Vec<Hit> {
    let all = proto::parse(reply).unwrap_or_default().into_iter().filter(|(field, _)| *field == 38);
    all.map(|(_, one)| {
        let text = |field| proto::sub(one, field).map(|t| String::from_utf8_lossy(t).into_owned()).unwrap_or_default();
        let sure = proto::float(one, 5).filter(|s| *s > 0.0).map(|s| (s.min(1.0) * 100.0).round() as u8);
        Hit { id: text(1), artist: text(2), title: text(3), album: text(4), sure }
    })
    .filter(|hit| !hit.id.is_empty() && !hit.title.is_empty())
    .collect()
}

/// Una sola per tutto Kalulu, e solo se si canticchia.
fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder.worker_threads(1).thread_name("canticchia").enable_all().build().expect("un filo in più")
    })
}

/// Un ascolto. Eliminarlo chiude la connessione.
pub struct Session {
    audio: Option<mpsc::UnboundedSender<Bytes>>,
    // Quanti campioni si possono ancora mandare.
    left: usize,
    work: Option<JoinHandle<Result<Vec<Hit>, Error>>>,
}

impl Session {
    /// `language` come «it-IT» o «it», `country` come «IT».
    pub fn start(language: &str, country: &str) -> Self {
        let (audio, heard) = mpsc::unbounded_channel();
        let work = runtime().spawn(ask(heard, opening(language, country)));
        Self { audio: Some(audio), left: RATE as usize * LISTEN.as_secs() as usize, work: Some(work) }
    }

    /// Manda altro audio. Falso quando non ne serve più: allora c'è `wait`.
    pub fn send(&mut self, samples: &[i16]) -> bool {
        let part = &samples[..samples.len().min(self.left)];
        self.left -= part.len();
        if let Some(audio) = &self.audio {
            for piece in part.chunks(640) {
                audio.send(piece.iter().flat_map(|s| s.to_le_bytes()).collect()).ok();
            }
        }
        self.left > 0 && self.work.as_ref().is_some_and(|w| !w.is_finished())
    }

    /// La risposta è già arrivata: `wait` non fa aspettare.
    pub fn answered(&self) -> bool {
        self.work.as_ref().is_some_and(|w| w.is_finished())
    }

    /// L'audio è finito: aspetta i brani, dal più probabile. Vuoto se non ne conosce.
    pub fn wait(mut self) -> Result<Vec<Hit>, Error> {
        self.audio = None;
        let work = self.work.take().expect("si aspetta una volta sola");
        runtime().block_on(work).unwrap_or_else(|e| Err(Error::Network(e.to_string())))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(work) = &self.work {
            work.abort();
        }
    }
}

async fn ask(mut heard: mpsc::UnboundedReceiver<Bytes>, opening: Bytes) -> Result<Vec<Hit>, Error> {
    let network = |e: tonic::transport::Error| {
        let cause = std::error::Error::source(&e).map(|c| format!(" ({c})")).unwrap_or_default();
        Error::Network(format!("{e}{cause}"))
    };
    let endpoint = Endpoint::from_static(HOST).tls_config(ClientTlsConfig::new().with_webpki_roots()).map_err(network)?;
    let channel = endpoint.connect_timeout(Duration::from_secs(10)).connect().await.map_err(network)?;
    let (sender, stream) = mpsc::channel::<Bytes>(8);
    tokio::spawn(async move {
        if sender.send(opening).await.is_err() {
            return;
        }
        while let Some(part) = heard.recv().await {
            if sender.send(Msg::new().bytes(1, &part).0.into()).await.is_err() {
                return;
            }
        }
    });
    let mut request = Request::new(ReceiverStream::new(stream));
    request.metadata_mut().insert("x-goog-api-key", MetadataValue::from_static(KEY));
    let mut grpc = Grpc::new(channel).max_decoding_message_size(16 << 20);
    grpc.ready().await.map_err(network)?;
    let answer = async {
        let mut replies = grpc.streaming(request, METHOD.parse().expect("è un percorso"), Raw).await?.into_inner();
        while let Some(reply) = replies.message().await? {
            // 7.9 è ciò che va all'app, e il suo campo 1 la risposta di YouTube.
            let page = proto::sub(&reply, 7).and_then(|r| proto::sub(r, 9)).and_then(|r| proto::sub(r, 1));
            if let Some(page) = page {
                return Ok(hits(page));
            }
        }
        Ok(Vec::new())
    };
    tokio::time::timeout(LISTEN + Duration::from_secs(15), answer).await.map_err(|_| Error::Late)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply() -> Vec<u8> {
        let one = Msg::new().str(1, "abc").str(2, "Milva").str(3, "Bella ciao").str(4, "La filanda").float(5, 0.2975);
        Msg::new().int(4, 7).msg(38, one).msg(38, Msg::new().str(2, "senza codice")).0
    }

    #[test]
    fn legge_i_brani_con_la_percentuale() {
        let hit = Hit { id: "abc".into(), title: "Bella ciao".into(), artist: "Milva".into(), album: "La filanda".into(), sure: Some(30) };
        assert_eq!(hits(&reply()), [hit]);
    }

    #[test]
    fn una_risposta_a_meta_non_rompe_niente() {
        let all = reply();
        for n in 0..all.len() {
            hits(&all[..n]);
        }
    }

    /// `KALULU_AUDIO=brano.s16 cargo test -p kalulu-hum dal_vivo -- --ignored --nocapture`
    #[test]
    #[ignore = "usa la rete e un file"]
    fn dal_vivo_riconosce() {
        let audio = std::fs::read(std::env::var("KALULU_AUDIO").unwrap()).unwrap();
        let audio: Vec<i16> = audio.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let mut session = Session::start("it", "IT");
        for part in audio.chunks(RATE as usize / 20) {
            std::thread::sleep(Duration::from_millis(50));
            if !session.send(part) {
                break;
            }
        }
        for hit in session.wait().unwrap() {
            println!("{hit:?}");
        }
    }
}
