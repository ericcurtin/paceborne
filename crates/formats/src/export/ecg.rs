// SPDX-License-Identifier: Apache-2.0
//! One heart trace as a table: some lines about it, then one value on each line. The words before the
//! values are in the language of the phone, so they are told apart by what they say.

use crate::{noted::Trace, time};

/// A made trace has more than this. Fewer values are another table.
const FEWEST: usize = 1000;
/// Two minutes at 512 a second. Watches measure 30 seconds.
const MOST: usize = 65_536;
/// Enough to see each beat, and a quarter of what the watch writes.
const HERTZ: f64 = 128.0;

/// `None` when the bytes are something else. The name and the birth date in the file are not taken.
pub fn read(data: &[u8]) -> Option<Trace> {
    let text = std::str::from_utf8(data).ok()?.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    let (mut at, mut class, mut hertz, mut device) = (None, "", None, "");
    let mut factor = 1.0;
    let (mut before, mut after_date) = ("", false);
    let mut first = None;
    for line in lines.by_ref().take(40) {
        let line = line.trim();
        if number(line).is_some() {
            first = Some(line);
            break;
        }
        let Some((name, value)) = line.split_once(',') else { continue };
        let value = value.trim().trim_matches('"');
        if std::mem::take(&mut after_date) || name == "Classification" {
            class = value;
        }
        let low = value.to_lowercase();
        if value.contains(':') && time::iso(value).is_some() {
            at = time::iso(value);
            after_date = true;
        } else if low.contains("hertz") || low.ends_with("hz") {
            hertz = low.split_whitespace().next().and_then(number);
            // The device stands before it.
            device = before;
        } else if value == "mV" {
            factor = 1000.0;
        }
        before = value;
    }
    let (at, hertz) = at.zip(hertz.filter(|h| (50.0..=2000.0).contains(h)))?;
    let all: Vec<f64> = first.into_iter().chain(lines).map_while(number).take(MOST).collect();
    if all.len() < FEWEST || !time::is_sane(at.ms) {
        return None;
    }
    let step = (hertz / HERTZ).round().max(1.0) as usize;
    Some(Trace {
        start_ms: at.ms,
        offset_min: at.offset_min,
        class: class.into(),
        hertz: hertz / step as f64,
        uv: all
            .chunks_exact(step)
            .map(|part| (part.iter().sum::<f64>() / step as f64 * factor).round() as i16)
            .collect(),
        device: device.into(),
    })
}

fn number(text: &str) -> Option<f64> {
    text.trim().trim_matches('"').replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn file(head: &str, count: usize) -> String {
        let values: String = (0..count).map(|i| format!("{}\n", if i % 512 < 4 { 900.4 } else { -12.5 })).collect();
        format!("{head}\n\nLead,Lead I\nUnit,µV\n\n{values}")
    }

    pub const ENGLISH: &str = "Name,Tom Somebody\nDate of Birth,\"Jan 1, 1980\"\nRecorded Date,2026-05-01 10:32:12 +0200\nClassification,Sinus Rhythm\nSymptoms,\nSoftware Version,2.0\nDevice,\"Watch7,3\"\nSample Rate,512 hertz";

    #[test]
    fn reads_a_trace_and_forgets_whose_it_is() {
        let t = read(file(ENGLISH, 15_360).as_bytes()).unwrap();
        assert_eq!((t.class.as_str(), t.device.as_str(), t.hertz), ("Sinus Rhythm", "Watch7,3", 128.0));
        assert_eq!((t.start_ms, t.offset_min), (1_777_624_332_000, Some(120)));
        assert_eq!((t.uv.len(), t.uv[0], t.uv[1], t.uv[128]), (3840, 900, -13, 900));
    }

    #[test]
    fn the_language_of_the_phone_does_not_matter() {
        let head = "Name,Tom\nGeburtsdatum,01.01.1980\nAufgezeichnet am,2026-05-01 10:32:12 +0200\nKlassifizierung,Vorhofflimmern\nSymptome,\nSoftwareversion,2.0\nGerät,\"Watch7,3\"\nAbtastrate,512 Hertz";
        let t = read(file(head, 15_360).replace("900.4", "\"900,4\"").as_bytes()).unwrap();
        assert_eq!((t.class.as_str(), t.device.as_str(), t.uv[0]), ("Vorhofflimmern", "Watch7,3", 900));
    }

    #[test]
    fn other_tables_are_none() {
        assert!(read(b"day,steps\n2026-05-01 10:00:00,512\n").is_none());
        assert!(read(file(ENGLISH, 200).as_bytes()).is_none());
        assert!(read(file(&ENGLISH.replace("512 hertz", ""), 15_360).as_bytes()).is_none());
        assert!(read(&[0xff, 0xfe, 0, 1]).is_none());
    }
}
