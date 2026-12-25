//! Chi mostra le icone di sistema su Linux, e gli avvisi del desktop.

use std::collections::HashMap;
use zbus::blocking::{Connection, MessageIterator, fdo::DBusProxy};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{MatchRule, message::Type};

const PLACE: &str = "org.kde.StatusNotifierWatcher";
const PATH: &str = "/StatusNotifierWatcher";

/// Dice se c'è una barra che mostra le icone di sistema: subito, e ogni volta che cambia.
pub fn watch(changed: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = listen(&changed) {
            eprintln!("icona di sistema: {e}");
        }
        // Senza bus non c'è neanche l'icona.
        changed(false);
    });
}

fn listen(changed: &impl Fn(bool)) -> zbus::Result<()> {
    let desktop = Connection::session()?;
    let bus = DBusProxy::new(&desktop)?;
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let owner = signals().sender("org.freedesktop.DBus")?.member("NameOwnerChanged")?.arg(0, PLACE)?.build();
    let news = MessageIterator::from(&desktop);
    bus.add_match_rule(owner)?;
    bus.add_match_rule(signals().interface(PLACE)?.build())?;
    let mut last = hosted(&desktop, &bus);
    changed(last);
    for message in news {
        if message?.message_type() != Type::Signal {
            continue;
        }
        let now = hosted(&desktop, &bus);
        if now != last {
            changed(now);
        }
        last = now;
    }
    Ok(())
}

fn hosted(desktop: &Connection, bus: &DBusProxy) -> bool {
    let Ok(name) = PLACE.try_into() else { return false };
    if !bus.name_has_owner(name).unwrap_or(false) {
        return false;
    }
    let answer = desktop.call_method(Some(PLACE), PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(PLACE, "IsStatusNotifierHostRegistered"));
    // Chi non lo dice le mostra lui stesso.
    let shown = answer.and_then(|a| a.body().deserialize::<OwnedValue>()).ok().and_then(|v| bool::try_from(v).ok());
    shown.unwrap_or(true)
}

/// Un avviso del desktop, che passa da solo.
pub fn tell(title: &str, text: &str) -> zbus::Result<()> {
    const PLACE: &str = "org.freedesktop.Notifications";
    let icon = crate::links::icon().and_then(|i| i.to_str().map(str::to_owned)).unwrap_or_default();
    let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", "kalulu-link".into())]);
    let notice = ("Kalulu", 0u32, icon, title, text, Vec::<&str>::new(), hints, -1i32);
    Connection::session()?.call_method(Some(PLACE), "/org/freedesktop/Notifications", Some(PLACE), "Notify", &notice)?;
    Ok(())
}
