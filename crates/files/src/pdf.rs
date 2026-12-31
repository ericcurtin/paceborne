// SPDX-License-Identifier: Apache-2.0
//! The words of a PDF, line by line as they stand on the paper. Only what is needed to read a sheet
//! of a laboratory: no pictures, no fonts that keep their letters secret, nothing behind a password.

use flate2::read::ZlibDecoder;
use std::{
    collections::{BTreeMap, HashMap},
    io::Read as _,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It starts like something else.
    NotOne,
    /// It opens only with a password.
    Locked,
    /// Most likely a picture of a paper.
    NoText,
}

/// All streams of a file together may not unpack to more.
const MOST: usize = 96 << 20;
const DEEP: u32 = 32;

type Dict = BTreeMap<String, Thing>;

#[derive(Clone, Debug)]
enum Thing {
    Nothing,
    Number(f64),
    Name(String),
    Text(Vec<u8>),
    List(Vec<Thing>),
    Dict(Dict),
    Link(u32),
    /// A command of a page, or a word such as `true`.
    Word(Vec<u8>),
}

impl Thing {
    fn number(&self) -> Option<f64> {
        match self {
            Thing::Number(n) => Some(*n),
            _ => None,
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Thing::Name(n) => Some(n),
            _ => None,
        }
    }
}

fn is_white(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_mark(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

struct Reader<'a> {
    all: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(all: &'a [u8], at: usize) -> Reader<'a> {
        Reader { all, at }
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.all.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn skip(&mut self) {
        while let Some(b) = self.all.get(self.at) {
            if *b == b'%' {
                while self.all.get(self.at).is_some_and(|b| !matches!(b, 10 | 13)) {
                    self.at += 1;
                }
            } else if is_white(*b) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let from = self.at;
        while self.all.get(self.at).is_some_and(|b| !is_white(*b) && !is_mark(*b)) {
            self.at += 1;
        }
        &self.all[from..self.at]
    }

    /// The next thing. `links` are only in files, not on pages.
    fn next(&mut self, links: bool, deep: u32) -> Option<Thing> {
        self.skip();
        let first = *self.all.get(self.at)?;
        if deep == 0 {
            return None;
        }
        Some(match first {
            b'/' => {
                self.at += 1;
                Thing::Name(name(self.word()))
            }
            b'(' => Thing::Text(self.text()),
            b'<' if self.peek(1) == b'<' => {
                self.at += 2;
                let mut dict = Dict::new();
                loop {
                    self.skip();
                    if self.peek(0) == b'>' {
                        self.at += 2;
                        break;
                    }
                    let Thing::Name(key) = self.next(links, deep - 1)? else { continue };
                    dict.insert(key, self.next(links, deep - 1)?);
                }
                Thing::Dict(dict)
            }
            b'<' => {
                self.at += 1;
                let from = self.at;
                while self.at < self.all.len() && self.all[self.at] != b'>' {
                    self.at += 1;
                }
                let text = hex(&self.all[from..self.at]);
                self.at += 1;
                Thing::Text(text)
            }
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.skip();
                    if self.peek(0) == b']' {
                        self.at += 1;
                        break;
                    }
                    list.push(self.next(links, deep - 1)?);
                }
                Thing::List(list)
            }
            b')' | b'>' | b']' | b'{' | b'}' => {
                self.at += 1;
                Thing::Nothing
            }
            _ => {
                let word = self.word();
                let Some(n) = number(word) else {
                    return Some(if word == b"null" { Thing::Nothing } else { Thing::Word(word.to_vec()) });
                };
                if links && n >= 0.0 && n.fract() == 0.0 {
                    let back = self.at;
                    self.skip();
                    let second = self.word();
                    self.skip();
                    if !second.is_empty() && second.iter().all(u8::is_ascii_digit) && self.word() == b"R" {
                        return Some(Thing::Link(n as u32));
                    }
                    self.at = back;
                }
                Thing::Number(n)
            }
        })
    }

    fn text(&mut self) -> Vec<u8> {
        self.at += 1;
        let (mut out, mut open) = (Vec::new(), 1);
        while let Some(b) = self.all.get(self.at).copied() {
            self.at += 1;
            match b {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let e = self.peek(0);
                    self.at += 1;
                    out.push(match e {
                        b'n' => 10,
                        b'r' => 13,
                        b't' => 9,
                        b'b' => 8,
                        b'f' => 12,
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                let d = self.peek(0);
                                if !(b'0'..=b'7').contains(&d) {
                                    break;
                                }
                                v = v * 8 + u32::from(d - b'0');
                                self.at += 1;
                            }
                            v as u8
                        }
                        13 => {
                            self.at += usize::from(self.peek(0) == 10);
                            continue;
                        }
                        10 => continue,
                        other => other,
                    });
                    continue;
                }
                _ => {}
            }
            out.push(b);
        }
        out
    }
}

