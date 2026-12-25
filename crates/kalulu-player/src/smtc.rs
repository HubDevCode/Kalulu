//! I comandi multimediali di Windows: tasti della tastiera, riquadro del volume e schermata di blocco.

use crate::player::{Event, Player, Repeat, State, Status};
use kalulu_youtube::pages::Song;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode, MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, ShuffleEnabledChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, WINDOW_EX_STYLE, WM_QUIT, WS_POPUP};
use windows::core::{Error, HSTRING, Result, factory, w};

/// Ogni quanto si ripete a Windows il punto in cui si è, mentre suona.
const TICK: Duration = Duration::from_secs(5);

/// Lasciandolo cadere Kalulu sparisce dai comandi di Windows.
pub struct Smtc {
    controls: SystemMediaTransportControls,
    thread: u32,
}

impl Smtc {
    /// Come su Linux, ma Windows mostra e chiude la finestra per conto suo: non lo chiede qui.
    pub fn start(player: Player, _raise: impl Fn(), _quit: impl Fn()) -> Result<Self> {
        let (sender, ready) = channel();
        // I comandi vogliono una finestra che riceva messaggi: ce n'è una apposta, che non si vede.
        std::thread::Builder::new()
            .name("kalulu-comandi".into())
            .spawn(move || {
                // SAFETY: la finestra vive e muore in questo thread.
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let window = match CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Kalulu"), WS_POPUP, 0, 0, 0, 0, None, None, None, None) {
                        Ok(window) => window,
                        Err(e) => return drop(sender.send(Err(e))),
                    };
                    let controls: Result<SystemMediaTransportControls> = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>().and_then(|i| i.GetForWindow(window));
                    sender.send(controls.map(|c| (c, GetCurrentThreadId()))).ok();
                    let mut message = MSG::default();
                    while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                        DispatchMessageW(&message);
                    }
                    let _ = DestroyWindow(window);
                }
            })
            .map_err(|e| Error::from_hresult(windows::core::HRESULT::from_win32(e.raw_os_error().unwrap_or_default() as u32)))?;
        let (controls, thread) = ready.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| Err(Error::empty()))?;
        let this = Self { controls: controls.clone(), thread };
        listen(&controls, &player)?;
        let events = player.subscribe();
        std::thread::Builder::new()
            .name("kalulu-smtc".into())
            .spawn(move || {
                // SAFETY: questo thread non finisce prima di aver smesso di usare gli oggetti di Windows.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let mut old = State::default();
                show(&controls, &old, &player.state(), true).ok();
                place(&controls, &player).ok();
                loop {
                    match events.recv_timeout(TICK) {
                        Ok(Event::State(new)) => {
                            show(&controls, &old, &new, false).ok();
                            old = (*new).clone();
                        }
                        Ok(_) => continue,
                        Err(RecvTimeoutError::Timeout) if !old.playing => continue,
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    place(&controls, &player).ok();
                }
            })
            .map_err(|_| Error::empty())?;
        Ok(this)
    }
}

impl Drop for Smtc {
    fn drop(&mut self) {
        self.controls.SetIsEnabled(false).ok();
        // SAFETY: chiede solo di finire al thread della finestra.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)).ok() };
    }
}

fn span(ms: u64) -> TimeSpan {
    TimeSpan { Duration: ms as i64 * 10_000 }
}

fn listen(controls: &SystemMediaTransportControls, player: &Player) -> Result<()> {
    let p = player.clone();
    controls.ButtonPressed(&TypedEventHandler::new(move |_, pressed: windows::core::Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
        press(&p, pressed.ok()?.Button()?);
        Ok(())
    }))?;
    let p = player.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(move |_, asked: windows::core::Ref<PlaybackPositionChangeRequestedEventArgs>| {
        p.seek((asked.ok()?.RequestedPlaybackPosition()?.Duration.max(0) / 10_000) as u64);
        Ok(())
    }))?;
    let p = player.clone();
    controls.ShuffleEnabledChangeRequested(&TypedEventHandler::new(move |_, asked: windows::core::Ref<ShuffleEnabledChangeRequestedEventArgs>| {
        if asked.ok()?.RequestedShuffleEnabled()? != p.state().queue.is_shuffled() {
            p.toggle_shuffle();
        }
        Ok(())
    }))?;
    let p = player.clone();
    controls.AutoRepeatModeChangeRequested(&TypedEventHandler::new(move |_, asked: windows::core::Ref<AutoRepeatModeChangeRequestedEventArgs>| {
        p.set_repeat(match asked.ok()?.RequestedAutoRepeatMode()? {
            MediaPlaybackAutoRepeatMode::Track => Repeat::One,
            MediaPlaybackAutoRepeatMode::List => Repeat::All,
            _ => Repeat::Off,
        });
        Ok(())
    }))?;
    Ok(())
}

fn press(player: &Player, button: Button) {
    match button {
        Button::Play => player.resume(),
        Button::Pause | Button::Stop => player.pause(),
        Button::Next => player.next(),
        Button::Previous => player.previous(),
        _ => {}
    }
}

