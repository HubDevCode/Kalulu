//! Kalulu vero, comandato da righe di testo e ripreso immagine per immagine: i filmati del giro iniziale
//! nascono da qui. Lo guida `strumenti/giro.py`.

use kalulu_app::*;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, Model, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};
use std::cell::RefCell;
use std::io::{BufRead, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const RATE: f64 = 30.0;

type Shot = (f64, SharedPixelBuffer<Rgba8Pixel>);

/// Una ripresa in corso.
struct Take {
    from: Instant,
    out: SyncSender<Shot>,
    writer: JoinHandle<()>,
}

thread_local! {
    static TAKE: RefCell<Option<Take>> = const { RefCell::new(None) };
    static CAMERA: Timer = Timer::default();
    static HAND: Timer = Timer::default();
}

fn encoder(file: &str, w: u32, h: u32) -> Child {
    let size = format!("{w}x{h}");
    Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "30", "-i", "-"])
        .args(["-c:v", "libx264rgb", "-preset", "ultrafast", "-qp", "4", file])
        .stdin(Stdio::piped())
        .spawn()
        .expect("serve ffmpeg")
}

/// Trenta immagini al secondo precise, anche se la finestra non le ha date a tempo.
fn start(app: &App, file: String) {
    let (out, shots) = sync_channel::<Shot>(20);
    let writer = std::thread::spawn(move || {
        let (mut ffmpeg, mut written, mut fresh) = (None::<Child>, 0u64, 0u64);
        for (at, shot) in shots {
            fresh += 1;
            let ffmpeg = ffmpeg.get_or_insert_with(|| encoder(&file, shot.width(), shot.height()));
            while (written as f64) <= at * RATE {
                ffmpeg.stdin.as_mut().unwrap().write_all(shot.as_bytes()).unwrap();
                written += 1;
            }
        }
        if let Some(mut ffmpeg) = ffmpeg {
            drop(ffmpeg.stdin.take());
            ffmpeg.wait().unwrap();
        }
        println!("ripreso\timmagini={written}\tnuove={fresh}");
    });
    TAKE.replace(Some(Take { from: Instant::now(), out, writer }));
    let weak = app.as_weak();
    CAMERA.with(|c| c.start(TimerMode::Repeated, Duration::from_millis(33), move || {
        let Some(app) = weak.upgrade() else { return };
        TAKE.with_borrow(|take| {
            let Some(take) = take else { return };
            let at = take.from.elapsed().as_secs_f64();
            match app.window().take_snapshot() {
                Ok(shot) => take.out.send((at, shot)).unwrap(),
                Err(e) => eprintln!("immagine: {e}"),
            }
        });
    }));
}

fn stop() {
    CAMERA.with(|c| c.stop());
    if let Some(take) = TAKE.take() {
        drop(take.out);
        take.writer.join().unwrap();
    }
}

/// Il telefono che si inclina piano da una parte e dall'altra: un giro intero in `seconds`, così il filmato si richiude.
fn sway(app: &App, seconds: f32) {
    let (weak, from) = (app.as_weak(), Instant::now());
    HAND.with(|h| h.start(TimerMode::Repeated, Duration::from_millis(16), move || {
        let Some(app) = weak.upgrade() else { return };
        let turn = from.elapsed().as_secs_f32() / seconds * std::f32::consts::TAU;
        let tilt = app.global::<Tilt>();
        tilt.set_y(17.0 * turn.sin());
        tilt.set_x(9.0 * (turn * 2.0).sin());
    }));
}

