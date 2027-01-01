// SPDX-License-Identifier: Apache-2.0
//! The text of the app in every language it speaks.
//!
//! The sources are written in English. [`rsx!`] and [`say!`] look up a text by its English words, with
//! numbered holes: `{1} of {2} days`. What stands in a hole is looked up as well when it is a text of its
//! own, so a name from a table needs nothing. In English nothing is looked up at all.

#[cfg(test)]
extern crate self as paceborne_words;

mod date;
pub mod list;

pub use date::Dated;
pub use paceborne_words_macro::{rsx, say};

use std::{
    borrow::Cow,
    cell::Cell,
    fmt::{Arguments, Write},
    sync::atomic::{AtomicU8, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Lang {
    English,
    German,
    Spanish,
    French,
}

impl Lang {
    pub const ALL: [Self; 4] = [Self::English, Self::German, Self::Spanish, Self::French];
    /// The ones with a whole list. Only these can be chosen.
    pub const READY: &[Self] = &Self::ALL;

    pub fn code(self) -> &'static str {
        ["en", "de", "es", "fr"][self as usize]
    }

    /// The name of the language in the language itself.
    pub fn name(self) -> &'static str {
        ["English", "Deutsch", "Español", "Français"][self as usize]
    }

    /// The first language of the wishes that the app speaks. A wish looks like `de-AT` or `de_AT.UTF-8`.
    pub fn of<'a>(wishes: impl IntoIterator<Item = &'a str>) -> Self {
        let speaks = |w: &str| Self::READY.iter().copied().find(|l| w.split(['-', '_', '.']).next() == Some(l.code()));
        wishes.into_iter().find_map(|w| speaks(&w.to_ascii_lowercase())).unwrap_or(Self::English)
    }

    fn words(self) -> &'static [u8] {
        match self {
            Self::English => &[0; 4],
            Self::German => include_bytes!(concat!(env!("OUT_DIR"), "/de")),
            Self::Spanish => include_bytes!(concat!(env!("OUT_DIR"), "/es")),
            Self::French => include_bytes!(concat!(env!("OUT_DIR"), "/fr")),
        }
    }
}

static CHOSEN: AtomicU8 = AtomicU8::new(0);

thread_local! {
    static PLAIN: Cell<bool> = const { Cell::new(false) };
}

pub fn choose(lang: Lang) {
    CHOSEN.store(lang as u8, Ordering::Relaxed);
}

/// The language of everything that is shown.
pub fn chosen() -> Lang {
    match CHOSEN.load(Ordering::Relaxed) {
        0 => Lang::English,
        _ if PLAIN.get() => Lang::English,
        n => Lang::ALL[usize::from(n)],
    }
}

/// Makes text in English, whatever is chosen: for files that other programs read, and for the English voices.
pub fn in_english<T>(make: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            PLAIN.set(self.0);
        }
    }
    let _back = Back(PLAIN.replace(true));
    make()
}

fn number(bytes: &[u8], i: usize) -> usize {
    u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize
}

/// The translation of an English text.
fn find(lang: Lang, text: &str) -> Option<&'static str> {
    let bytes = lang.words();
    let count = number(bytes, 0);
    let (marks, rest) = bytes[4..].split_at(count * 8);
    let (ends, words) = rest.split_at(count * 4);
    let mark = list::mark(text.as_bytes());
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = low.midpoint(high);
        let here = u64::from_le_bytes(marks[mid * 8..mid * 8 + 8].try_into().ok()?);
        match here.cmp(&mark) {
            std::cmp::Ordering::Less => low = mid + 1,
            std::cmp::Ordering::Greater => high = mid,
            std::cmp::Ordering::Equal => {
                let from = if mid == 0 { 0 } else { number(ends, mid * 4 - 4) };
                return std::str::from_utf8(&words[from..number(ends, mid * 4)]).ok();
            }
        }
    }
    None
}