fn status(state: &State) -> MediaPlaybackStatus {
    match state.status {
        Status::Stopped => MediaPlaybackStatus::Stopped,
        _ if state.playing => MediaPlaybackStatus::Playing,
        _ => MediaPlaybackStatus::Paused,
    }
}

/// Racconta a Windows ciò che è cambiato, o tutto.
fn show(controls: &SystemMediaTransportControls, old: &State, new: &State, all: bool) -> Result<()> {
    if all || status(old) != status(new) {
        controls.SetPlaybackStatus(status(new))?;
    }
    if all || old.queue.is_empty() != new.queue.is_empty() {
        let any = !new.queue.is_empty();
        controls.SetIsEnabled(any)?;
        controls.SetIsPlayEnabled(any)?;
        controls.SetIsPauseEnabled(any)?;
        controls.SetIsStopEnabled(any)?;
        controls.SetIsNextEnabled(any)?;
        controls.SetIsPreviousEnabled(any)?;
    }
    if all || old.song != new.song {
        let display = controls.DisplayUpdater()?;
        display.ClearAll()?;
        if let Some(song) = &new.song {
            display.SetType(MediaPlaybackType::Music)?;
            let music = display.MusicProperties()?;
            music.SetTitle(&HSTRING::from(song.title.as_str()))?;
            music.SetArtist(&HSTRING::from(artists(song)))?;
            music.SetAlbumTitle(&HSTRING::from(song.album.as_ref().map(|a| a.name.as_str()).unwrap_or_default()))?;
            // Senza copertina restano titolo e artista.
            if let Some(cover) = song.thumbnail.as_deref().and_then(|c| cover(c).ok()) {
                display.SetThumbnail(&cover)?;
            }
        }
        display.Update()?;
    }
    if all || old.repeat != new.repeat {
        controls.SetAutoRepeatMode(match new.repeat {
            Repeat::Off => MediaPlaybackAutoRepeatMode::None,
            Repeat::All => MediaPlaybackAutoRepeatMode::List,
            Repeat::One => MediaPlaybackAutoRepeatMode::Track,
        })?;
    }
    if all || old.queue.is_shuffled() != new.queue.is_shuffled() {
        controls.SetShuffleEnabled(new.queue.is_shuffled())?;
    }
    Ok(())
}

fn artists(song: &Song) -> String {
    song.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
}

/// Quelle della rete le scarica Windows; quelle dei file si leggono qui.
fn cover(address: &str) -> Result<RandomAccessStreamReference> {
    let Some(path) = address.strip_prefix("file://") else { return RandomAccessStreamReference::CreateFromUri(&Uri::CreateUri(&HSTRING::from(address))?) };
    let data = std::fs::read(path)?;
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&data)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    RandomAccessStreamReference::CreateFromStream(&stream)
}

fn place(controls: &SystemMediaTransportControls, player: &Player) -> Result<()> {
    let now = player.position();
    let line = SystemMediaTransportControlsTimelineProperties::new()?;
    line.SetStartTime(span(0))?;
    line.SetMinSeekTime(span(0))?;
    line.SetEndTime(span(now.duration_ms))?;
    line.SetMaxSeekTime(span(now.duration_ms))?;
    line.SetPosition(span(now.ms.min(now.duration_ms)))?;
    controls.UpdateTimelineProperties(&line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::Queue;
    use kalulu_youtube::pages::ArtistRef;
    use std::sync::Arc;

    #[test]
    fn what_windows_is_told() {
        let state = |status, playing| State { status, playing, ..Default::default() };
        assert_eq!(status(&state(Status::Stopped, false)), MediaPlaybackStatus::Stopped);
        assert_eq!(status(&state(Status::Loading, true)), MediaPlaybackStatus::Playing);
        assert_eq!(status(&state(Status::Loading, false)), MediaPlaybackStatus::Paused);
        let named = |n: &str| ArtistRef { id: None, name: n.into() };
        assert_eq!(artists(&Song { artists: vec![named("Uno"), named("Due")], ..Default::default() }), "Uno, Due");
        assert_eq!(span(1_500).Duration, 15_000_000);
    }

    /// Senza Windows vero può mancare chi risponde: la prova dice almeno se le chiamate sono accettate.
    #[test]
    #[ignore = "vuole i comandi multimediali di Windows"]
    fn windows_takes_the_song() {
        let (sender, ready) = channel();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("Kalulu"), WS_POPUP, 0, 0, 0, 0, None, None, None, None).unwrap();
            sender.send(factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>().and_then(|i| i.GetForWindow(window))).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
        });
        let controls: SystemMediaTransportControls = ready.recv().unwrap().unwrap();
        let song = Song { id: "abc".into(), title: "Titolo".into(), ..Default::default() };
        let mut queue = Queue::default();
        queue.set(vec![song.clone()], 0);
        let new = State { song: Some(song), queue: Arc::new(queue), duration_ms: 2000, playing: true, status: Status::Loading, ..Default::default() };
        let all = show(&controls, &State::default(), &new, true);
        assert_eq!(controls.PlaybackStatus().unwrap(), MediaPlaybackStatus::Playing);
        assert!(controls.IsNextEnabled().unwrap());
        // Wine 11 accetta tutto fino a titolo e copertina: gli mancano ripetizione e ordine casuale.
        all.unwrap();
    }
}
