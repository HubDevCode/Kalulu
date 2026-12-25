//! Si accorge quando si collegano cuffie o casse Bluetooth, chiedendolo a BlueZ.

use std::collections::HashMap;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::Value;
use zbus::{MatchRule, message::Type};

const DEVICE: &str = "org.bluez.Device1";
/// Chi sa suonare la musica che gli si manda: A2DP.
const SINK: &str = "0000110b-0000-1000-8000-00805f9b34fb";

/// Chiama `connected` a ogni apparecchio audio che si collega. Senza Bluetooth non fa niente.
pub fn watch(connected: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = listen(&connected) {
            eprintln!("bluetooth: {e}");
        }
    });
}

fn listen(connected: &impl Fn()) -> zbus::Result<()> {
    let system = Connection::system()?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace("/org/bluez")?
        .arg(0, DEVICE)?
        .build();
    for message in MessageIterator::for_match_rule(rule, &system, None)? {
        let message = message?;
        let body = message.body();
        let Ok((_, news, _)) = body.deserialize::<(&str, HashMap<&str, Value>, Vec<&str>)>() else { continue };
        if !matches!(news.get("Connected"), Some(Value::Bool(true))) {
            continue;
        }
        let Some(path) = message.header().path().cloned() else { continue };
        let services: Vec<String> = Proxy::new(&system, "org.bluez", path, DEVICE).and_then(|d| d.get_property("UUIDs")).unwrap_or_default();
        if plays(&services) {
            connected();
        }
    }
    Ok(())
}

fn plays(services: &[String]) -> bool {
    services.iter().any(|s| s.eq_ignore_ascii_case(SINK))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_plays_music() {
        assert!(plays(&["0000110B-0000-1000-8000-00805F9B34FB".into()]));
        assert!(!plays(&["00001124-0000-1000-8000-00805f9b34fb".into()]));
        assert!(!plays(&[]));
    }
}
