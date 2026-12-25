//! Le pagine su Windows: le apre WebView2, il Chromium di Microsoft, in un processo a parte e in una
//! finestra che sta fuori dallo schermo. Non tiene niente sul disco: è sempre una visita privata.

use crate::Seen;
use crate::chromium::{Goal, Hidden, News, Page, Visit, Wire};
use crate::messages::{COOKIE, COPIED, FRAME, PLACE_AT, RETURN, RETURNED, tell};
use crate::sites::{GOOGLE, SPOTIFY, Site};
use serde_json::Value;
use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Controller, ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, ICoreWebView2Environment, ICoreWebView2Environment10, ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, MSG, MsgWaitForMultipleObjects, MoveWindow, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage,
    WM_NULL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Result, s, w};

/// WebView2 non c'è: chi ci ha lanciato non ci deve riprovare.
pub(crate) const NO_WEBKIT: i32 = 3;
/// Fuori da qualunque schermo.
const AWAY: i32 = -32_000;
/// La finestra non si vede mai: senza queste scelte Chromium smetterebbe di disegnarla.
const ARGUMENTS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --mute-audio";
const EVENTS: [&str; 5] = [
    "Page.loadEventFired",
    "Page.screencastFrame",
    "Page.frameNavigated",
    "Page.navigatedWithinDocument",
    "Page.frameRequestedNavigation",
];
const TICK: u32 = 50;
const START_LIMIT: Duration = Duration::from_secs(30);

struct Webview {
    view: ICoreWebView2,
    controller: ICoreWebView2Controller,
    window: HWND,
    news: Sender<News>,
}

impl Wire for Webview {
    fn call(&self, id: u32, method: &str, params: Value) {
        let news = self.news.clone();
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |error, text| {
            let answer = error.is_ok().then(|| serde_json::from_str(&text).unwrap_or_default());
            news.send(News::Answer(id, answer)).ok();
            Ok(())
        }));
        // SAFETY: siamo nel thread che ha creato la vista; i testi vivono per tutta la chiamata.
        let sent = unsafe { self.view.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params.to_string()), &done) };
        if sent.is_err() {
            self.news.send(News::Answer(id, None)).ok();
        }
    }

    fn resize(&self, width: i32, height: i32) {
        // SAFETY: come sopra; la finestra vive quanto il processo.
        unsafe {
            let _ = MoveWindow(self.window, AWAY, AWAY, width, height, false);
            self.controller.SetBounds(RECT { left: 0, top: 0, right: width, bottom: height }).ok();
        }
    }
}

/// Aspetta un messaggio per le finestre di questo thread, al massimo `limit` millisecondi, e le fa girare.
fn pump(limit: u32) {
    // SAFETY: chiamate normali di un giro di messaggi.
    unsafe {
        MsgWaitForMultipleObjects(None, false, limit, QS_ALLINPUT);
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn wait<T>(ready: &Receiver<T>) -> Option<T> {
    let start = std::time::Instant::now();
    while start.elapsed() < START_LIMIT {
        pump(TICK);
        if let Ok(value) = ready.try_recv() {
            return Some(value);
        }
    }
    None
}

type Create = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut std::ffi::c_void, *mut std::ffi::c_void) -> HRESULT;

/// Il caricatore di WebView2 sta accanto al programma: se manca si perde solo questo.
unsafe fn environment(folder: &HSTRING) -> Option<ICoreWebView2Environment> {
    // SAFETY: la firma è quella di `WebView2.h`; gli oggetti vivono fino alla risposta.
    unsafe {
        let library = std::env::current_exe().ok()?.with_file_name("WebView2Loader.dll");
        let library = LoadLibraryW(&HSTRING::from(library.as_path())).ok()?;
        let create: Create = std::mem::transmute(GetProcAddress(library, s!("CreateCoreWebView2EnvironmentWithOptions"))?);
        let options = CoreWebView2EnvironmentOptions::default();
        options.set_additional_browser_arguments(ARGUMENTS.into());
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let (sender, ready) = channel();
        let done: ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |_, made| {
            sender.send(made).ok();
            Ok(())
        }));
        create(PCWSTR::null(), PCWSTR(folder.as_ptr()), options.as_raw(), done.as_raw()).ok().ok()?;
        wait(&ready)?
    }
}

/// Apre WebView2 e gira finché Kalulu non chiude. `kind` separa le pagine nascoste da quelle dove si entra.
fn run(kind: &str, make: impl FnOnce(Webview) -> Box<dyn Page>) -> ! {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, Into::into);
    let folder = base.join("Kalulu").join("cache").join("webview").join(kind);
    let (sender, news) = channel();
    // SAFETY: tutto ciò che è di WebView2 si crea e si usa in questo thread.
    let mut page = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Some(environment) = environment(&HSTRING::from(folder.as_path())) else { std::process::exit(NO_WEBKIT) };
        match open_view(&environment, sender.clone()) {
            Ok(view) => make(view),
            Err(_) => std::process::exit(1),
        }
    };
    // SAFETY: chiede solo un numero.
    let thread = unsafe { GetCurrentThreadId() };
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(std::result::Result::ok) {
            sender.send(News::Line(line)).ok();
            // SAFETY: sveglia soltanto l'altro thread.
            unsafe { PostThreadMessageW(thread, WM_NULL, WPARAM(0), LPARAM(0)).ok() };
        }
        // Kalulu si è chiuso, o ha chiuso la pagina.
        std::process::exit(0);
    });
    page.start();
    loop {
        pump(TICK);
        while let Ok(one) = news.try_recv() {
            page.news(one);
        }
        page.tick();
    }
}

