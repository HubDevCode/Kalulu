//! Si accorge quando si collegano cuffie o casse Bluetooth: per Windows sono un'uscita audio che si accende.

use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{
    DEVICE_STATE, DEVICE_STATE_ACTIVE, EDataFlow, ERole, IMMDeviceEnumerator, IMMEndpoint, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ};
use windows::core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};

/// `PKEY_Device_EnumeratorName`: da dove viene il dispositivo.
const ENUMERATOR: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 24 };

/// Chiama `connected` a ogni apparecchio audio che si collega. Senza Bluetooth non fa niente.
pub fn watch(connected: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(e) = listen(&connected) {
            eprintln!("bluetooth: {e}");
        }
    });
}

#[implement(IMMNotificationClient)]
struct Watcher(Mutex<Sender<HSTRING>>);

impl IMMNotificationClient_Impl for Watcher_Impl {
    fn OnDeviceStateChanged(&self, id: &PCWSTR, state: DEVICE_STATE) -> Result<()> {
        if state == DEVICE_STATE_ACTIVE {
            // Qui dentro non si possono fare domande a Windows: le fa l'altro thread.
            // SAFETY: il nome finisce con zero e vive per tutta la chiamata.
            self.0.lock().unwrap().send(unsafe { id.to_hstring() }).ok();
        }
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

fn listen(connected: &impl Fn()) -> Result<()> {
    let (sender, ids) = channel();
    let watcher: IMMNotificationClient = Watcher(Mutex::new(sender)).into();
    // SAFETY: COM resta acceso quanto il thread, che finisce col programma.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.RegisterEndpointNotificationCallback(&watcher)?;
        for id in ids {
            if origin(&all, &id).is_ok_and(|name| plays(&name)) {
                connected();
            }
        }
    }
    Ok(())
}

/// Da dove viene un'uscita; vuoto per i microfoni.
unsafe fn origin(all: &IMMDeviceEnumerator, id: &HSTRING) -> Result<String> {
    // SAFETY: il nome finisce con zero; COM è acceso in chi chiama.
    unsafe {
        let device = all.GetDevice(id)?;
        if device.cast::<IMMEndpoint>()?.GetDataFlow()? != eRender {
            return Ok(String::new());
        }
        Ok(device.OpenPropertyStore(STGM_READ)?.GetValue(&ENUMERATOR)?.to_string())
    }
}

/// `BTHENUM` è la musica; `BTHHFENUM` le telefonate dello stesso apparecchio.
fn plays(origin: &str) -> bool {
    let origin = origin.to_ascii_uppercase();
    origin.starts_with("BTH") && !origin.starts_with("BTHHF")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_plays_music() {
        assert!(plays("BTHENUM") && plays("bthleenum"));
        assert!(!plays("BTHHFENUM") && !plays("HDAUDIO") && !plays("USB") && !plays(""));
    }
}