/// A fixed text.
#[inline]
pub fn t(text: &'static str) -> &'static str {
    match chosen() {
        Lang::English => text,
        lang => find(lang, text).unwrap_or(text),
    }
}

/// A word with several meanings that other languages say differently: `Light (colours)`. What stands in
/// the brackets is only for the lists.
pub fn meant(text: &'static str) -> &'static str {
    let found = match chosen() {
        Lang::English => None,
        lang => find(lang, text),
    };
    found.unwrap_or_else(|| text.rsplit_once(" (").map_or(text, |(word, _)| word))
}

/// A text from elsewhere, when it is one that the app knows: the name of a sport, a word, a number.
pub fn value(text: &str) -> Cow<'_, str> {
    match chosen() {
        Lang::English => Cow::Borrowed(text),
        lang => known(lang, text),
    }
}

fn known(lang: Lang, text: &str) -> Cow<'_, str> {
    if text.len() > 400 || text.is_empty() {
        return Cow::Borrowed(text);
    }
    let inner = text.trim_matches(' ');
    if inner.len() < text.len() {
        let words = known(lang, inner);
        return if words == inner { Cow::Borrowed(text) } else { Cow::Owned(text.replacen(inner, &words, 1)) };
    }
    if let Some(words) = find(lang, text) {
        return Cow::Borrowed(words);
    }
    if let Some(words) = capital(text).and_then(|t| find(lang, &t)) {
        return if lang == Lang::German { Cow::Borrowed(words) } else { Cow::Owned(small(words)) };
    }
    for (between, key) in [(" of ", "{1} of {2}"), (" to ", "{1} to {2}")] {
        if let Some((a, b)) = text.split_once(between).filter(|(a, _)| is_figure(a) || is_clock(a)) {
            if let Some(words) = find(lang, key).filter(|_| b.starts_with(|c: char| c.is_ascii_digit())) {
                let mut out = String::new();
                put(&mut out, lang, words, &[known(lang, a).into_owned(), known(lang, b).into_owned()]);
                return Cow::Owned(out);
            }
        }
    }
    let (figure, unit) = text.split_once(' ').unwrap_or((text, ""));
    let word = || if unit.is_empty() { None } else { find(lang, unit) };
    match (figure_in(lang, figure), figure.ends_with(|c: char| c.is_ascii_digit() || c == '%')) {
        (Some(figure), _) if unit.is_empty() => Cow::Owned(figure),
        (Some(figure), _) => Cow::Owned(format!("{figure} {}", word().unwrap_or(unit))),
        (None, true) if is_figure(figure) => {
            word().map_or(Cow::Borrowed(text), |w| Cow::Owned(format!("{figure} {w}")))
        }
        _ => listed(lang, text).map_or(Cow::Borrowed(text), Cow::Owned),
    }
}

/// A short list such as `1 food, 2 recipes` or `Today, 14:30`, when each of its parts is known.
fn listed(lang: Lang, text: &str) -> Option<String> {
    let parts = text.split(", ").map(|part| match known(lang, part) {
        Cow::Owned(words) => Some(words),
        Cow::Borrowed(words) if !std::ptr::eq(words, part) || is_clock(part) => Some(words.to_string()),
        Cow::Borrowed(_) => None,
    });
    if text.contains(", ") && text.len() < 120 {
        Some(parts.collect::<Option<Vec<_>>>()?.join(", "))
    } else {
        None
    }
}

fn bare(figure: &str) -> &str {
    figure.trim_start_matches(['+', '-', '\u{2212}', '\u{b1}', '~']).trim_end_matches('%')
}

/// Digits, perhaps in groups of three, perhaps with decimals.
fn is_figure(figure: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let (whole, part) = bare(figure).split_once('.').map_or((bare(figure), None), |(a, b)| (a, Some(b)));
    let mut groups = whole.split(',');
    groups.next().is_some_and(|g| digits(g) && (g.len() < 4 || !whole.contains(',')))
        && groups.all(|g| g.len() == 3 && digits(g))
        && part.is_none_or(digits)
}

/// `7:05` and `14:30`.
fn is_clock(text: &str) -> bool {
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    text.split_once(':').is_some_and(|(h, m)| matches!(h.len(), 1 | 2) && m.len() == 2 && digits(h) && digits(m))
}

/// The same words with a capital at the start, if there is none yet: a name may stand within a sentence.
fn capital(text: &str) -> Option<String> {
    let first = text.chars().next().filter(char::is_ascii_lowercase)?;
    Some(format!("{}{}", first.to_ascii_uppercase(), &text[1..]))
}

