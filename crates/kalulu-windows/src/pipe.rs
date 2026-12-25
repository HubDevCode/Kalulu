//! Le pipe con un nome: al posto dei socket Unix. Chi legge e chi scrive non aspetta mai per sempre.

use crate::wrong;
use std::io::{self, ErrorKind, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES};
use windows::Win32::System::Threading::{CreateEventW, INFINITE};
use windows::core::{HRESULT, HSTRING};

const BUFFER: u32 = 16 << 10;

/// Un capo della pipe.
pub struct Stream {
    pipe: OwnedHandle,
    /// Per ogni lavoro in corso: ce n'è uno alla volta.
    event: OwnedHandle,
    limit: Option<Duration>,
}

fn handle(owned: &OwnedHandle) -> HANDLE {
    HANDLE(owned.as_raw_handle())
}

fn is(error: &windows::core::Error, code: windows::Win32::Foundation::WIN32_ERROR) -> bool {
    error.code() == HRESULT::from_win32(code.0)
}

impl Stream {
    fn new(pipe: OwnedHandle, limit: Option<Duration>) -> io::Result<Self> {
        // SAFETY: l'evento appena creato è solo nostro.
        let event = unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None).map_err(wrong)?.0) };
        Ok(Self { pipe, event, limit })
    }

    /// Si collega a chi ascolta con questo nome. `limit` è quanto può durare ogni lettura e scrittura.
    pub fn connect(name: &str, limit: Duration) -> io::Result<Self> {
        // Chi sta dall'altra parte può sapere chi siamo, non agire al posto nostro.
        let flags = FILE_FLAG_OVERLAPPED | FILE_FLAGS_AND_ATTRIBUTES(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0);
        // SAFETY: il nome finisce con zero; la maniglia aperta è solo nostra.
        let pipe = unsafe {
            let raw = CreateFileW(&HSTRING::from(name), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None).map_err(wrong)?;
            OwnedHandle::from_raw_handle(raw.0)
        };
        Self::new(pipe, Some(limit))
    }

    /// Fa partire un lavoro e ne aspetta la fine, o lo ferma quando è passato il tempo.
    fn run(&self, start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> windows::core::Result<()>) -> io::Result<usize> {
        let mut job = OVERLAPPED { hEvent: handle(&self.event), ..Default::default() };
        if let Err(e) = start(handle(&self.pipe), &mut job) {
            if !is(&e, ERROR_IO_PENDING) {
                return Err(wrong(e));
            }
        }
        let mut count = 0;
        let limit = self.limit.map_or(INFINITE, |l| l.as_millis() as u32);
        // SAFETY: `job` e la memoria del lavoro restano validi finché non è finito: anche fermandolo si aspetta.
        unsafe {
            match GetOverlappedResultEx(handle(&self.pipe), &job, &mut count, limit, false) {
                Ok(()) => Ok(count as usize),
                Err(e) if is(&e, windows::Win32::Foundation::WIN32_ERROR(WAIT_TIMEOUT.0)) => {
                    let _ = CancelIoEx(handle(&self.pipe), Some(&job));
                    // Può essere finito proprio adesso: in quel caso vale.
                    match GetOverlappedResult(handle(&self.pipe), &job, &mut count, true) {
                        Ok(()) => Ok(count as usize),
                        Err(_) => Err(ErrorKind::TimedOut.into()),
                    }
                }
                Err(e) => Err(wrong(e)),
            }
        }
    }
}

impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        // SAFETY: `run` torna solo a lavoro finito, quando `out` non serve più a Windows.
        let read = self.run(|pipe, job| unsafe { ReadFile(pipe, Some(out), None, Some(job)) });
        match read {
            // L'altro ha chiuso.
            Err(e) if [ERROR_BROKEN_PIPE, ERROR_PIPE_NOT_CONNECTED].iter().any(|c| e.raw_os_error() == Some(c.0 as i32)) => Ok(0),
            read => read,
        }
    }
}

