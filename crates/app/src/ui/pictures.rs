// SPDX-License-Identifier: Apache-2.0
//! Pictures that the user chooses. A file field of the page would only hold empty files, so the app
//! asks for the files itself, reads them, and shows the page the one that it is to draw.

use crate::system;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use dioxus::desktop as shell;
#[cfg(any(target_os = "android", target_os = "ios"))]
use dioxus::mobile as shell;
use dioxus::prelude::*;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::UNIX_EPOCH,
};
use tokio::sync::oneshot::{channel, Sender};

type Files = Vec<Option<String>>;

static CODE: Mutex<Option<Sender<String>>> = Mutex::new(None);
static WAITS: Mutex<Option<Sender<Files>>> = Mutex::new(None);
static SHOWN: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static FILM: Mutex<Option<PathBuf>> = Mutex::new(None);
/// A video goes to the page in pieces, because it can be larger than the memory of an app.
const PIECE: u64 = 4 << 20;

pub struct Picture {
    pub bytes: Vec<u8>,
    /// When the file was changed, where the system says it.
    pub changed_ms: Option<i64>,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Gives the page the picture it asks for. Belongs in the first component, once.
pub fn use_pictures() {
    shell::use_asset_handler("picture", |_, responder| {
        let body = lock(&SHOWN).clone();
        let response = shell::wry::http::Response::builder()
            .status(if body.is_empty() { 404 } else { 200 })
            .header("Content-Type", "image/jpeg")
            .header("Cache-Control", "no-store")
            .body(body);
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
    shell::use_asset_handler("film", |request, responder| {
        let from = request.uri().path().rsplit('/').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        let body = lock(&FILM).as_deref().and_then(|path| piece(path, from));
        let response = shell::wry::http::Response::builder()
            .status(if body.is_some() { 200 } else { 404 })
            .header("Content-Type", "application/octet-stream")
            .header("Cache-Control", "no-store")
            .body(body.unwrap_or_default());
        if let Ok(response) = response {
            responder.respond(response);
        }
    });
}

/// Empty behind the end.
fn piece(path: &Path, from: u64) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut body = Vec::new();
    file.take(PIECE).read_to_end(&mut body).ok()?;
    Some(body)
}

/// Lets the user choose, or take one with the camera where that can be asked for. What cannot be
/// read is `None`; nothing chosen is an empty list.
pub async fn choose(camera: bool) -> Vec<Option<Picture>> {
    let what = if camera && system::IS_ANDROID {
        json!({ "do": "photo" })
    } else {
        json!({ "do": "pick", "type": "image/*" })
    };
    ask(what).await.into_iter().map(|path| read(Path::new(&path?))).collect()
}

/// Android shows only files of the `type`, where one is given.
async fn ask(what: Value) -> Files {
    let (send, files) = channel();
    *lock(&WAITS) = Some(send);
    system::ask(what);
    files.await.unwrap_or_default()
}

/// Music. On a phone they are copies, which the caller removes.
pub async fn sounds() -> Vec<PathBuf> {
    ask(json!({ "do": "pick", "type": "audio/*" })).await.into_iter().flatten().map(PathBuf::from).collect()
}

/// Looks for a barcode with the camera. `None` when it was closed without one.
pub async fn scan() -> Option<String> {
    let (send, code) = channel();
    *lock(&CODE) = Some(send);
    system::act("barcode");
    code.await.ok().filter(|code| !code.is_empty())
}

pub fn scanned(code: String) {
    if let Some(send) = lock(&CODE).take() {
        let _ = send.send(code);
    }
}

/// Lets the user choose a video. The page then gets it at `/film/…`. `None` when nothing was chosen.
pub async fn choose_film() -> Option<PathBuf> {
    let path = PathBuf::from(ask(json!({ "do": "pick", "type": "video/*" })).await.into_iter().next()??);
    *lock(&FILM) = Some(path.clone());
    Some(path)
}

/// The video is not needed any more. On a phone it was a copy.
pub fn drop_film() {
    if let Some(path) = lock(&FILM).take().filter(|_| system::IS_PHONE) {
        let _ = std::fs::remove_file(path);
    }
}

/// Files that the system handed over. They come back when no picture was asked for.
pub fn take(files: Files) -> Option<Files> {
    match lock(&WAITS).take().filter(|w| !w.is_closed()) {
        Some(waits) => waits.send(files).err(),
        None => Some(files),
    }
}

fn read(path: &Path) -> Option<Picture> {
    let bytes = std::fs::read(path).ok();
    if system::IS_PHONE {
        // It is a copy, made just now.
        let _ = std::fs::remove_file(path);
        return Some(Picture { bytes: bytes?, changed_ms: None });
    }
    let changed = path.metadata().and_then(|m| m.modified()).ok();
    let changed_ms = changed.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64);
    Some(Picture { bytes: bytes?, changed_ms })
}

/// Runs a script of the page that draws the picture, there called `img`, and returns something.
pub async fn draw<T: DeserializeOwned + 'static>(picture: &[u8], script: &str) -> Option<T> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    *lock(&SHOWN) = picture.to_vec();
    let script = format!(
        "try {{ const img = new Image(); img.src = '/picture/{number}'; await img.decode(); {script} }} catch (_) {{ return null; }}"
    );
    let made = document::eval(&script).join::<Option<T>>().await.ok().flatten();
    lock(&SHOWN).clear();
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_goes_over_in_pieces() {
        let path = std::env::temp_dir().join(format!("paceborne-film-{}", std::process::id()));
        std::fs::write(&path, vec![7u8; PIECE as usize + 3]).expect("a file");
        let lengths = [0, PIECE, PIECE + 3].map(|from| piece(&path, from).map(|b| b.len()));
        assert_eq!(lengths, [Some(PIECE as usize), Some(3), Some(0)]);
        std::fs::remove_file(&path).expect("gone");
        assert!(piece(&path, 0).is_none());
    }

    #[test]
    fn files_go_to_the_one_who_waits() {
        let files = || vec![Some("a.jpg".to_string()), None];
        assert_eq!(take(files()), Some(files()));
        let (send, mut waits) = channel();
        *lock(&WAITS) = Some(send);
        assert_eq!(take(files()), None);
        assert_eq!(waits.try_recv(), Ok(files()));
        // The page that asked was left.
        let (send, waits) = channel();
        *lock(&WAITS) = Some(send);
        drop(waits);
        assert_eq!(take(files()), Some(files()));
    }
}
