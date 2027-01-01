// SPDX-License-Identifier: Apache-2.0
//! What only the system can do: permissions, its settings pages, sharing, sensors. On Android the
//! answers come from Kotlin; both sides speak JSON.

use paceborne_food::barcode;
use paceborne_words::Lang;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, OnceLock, PoisonError,
    },
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

type Call = fn(&str) -> Option<String>;
type Channel = (UnboundedSender<Event>, Mutex<Option<UnboundedReceiver<Event>>>);

static HOST: OnceLock<(PathBuf, Call)> = OnceLock::new();

fn channel() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (sender, receiver) = unbounded_channel();
        (sender, Mutex::new(Some(receiver)))
    })
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Insets {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub keyboard: f64,
}

const INSETS: &str = "insets.json";

impl Insets {
    /// The edges as they were at the last start. The system tells them only when the page is
    /// already there, and everything would move then.
    pub fn kept(dir: &Path) -> Insets {
        std::fs::read(dir.join(INSETS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn keep(&self, dir: &Path) {
        if self.keyboard == 0.0 && *self != Insets::default() && *self != Insets::kept(dir) {
            if let Ok(text) = serde_json::to_vec(self) {
                let _ = std::fs::write(dir.join(INSETS), text);
            }
        }
    }

    /// For the style of the page.
    pub fn style(&self) -> String {
        format!(
            "--top:{}px;--bottom:{}px;--left:{}px;--right:{}px;--keyboard:{}px;",
            self.top, self.bottom, self.left, self.right, self.keyboard
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub granted: Vec<String>,
    pub refused: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Found {
    pub address: String,
    pub name: String,
    pub signal: i32,
    pub services: Vec<u16>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct HealthRead {
    pub count: u32,
    pub failed: Vec<Value>,
}

/// What a scale, cuff or meter sent.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Sent {
    pub address: String,
    pub number: u16,
    pub bytes: Vec<u8>,
}

/// 0 searching, 1 connected, 2 gone again.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Meter {
    pub address: String,
    pub state: u8,
}

/// A picture of the camera in a few numbers. The grid holds its brightness as hex digits, row by row.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Frame {
    /// Seconds on the clock of the camera.
    pub t: f64,
    pub light: f64,
    pub blue: f64,
    pub red: f64,
    pub width: usize,
    pub grid: String,
    pub failed: bool,
}

static FRAMES: Mutex<Vec<Frame>> = Mutex::new(Vec::new());

/// The pictures since the last call.
pub fn frames() -> Vec<Frame> {
    std::mem::take(&mut *FRAMES.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Exactly one of these is there.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Event {
    pub insets: Option<Insets>,
    pub permissions: Option<Asked>,
    pub open: Option<String>,
    /// Back was pressed while the app had said that it is inside a page.
    pub back: Option<bool>,
    pub resumed: Option<bool>,
    /// A button of the player outside of the app.
    pub player: Option<String>,
    pub device: Option<Found>,
    pub scan_failed: Option<i32>,
    pub meter: Option<Meter>,
    pub sent: Option<Sent>,
    pub picked: Option<Vec<Option<String>>>,
    /// To be watched for new files.
    pub folder: Option<PathBuf>,
    pub saved: Option<bool>,
    /// The position is known, to so many metres.
    pub located: Option<f64>,
    /// The answer of the phone's own lock.
    pub unlocked: Option<bool>,
    pub health_read: Option<HealthRead>,
    /// The phone has counted new steps.
    pub steps_counted: Option<bool>,
    pub health_written: Option<Value>,
    /// Why the records of clinics did not come.
    pub records_failed: Option<String>,
    pub frame: Option<Frame>,
    /// The digits of a barcode. Empty when the camera was closed without one.
    pub scanned: Option<String>,
}

/// Called by the platform before the first screen.
pub fn attach(dir: PathBuf, call: Call) {
    let _ = HOST.set((dir, call));
}

static PAUSES: AtomicU32 = AtomicU32::new(0);

/// How often the app has left the front. Known at once, before the events are worked through.
pub fn pauses() -> u32 {
    PAUSES.load(Ordering::Relaxed)
}

/// Called by the platform when something happened.
pub fn event(json: &str) {
    if let Ok(event) = serde_json::from_str::<Event>(json) {
        if let Some(frame) = event.frame {
            let mut all = FRAMES.lock().unwrap_or_else(PoisonError::into_inner);
            // Nobody takes them once the page is closed.
            if all.len() > 300 {
                all.clear();
            }
            return all.push(frame);
        }
        if event.resumed == Some(false) {
            PAUSES.fetch_add(1, Ordering::Relaxed);
        }
        #[cfg(target_os = "android")]
        if let Some(resumed) = event.resumed {
            crate::pulse::in_front(resumed);
        }
        let _ = channel().0.send(event);
    }
}

/// The events, for one listener at a time.
pub struct Events(Option<UnboundedReceiver<Event>>);

pub fn events() -> Events {
    Events(channel().1.lock().unwrap_or_else(PoisonError::into_inner).take())
}

impl Events {
    pub async fn next(&mut self) -> Option<Event> {
        self.0.as_mut()?.recv().await
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        if let Some(receiver) = self.0.take() {
            *channel().1.lock().unwrap_or_else(PoisonError::into_inner) = Some(receiver);
        }
    }
}

/// The digits of the barcode in a grey picture of this width, height and length of a row.
pub fn barcode(grey: &[u8], [width, height, stride]: [usize; 3]) -> Option<String> {
    barcode::read(&barcode::Picture::new(grey, width, height, stride)?)
}

/// Asks the platform. Nothing on platforms without this part.
pub fn ask(what: Value) -> Value {
    if !IS_ANDROID {
        return crate::desktop::ask(&what);
    }
    HOST.get()
        .and_then(|(_, call)| call(&what.to_string()))
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

/// The languages that somebody set on the device, the most wanted first, like `de-AT`.
pub fn languages() -> Vec<String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    return serde_json::from_value(ask(json!({ "do": "languages" }))["all"].take()).unwrap_or_default();
    #[cfg(target_os = "macos")]
    return std::process::Command::new("/usr/bin/defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).split('"').skip(1).step_by(2).map(String::from).collect())
        .unwrap_or_default();
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        // SAFETY: takes nothing and returns a number, whose lower ten bits are the language.
        let code = match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
            0x07 => "de",
            0x0A => "es",
            0x0C => "fr",
            _ => "en",
        };
        return vec![code.into()];
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_os = "macos", windows)))]
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|all| !all.is_empty())
        .map(|all| all.split(':').map(String::from).collect())
        .unwrap_or_default()
}

/// Speaks the chosen language from now on, or that of the device.
pub fn speak(chosen: &str) {
    let all = if chosen.is_empty() && Lang::READY.len() > 1 { languages() } else { Vec::new() };
    paceborne_words::choose(Lang::of(std::iter::once(chosen).chain(all.iter().map(String::as_str))));
}

/// Keeps the screen on while something runs.
pub fn awake(on: bool) {
    ask(serde_json::json!({ "do": "awake", "on": on }));
}

/// Shows the system what the page plays, so that it goes on in the dark and has buttons on the lock
/// screen. A press comes back as an event and is for `window.player` of the page.
pub fn plays(title: &str, text: &str, on: bool, more: bool) {
    ask(json!({ "do": "play", "what": { "title": title, "text": text, "on": on, "more": more } }));
}

/// The page is done with playing.
pub fn silent() {
    ask(json!({ "do": "play" }));
}

pub fn act(what: &str) {
    ask(json!({ "do": what }));
}

pub const IS_ANDROID: bool = cfg!(target_os = "android");
pub const IS_IPHONE: bool = cfg!(target_os = "ios");
pub const IS_PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

pub const LOCATION: &str = "android.permission.ACCESS_FINE_LOCATION";
pub const COARSE: &str = "android.permission.ACCESS_COARSE_LOCATION";
pub const STEPS: &str = "android.permission.ACTIVITY_RECOGNITION";
pub const NOTIFY: &str = "android.permission.POST_NOTIFICATIONS";
pub const CAMERA: &str = "android.permission.CAMERA";
pub const MICROPHONE: &str = "android.permission.RECORD_AUDIO";
pub const SCAN: &str = "android.permission.BLUETOOTH_SCAN";
pub const CONNECT: &str = "android.permission.BLUETOOTH_CONNECT";
pub const ADVERTISE: &str = "android.permission.BLUETOOTH_ADVERTISE";

pub fn has(permission: &str) -> bool {
    if !IS_PHONE {
        return true;
    }
    ask(json!({ "do": "permissions", "names": [permission] }))[permission].as_bool().unwrap_or(false)
}

pub fn request(permissions: &[&str]) {
    ask(json!({ "do": "request", "names": permissions }));
}

/// What this phone is and has.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Phone {
    pub maker: String,
    pub model: String,
    pub android: u32,
    pub gps: bool,
    pub location_on: bool,
    pub steps: bool,
    pub pressure: bool,
    pub battery_free: bool,
    pub notifications: bool,
    pub bluetooth: bool,
    pub bluetooth_on: bool,
    pub dark: bool,
    /// A camera with a lamp beside it.
    pub lamp: bool,
    pub front_camera: bool,
    /// It can feel that it is moved.
    pub movement: bool,
    pub light: bool,
    pub microphone: bool,
    /// One on the back.
    pub camera: bool,
}