impl Write for Stream {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        // SAFETY: come sopra.
        self.run(|pipe, job| unsafe { WriteFile(pipe, Some(data), None, Some(job)) })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Chi risponde alla pipe. Solo da questo computer.
pub struct Listener {
    name: HSTRING,
    next: Stream,
}

fn instance(name: &HSTRING, first: bool) -> io::Result<Stream> {
    let first = if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
    // SAFETY: il nome finisce con zero; la maniglia è solo nostra.
    let pipe = unsafe {
        let raw = CreateNamedPipeW(name, PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | first, PIPE_REJECT_REMOTE_CLIENTS, PIPE_UNLIMITED_INSTANCES, BUFFER, BUFFER, 0, None);
        if raw.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        OwnedHandle::from_raw_handle(raw.0)
    };
    Stream::new(pipe, None)
}

impl Listener {
    /// Prende il nome; è un errore se ce l'ha già qualcun altro.
    pub fn bind(name: &str) -> io::Result<Self> {
        let name = HSTRING::from(name);
        let next = instance(&name, true)?;
        Ok(Self { name, next })
    }

    /// Aspetta chi si collega.
    pub fn accept(&mut self, limit: Duration) -> io::Result<Stream> {
        // SAFETY: `run` torna solo a lavoro finito.
        let connected = self.next.run(|pipe, job| unsafe {
            match ConnectNamedPipe(pipe, Some(job)) {
                // Era già collegato: l'evento non lo dice nessuno, quindi non si aspetta.
                Err(e) if is(&e, ERROR_PIPE_CONNECTED) => windows::Win32::System::Threading::SetEvent((*job).hEvent),
                other => other,
            }
        });
        // Prima di occuparsi di questo se ne prepara un altro: il nome c'è sempre.
        let mut stream = std::mem::replace(&mut self.next, instance(&self.name, false)?);
        // Chi ha scritto e poi chiuso ha lasciato comunque il suo messaggio.
        match connected {
            Err(e) if e.raw_os_error() != Some(windows::Win32::Foundation::ERROR_NO_DATA.0 as i32) => return Err(e),
            _ => {}
        }
        stream.limit = Some(limit);
        Ok(stream)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const LIMIT: Duration = Duration::from_secs(3);

    fn name(what: &str) -> String {
        format!(r"\\.\pipe\kalulu-prova-{what}-{}", std::process::id())
    }

    #[test]
    fn two_ends_talk() {
        let name = name("parla");
        let mut listener = Listener::bind(&name).unwrap();
        assert!(Listener::bind(&name).is_err());
        let client = std::thread::spawn({
            let name = name.clone();
            move || {
                let mut stream = Stream::connect(&name, LIMIT).unwrap();
                stream.write_all(b"ciao").unwrap();
                let mut answer = [0; 5];
                stream.read_exact(&mut answer).unwrap();
                answer
            }
        });
        let mut stream = listener.accept(LIMIT).unwrap();
        let mut asked = [0; 4];
        stream.read_exact(&mut asked).unwrap();
        stream.write_all(b"salve").unwrap();
        assert_eq!((&asked, &client.join().unwrap()), (b"ciao", b"salve"));
        let mut rest = Vec::new();
        assert_eq!(stream.read_to_end(&mut rest).unwrap(), 0);
        // Il nome resta anche per chi viene dopo.
        drop(Stream::connect(&name, LIMIT).unwrap());
    }

    #[test]
    fn whoever_is_silent_does_not_block() {
        let name = name("zitto");
        let mut listener = Listener::bind(&name).unwrap();
        let _quiet = Stream::connect(&name, LIMIT).unwrap();
        let mut stream = listener.accept(Duration::from_millis(200)).unwrap();
        let start = Instant::now();
        assert_eq!(stream.read(&mut [0; 4]).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(start.elapsed() < LIMIT);
        assert!(Stream::connect(r"\\.\pipe\kalulu-che-non-esiste", LIMIT).is_err());
    }
}