fn small(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or_else(String::new, |c| c.to_lowercase().chain(all).collect())
}

/// A number with the marks of the language, when they differ from the English ones.
fn figure_in(lang: Lang, figure: &str) -> Option<String> {
    if !figure.contains([',', '.']) || !is_figure(figure) {
        return None;
    }
    // `1.489` is most likely a figure that has its marks already.
    if !figure.contains(',')
        && !bare(figure).starts_with("0.")
        && bare(figure).split('.').nth(1).is_some_and(|d| d.len() == 3)
    {
        return None;
    }
    let group = if lang == Lang::French { '\u{202f}' } else { '.' };
    Some(
        figure
            .chars()
            .map(|c| {
                if c == ',' {
                    group
                } else if c == '.' {
                    ','
                } else {
                    c
                }
            })
            .collect(),
    )
}

/// What `rsx!` and `say!` call: the English text with its holes, which holes are numbers with decimals, the
/// text as it is in English, and what stands in each hole.
pub fn told(key: &'static str, decimals: u32, whole: Arguments, holes: &[Arguments]) -> String {
    match chosen() {
        Lang::English => std::fmt::format(whole),
        lang => fill(lang, key, decimals, holes),
    }
}

#[cold]
fn fill(lang: Lang, key: &'static str, decimals: u32, holes: &[Arguments]) -> String {
    let inner = key.trim();
    let values: Vec<String> = holes
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let text = h.to_string();
            if i < 32 && decimals & 1 << i != 0 {
                return text.replace('.', ",");
            }
            match known(lang, &text) {
                Cow::Owned(words) => words,
                Cow::Borrowed(words) if words.len() == text.len() && words == text => text,
                Cow::Borrowed(words) => words.to_string(),
            }
        })
        .collect();
    let mut out = String::with_capacity(key.len() + 32);
    out.push_str(&key[..key.len() - key.trim_start().len()]);
    match find(lang, inner) {
        Some(words) => put(&mut out, lang, words, &values),
        // A text of holes and marks only is in no list, but French has a space before a colon.
        None if lang == Lang::French => put(&mut out, lang, &inner.replace("}: ", "}\u{a0}: "), &values),
        None => put(&mut out, lang, inner, &values),
    }
    out.push_str(&key[key.trim_end().len()..]);
    out
}

/// Fills the holes. `{1}` is the first value, `{1|Tag|Tage}` a word for one or for many, `{1:low}` begins
/// with a small letter and `{1:up}` with a capital.
fn put(out: &mut String, lang: Lang, words: &str, values: &[String]) {
    let mut rest = words;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        if tail.starts_with(['{', '}']) {
            out.push_str(&tail[..1]);
            rest = &tail[1..];
            continue;
        }
        let Some(end) = tail.find('}') else { return out.push_str(&rest[i..]) };
        let inside = &tail[..end];
        rest = &tail[end + 1..];
        let digits = inside.find(|c: char| !c.is_ascii_digit()).unwrap_or(inside.len());
        let value = inside[..digits].parse::<usize>().ok().and_then(|n| values.get(n.wrapping_sub(1)));
        let value = value.map_or("", String::as_str);
        let how = &inside[digits..];
        if let Some((one, many)) = how.strip_prefix('|').and_then(|w| w.split_once('|')) {
            out.push_str(if is_one(lang, value) { one } else { many });
        } else {
            let mut letters = value.chars();
            match (how, letters.next()) {
                (":low", Some(c)) => out.extend(c.to_lowercase()),
                (":up", Some(c)) => out.extend(c.to_uppercase()),
                (_, Some(c)) => out.push(c),
                (_, None) => {}
            }
            out.push_str(letters.as_str());
        }
    }
    out.push_str(rest);
}

/// French counts up to 1.9 as one.
fn is_one(lang: Lang, value: &str) -> bool {
    match lang {
        Lang::French => matches!(value.split(',').next(), Some("0" | "1")),
        _ => value == "1",
    }
}

