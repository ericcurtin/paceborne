// SPDX-License-Identifier: Apache-2.0
//! Values from the lines of a laboratory sheet. Whatever can be read in two ways is left out and
//! counted, so that the person types it in from the paper.

use crate::{
    clinic::Found,
    lab,
    record::{Record, What},
};
use chrono::NaiveDate;
use paceborne_words::say;

const NOTE: &str = "From a laboratory sheet.";

#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Word(String),
    Number(f64),
    Range(f64, f64),
    /// "Less than" or "more than" a number.
    Limit(char, f64),
    Unit(String),
    Dash,
    /// A number that has two meanings, such as `5,900` on a sheet without other commas.
    Unclear,
}

/// Which signs stand before the decimals on this sheet.
#[derive(Clone, Copy, Default)]
struct Style {
    comma: bool,
    point: bool,
}

/// The digits before and after the last comma or point.
fn split(text: &str) -> Option<(&str, char, &str)> {
    let at = text.rfind([',', '.'])?;
    let (a, b) = (&text[..at], &text[at + 1..]);
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let whole = a.split([',', '.']).enumerate().all(|(i, p)| digits(p) && (i == 0 || p.len() == 3));
    (whole && digits(b)).then(|| (a, if text.as_bytes()[at] == b',' { ',' } else { '.' }, b))
}

impl Style {
    fn of(text: &str) -> Style {
        let mut style = Style::default();
        for t in text.split(|c: char| c.is_whitespace() || "()[]-–<>".contains(c)) {
            match split(t) {
                Some((_, ',', b)) if b.len() < 3 => style.comma = true,
                Some((_, '.', b)) if b.len() < 3 => style.point = true,
                _ => {}
            }
        }
        style
    }

    /// `Some(None)` is a number that is not clear.
    fn number(self, text: &str) -> Option<Option<f64>> {
        if text.is_empty() || !text.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        if text.bytes().all(|b| b.is_ascii_digit()) {
            return Some(text.parse().ok());
        }
        let (whole, sign, rest) = split(text)?;
        let plain: String = whole.chars().filter(char::is_ascii_digit).collect();
        let decimals = if rest.len() != 3 {
            true
        } else if whole.contains(sign) {
            false
        } else if whole.contains([',', '.']) {
            true
        } else {
            match (sign, self.comma, self.point) {
                (_, true, true) => return Some(None),
                (',', true, _) => true,
                (',', _, true) => false,
                (',', ..) => return Some(None),
                // Nobody measures to a thousandth and finds nothing but zeros.
                (_, false, false) if rest == "000" => return Some(None),
                (_, comma, _) => !comma,
            }
        };
        Some(if decimals { format!("{plain}.{rest}") } else { plain + rest }.parse().ok())
    }
}

const PER: [&str; 21] = [
    "l", "dl", "cl", "ml", "ul", "µl", "nl", "mm3", "min", "h", "hr", "hour", "mol", "mmol", "g", "mg", "kg", "24h",
    "d", "hpf", "100",
];
const ALONE: [&str; 12] = ["%", "fl", "pg", "iu", "u", "sec", "secs", "seconds", "mosm", "mm", "‰", "ratio"];

fn unit(text: &str) -> Option<String> {
    // Two letters look the same: the sign for a millionth and the Greek one.
    let text = text.trim_matches(['(', ')', '[', ']', ',', ';']).replace('μ', "µ");
    let lower = text.to_lowercase();
    let known = ALONE.contains(&lower.as_str())
        || lower.split('/').nth(1).is_some_and(|p| PER.contains(&p.trim_end_matches('.'))) && !lower.contains("//");
    if !known {
        return None;
    }
    // A raised power comes out of the paper as plain digits.
    let bare = text.trim_start_matches(['x', 'X', '×']);
    match bare.split_once('/') {
        Some((ten, per)) if ten.len() > 2 && ten.starts_with("10") && ten.bytes().all(|b| b.is_ascii_digit()) => {
            let power = &ten[2..];
            let round = power.bytes().all(|b| b == b'0');
            Some(if round { text.clone() } else { format!("10^{power}/{per}") })
        }
        Some(_) if bare.starts_with("10") => Some(bare.to_string()),
        _ => Some(text),
    }
}