fn number(word: &[u8]) -> Option<f64> {
    let digits = word.iter().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'));
    std::str::from_utf8(word).ok().filter(|_| digits)?.parse().ok().filter(|n: &f64| n.is_finite())
}

fn name(word: &[u8]) -> String {
    let mut out = Vec::new();
    let mut i = 0;
    while i < word.len() {
        match (word[i], word.get(i + 1..i + 3)) {
            (b'#', Some(two)) => {
                out.extend(hex(two));
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(text: &[u8]) -> Vec<u8> {
    let digits: Vec<u8> = text.iter().filter_map(|b| char::from(*b).to_digit(16)).map(|d| d as u8).collect();
    digits.chunks(2).map(|c| c[0] * 16 + c.get(1).copied().unwrap_or(0)).collect()
}

/// Bytes written as letters, five for four.
fn letters85(text: &[u8]) -> Vec<u8> {
    let (mut out, mut five) = (Vec::new(), Vec::new());
    for b in text.iter().copied().filter(|b| !is_white(*b)) {
        match b {
            b'z' if five.is_empty() => out.extend([0; 4]),
            b'!'..=b'u' => five.push(u32::from(b - b'!')),
            _ => break,
        }
        if five.len() == 5 {
            let v = five.iter().fold(0u32, |v, d| v.wrapping_mul(85).wrapping_add(*d));
            out.extend(v.to_be_bytes());
            five.clear();
        }
    }
    if five.len() > 1 {
        let n = five.len() - 1;
        five.resize(5, 84);
        let v = five.iter().fold(0u32, |v, d| v.wrapping_mul(85).wrapping_add(*d));
        out.extend(&v.to_be_bytes()[..n]);
    }
    out
}

fn find(all: &[u8], what: &[u8], from: usize) -> Option<usize> {
    all.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| i + from)
}

struct Item {
    thing: Thing,
    /// Where the bytes of a stream lie.
    stream: Option<(usize, usize)>,
}

struct File<'a> {
    all: &'a [u8],
    items: HashMap<u32, Item>,
    left: std::cell::Cell<usize>,
}

impl<'a> File<'a> {
    /// Finds every object by its start and not by the list at the end, which is often wrong.
    fn open(all: &'a [u8]) -> File<'a> {
        let mut file = File { all, items: HashMap::new(), left: std::cell::Cell::new(MOST) };
        let mut at = 0;
        while let Some(found) = find(all, b"obj", at) {
            at = found + 3;
            let Some(id) = number_before(all, found) else { continue };
            let mut r = Reader::new(all, at);
            let Some(thing) = r.next(true, DEEP) else { continue };
            r.skip();
            let mut stream = None;
            if all.get(r.at..).is_some_and(|rest| rest.starts_with(b"stream")) {
                let mut from = r.at + 6;
                from += usize::from(all.get(from) == Some(&13));
                from += usize::from(all.get(from) == Some(&10));
                let said = match &thing {
                    Thing::Dict(d) => d.get("Length").and_then(Thing::number).map(|n| from.saturating_add(n as usize)),
                    _ => None,
                };
                let fits = |end: &usize| find(all, b"endstream", *end).is_some_and(|e| e - end < 4);
                let end = said.filter(fits).or_else(|| find(all, b"endstream", from)).unwrap_or(all.len());
                stream = Some((from.min(end), end));
                at = end;
            } else {
                at = at.max(r.at.min(all.len()));
            }
            file.items.insert(id, Item { thing, stream });
        }
        let packed: Vec<u32> =
            file.items.iter().filter(|(_, i)| is_type(&i.thing, "ObjStm")).map(|(n, _)| *n).collect();
        for id in packed {
            let Some((dict, bytes)) = file.stream(id) else { continue };
            let count = |key: &str| dict.get(key).and_then(Thing::number).map_or(0, |n| n as usize);
            let (many, first) = (count("N"), count("First"));
            let mut heads = Reader::new(&bytes, 0);
            for _ in 0..many {
                let (Some(Thing::Number(n)), Some(Thing::Number(at))) = (heads.next(false, 2), heads.next(false, 2))
                else {
                    break;
                };
                let start = first.saturating_add(at as usize);
                if start < bytes.len() {
                    if let Some(thing) = Reader::new(&bytes, start).next(true, DEEP) {
                        file.items.entry(n as u32).or_insert(Item { thing, stream: None });
                    }
                }
            }
        }
        file
    }

    /// Follows links to the thing itself.
    fn at<'b>(&'b self, thing: &'b Thing) -> &'b Thing {
        let mut thing = thing;
        for _ in 0..8 {
            match thing {
                Thing::Link(n) => thing = self.items.get(n).map_or(&Thing::Nothing, |i| &i.thing),
                _ => return thing,
            }
        }
        &Thing::Nothing
    }

    fn get<'b>(&'b self, dict: &'b Dict, key: &str) -> &'b Thing {
        dict.get(key).map_or(&Thing::Nothing, |t| self.at(t))
    }

    fn dict<'b>(&'b self, dict: &'b Dict, key: &str) -> Option<&'b Dict> {
        match self.get(dict, key) {
            Thing::Dict(d) => Some(d),
            _ => None,
        }
    }

    fn stream(&self, id: u32) -> Option<(&Dict, Vec<u8>)> {
        let item = self.items.get(&id)?;
        let (Thing::Dict(dict), Some((from, to))) = (&item.thing, item.stream) else { return None };
        let mut bytes = self.all[from..to].to_vec();
        let filters = match self.get(dict, "Filter") {
            Thing::List(l) => l.iter().filter_map(|t| self.at(t).name()).collect(),
            Thing::Name(n) => vec![n.as_str()],
            _ => Vec::new(),
        };
        for filter in filters {
            bytes = match filter {
                "FlateDecode" | "Fl" => {
                    let mut out = Vec::new();
                    // What was read before a fault still counts.
                    let _ = ZlibDecoder::new(&bytes[..]).take(self.left.get() as u64).read_to_end(&mut out);
                    self.left.set(self.left.get().saturating_sub(out.len()));
                    out
                }
                "ASCII85Decode" | "A85" => letters85(&bytes),
                "ASCIIHexDecode" | "AHx" => hex(&bytes),
                _ => return None,
            };
        }
        let how = match self.get(dict, "DecodeParms") {
            Thing::Dict(d) => Some(d),
            Thing::List(l) => l.iter().find_map(|t| match self.at(t) {
                Thing::Dict(d) => Some(d),
                _ => None,
            }),
            _ => None,
        };
        if let Some(how) = how.filter(|h| h.get("Predictor").and_then(Thing::number).unwrap_or(1.0) >= 10.0) {
            let wide = how.get("Columns").and_then(Thing::number).unwrap_or(1.0).clamp(1.0, 65536.0) as usize;
            bytes = unfilter(&bytes, wide);
        }
        Some((dict, bytes))
    }

    /// The pages in order, each with what it takes over from the ones above it.
    fn pages(&self) -> Vec<(&Dict, Option<&Dict>)> {
        let mut out = Vec::new();
        let catalog = self.items.values().find(|i| is_type(&i.thing, "Catalog"));
        if let Some(Thing::Dict(c)) = catalog.map(|i| &i.thing) {
            self.walk(self.get(c, "Pages"), None, DEEP, &mut out);
        }
        if out.is_empty() {
            let mut all: Vec<_> = self.items.iter().filter(|(_, i)| is_type(&i.thing, "Page")).collect();
            all.sort_by_key(|(n, _)| **n);
            out.extend(all.into_iter().filter_map(|(_, i)| match &i.thing {
                Thing::Dict(d) => Some((d, self.dict(d, "Resources"))),
                _ => None,
            }));
        }
        out
    }

    fn walk<'b>(
        &'b self,
        node: &'b Thing,
        from: Option<&'b Dict>,
        deep: u32,
        out: &mut Vec<(&'b Dict, Option<&'b Dict>)>,
    ) {
        let Thing::Dict(d) = node else { return };
        let own = self.dict(d, "Resources").or(from);
        match self.get(d, "Kids") {
            Thing::List(kids) if deep > 0 => kids.iter().for_each(|k| self.walk(self.at(k), own, deep - 1, out)),
            _ if out.len() < 200 => out.push((d, own)),
            _ => {}
        }
    }
}

fn is_type(thing: &Thing, name: &str) -> bool {
    matches!(thing, Thing::Dict(d) if d.get("Type").and_then(Thing::name) == Some(name))
}

/// The first of the two numbers before `obj`.
fn number_before(all: &[u8], end: usize) -> Option<u32> {
    let mut at = end;
    let mut last = None;
    for _ in 0..2 {
        while at > 0 && is_white(all[at - 1]) {
            at -= 1;
        }
        let to = at;
        while at > 0 && all[at - 1].is_ascii_digit() && to - at < 10 {
            at -= 1;
        }
        last = std::str::from_utf8(&all[at..to]).ok()?.parse().ok();
        last?;
    }
    last
}

/// Takes back the line filters of PNG, for one byte a point.
fn unfilter(bytes: &[u8], wide: usize) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut above = vec![0u8; wide];
    for line in bytes.chunks(wide + 1) {
        let mut now = vec![0u8; wide];
        for (i, b) in line[1..].iter().enumerate() {
            let left = if i > 0 { now[i - 1] } else { 0 };
            let corner = if i > 0 { above[i - 1] } else { 0 };
            let guess = match line[0] {
                1 => left,
                2 => above[i],
                3 => ((u16::from(left) + u16::from(above[i])) / 2) as u8,
                4 => {
                    let p = i32::from(left) + i32::from(above[i]) - i32::from(corner);
                    let far = |x: u8| (p - i32::from(x)).abs();
                    if far(left) <= far(above[i]) && far(left) <= far(corner) {
                        left
                    } else if far(above[i]) <= far(corner) {
                        above[i]
                    } else {
                        corner
                    }
                }
                _ => 0,
            };
            now[i] = b.wrapping_add(guess);
        }
        out.extend(&now[..line.len() - 1]);
        above = now;
    }
    out
}

/// How the codes of a font become letters, and how wide they are.
#[derive(Default)]
struct Font {
    /// Two bytes make one code.
    double: bool,
    letters: HashMap<u32, String>,
    wide: HashMap<u32, f64>,
    usual: f64,
    /// No table says what its codes mean, so nothing of it can be read.
    secret: bool,
}

impl Font {
    fn new(file: &File, dict: &Dict) -> Font {
        let double = dict.get("Subtype").and_then(Thing::name) == Some("Type0");
        let mut font = Font { double, usual: 0.5, ..Font::default() };
        if let Some(Thing::Link(id)) = dict.get("ToUnicode") {
            if let Some((_, bytes)) = file.stream(*id) {
                font.table(&bytes);
            }
        }
        if double {
            font.secret = font.letters.is_empty();
            font.usual = 1.0;
            let below = match file.get(dict, "DescendantFonts") {
                Thing::List(l) => l.first().map(|t| file.at(t)),
                _ => None,
            };
            let Some(Thing::Dict(below)) = below else { return font };
            font.usual = below.get("DW").and_then(Thing::number).map_or(1.0, |w| w / 1000.0);
            if let Thing::List(w) = file.get(below, "W") {
                let mut i = 0;
                while let Some(from) = w.get(i).and_then(Thing::number) {
                    match (w.get(i + 1).map(|t| file.at(t)), w.get(i + 2).and_then(Thing::number)) {
                        (Some(Thing::List(each)), _) => {
                            for (n, v) in each.iter().filter_map(Thing::number).enumerate() {
                                font.wide.insert(from as u32 + n as u32, v / 1000.0);
                            }
                            i += 2;
                        }
                        (Some(Thing::Number(to)), Some(v)) => {
                            for n in (from as u32..=*to as u32).take(65536) {
                                font.wide.insert(n, v / 1000.0);
                            }
                            i += 3;
                        }
                        _ => break,
                    }
                }
            }
            return font;
        }
        let first = dict.get("FirstChar").and_then(Thing::number).unwrap_or(0.0) as u32;
        if let Thing::List(w) = file.get(dict, "Widths") {
            let each = w.iter().map(|t| file.at(t).number().unwrap_or(0.0) / 1000.0);
            font.wide.extend(each.enumerate().map(|(n, v)| (first + n as u32, v)));
        }
        if let Some(Thing::List(list)) = file.dict(dict, "Encoding").map(|e| file.get(e, "Differences")) {
            let mut code = 0;
            for t in list {
                match t {
                    Thing::Number(n) => code = *n as u32,
                    Thing::Name(n) => {
                        if let Some(c) = glyph(n) {
                            font.letters.entry(code).or_insert_with(|| c.to_string());
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
        font
    }

    /// The table that a font brings for copying its text.
    fn table(&mut self, bytes: &[u8]) {
        let wide = |b: &[u8]| b.iter().fold(0u32, |v, x| (v << 8) | u32::from(*x));
        let said = |b: &[u8]| {
            let units: Vec<u16> = b.chunks(2).map(|c| c.iter().fold(0, |v, x| (v << 8) | u16::from(*x))).collect();
            String::from_utf16_lossy(&units)
        };
        let mut r = Reader::new(bytes, 0);
        let mut list: Vec<Thing> = Vec::new();
        while let Some(t) = r.next(false, DEEP) {
            let Thing::Word(w) = &t else {
                list.push(t);
                continue;
            };
            match &w[..] {
                b"endbfchar" => {
                    for two in list.chunks(2) {
                        if let [Thing::Text(code), Thing::Text(text)] = two {
                            self.letters.insert(wide(code), said(text));
                        }
                    }
                }
                b"endbfrange" => {
                    for three in list.chunks(3) {
                        let [Thing::Text(from), Thing::Text(to), start] = three else { continue };
                        let (from, to) = (wide(from), wide(to));
                        for (n, code) in (from..=to).take(65536).enumerate() {
                            match start {
                                Thing::Text(text) => {
                                    let mut text = text.clone();
                                    if let [.., high, low] = &mut text[..] {
                                        let v = u16::from_be_bytes([*high, *low]).wrapping_add(n as u16);
                                        [*high, *low] = v.to_be_bytes();
                                    } else if let [one] = &mut text[..] {
                                        *one = one.wrapping_add(n as u8);
                                    }
                                    self.letters.insert(code, said(&text));
                                }
                                Thing::List(each) => {
                                    if let Some(Thing::Text(text)) = each.get(n) {
                                        self.letters.insert(code, said(text));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
            list.clear();
        }
    }

    fn codes(&self, text: &[u8]) -> Vec<u32> {
        if self.double {
            text.chunks(2).map(|c| c.iter().fold(0, |v, x| (v << 8) | u32::from(*x))).collect()
        } else {
            text.iter().map(|b| u32::from(*b)).collect()
        }
    }

    fn letter(&self, code: u32) -> String {
        match self.letters.get(&code) {
            Some(l) => l.clone(),
            None if self.double || self.secret => String::new(),
            None => windows(code as u8).to_string(),
        }
    }
}

/// The letters of the code page of western computers.
fn windows(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '‘', '’', '“', '”', '•',
        '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

/// The names that fonts give to letters, as far as a sheet with numbers needs them.
fn glyph(name: &str) -> Option<char> {
    const NAMES: [(&str, char); 52] = [
        ("space", ' '),
        ("zero", '0'),
        ("one", '1'),
        ("two", '2'),
        ("three", '3'),
        ("four", '4'),
        ("five", '5'),
        ("six", '6'),
        ("seven", '7'),
        ("eight", '8'),
        ("nine", '9'),
        ("period", '.'),
        ("comma", ','),
        ("colon", ':'),
        ("semicolon", ';'),
        ("hyphen", '-'),
        ("minus", '-'),
        ("endash", '–'),
        ("emdash", '—'),
        ("parenleft", '('),
        ("parenright", ')'),
        ("bracketleft", '['),
        ("bracketright", ']'),
        ("slash", '/'),
        ("percent", '%'),
        ("less", '<'),
        ("greater", '>'),
        ("lessequal", '≤'),
        ("greaterequal", '≥'),
        ("equal", '='),
        ("plus", '+'),
        ("asterisk", '*'),
        ("asciicircum", '^'),
        ("underscore", '_'),
        ("quotesingle", '\''),
        ("quoteright", '’'),
        ("quoteleft", '‘'),
        ("quotedbl", '"'),
        ("ampersand", '&'),
        ("numbersign", '#'),
        ("mu", 'µ'),
        ("degree", '°'),
        ("twosuperior", '²'),
        ("threesuperior", '³'),
        ("adieresis", 'ä'),
        ("odieresis", 'ö'),
        ("udieresis", 'ü'),
        ("germandbls", 'ß'),
        ("eacute", 'é'),
        ("egrave", 'è'),
        ("exclam", '!'),
        ("question", '?'),
    ];
    if name.chars().count() == 1 {
        return name.chars().next();
    }
    if let Some(n) = NAMES.iter().find(|n| n.0 == name) {
        return Some(n.1);
    }
    let code = name.strip_prefix("uni").or(name.strip_prefix('u'))?;
    char::from_u32(u32::from_str_radix(code.get(..4)?, 16).ok()?)
}

/// Turns, sizes and moves, as six numbers.
type Turn = [f64; 6];

const STILL: Turn = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn after(a: Turn, b: Turn) -> Turn {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// Some letters at a place on the page.
struct Bit {
    x: f64,
    y: f64,
    end: f64,
    size: f64,
    text: String,
}

struct Page<'a, 'b> {
    file: &'b File<'a>,
    bits: Vec<Bit>,
    fonts: HashMap<*const Dict, std::rc::Rc<Font>>,
    steps: usize,
}

impl Page<'_, '_> {
    fn run(&mut self, bytes: &[u8], own: Option<&Dict>, start: Turn, deep: u32) {
        let mut r = Reader::new(bytes, 0);
        let mut list: Vec<Thing> = Vec::new();
        let (mut view, mut kept) = (start, Vec::<Turn>::new());
        let (mut line, mut at) = (STILL, STILL);
        let mut font = std::rc::Rc::new(Font { usual: 0.5, ..Font::default() });
        let (mut size, mut apart, mut words, mut lead, mut broad) = (12.0, 0.0, 0.0, 0.0, 1.0);
        while let Some(t) = r.next(false, DEEP) {
            let Thing::Word(op) = t else {
                list.push(t);
                continue;
            };
            self.steps += 1;
            if self.steps > 2_000_000 {
                return;
            }
            let n = |i: usize| list.get(i).and_then(Thing::number).unwrap_or(0.0);
            let six = || [n(0), n(1), n(2), n(3), n(4), n(5)];
            match &op[..] {
                b"q" if kept.len() < 1000 => kept.push(view),
                b"Q" => view = kept.pop().unwrap_or(start),
                b"cm" => view = after(six(), view),
                b"BT" => (line, at) = (STILL, STILL),
                b"Tc" => apart = n(0),
                b"Tw" => words = n(0),
                b"Tz" => broad = n(0) / 100.0,
                b"TL" => lead = n(0),
                b"Tm" => (line, at) = (six(), six()),
                b"Td" | b"TD" => {
                    if op == b"TD" {
                        lead = -n(1);
                    }
                    line = after([1.0, 0.0, 0.0, 1.0, n(0), n(1)], line);
                    at = line;
                }
                b"Tf" => {
                    size = n(1);
                    let fonts = own.and_then(|o| self.file.dict(o, "Font"));
                    let name = list.first().and_then(Thing::name).unwrap_or_default();
                    if let Some(d) = fonts.and_then(|f| self.file.dict(f, name)) {
                        let file = self.file;
                        font = self
                            .fonts
                            .entry(std::ptr::from_ref(d))
                            .or_insert_with(|| Font::new(file, d).into())
                            .clone();
                    }
                }
                b"Tj" | b"TJ" | b"'" | b"\"" | b"T*" => {
                    if matches!(&op[..], b"'" | b"\"" | b"T*") {
                        line = after([1.0, 0.0, 0.0, 1.0, 0.0, -lead], line);
                        at = line;
                    }
                    if op == b"\"" {
                        (words, apart) = (n(0), n(1));
                    }
                    let parts = match list.last() {
                        Some(Thing::List(l)) => l.clone(),
                        Some(t @ Thing::Text(_)) => vec![t.clone()],
                        _ => Vec::new(),
                    };
                    for part in parts {
                        let far = match part {
                            Thing::Number(back) => -back / 1000.0 * size * broad,
                            Thing::Text(text) => self.write(&text, &font, after(at, view), [size, apart, words, broad]),
                            _ => 0.0,
                        };
                        at = after([1.0, 0.0, 0.0, 1.0, far, 0.0], at);
                    }
                }
                b"Do" if deep > 0 => {
                    let forms = own.and_then(|o| self.file.dict(o, "XObject"));
                    let name = list.first().and_then(Thing::name).unwrap_or_default();
                    if let Some(Thing::Link(id)) = forms.and_then(|f| f.get(name)) {
                        let is_form = |d: &Dict| d.get("Subtype").and_then(Thing::name) == Some("Form");
                        let form =
                            matches!(self.file.items.get(id), Some(Item { thing: Thing::Dict(d), .. }) if is_form(d));
                        if let Some((d, bytes)) = form.then(|| self.file.stream(*id)).flatten() {
                            let mut turn = STILL;
                            if let Thing::List(m) = self.file.get(d, "Matrix") {
                                m.iter().filter_map(Thing::number).zip(&mut turn).for_each(|(v, t)| *t = v);
                            }
                            self.run(&bytes, self.file.dict(d, "Resources").or(own), after(turn, view), deep - 1);
                        }
                    }
                }
                b"BI" => {
                    // A small picture inside the page: its bytes are no commands.
                    let end = find(bytes, b"EI", r.at).unwrap_or(bytes.len());
                    r.at = (end + 2).min(bytes.len());
                }
                _ => {}
            }
            list.clear();
        }
    }

    /// Writes letters down and tells how far they reach.
    fn write(&mut self, text: &[u8], font: &Font, turn: Turn, [size, apart, words, broad]: [f64; 4]) -> f64 {
        let (mut far, mut said) = (0.0, String::new());
        for code in font.codes(text) {
            let wide = font.wide.get(&code).copied().unwrap_or(font.usual);
            far += (wide * size + apart + if code == 32 && !font.double { words } else { 0.0 }) * broad;
            said.push_str(&font.letter(code));
        }
        let scale = turn[0].hypot(turn[1]);
        if !said.is_empty() {
            let tall = (turn[2].hypot(turn[3]) * size).abs().max(0.1);
            self.bits.push(Bit { x: turn[4], y: turn[5], end: turn[4] + far * scale, size: tall, text: said });
        }
        far
    }

    /// What stands at one height is one line, from left to right.
    fn lines(mut self) -> String {
        self.bits.retain(|b| b.x.is_finite() && b.y.is_finite());
        self.bits.sort_by(|a, b| b.y.total_cmp(&a.y));
        let mut lines: Vec<Vec<Bit>> = Vec::new();
        for bit in self.bits {
            match lines.last_mut() {
                Some(l) if l[0].y - bit.y < 0.45 * l[0].size.max(bit.size) => l.push(bit),
                _ => lines.push(vec![bit]),
            }
        }
        let mut out = String::new();
        for mut line in lines {
            line.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut end = f64::INFINITY;
            for bit in line {
                if bit.x - end > 0.15 * bit.size && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.extend(bit.text.chars().map(|c| if c.is_control() || c == '\u{a0}' { ' ' } else { c }));
                end = bit.end;
            }
            out.truncate(out.trim_end().len());
            out.push('\n');
        }
        out
    }
}

pub fn is_one(bytes: &[u8]) -> bool {
    find(&bytes[..bytes.len().min(1024)], b"%PDF-", 0).is_some()
}

/// The words of all pages.
pub fn text(bytes: &[u8]) -> Result<String, Refused> {
    if !is_one(bytes) {
        return Err(Refused::NotOne);
    }
    let file = File::open(bytes);
    // The word stands in the end of the file, or in the dictionary of a stream that lists the objects.
    let locked = find(bytes, b"/Encrypt", 0).is_some_and(|at| !bytes[at + 8..].starts_with(b"Metadata"));
    if locked {
        return Err(Refused::Locked);
    }
    let mut out = String::new();
    for (page, own) in file.pages() {
        let mut bytes = Vec::new();
        let contents = page.get("Contents");
        let parts = match (contents, contents.map(|c| file.at(c))) {
            (_, Some(Thing::List(l))) => l.clone(),
            (Some(link @ Thing::Link(_)), _) => vec![link.clone()],
            _ => Vec::new(),
        };
        for part in parts {
            if let Thing::Link(id) = part {
                bytes.extend(file.stream(id).map(|s| s.1).unwrap_or_default());
                bytes.push(b'\n');
            }
        }
        let mut p = Page { file: &file, bits: Vec::new(), fonts: HashMap::new(), steps: 0 };
        p.run(&bytes, own, STILL, 8);
        out.push_str(&p.lines());
        out.push('\n');
    }
    if out.chars().filter(|c| c.is_alphanumeric()).count() < 4 {
        return Err(Refused::NoText);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write as _;

    fn packed(text: &str) -> Vec<u8> {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(text.as_bytes()).unwrap();
        z.finish().unwrap()
    }

    fn file(page: &str, font: &str, more: &[(u32, &str, Vec<u8>)]) -> Vec<u8> {
        let mut out = b"%PDF-1.5\n1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1/Resources<</Font<</F1 5 0 R>>>>>> endobj\n3 0 obj <</Type/Page/Parent 2 0 R/Contents 4 0 R>> endobj\n".to_vec();
        out.extend(format!("5 0 obj {font} endobj\n").bytes());
        let mut put = |id: u32, dict: &str, bytes: &[u8]| {
            out.extend(format!("{id} 0 obj <<{dict}/Length {}>>\nstream\n", bytes.len()).bytes());
            out.extend(bytes);
            out.extend(b"\nendstream endobj\n");
        };
        put(4, "/Filter/FlateDecode", &packed(page));
        for (id, dict, bytes) in more {
            put(*id, dict, bytes);
        }
        out.extend(b"trailer <</Root 1 0 R>>\n%%EOF");
        out
    }

    const PLAIN: &str = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>";

    #[test]
    fn columns_become_lines() {
        // The columns are written one after the other, as many programs do.
        let page = "BT /F1 10 Tf 50 700 Td (Haemoglobin) Tj 0 -14 Td (Ferritin \\(serum\\)) Tj ET \
            BT /F1 10 Tf 200 700 Td (14.2) Tj 0 -14 Td (28) Tj ET \
            q 1 0 0 1 250 0 cm BT /F1 10 Tf 0 700.5 Td [(g/)-20(dL)] TJ T* ET Q \
            BT /F1 10 Tf 1 0 0 1 320 686 Tm (30 \\226 400) Tj ET";
        assert_eq!(text(&file(page, PLAIN, &[])).unwrap(), "Haemoglobin 14.2 g/dL\nFerritin (serum) 28 30 – 400\n\n");
    }

    #[test]
    fn fonts_with_a_table() {
        let font = "<</Type/Font/Subtype/Type0/ToUnicode 6 0 R/DescendantFonts[7 0 R]>>";
        let table =
            "2 beginbfchar <0001> <0054> <0002> <00530048> endbfchar 1 beginbfrange <0010> <0019> <0030> endbfrange";
        let more = [(6, "", table.as_bytes().to_vec()), (7, "/DW 500", Vec::new())];
        assert_eq!(text(&file("BT /F1 9 Tf <00010002> Tj 30 0 Td <0012> Tj ET", font, &more)).unwrap(), "TSH 2\n\n");
        // Without the table the codes mean nothing.
        let secret = "<</Type/Font/Subtype/Type0/DescendantFonts[7 0 R]>>";
        assert_eq!(text(&file("BT /F1 9 Tf <00010002> Tj ET", secret, &more)), Err(Refused::NoText));
    }

    #[test]
    fn packed_objects_and_letters() {
        let inside = "8 0 <</Type/Font/Subtype/Type1/Encoding<</Differences[1/T/S/H/space/two/period/one]>>>>";
        let more = [(9, "/Type/ObjStm/N 1/First 4", inside.as_bytes().to_vec())];
        let made = file("BT /F1 9 Tf (\\001\\002\\003\\004\\005\\006\\007) Tj ET", "8 0 R", &more);
        assert_eq!(text(&made).unwrap(), "TSH 2.1\n\n");
        assert_eq!(letters85(b"87cURD]i,\"Ebo80~>"), b"Hello World!");
        assert_eq!(unfilter(&[2, 1, 2, 2, 1, 1, 1, 5, 1], 2), [1, 2, 2, 3, 5, 6]);
    }

    #[test]
    fn says_why_not() {
        assert_eq!(text(b"hello"), Err(Refused::NotOne));
        assert_eq!(text(&file("0 0 10 10 re f", PLAIN, &[])), Err(Refused::NoText));
        let mut locked = file("BT /F1 9 Tf (Secret) Tj ET", PLAIN, &[]);
        locked.extend(b"trailer <</Encrypt 9 0 R>>");
        assert_eq!(text(&locked), Err(Refused::Locked));
    }

    #[test]
    fn a_broken_file_stops_nothing() {
        let whole = file("BT /F1 10 Tf 50 700 Td (Ferritin 28) Tj ET", PLAIN, &[]);
        for end in 0..whole.len() {
            let _ = text(&whole[..end]);
            let mut other = whole.clone();
            other[end] ^= 0x15;
            let _ = text(&other);
        }
        let deep = [b"%PDF-1.4 1 0 obj ".to_vec(), vec![b'['; 100_000]].concat();
        assert_eq!(text(&deep), Err(Refused::NoText));
    }
}
