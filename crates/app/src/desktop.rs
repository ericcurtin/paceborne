// SPDX-License-Identifier: Apache-2.0
//! What Kotlin answers on Android, for computers and iPhones.

use crate::system;
use paceborne_desk::ble::{self, News, Work};
use paceborne_store::profile::Sensor;
use paceborne_tracker::{link::now_ms, Device, DeviceState, Host};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, PoisonError};

pub fn ask(what: &Value) -> Value {
    #[cfg(target_os = "ios")]
    if let Some(answer) = crate::ios::ask(what) {
        return answer;
    }
    match what["do"].as_str() {
        // Whether Bluetooth is there shows in the search, where the system asks the user too.
        Some("phone") => json!({ "bluetooth": true, "bluetooth_on": true }),
        Some("scan") => {
            scan(what["on"].as_bool().unwrap_or(false));
            Value::Null
        }
        Some("meters") => {
            meters(serde_json::from_value(what["devices"].clone()).unwrap_or_default());
            Value::Null
        }
        Some("tell") => {
            if let Ok(sent) = serde_json::from_value::<system::Sent>(what.clone()) {
                write(sent.address, sent.number, sent.bytes);
            }
            Value::Null
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Some("pick") => {
            dialogs::pick();
            Value::Null
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Some("folder") => {
            dialogs::folder();
            Value::Null
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Some("save") => {
            dialogs::save(what["name"].as_str().unwrap_or("paceborne").into());
            Value::Null
        }
        Some("quit") => std::process::exit(0),
        _ => Value::Null,
    }
}

/// The file dialogs of the system.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod dialogs {
    use super::{json, system};
    use dioxus::core::spawn_forever;
    use rfd::AsyncFileDialog;

    pub fn pick() {
        let dialog = AsyncFileDialog::new().set_title("Choose files for Paceborne").pick_files();
        spawn_forever(async move {
            let files = dialog.await.unwrap_or_default();
            let files: Vec<_> = files.iter().map(|f| f.path().to_string_lossy().into_owned()).collect();
            system::event(&json!({ "picked": files }).to_string());
        });
    }

    pub fn folder() {
        let dialog = AsyncFileDialog::new().set_title("Choose the folder to watch").pick_folder();
        spawn_forever(async move {
            if let Some(folder) = dialog.await {
                system::event(&json!({ "folder": folder.path().to_string_lossy() }).to_string());
            }
        });
    }

    pub fn save(name: String) {
        let dialog = AsyncFileDialog::new().set_file_name(&name).save_file();
        spawn_forever(async move {
            if let Some(to) = dialog.await {
                let saved = std::fs::copy(system::share_dir().join(name), to.path()).is_ok();
                system::event(&json!({ "saved": saved }).to_string());
            }
        });
    }
}

/// The connections to sensors. They end when this is dropped.
pub struct Linked {
    _radio: Work,
    #[cfg(target_os = "ios")]
    _watch: Option<paceborne_apple::wrist::Listening>,
    #[cfg(target_os = "ios")]
    _ears: Option<paceborne_apple::ears::Hearing>,
}

/// An Apple Watch and the earphones are not reached by Bluetooth, but look the same from here on.
fn connect(addresses: Vec<String>, tell: impl Fn(&str, News) + Clone + Send + Sync + 'static) -> Linked {
    #[cfg(target_os = "ios")]
    let (addresses, watch) = crate::ios::watch(addresses, tell.clone());
    #[cfg(target_os = "ios")]
    let (addresses, ears) = crate::ios::ears(addresses, tell.clone());
    Linked {
        _radio: ble::connect(addresses, tell),
        #[cfg(target_os = "ios")]
        _watch: watch,
        #[cfg(target_os = "ios")]
        _ears: ears,
    }
}

pub fn write(address: String, number: u16, bytes: Vec<u8>) {
    #[cfg(target_os = "ios")]
    if address == paceborne_apple::wrist::ADDRESS {
        return paceborne_apple::wrist::send(&bytes);
    }
    ble::write(address, number, bytes);
}

fn scan(on: bool) {
    static SCAN: Mutex<Option<Work>> = Mutex::new(None);
    let work = on.then(|| {
        #[cfg(target_os = "ios")]
        crate::ios::find();
        ble::scan(|found| {
            let event = match found {
                Ok(f) => {
                    json!({ "device": { "address": f.address, "name": f.name, "signal": f.signal, "services": f.services } })
                }
                Err(_) => json!({ "scan_failed": 0 }),
            };
            system::event(&event.to_string());
        })
    });
    *SCAN.lock().unwrap_or_else(PoisonError::into_inner) = work;
}

/// Listens to scales, cuffs and meters until it is called with none.
fn meters(devices: Vec<Sensor>) {
    static METERS: Mutex<Option<Linked>> = Mutex::new(None);
    let work = (!devices.is_empty()).then(|| {
        connect(devices.into_iter().map(|d| d.address).collect(), |address, news| {
            let state = match news {
                News::Value(number, bytes) => {
                    let sent = json!({ "sent": { "address": address, "number": number, "bytes": bytes } });
                    return system::event(&sent.to_string());
                }
                News::Searching => 0,
                News::Connected => 1,
                News::Lost => 2,
            };
            system::event(&json!({ "meter": { "address": address, "state": state } }).to_string());
        })
    });
    *METERS.lock().unwrap_or_else(PoisonError::into_inner) = work;
}

/// Brings the values of the user's sensors into a run for as long as the result lives.
pub fn sensors(host: &Arc<Host>, sensors: &[Sensor]) -> Linked {
    let host = host.clone();
    let names: Vec<(String, String)> = sensors.iter().map(|s| (s.address.clone(), s.name.clone())).collect();
    connect(sensors.iter().map(|s| s.address.clone()).collect(), move |address, news| {
        let state = match news {
            News::Value(characteristic, bytes) => return host.bytes(now_ms(), address, characteristic, &bytes),
            News::Searching => DeviceState::Searching,
            News::Connected => DeviceState::Connected,
            News::Lost => DeviceState::Lost,
        };
        let name = names.iter().find(|n| n.0 == address).map(|n| n.1.clone()).unwrap_or_default();
        host.device(Device { address: address.into(), name, state, battery: None });
    })
}