const FLAGS: [&str; 18] =
    ["h", "l", "hh", "ll", "n", "*", "**", "+", "++", "+++", "--", "↑", "↓", "high", "low", "a", "(h)", "(l)"];

fn pieces(line: &str, style: Style) -> Vec<Piece> {
    let mut raw: Vec<Piece> = Vec::new();
    let words: Vec<&str> = line.split([' ', '\t', '|']).filter(|w| !w.is_empty()).collect();
    let mut i = 0;
    while let Some(word) = words.get(i).copied() {
        i += 1;
        if date(word, true).is_some() || is_time(word) {
            continue;
        }
        let has_value = raw.iter().any(|p| !matches!(p, Piece::Word(_)));
        let next = words.get(i).copied().unwrap_or_default();
        if word.eq_ignore_ascii_case("b") && next.trim_end_matches(':') == "12" {
            raw.push(Piece::Word("B12".into()));
            i += 1;
            continue;
        }
        let bare = word.trim_matches(['(', ')', '[', ']', ':', ';', '*']);
        if matches!(bare, "-" | "–" | "—" | "to") && has_value {
            raw.push(Piece::Dash);
            continue;
        }
        if has_value && FLAGS.contains(&word.to_lowercase().as_str()) {
            continue;
        }
        if has_value && matches!(word, "x" | "X" | "×") && unit(next).is_some() {
            continue;
        }
        if let Some(mut u) = unit(word).filter(|_| has_value) {
            if u.ends_with("1.73") && matches!(next, "m2" | "m²") {
                u += next;
                i += 1;
            }
            raw.push(Piece::Unit(u));
            continue;
        }
        let of = |n: Option<f64>, make: &dyn Fn(f64) -> Piece| n.map_or(Piece::Unclear, make);
        if let Some(n) = style.number(bare) {
            raw.push(of(n, &Piece::Number));
            continue;
        }
        if let Some((a, b)) = bare.split_once(['-', '–', '—']) {
            if let (Some(a), Some(b)) = (style.number(a), style.number(b)) {
                raw.push(a.zip(b).map_or(Piece::Unclear, |(a, b)| Piece::Range(a, b)));
                continue;
            }
        }
        if let Some(sign) = bare.chars().next().filter(|c| "<>≤≥".contains(*c)) {
            let sign = if "<≤".contains(sign) { '<' } else { '>' };
            let mut rest = bare.trim_start_matches(['<', '>', '≤', '≥', '=']);
            if rest.is_empty() {
                rest = next.trim_matches(['(', ')', '[', ']', '=']);
                i += 1;
            }
            if let Some(n) = style.number(rest) {
                raw.push(of(n, &|n| Piece::Limit(sign, n)));
                continue;
            }
        }
        // A number with its unit or percent sign right behind it.
        let end = bare.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(0);
        if let (Some(n), Some(u)) = (style.number(&bare[..end]), unit(&bare[end..])) {
            raw.extend([of(n, &Piece::Number), Piece::Unit(u)]);
            continue;
        }
        raw.push(Piece::Word(word.into()));
    }
    let mut out: Vec<Piece> = Vec::new();
    for p in raw {
        match (&out[..], &p) {
            ([.., Piece::Number(a), Piece::Dash], Piece::Number(b)) => {
                let range = Piece::Range(*a, *b);
                out.truncate(out.len() - 2);
                out.push(range);
            }
            _ => out.push(p),
        }
    }
    out
}

fn is_time(word: &str) -> bool {
    word.split_once(':').is_some_and(|(h, m)| {
        let two = |t: &str| (1..=2).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
        two(h) && two(m.get(..2).unwrap_or(m))
    })
}

/// Words of a sentence about values, not of a name.
const TALK: [&str; 22] = [
    "below",
    "above",
    "under",
    "over",
    "between",
    "less",
    "than",
    "if",
    "is",
    "are",
    "should",
    "target",
    "range",
    "normal",
    "reference",
    "values",
    "from",
    "page",
    "of",
    "risk",
    "years",
    "phone",
];

enum Line {
    Value(Record),
    Unsure,
    Other,
}