pub fn phone() -> Phone {
    serde_json::from_value(ask(json!({ "do": "phone" }))).unwrap_or_default()
}

/// What this device is called in a list of devices.
pub fn device_name() -> String {
    if IS_ANDROID {
        let phone = phone();
        return if phone.model.is_empty() { "Android phone".into() } else { phone.model };
    }
    match std::env::consts::OS {
        "macos" => "Mac",
        "ios" => "iPhone or iPad",
        "windows" => "Windows computer",
        _ => "Linux computer",
    }
    .into()
}

/// An app on this phone, with the name that the system gives it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Installed {
    pub package: String,
    pub name: String,
}

/// The apps that may write to Health Connect, such as the one of a tracker.
pub fn health_apps() -> Vec<Installed> {
    serde_json::from_value(ask(json!({ "do": "health-apps" }))["apps"].take()).unwrap_or_default()
}

/// The name of the app that wrote a value. The system knows it while the app is installed.
pub fn origin_name(origin: &str) -> String {
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let own = paceborne_health::origin_name(origin);
    if !IS_PHONE || paceborne_health::known_origin(origin).is_some() || !origin.contains('.') {
        return own;
    }
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let names = names.get_or_insert_default();
    if let Some(name) = names.get(origin) {
        return name.clone();
    }
    let answer = ask(json!({ "do": "app-name", "package": origin }));
    let Some(name) = answer["name"].as_str().filter(|n| !n.trim().is_empty()) else { return own };
    names.insert(origin.into(), name.into());
    name.into()
}

