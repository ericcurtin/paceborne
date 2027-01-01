// SPDX-License-Identifier: Apache-2.0
use paceborne_store::profile::Theme;
use std::path::PathBuf;

pub const HELP: &str = "Paceborne: health, activity and story running in one private app

Usage: paceborne [options]

  --sample           Start with a made-up person. Nothing is saved.
  --tour             With --sample: show the app by itself, for the demo videos.
  --server ADDRESS   With --sample: use this server, and fill it with made-up friends when it is empty.
  --code CODE        The code of an empty server, from its log.
  --screen NAME      Open on one screen, such as today, train, story, health, live or settings.
  --theme NAME       Use light or dark for this run.
  --language CODE    Use this language for this run, such as en.
  --size WxH         Window size, such as 1440x900, or full.
  --data-dir PATH    Keep data in this folder.
  --version          Print the version.
  --help             Print this help.";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub sample: bool,
    pub tour: bool,
    pub server: Option<String>,
    pub code: Option<String>,
    pub screen: Option<String>,
    pub theme: Option<Theme>,
    pub language: Option<String>,
    pub size: Option<(f64, f64)>,
    pub full: bool,
    pub data_dir: Option<PathBuf>,
    pub help: bool,
    pub version: bool,
}

impl Options {
    #[cfg(not(target_os = "android"))]
    pub fn from_env() -> Options {
        Options::parse(std::env::args().skip(1))
    }

    /// Android passes no arguments, and reading them there is not safe: the loader calls `main`
    /// without setting them. A debug property carries them instead.
    #[cfg(target_os = "android")]
    pub fn from_env() -> Options {
        use std::ffi::{c_char, c_int, CStr};
        extern "C" {
            fn __system_property_get(name: *const c_char, value: *mut c_char) -> c_int;
        }
        let mut value: [c_char; 92] = [0; 92];
        // SAFETY: a value has at most 92 bytes (PROP_VALUE_MAX), its closing zero included.
        let text = unsafe {
            __system_property_get(c"debug.paceborne.args".as_ptr(), value.as_mut_ptr());
            CStr::from_ptr(value.as_ptr())
        };
        Options::parse(text.to_string_lossy().split_whitespace().map(str::to_string))
    }

    pub fn parse(mut args: impl Iterator<Item = String>) -> Options {
        let mut options = Options::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--sample" => options.sample = true,
                "--tour" => options.tour = true,
                "--server" => options.server = args.next(),
                "--code" => options.code = args.next(),
                "--screen" => options.screen = args.next(),
                "--language" => options.language = args.next(),
                "--theme" => {
                    options.theme = match args.next().as_deref() {
                        Some("dark") => Some(Theme::Dark),
                        Some("light") => Some(Theme::Light),
                        _ => None,
                    }
                }
                "--size" => match args.next().as_deref() {
                    Some("full") => options.full = true,
                    size => {
                        options.size = size.and_then(|s| {
                            let (w, h) = s.split_once('x')?;
                            Some((w.parse().ok()?, h.parse().ok()?))
                        })
                    }
                },
                "--data-dir" => options.data_dir = args.next().map(PathBuf::from),
                "--help" | "-h" => options.help = true,
                "--version" | "-V" => options.version = true,
                _ => {}
            }
        }
        options
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_arguments() {
        let text = "--sample --size 393x895 --theme dark --screen story --unknown";
        let o = Options::parse(text.split(' ').map(str::to_string));
        assert!(o.sample);
        assert_eq!((o.size, o.theme, o.screen.as_deref()), (Some((393.0, 895.0)), Some(Theme::Dark), Some("story")));
    }
}