fn read_line(line: &str, style: Style) -> Line {
    let pieces = pieces(line, style);
    let start = pieces.iter().position(|p| !matches!(p, Piece::Word(_))).unwrap_or(pieces.len());
    let words: Vec<&str> = pieces[..start]
        .iter()
        .filter_map(|p| match p {
            Piece::Word(w) => Some(w.trim_end_matches(['.', ':', '…', '*'])).filter(|w| !w.is_empty()),
            _ => None,
        })
        .collect();
    let title = words.join(" ");
    let letters = title.chars().filter(|c| c.is_alphabetic()).count();
    let talks = words.iter().any(|w| TALK.contains(&w.to_lowercase().as_str()));
    if letters < 2 || title.chars().count() > 60 || talks {
        return Line::Other;
    }
    let rest = &pieces[start..];
    let unit = rest.iter().position(|p| matches!(p, Piece::Unit(_)));
    let range = rest.iter().find(|p| matches!(p, Piece::Range(..)));
    if !rest.iter().any(|p| matches!(p, Piece::Number(_) | Piece::Range(..) | Piece::Limit(..) | Piece::Unclear)) {
        return Line::Other;
    }
    let known = lab::about(&title).is_some();
    if !known && (unit.is_none() || !rest.iter().skip(1).any(|p| matches!(p, Piece::Range(..) | Piece::Limit(..)))) {
        return Line::Other;
    }
    let before = &rest[..unit.unwrap_or(rest.len())];
    let numbers = before.iter().filter(|p| matches!(p, Piece::Number(_))).count();
    if numbers > 1 || before.contains(&Piece::Unclear) {
        return Line::Unsure;
    }
    let value = rest.iter().position(|p| matches!(p, Piece::Number(_)));
    let limits: Vec<(usize, char, f64)> = rest
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Piece::Limit(s, n) => Some((i, *s, *n)),
            _ => None,
        })
        .collect();
    // A limit in front of everything is the result itself: less than what can be measured.
    let result = limits.first().filter(|l| l.0 == 0 && numbers == 0);
    let (low, high) = match (range, limits.iter().find(|l| result.is_none_or(|r| r.0 != l.0))) {
        (Some(Piece::Range(a, b)), _) if a < b => (Some(*a), Some(*b)),
        (Some(_), _) => return Line::Unsure,
        (None, Some((_, '<', n))) => (None, Some(*n)),
        (None, Some((_, _, n))) => (Some(*n), None),
        (None, None) => (None, None),
    };
    let unit =
        rest.iter().find_map(|p| if let Piece::Unit(u) = p { Some(u.clone()) } else { None }).unwrap_or_default();
    let record = |what: What, note: String| Record {
        id: String::new(),
        title: title.clone(),
        day: None,
        note,
        emergency: false,
        what,
    };
    match (result, value.map(|i| &rest[i])) {
        (Some((_, sign, n)), _) => {
            Line::Value(record(What::Other, say!("Result: {sign} {n} {unit}").trim_end().to_string() + ". " + NOTE))
        }
        (None, Some(Piece::Number(value))) => {
            Line::Value(record(What::Lab { value: *value, unit, low, high }, NOTE.into()))
        }
        // Only a range: the result is a word, or stands somewhere else.
        _ => Line::Unsure,
    }
}

/// Nothing when no line has a value.
pub fn read(text: &str, today: NaiveDate) -> Option<Found> {
    let style = Style::of(text);
    let mut found = Found { is_sheet: true, ..Found::default() };
    for line in text.lines() {
        match read_line(line, style) {
            Line::Value(r) if !found.records.iter().any(|o| o.title == r.title && o.what == r.what) => {
                found.records.push(r)
            }
            Line::Unsure => found.left_out += 1,
            _ => {}
        }
    }
    let day = day_of(text, today);
    found.records = dated(&found.records, day);
    (!found.records.is_empty()).then_some(found)
}