fn obey(app: &App, line: &str) {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&order, rest)) = words.split_first() else { return };
    let number = |i: usize| rest.get(i).and_then(|w| w.parse::<f32>().ok()).unwrap_or(0.0);
    let on = number(0) > 0.0;
    let (player, catalog, nav, look) = (app.global::<Player>(), app.global::<Catalog>(), app.global::<Nav>(), app.global::<Look>());
    let window = app.window();
    match order {
        "riprendi" => start(app, rest[0].into()),
        "ferma" => stop(),
        "foto" => {
            let shot = window.take_snapshot().unwrap();
            let mut child = Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", shot.width(), shot.height()), "-i", "-", rest[0]])
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(shot.as_bytes()).unwrap();
            child.wait().unwrap();
        }
        "misura" => window.set_size(LogicalSize::new(number(0), number(1))),
        "bordi" => {
            look.set_top(number(0));
            look.set_over(number(0));
            look.set_bottom(number(1));
        }
        "telefono" => look.set_phone(on),
        "cerca" => {
            catalog.set_kind(number(0) as i32);
            catalog.invoke_search(rest[1..].join(" ").into());
        }
        "suona" => player.invoke_start(catalog.get_results().row_data(number(0) as usize).expect("nessun risultato")),
        "apri" => nav.invoke_show(catalog.get_results().row_data(number(0) as usize).expect("nessun risultato")),
        "casa" => nav.invoke_go(Page::Home),
        // Come appena aperto: niente fogli, niente pagine sopra.
        "pulisci" => {
            let prefs = app.global::<Prefs>();
            prefs.set_open(false);
            prefs.set_opened("".into());
            nav.set_dialog(Dialog::None);
            nav.set_menu(false);
            app.global::<Tilt>().set_open(false);
            app.global::<Imports>().set_step(ImportStep::From);
            app.global::<Imports>().set_links("".into());
            nav.invoke_go(Page::Home);
        }
        "mostra" => app.global::<Prefs>().invoke_show(rest.first().copied().unwrap_or_default().into()),
        // La schermata che mostra i filmati, come appena finita la configurazione.
        "giro" => nav.invoke_setup_done(),
        "passo" => app.global::<Tour>().invoke_go(number(0) as i32),
        "ricarica" => catalog.invoke_retry(),
        "grande" => nav.set_expanded(on),
        "solo" => nav.set_alone(on),
        "menu" => nav.set_drawer(on),
        "impostazioni" => app.global::<Prefs>().set_open(on),
        "vinile" => look.set_cover(if on { CoverStyle::Vinyl } else { CoverStyle::Rounded }),
        "canvas" => {
            if player.get_canvas_wanted() != on {
                player.invoke_toggle_canvas();
            }
        }
        "ingrandita" => app.global::<Tilt>().set_open(on),
        "dondola" => {
            if number(0) > 0.0 {
                sway(app, number(0));
            } else {
                HAND.with(|h| h.stop());
                app.global::<Tilt>().set_x(0.0);
                app.global::<Tilt>().set_y(0.0);
            }
        }
        "salta" => player.invoke_seek(number(0)),
        "pausa" => player.invoke_toggle(),
        "collegamenti" => app.global::<Imports>().set_links(rest.join("\n").into()),
        "tocca" | "premi" | "lascia" | "sopra" => {
            let (position, button) = (LogicalPosition::new(number(0), number(1)), PointerEventButton::Left);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            if order == "tocca" || order == "premi" {
                window.dispatch_event(WindowEvent::PointerPressed { position, button });
            }
            if order == "tocca" || order == "lascia" {
                window.dispatch_event(WindowEvent::PointerReleased { position, button });
            }
        }
        "fuori" => window.dispatch_event(WindowEvent::PointerExited),
        "scorri" => {
            let position = LogicalPosition::new(number(0), number(1));
            window.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: number(2) });
        }
        "esci" => {
            stop();
            slint::quit_event_loop().unwrap();
        }
        "stato" => {}
        _ => eprintln!("non capisco: {line}"),
    }
    let results = catalog.get_results();
    println!(
        "{order}\ttitolo={}\tsuona={}\tnota={}\ta={:.3}\tcanvas={}/{}\tcopertina={}\trighe={}\trisultati={}\tpasso={:?}\tscelti={}\terrore={}",
        player.get_song().title,
        player.get_playing() && !player.get_waiting(),
        player.get_note(),
        player.get_progress(),
        player.get_canvas_on(),
        player.get_canvas().size().width,
        player.get_cover().size().width,
        catalog.get_shelves().iter().map(|s| format!("{}:{}", s.key, s.items.row_count())).collect::<Vec<_>>().join(","),
        results.iter().take(6).map(|r| format!("{} – {}", r.song.title, r.song.artist)).collect::<Vec<_>>().join(" | "),
        app.global::<Imports>().get_step(),
        app.global::<Imports>().get_picked(),
        app.global::<Imports>().get_error(),
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    kalulu_token::serve_if_asked();
    for variable in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"] {
        assert!(std::env::var_os(variable).is_some(), "{variable} deve puntare a una cartella di prova");
    }
    let app = open()?;
    slint::set_xdg_app_id("kalulu-giro")?;
    app.global::<Nav>().set_setup(false);
    app.global::<Player>().invoke_set_volume(0.0);
    let weak = app.as_weak();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            weak.upgrade_in_event_loop(move |app| obey(&app, &line)).ok();
        }
        slint::invoke_from_event_loop(|| slint::quit_event_loop().unwrap()).ok();
    });
    app.show()?;
    slint::run_event_loop_until_quit()?;
    close();
    Ok(())
}