unsafe fn open_view(environment: &ICoreWebView2Environment, news: Sender<News>) -> Result<Webview> {
    let missing = || windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL);
    // SAFETY: firme di WebView2 e di Win32; i testi ricevuti si liberano con `take_pwstr`.
    unsafe {
        let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("Kalulu"), WS_POPUP, AWAY, AWAY, 480, 720, None, None, None, None)?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let (sender, ready) = channel();
        let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, made| {
            sender.send(made).ok();
            Ok(())
        }));
        match environment.cast::<ICoreWebView2Environment10>() {
            Ok(environment) => {
                let options = environment.CreateCoreWebView2ControllerOptions()?;
                options.SetIsInPrivateModeEnabled(true)?;
                environment.CreateCoreWebView2ControllerWithOptions(window, &options, &done)?;
            }
            Err(_) => environment.CreateCoreWebView2Controller(window, &done)?,
        }
        let controller = wait(&ready).flatten().ok_or_else(missing)?;
        let view = controller.CoreWebView2()?;
        let settings = view.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;

        let mut token = 0;
        for name in EVENTS {
            let news = news.clone();
            let heard = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, event| {
                let mut text = PWSTR::null();
                if let Some(event) = event {
                    event.ParameterObjectAsJson(&mut text)?;
                }
                news.send(News::Event(name.into(), serde_json::from_str(&take_pwstr(text)).unwrap_or_default())).ok();
                Ok(())
            }));
            view.GetDevToolsProtocolEventReceiver(&HSTRING::from(name))?.add_DevToolsProtocolEventReceived(&heard, &mut token)?;
        }
        // L'indirizzo del ritorno non si apre, si consegna: anche quando lo manda il server.
        let back = news.clone();
        let starting = NavigationStartingEventHandler::create(Box::new(move |_, event| {
            let Some(event) = event else { return Ok(()) };
            let mut text = PWSTR::null();
            event.Uri(&mut text)?;
            let address = take_pwstr(text);
            if address.starts_with(RETURN) {
                event.SetCancel(true)?;
                back.send(News::Returned(address)).ok();
            }
            Ok(())
        }));
        view.add_NavigationStarting(&starting, &mut token)?;
        // Una finestra nuova si apre in questa.
        let same = NewWindowRequestedEventHandler::create(Box::new(move |view, event| {
            let (Some(view), Some(event)) = (view, event) else { return Ok(()) };
            let mut text = PWSTR::null();
            event.Uri(&mut text)?;
            event.SetHandled(true)?;
            view.Navigate(&HSTRING::from(take_pwstr(text)))
        }));
        view.add_NewWindowRequested(&same, &mut token)?;
        let failed = ProcessFailedEventHandler::create(Box::new(|_, _| std::process::exit(1)));
        view.add_ProcessFailed(&failed, &mut token)?;
        controller.SetIsVisible(true)?;
        Ok(Webview { view, controller, window, news })
    }
}

/// La pagina nascosta, finché chi l'ha chiesta non si chiude.
pub(crate) fn hidden(agent: &str) -> ! {
    run("nascosta", |view| {
        Box::new(Hidden::new(view, agent, |value| {
            let mut out = std::io::stdout().lock();
            if writeln!(out, "{value}").and_then(|()| out.flush()).is_err() {
                std::process::exit(0);
            }
        }))
    })
}

/// Il sito dove si entra, o una pagina da guardare e basta.
pub(crate) fn visit(name: &str) -> ! {
    let known = |site: Site| Goal { start: site.start.to_string_lossy().into(), home: site.home.to_string_lossy().into(), proof: site.proof };
    let goal = match name {
        "google" => known(GOOGLE),
        "spotify" => known(SPOTIFY),
        // Senza cifratura solo da questo computer, per le prove.
        _ if name.starts_with("https://") || name.starts_with("http://127.0.0.1:") => Goal { start: name.into(), home: name.into(), proof: &[] },
        _ => std::process::exit(2),
    };
    run("accesso", |view| {
        Box::new(Visit::new(view, goal, |seen| match seen {
            Seen::Frame { width, height, pixels } => tell(FRAME, &[&width.to_le_bytes(), &height.to_le_bytes(), &pixels]),
            Seen::Place(address) => tell(PLACE_AT, &[address.as_bytes()]),
            Seen::Returned(address) => tell(RETURNED, &[address.as_bytes()]),
            Seen::Copied(text) => tell(COPIED, &[text.as_bytes()]),
            Seen::Cookie(cookie) => {
                tell(COOKIE, &[cookie.as_bytes()]);
                std::process::exit(0);
            }
            Seen::Closed | Seen::Left | Seen::Unavailable => std::process::exit(0),
        }))
    })
}