/// The same values on another day. The day is part of what tells them apart.
pub fn dated(records: &[Record], day: Option<NaiveDate>) -> Vec<Record> {
    let on = day.map(|d| d.to_string()).unwrap_or_default();
    let id = |r: &Record| {
        let value = if let What::Lab { value, .. } = r.what { value.to_string() } else { r.note.clone() };
        format!("sheet-{on}-{}-{value}", r.title.to_lowercase())
    };
    records.iter().map(|r| Record { id: id(r), day, ..r.clone() }).collect()
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn date(text: &str, day_first: bool) -> Option<NaiveDate> {
    let text = text.trim_matches([',', ';', '(', ')', ':']);
    let text = text.split_once('T').map_or(text, |t| if t.0.len() == 10 { t.0 } else { text });
    let parts: Vec<&str> = text.split(['-', '.', '/']).collect();
    let [a, b, c] = parts[..] else { return None };
    // `1.5-10` is a range.
    if text.as_bytes().get(a.len()) != text.as_bytes().get(a.len() + 1 + b.len()) {
        return None;
    }
    let number = |t: &str| t.parse::<u32>().ok().filter(|_| t.len() <= 4);
    let year = |t: &str| {
        number(t).filter(|_| matches!(t.len(), 2 | 4)).map(|y| if y < 100 { 2000 + y as i32 } else { y as i32 })
    };
    if a.len() == 4 {
        return NaiveDate::from_ymd_opt(year(a)?, number(b)?, number(c)?);
    }
    let month = MONTHS.iter().position(|m| b.to_lowercase().starts_with(m)).map(|m| m as u32 + 1);
    match month {
        Some(m) => NaiveDate::from_ymd_opt(year(c)?, m, number(a)?),
        None => {
            let (first, second) = (number(a)?, number(b)?);
            let (d, m) = if (day_first || first > 12) && second <= 12 { (first, second) } else { (second, first) };
            NaiveDate::from_ymd_opt(year(c)?, m, d)
        }
    }
}

/// `3 March 2026` and `March 3, 2026` as well.
fn dates(line: &str, day_first: bool) -> Vec<NaiveDate> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let long = words.windows(3).filter_map(|w| {
        let [a, b, c] = [w[0], w[1], w[2]].map(|t| t.trim_matches([',', '.', ':', ';', '(', ')']));
        let a_letter = |t: &str| t.starts_with(char::is_alphabetic);
        let bare = |t: &str| t.trim_end_matches(|c: char| c.is_alphabetic()).to_string();
        match (a_letter(a), a_letter(b)) {
            (false, true) => date(&format!("{}-{b}-{c}", bare(a)), true),
            (true, false) => date(&format!("{}-{a}-{c}", bare(b)), true),
            _ => None,
        }
    });
    words.iter().filter_map(|w| date(w, day_first)).chain(long).collect()
}

