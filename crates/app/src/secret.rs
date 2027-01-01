// SPDX-License-Identifier: Apache-2.0
//! Small texts such as the key to an account. They go to the store of the system for such things:
//! the keychain, the key ring of the desktop, or the key store of the phone. A file in the folder of
//! the app holds the name under which each one is there. Where no such store runs, the file holds the
//! text itself and only this user can read it.

use crate::screens::daily::chat::keep_key;
use ring::rand::{SecureRandom as _, SystemRandom};
use std::{io, path::Path};

const IN_SYSTEM: &str = "system:";

/// So many random bytes.
pub fn chance<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new().fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

#[cfg(target_os = "android")]
fn ask(name: &str, text: Option<&str>) -> Option<String> {
    let answer = crate::system::ask(serde_json::json!({ "do": "secret", "name": name, "text": text }));
    answer["text"].as_str().map(str::to_string)
}

#[cfg(target_os = "android")]
fn put(name: &str, text: &str) -> bool {
    ask(name, Some(text)).as_deref() == Some(text)
}

#[cfg(target_os = "android")]
fn get(name: &str) -> Option<String> {
    ask(name, None)
}

#[cfg(target_os = "android")]
fn drop_it(name: &str) {
    ask(name, Some(""));
}

#[cfg(not(target_os = "android"))]
fn entry(name: &str) -> Option<keyring::Entry> {
    keyring::Entry::new("paceborne", name).ok()
}

#[cfg(not(target_os = "android"))]
fn put(name: &str, text: &str) -> bool {
    // Some stores take it and keep nothing.
    entry(name).is_some_and(|e| e.set_password(text).is_ok()) && get(name).as_deref() == Some(text)
}

#[cfg(not(target_os = "android"))]
fn get(name: &str) -> Option<String> {
    entry(name)?.get_password().ok()
}

#[cfg(not(target_os = "android"))]
fn drop_it(name: &str) {
    if let Some(e) = entry(name) {
        let _ = e.delete_credential();
    }
}

/// Keeps `text` in place of the one before. Can wait for the user to open the key ring.
pub fn keep(file: &Path, text: &str) -> io::Result<()> {
    forget(file);
    let name: String = chance::<12>().iter().map(|b| format!("{b:02x}")).collect();
    if put(&name, text) {
        return keep_key(file, &format!("{IN_SYSTEM}{name}"));
    }
    keep_key(file, text)
}

pub fn read(file: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    match text.strip_prefix(IN_SYSTEM) {
        Some(name) => get(name),
        None => Some(text),
    }
}

pub fn forget(file: &Path) {
    if let Some(name) = std::fs::read_to_string(file).ok().as_deref().and_then(|t| t.strip_prefix(IN_SYSTEM)) {
        drop_it(name);
    }
    let _ = std::fs::remove_file(file);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_comes_back_and_goes() {
        let file = std::env::temp_dir().join(format!("paceborne-secret-{}", std::process::id()));
        assert_eq!(read(&file), None);
        for text in ["one", "another"] {
            keep(&file, text).unwrap();
            assert_eq!(read(&file).as_deref(), Some(text));
        }
        forget(&file);
        assert!(!file.exists() && read(&file).is_none());
        assert_ne!(chance::<16>(), chance::<16>());
    }
}
