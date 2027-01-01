// SPDX-License-Identifier: Apache-2.0
//! Gathers the text of the app from its sources and compares it with the lists of the other languages.

#[allow(dead_code)]
#[path = "../../words-macro/src/walk.rs"]
mod walk;

use crate::{root, Result};
use paceborne_words::{holes, list, Lang};
use proc_macro2::{Delimiter, Group, LineColumn, Spacing, TokenStream, TokenTree};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

/// The crates whose text never reaches the pages of the app.
const SKIPPED: [&str; 6] = ["noxdo", "sample", "server", "words", "words-macro", "xtask"];

/// Macros and methods whose words are not for readers.
const QUIET: [&str; 27] = [
    "println",
    "eprintln",
    "print",
    "eprint",
    "panic",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "unreachable",
    "todo",
    "include_str",
    "include_bytes",
    "concat",
    "env",
    "matches",
    "json",
    "expect",
    "starts_with",
    "ends_with",
    "strip_prefix",
    "strip_suffix",
    "contains",
    "split",
    "split_once",
    "eval",
    "var_os",
];

/// Properties that hold no text.
const NAMES: [&str; 9] = ["class", "style", "id", "key", "href", "tone", "d", "viewBox", "rename"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Kind {
    /// In `rsx!` or `say!`.
    Said,
    /// Any other text that looks like one for readers. It is looked up where it is shown.
    Value,
    /// Words in a `format!`, which no list can reach.
    Unsaid,
}

#[derive(Clone, Debug)]
struct Found {
    text: String,
    kind: Kind,
    file: String,
    line: usize,
}

pub fn run(what: Option<&str>) -> Result {
    let all = gather()?;
    match what {
        Some("all") => {
            for f in &all {
                println!("{:?}\t{}:{}\t{}", f.kind, f.file, f.line, f.text.replace('\n', "\\n"));
            }
            Ok(())
        }
        Some("sort") => sort(&all),
        _ => {
            let bad: Vec<String> = Lang::ALL[1..].iter().flat_map(|&l| lacks(l, &all)).collect();
            bad.iter().for_each(|b| println!("{b}"));
            println!("{} places", bad.len());
            Ok(())
        }
    }
}

fn read(name: &str) -> Result<String> {
    let path = root().join("crates/words/lists").join(name);
    fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
}

fn pairs(lang: Lang) -> Result<Vec<(String, String)>> {
    list::read(&read(&format!("{}.txt", lang.code()))?).map_err(|e| format!("{}: {e}", lang.name()))
}

/// The texts that look like English but are none for readers.
fn ignored() -> Result<HashSet<String>> {
    Ok(read("not.txt")?.lines().filter(|l| !l.starts_with("# ")).map(|l| l.replace("\\n", "\n")).collect())
}

/// What is wrong with a list, one line for each.
fn lacks(lang: Lang, all: &[Found]) -> Vec<String> {
    let words: BTreeMap<String, String> = match pairs(lang) {
        Ok(p) => p.into_iter().collect(),
        Err(e) => return vec![e],
    };
    let mut bad = Vec::new();
    let mut seen = HashSet::new();
    for f in all.iter().filter(|f| f.kind != Kind::Unsaid && seen.insert(&f.text)) {
        let Some(said) = words.get(&f.text) else {
            bad.push(format!("{}\t{}:{}\t{}", lang.code(), f.file, f.line, f.text.replace('\n', "\\n")));
            continue;
        };
        if let Err(why) = fits(&f.text, said) {
            bad.push(format!("{}\t{}:{}\t{}\t{why}", lang.code(), f.file, f.line, f.text.replace('\n', "\\n")));
        }
    }
    bad
}

/// Whether a translation uses the holes of the English. The ending of a word, as in `day{2}`, may go.
fn fits(english: &str, said: &str) -> Result {
    let (ours, theirs) = (holes(english)?, holes(said)?);
    if let Some(n) = theirs.iter().find(|n| !ours.contains(n)) {
        return Err(format!("there is no hole {n}"));
    }
    for n in ours.iter().filter(|n| !theirs.contains(n)) {
        let hole = english.find(&format!("{{{n}}}")).unwrap_or(0);
        if !english[..hole].ends_with(char::is_alphabetic) {
            return Err(format!("hole {n} is missing"));
        }
    }
    Ok(())
}

fn sort(all: &[Found]) -> Result {
    let used: HashSet<&str> = all.iter().map(|f| &f.text[..]).collect();
    for lang in &Lang::ALL[1..] {
        let mut words = pairs(*lang)?;
        words.sort();
        words.dedup_by(|a, b| a.0 == b.0);
        // Small words that stand alone in the code, such as "north", are not seen, so nothing goes by itself.
        let unseen = words.iter().filter(|(k, _)| !used.contains(&k[..]) && !k.starts_with('%') && reads(k));
        unseen.for_each(|(k, _)| println!("{}\tnot found in the code\t{k}", lang.code()));
        let text: String =
            words.iter().map(|(k, w)| format!("{}\n\t{}\n", k.replace('\n', "\\n"), w.replace('\n', "\\n"))).collect();
        let path = root().join("crates/words/lists").join(format!("{}.txt", lang.code()));
        fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

fn gather() -> Result<Vec<Found>> {
    let ignored = ignored()?;
    let mut files = Vec::new();
    let crates = root().join("crates");
    for entry in fs::read_dir(&crates).map_err(|e| e.to_string())?.flatten() {
        if !SKIPPED.contains(&&*entry.file_name().to_string_lossy()) {
            sources(&entry.path().join("src"), &mut files);
        }
    }
    files.sort();
    let mut all = packs()?;
    all.extend(foods()?);
    for path in files {
        let file = path.strip_prefix(&crates).unwrap_or(&path).to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
        let tokens = TokenStream::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        let mut look = Look { file, claimed: HashSet::new(), all: Vec::new() };
        look.over(tokens);
        all.extend(look.all.into_iter().filter(|f| !ignored.contains(&f.text)));
    }
    Ok(all)
}

/// What the packs of voices are called in `assets.toml`.
fn packs() -> Result<Vec<Found>> {
    let file = "assets.toml";
    let text = fs::read_to_string(root().join(file)).map_err(|e| format!("{file}: {e}"))?;
    let names = text.lines().zip(1..).filter_map(|(l, line)| {
        let text = l.strip_prefix("what = \"")?.strip_suffix('"')?;
        Some(Found { text: text.into(), kind: Kind::Value, file: file.into(), line })
    });
    Ok(names.collect())
}

/// The foods of the table with their portions, and the simple dishes with how they are made.
fn foods() -> Result<Vec<Found>> {
    let mut all = Vec::new();
    for name in ["common.txt", "ideas.txt"] {
        let file = format!("food/data/{name}");
        let text = fs::read_to_string(root().join("crates").join(&file)).map_err(|e| format!("{file}: {e}"))?;
        for (line, at) in text.lines().zip(1..).filter(|(l, _)| !l.starts_with('#')) {
            let cells: Vec<&str> = line.split('|').collect();
            let (Some(food), Some(last)) = (cells.get(1), cells.last()) else { continue };
            let mut add = |text: String| {
                all.push(Found { text, kind: Kind::Value, file: file.clone(), line: at });
            };
            add((*food).into());
            if name == "ideas.txt" {
                add((*last).into());
            } else {
                last.split(';').filter_map(|p| p.split_once('=')).for_each(|(p, _)| add(format!("1 {}", p.trim())));
            }
        }
    }
    Ok(all)
}

fn sources(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("tests.rs") {
            files.push(path);
        }
    }
}

struct Look {
    file: String,
    claimed: HashSet<(usize, usize)>,
    all: Vec<Found>,
}

fn punct(t: Option<&TokenTree>, c: char) -> bool {
    matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn group(t: Option<&TokenTree>) -> Option<&Group> {
    match t {
        Some(TokenTree::Group(g)) => Some(g),
        _ => None,
    }
}

impl Look {
    fn add(&mut self, text: String, kind: Kind, at: LineColumn) {
        self.all.push(Found { text: text.trim().into(), kind, file: self.file.clone(), line: at.line });
    }

    /// Takes what the walk over a page or a sentence has found.
    fn take(&mut self) {
        for (text, span) in walk::FOUND.take() {
            let at = span.start();
            if self.claimed.insert((at.line, at.column)) {
                self.add(text, Kind::Said, at);
            }
        }
    }

    fn over(&mut self, tokens: TokenStream) {
        let all: Vec<TokenTree> = tokens.into_iter().collect();
        let mut i = 0;
        while i < all.len() {
            let next = all.get(i + 1);
            match &all[i] {
                TokenTree::Punct(p) if p.as_char() == '#' => {
                    let Some(g) = group(next).or_else(|| group(all.get(i + 2))) else {
                        i += 1;
                        continue;
                    };
                    let what = g.stream().to_string();
                    i += if punct(next, '!') { 3 } else { 2 };
                    if what == "test" || what.starts_with("cfg") && what.contains("test") && !what.contains("not") {
                        while i < all.len() && !punct(all.get(i), ';') {
                            i += 1;
                            if group(all.get(i - 1)).is_some_and(|g| g.delimiter() == Delimiter::Brace) {
                                break;
                            }
                        }
                    }
                    continue;
                }
                TokenTree::Ident(name) => {
                    let name = name.to_string();
                    let macro_ = if punct(next, '!') { group(all.get(i + 2)) } else { None };
                    if let Some(g) = macro_ {
                        match &name[..] {
                            "rsx" => {
                                walk::page(g.stream());
                                self.take();
                            }
                            "say" => {
                                walk::sentence(g.stream());
                                self.take();
                            }
                            "format" | "write" | "writeln" => self.formatted(g),
                            _ => {}
                        }
                        if !QUIET.contains(&&name[..]) {
                            self.over(g.stream());
                        }
                        i += 3;
                        continue;
                    }
                    if name == "counted" {
                        self.counted(next);
                    }
                    if name == "const" && matches!(next, Some(TokenTree::Ident(n)) if *n == "CSS" || *n == "SQL") {
                        while i < all.len() && !punct(all.get(i), ';') {
                            i += 1;
                        }
                    }
                    if QUIET.contains(&&name[..]) && group(next).is_some() {
                        i += 2;
                        continue;
                    }
                    let argument = i > 0 && punct(all.get(i - 1), '|');
                    if NAMES.contains(&&name[..]) && punct(next, ':') && !argument {
                        while i < all.len() && !punct(all.get(i), ',') && !punct(all.get(i), ';') {
                            i += 1;
                        }
                    }
                }
                TokenTree::Group(g) => {
                    let one = |t: Option<&TokenTree>| t.is_some_and(|t| t.to_string() == "1");
                    let other = |t: Option<&TokenTree>| matches!(t, Some(TokenTree::Ident(n)) if *n == "else");
                    if g.delimiter() == Delimiter::Brace
                        && (i > 1 && one(all.get(i - 1)) && punct(all.get(i - 2), '=')
                            || i > 2 && other(all.get(i - 1)) && one(all.get(i - 3)))
                    {
                        self.counted(all.get(i));
                    }
                    self.over(g.stream());
                }
                TokenTree::Literal(l) => {
                    let compared = i > 1
                        && punct(all.get(i - 1), '=')
                        && {
                            matches!(&all[i - 2], TokenTree::Punct(p) if "=!".contains(p.as_char()) && p.spacing() == Spacing::Joint)
                        };
                    let pattern = punct(next, '=') && punct(all.get(i + 2), '>') || punct(next, '|');
                    let at = l.span().start();
                    if let Some(text) = walk::string(&all[i]) {
                        // A date within a text: `"{day.said("%-d %b")}"`.
                        for date in text.split("said(\"").skip(1).filter_map(|t| t.split('"').next()) {
                            self.add(date.to_string(), Kind::Value, at);
                        }
                        // The same for `"{counted(n, "day", "days")}"`.
                        for count in text.split("counted(").skip(1) {
                            for word in
                                count.split("\")}").next().into_iter().flat_map(|c| c.split('"').skip(1).step_by(2))
                            {
                                self.add(word.to_string(), Kind::Value, at);
                            }
                        }
                        if !compared && !pattern && reads(&text) && self.claimed.insert((at.line, at.column)) {
                            self.add(text, Kind::Value, at);
                        }
                    }
                }
                TokenTree::Punct(_) => {}
            }
            i += 1;
        }
    }

    /// The words for one and for more in `counted(n, "day", "days")` and `if n == 1 { "day" } else { "days" }`,
    /// which may be small words that stand alone.
    fn counted(&mut self, next: Option<&TokenTree>) {
        for t in group(next).into_iter().flat_map(|g| g.stream()) {
            let at = t.span().start();
            if let Some(text) = walk::string(&t).filter(|t| t.contains(char::is_alphabetic)) {
                if self.claimed.insert((at.line, at.column)) {
                    self.add(text, Kind::Value, at);
                }
            }
        }
    }

    fn formatted(&mut self, g: &Group) {
        let Some(first) = g.stream().into_iter().find(|t| walk::string(t).is_some()) else { return };
        let at = first.span().start();
        walk::sentence(TokenStream::from(first));
        for (text, _) in walk::FOUND.take() {
            if self.claimed.insert((at.line, at.column)) && text.contains(|c: char| c.is_alphabetic()) {
                self.add(text, Kind::Unsaid, at);
            }
        }
    }
}

/// Whether a string looks like text for readers: it begins with a capital, or has several words.
fn reads(text: &str) -> bool {
    let text = text.trim();
    let mut letters = text.chars();
    let (first, second) = (letters.next(), letters.next());
    let code =
        text.contains(['{', '}', '=', '<', '>', '_', '\\', ';', '`']) || text.contains("//") || text.contains("::");
    let capital =
        first.is_some_and(char::is_uppercase) && second.is_some_and(|c| c.is_lowercase() || c == ' ') && text.len() > 2;
    !code && (capital || text.split(' ').filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() > 1).count() > 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_on_offer_is_whole() {
        let all = gather().unwrap();
        for &lang in Lang::READY.iter().filter(|l| **l != Lang::English) {
            let bad = lacks(lang, &all);
            assert!(bad.is_empty(), "{} texts to translate, see `cargo xtask words`:\n{}", bad.len(), bad.join("\n"));
        }
    }

    #[test]
    fn a_translation_keeps_the_holes() {
        assert!(fits("{1} of {2} days", "{2} Tage, davon {1}").is_ok());
        assert!(fits("{1} day{2}", "{1} {1|Tag|Tage}").is_ok());
        assert!(fits("{1} of {2} days", "{1} Tage").is_err());
        assert!(fits("{1} days", "{2} Tage").is_err());
    }
}