pub fn data_dir() -> PathBuf {
    if let Some((dir, _)) = HOST.get() {
        return dir.clone();
    }
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = || var("HOME").unwrap_or_else(std::env::temp_dir);
    if cfg!(windows) {
        var("APPDATA").unwrap_or_else(std::env::temp_dir).join("Paceborne")
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        home().join("Library/Application Support/Paceborne")
    } else {
        var("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share")).join("paceborne")
    }
}

/// Where a file has to lie to be shared.
pub fn share_dir() -> PathBuf {
    let dir = match HOST.get() {
        Some((files, _)) => files.with_file_name("cache").join("share"),
        None => data_dir().join("exports"),
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Kilobytes, days and hours apart from UTC all follow the clock of the device.
pub fn offset_min() -> i32 {
    chrono::Local::now().offset().local_minus_utc() / 60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_kept_for_the_next_start() {
        let dir = std::env::temp_dir().join(format!("paceborne-insets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::Insets::kept(&dir), super::Insets::default());
        let edges = super::Insets { top: 31.5, bottom: 24.0, ..Default::default() };
        edges.keep(&dir);
        // An open keyboard is not an edge.
        super::Insets { keyboard: 300.0, ..edges.clone() }.keep(&dir);
        assert_eq!(super::Insets::kept(&dir), edges);
        assert!(edges.style().starts_with("--top:31.5px;--bottom:24px;"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn events_have_one_part_each() {
        let e: Event = serde_json::from_str(r#"{"insets":{"top":24,"bottom":16.5,"keyboard":0}}"#).unwrap();
        assert_eq!(e.insets.unwrap().bottom, 16.5);
        let e: Event =
            serde_json::from_str(r#"{"device":{"address":"A","name":"Strap","signal":-60,"services":[6157]}}"#)
                .unwrap();
        assert_eq!(e.device.unwrap().services, [0x180D]);
        assert_eq!(serde_json::from_str::<Event>(r#"{"new_thing":1}"#).unwrap(), Event::default());
    }

    #[test]
    fn an_app_that_nobody_knows_keeps_its_own_name() {
        assert_eq!(origin_name("com.example.tracker"), "com.example.tracker");
        assert_eq!((origin_name("android"), origin_name("paceborne")), ("This phone".into(), "Paceborne".into()));
        assert_eq!(origin_name("com.android.healthconnect.phone.0123456789abcdef"), "This phone");
        assert!(health_apps().is_empty());
    }
}
