// SPDX-License-Identifier: Apache-2.0
//! What a watch said about the rhythm of the heart, and the traces it took. Nothing here judges a
//! rhythm: the words are those of the maker.

use crate::Keep;
use paceborne_formats::noted::{self, Rhythm};
use serde::{Deserialize, Serialize};

/// The watch gave this notice on its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub at_ms: i64,
    pub offset_min: i32,
    pub what: Rhythm,
    pub origin: String,
}

impl Keep for Notice {
    const KIND: &'static str = "rhythm";
    fn id(&self) -> &str {
        &self.id
    }
}

impl Notice {
    pub fn of_file(n: &noted::Notice, offset_min: i32) -> Notice {
        let what = match n.what {
            Rhythm::Irregular => "irregular",
            Rhythm::High => "high",
            Rhythm::Low => "low",
        };
        Notice {
            id: format!("file-{what}-{}-{:x}", n.origin, n.start_ms),
            at_ms: n.start_ms,
            offset_min,
            what: n.what,
            origin: n.origin.clone(),
        }
    }

    pub fn title(&self) -> &'static str {
        match self.what {
            Rhythm::Irregular => "Irregular rhythm",
            Rhythm::High => "High heart rate at rest",
            Rhythm::Low => "Low heart rate",
        }
    }
}

/// A heart trace. `uv` has `hertz` values a second, in microvolts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trace {
    pub id: String,
    pub at_ms: i64,
    pub offset_min: i32,
    /// What the maker wrote about it, in the language of the phone that wrote it.
    pub class: String,
    pub device: String,
    pub hertz: f64,
    pub uv: Vec<i16>,
}

impl Keep for Trace {
    const KIND: &'static str = "trace";
    fn id(&self) -> &str {
        &self.id
    }
}

/// A trace without its values, for the list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Title {
    pub id: String,
    pub at_ms: i64,
    pub offset_min: i32,
    pub class: String,
    pub device: String,
}

impl Keep for Title {
    const KIND: &'static str = Trace::KIND;
    fn id(&self) -> &str {
        &self.id
    }
}

/// Paper runs at 25 mm a second, and one millivolt is 10 mm high.
pub const MM_A_SECOND: f64 = 25.0;
pub const MM_A_MILLIVOLT: f64 = 10.0;
/// The lines of the paper are so far apart.
pub const BOX: f64 = 5.0;

/// The drawing of a trace on the paper that doctors know, cut into pieces of the same length.
#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    /// In millimetres, a whole number of boxes.
    pub width: f64,
    pub height: f64,
    /// The path of each piece.
    pub pieces: Vec<String>,
}

impl Trace {
    pub fn of_file(t: noted::Trace, offset_min: i32) -> Trace {
        Trace {
            id: format!("file-trace-{:x}", t.start_ms),
            at_ms: t.start_ms,
            offset_min,
            class: t.class,
            device: t.device,
            hertz: t.hertz,
            uv: t.uv,
        }
    }

    pub fn seconds(&self) -> f64 {
        self.uv.len() as f64 / self.hertz.max(1.0)
    }

    pub fn paper(&self, seconds: f64) -> Paper {
        let mut sorted = self.uv.clone();
        sorted.sort_unstable();
        let share = |s: f64| sorted.get((sorted.len() as f64 * s) as usize).map_or(0.0, |v| f64::from(*v));
        // One knock against the watch does not make the beats small.
        let (least, most) = (share(0.002), share(0.998));
        let mm = |uv: f64| uv / 1000.0 * MM_A_MILLIVOLT;
        let height = ((mm(most - least) / BOX).ceil() * BOX + 2.0 * BOX).clamp(4.0 * BOX, 12.0 * BOX);
        let middle = (most + least) / 2.0;
        let count = ((seconds * self.hertz) as usize).max(2);
        let pieces = self
            .uv
            // The first value of the next piece belongs to this line too.
            .chunks(count)
            .enumerate()
            .filter(|(_, part)| part.len() > 1)
            .map(|(n, part)| {
                let next = self.uv.get((n + 1) * count);
                let mut path = String::with_capacity(part.len() * 11);
                for (i, v) in part.iter().chain(next).enumerate() {
                    let x = i as f64 / self.hertz * MM_A_SECOND;
                    let y = (height / 2.0 - mm(f64::from(*v) - middle)).clamp(0.0, height);
                    path += &format!("{}{x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' });
                }
                path
            })
            .collect();
        Paper { width: seconds * MM_A_SECOND, height, pieces }
    }
}

/// Said below every notice and trace.
pub const CARE: &str =
    "Paceborne shows what the watch found and does not judge it. A watch can be wrong, and it cannot see a heart \
attack. Show a notice of an irregular rhythm to a doctor soon, even if you feel well. With pain in the chest, short \
breath, fainting, or a weak or numb side, call the emergency number now.";

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(uv: Vec<i16>) -> Trace {
        let t = noted::Trace {
            start_ms: 1_777_624_332_000,
            offset_min: None,
            class: "Sinus Rhythm".into(),
            hertz: 128.0,
            uv,
            device: "Watch".into(),
        };
        Trace::of_file(t, 60)
    }

    #[test]
    fn the_paper_has_whole_boxes_and_all_seconds() {
        let uv = (0..3840).map(|i| if i % 128 == 5 { 1000 } else { 0 }).collect();
        let t = trace(uv);
        assert!((t.seconds() - 30.0).abs() < 1e-9);
        let p = t.paper(5.0);
        assert_eq!((p.pieces.len(), p.width, p.height), (6, 125.0, 20.0));
        // The beat is a millivolt, so ten millimetres above the line.
        assert!(p.pieces[0].starts_with("M0.0 15.0") && p.pieces[0].contains("L1.0 5.0"));
        // The line goes on to the edge.
        assert!(p.pieces[0].contains("L125.0 ") && !p.pieces[5].contains("L125.0 "));
        assert_eq!(p.pieces.iter().map(|p| p.matches('L').count()).sum::<usize>(), 3839);
    }

    #[test]
    fn flat_short_and_wild_traces_are_drawn() {
        assert!(trace(Vec::new()).paper(5.0).pieces.is_empty());
        assert_eq!(trace(vec![0; 3840]).paper(5.0).height, 20.0);
        let wild = (0..3840).map(|i| if i % 2 == 0 { i16::MIN } else { i16::MAX }).collect();
        let p = trace(wild).paper(5.0);
        assert_eq!(p.height, 60.0);
        assert!(!p.pieces[0].contains('-'));
    }

    #[test]
    fn the_list_reads_a_trace_without_its_values() {
        let t = trace(vec![1; 10]);
        let title: Title = serde_json::from_str(&serde_json::to_string(&t).unwrap()).unwrap();
        assert_eq!((title.id, title.class), (t.id, t.class));
    }
}