/// The day the blood was taken, or else the latest day on the sheet.
fn day_of(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    // Some countries write the month first. A number above twelve gives it away.
    let month_first = text.split_whitespace().any(|w| {
        let p: Vec<u32> = w.split('/').filter_map(|p| p.trim_matches([',', '(', ')']).parse().ok()).collect();
        p.len() == 3 && p[0] <= 12 && (13..=31).contains(&p[1])
    });
    let mut other = None;
    for line in text.lines() {
        let lower = line.to_lowercase();
        if ["birth", "dob", "born"].iter().any(|w| lower.contains(w)) {
            continue;
        }
        let days = dates(line, !month_first).into_iter().filter(|d| *d <= today);
        let taken = ["collect", "taken", "sampl", "drawn", "specimen"].iter().any(|w| lower.contains(w));
        for d in days {
            if taken {
                return Some(d);
            }
            other = other.max(Some(d));
        }
    }
    other
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::date as day;

    fn all(text: &str) -> Vec<(String, String)> {
        let found = read(text, day("2026-12-31")).unwrap_or_default();
        let show = |r: Record| match &r.what {
            What::Lab { value, unit, low, high } => (r.title.clone(), format!("{value} {unit} {low:?} {high:?}")),
            _ => (r.title.clone(), r.note.clone()),
        };
        found.records.into_iter().map(show).collect()
    }

    fn one(line: &str) -> String {
        let mut found = all(line);
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        let (title, text) = found.remove(0);
        format!("{title} = {text}")
    }

    #[test]
    fn the_usual_columns() {
        assert_eq!(one("Haemoglobin 14.2 g/dL 13.0 - 17.5"), "Haemoglobin = 14.2 g/dL Some(13.0) Some(17.5)");
        assert_eq!(one("Ferritin (serum): 28 L 30–400 ng/mL"), "Ferritin (serum) = 28 ng/mL Some(30.0) Some(400.0)");
        assert_eq!(one("CRP ..... 7.1 * mg/L (< 5.0)"), "CRP = 7.1 mg/L None Some(5.0)");
        assert_eq!(one("HDL cholesterol 1.4 mmol/L >1.0"), "HDL cholesterol = 1.4 mmol/L Some(1.0) None");
        assert_eq!(one("Vitamin B 12 512 pg/mL [197-771]"), "Vitamin B12 = 512 pg/mL Some(197.0) Some(771.0)");
        assert_eq!(one("HbA1c 5.4% 4.0-5.6"), "HbA1c = 5.4 % Some(4.0) Some(5.6)");
        assert_eq!(one("eGFR 92 mL/min/1.73 m²"), "eGFR = 92 mL/min/1.73m² None None");
        assert_eq!(one("Leukocytes 5.9 x 109/L 4.0 - 10.0"), "Leukocytes = 5.9 10^9/L Some(4.0) Some(10.0)");
        assert_eq!(one("Lipoprotein (a) 12 mg/dL < 30"), "Lipoprotein (a) = 12 mg/dL None Some(30.0)");
        assert_eq!(one("CRP < 0.5 mg/L < 5.0"), "CRP = Result: < 0.5 mg/L. From a laboratory sheet.");
    }

    #[test]
    fn commas_and_points() {
        assert_eq!(one("Potassium 4,2 mmol/l 3,5 - 5,1"), "Potassium = 4.2 mmol/l Some(3.5) Some(5.1)");
        let both = all("Potassium 4,2 mmol/l\nPlatelets 250.000 /µl 150.000 - 400.000");
        assert_eq!(both[1].1, "250000 /µl Some(150000.0) Some(400000.0)");
        assert_eq!(all("Potassium 4.2 mmol/L\nPlatelets 250,000 /µL")[1].1, "250000 /µL None None");
        assert_eq!(one("TSH 2.105 mIU/L"), "TSH = 2.105 mIU/L None None");
        assert_eq!(all("Platelets 250.000 /µl"), []);
        assert_eq!(one("Uric acid 4 mg/dL 1.5-10"), "Uric acid = 4 mg/dL Some(1.5) Some(10.0)");
    }

    #[test]
    fn what_is_not_clear_is_only_counted() {
        let text = "Ferritin 28 35 ng/mL 30 - 400\nLeukocytes 5,900 /µL\nGlucose negative 4-6 mmol/L\nTSH 2 mIU/L";
        let found = read(text, day("2026-12-31")).unwrap();
        assert_eq!((found.records.len(), found.left_out), (1, 3));
    }

    #[test]
    fn other_lines_are_no_values() {
        for line in [
            "Patient number 1234567",
            "Page 1 of 2",
            "Phone 01 234 5678",
            "HbA1c below 5.7 % is normal",
            "Born 03.04.1985 Age 41",
            "12 High Street 40-42",
            "Ferritin",
            "",
        ] {
            assert_eq!(all(line), [], "{line}");
        }
    }

    #[test]
    fn the_day_of_the_blood() {
        let on = |text: &str| day_of(text, day("2026-12-31")).map(|d| d.to_string()).unwrap_or_default();
        assert_eq!(on("Date of birth 01/02/1985\nCollected: 03/11/2026 08:15\nReported 05/11/2026"), "2026-11-03");
        assert_eq!(on("Collected 11/03/2026\nReported 11/25/2026"), "2026-11-03");
        assert_eq!(on("Printed 7 March 2026"), "2026-03-07");
        assert_eq!(on("Sample taken March 5th, 2026"), "2026-03-05");
        assert_eq!(on("Report 2026-05-01, next 2027-05-01"), "2026-05-01");
        assert_eq!(on("Ferritin 28"), "");
    }

    #[test]
    fn another_day_makes_other_entries() {
        let found = read("Taken 01.05.2026\nTSH 2.1 mIU/L", day("2026-12-31")).unwrap();
        assert_eq!(found.records[0].id, "sheet-2026-05-01-tsh-2.1");
        assert_eq!(dated(&found.records, None)[0].id, "sheet--tsh-2.1");
    }
}
