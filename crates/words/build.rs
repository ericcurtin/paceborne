// SPDX-License-Identifier: Apache-2.0
//! Packs each list of words: the sorted marks of the English texts, where each translation ends, and the
//! translations in one piece. The program reads it where it lies.

#[path = "src/list.rs"]
mod list;

use std::{fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=lists");
    println!("cargo:rerun-if-changed=src/list.rs");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for code in ["de", "es", "fr"] {
        let text = fs::read_to_string(format!("lists/{code}.txt")).unwrap();
        fs::write(out.join(code), list::pack(&list::read(&text).unwrap_or_else(|e| panic!("{code}.txt: {e}"))))
            .unwrap();
    }
}