/// The holes of a text, for the checks of a list: `1`, `2`. An `Err` is a text that cannot be read.
pub fn holes(text: &str) -> Result<Vec<usize>, String> {
    let mut all = Vec::new();
    let plain = text.replace("{{", "").replace("}}", "");
    let mut rest = &plain[..];
    while let Some(i) = rest.find(['{', '}']) {
        let end = rest[i..].find('}').map(|n| i + n).filter(|&n| n > i).ok_or("a brace is open")?;
        let inside = &rest[i + 1..end];
        let digits = inside.find(|c: char| !c.is_ascii_digit()).unwrap_or(inside.len());
        let how = &inside[digits..];
        if !matches!(how, "" | ":low" | ":up") && how.matches('|').count() != 2 {
            return Err(format!("{{{inside}}} cannot be read"));
        }
        all.push(inside[..digits].parse().map_err(|_| format!("{{{inside}}} has no number"))?);
        rest = &rest[end + 1..];
    }
    Ok(all)
}

/// Something that an attribute can show: a text, or perhaps a text.
pub trait Words {
    type Out;
    fn words(self) -> Self::Out;
}

impl Words for &str {
    type Out = String;
    fn words(self) -> String {
        value(self).into_owned()
    }
}

impl Words for String {
    type Out = String;
    fn words(self) -> String {
        match value(&self) {
            Cow::Owned(words) => words,
            Cow::Borrowed(words) if words.len() == self.len() => self,
            Cow::Borrowed(words) => words.to_string(),
        }
    }
}

impl Words for &String {
    type Out = String;
    fn words(self) -> String {
        value(self).into_owned()
    }
}

impl<T: Words> Words for Option<T> {
    type Out = Option<T::Out>;
    fn words(self) -> Self::Out {
        self.map(T::words)
    }
}

/// Joins names with commas, each in the chosen language.
pub fn joined<S: AsRef<str>>(all: impl IntoIterator<Item = S>, between: &str) -> String {
    let mut out = String::new();
    for (i, one) in all.into_iter().enumerate() {
        let _ = write!(out, "{}{}", if i == 0 { "" } else { between }, value(one.as_ref()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// One test, because the chosen language counts for the whole program.
    #[test]
    fn finds_and_fills() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap();
        let (km, n) = (5.24, 3);
        assert_eq!(say!("{km:.1} km in {} days, {n:>2}", n + 1), "5.2 km in 4 days,  3");
        assert_eq!(day.said("%A, %-d %B"), "Monday, 2 March");
        assert_eq!([meant("Light (colours)"), meant("Light")], ["Light"; 2]);

        choose(Lang::German);
        assert_eq!(value("14:30 to 15:00"), "14:30 bis 15:00");
        assert_eq!(value("Today, 14:30"), "Heute, 14:30");
        assert_eq!(value("Xyz, 14:30"), "Xyz, 14:30");
        assert_eq!(day.said("%A, %-d %B"), "Montag, 2. März");
        assert_eq!(say!(" {km:.1} xx {} ", 2.5), " 5,2 xx 2,5 ");
        assert_eq!(value("12.5 xx"), "12,5 xx");
        assert_eq!([meant("Light (colours)"), t("Light"), meant("No such (word)")], ["Hell", "Leicht", "No such"]);
        assert_eq!(value(" 12.5 xx  "), " 12,5 xx  ");
        assert_eq!(value("  "), "  ");
        assert_eq!(value("v1.2.5"), "v1.2.5");
        assert_eq!(in_english(|| day.said("%-d %B")), "2 March");
        choose(Lang::French);
        assert_eq!(day.said("%A, %-d %B"), "Lundi 2 mars");
        assert_eq!(say!("{}: {} xx", "a", 2.5), "a\u{a0}: 2,5 xx");
        choose(Lang::English);

        let mut out = String::new();
        put(&mut out, Lang::German, "{1} {1|Tag|Tage}, {2:low} {{{3:up}", &["1".into(), "Montag".into(), "x".into()]);
        assert_eq!(out, "1 Tag, montag {X");
        assert_eq!(holes("{1} {1|a|b} {{x}} {2:low}").unwrap(), [1, 1, 2]);
        assert!(holes("{1} {x}").is_err());
    }

    #[test]
    fn knows_the_wishes_of_the_phone() {
        assert_eq!(Lang::of(["xx-YY", "en_GB.UTF-8"]), Lang::English);
        assert_eq!(Lang::of(["C"]), Lang::English);
    }
}
