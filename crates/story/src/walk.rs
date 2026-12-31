// SPDX-License-Identifier: Apache-2.0
//! The slow story. A part opens for the steps of the day, and never more than one a day after the first.

/// The steps that open a part.
pub const STEPS: f64 = 5_000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Walked<D> {
    /// The day on which each open part opened.
    pub open: Vec<D>,
    /// Steps that are there for the next part.
    pub saved: f64,
}

/// `days` are the steps of each day in order. The first part is open from the start. What somebody
/// walks beyond a part counts for the next day, as far as one part.
pub fn walked<D: Copy>(from: D, days: impl IntoIterator<Item = (D, f64)>, parts: usize) -> Walked<D> {
    let mut w = Walked { open: vec![from], saved: 0.0 };
    for (day, steps) in days {
        if w.open.len() >= parts {
            break;
        }
        w.saved += steps.max(0.0);
        if w.saved >= STEPS {
            w.open.push(day);
            w.saved = (w.saved - STEPS).min(STEPS);
        }
    }
    if w.open.len() >= parts {
        w.saved = 0.0;
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::library;

    fn after(steps: &[f64]) -> (Vec<usize>, f64) {
        let w = walked(1, steps.iter().copied().enumerate().map(|(i, s)| (i + 1, s)), 4);
        (w.open, w.saved)
    }

    #[test]
    fn a_part_a_day_at_most_and_the_rest_is_kept() {
        assert_eq!(after(&[]), (vec![1], 0.0));
        assert_eq!(after(&[3000.0]), (vec![1], 3000.0));
        assert_eq!(after(&[3000.0, 2500.0]), (vec![1, 2], 500.0));
        assert_eq!(after(&[30_000.0]), (vec![1, 1], 5000.0));
        assert_eq!(after(&[30_000.0, 0.0, 4000.0]), (vec![1, 1, 2], 4000.0));
        assert_eq!(after(&[9000.0; 9]), (vec![1, 1, 2, 3], 0.0));
    }

    #[test]
    fn the_parts_are_whole() {
        let parts = &library().walk;
        assert_eq!(parts.len(), 28);
        for p in parts {
            let words = p.text.split_whitespace().count();
            assert!((100..=300).contains(&words), "{}: {words} words", p.id);
            assert!(!p.title.is_empty() && !p.text.contains("  ") && p.text.matches('*').count() % 2 == 0, "{}", p.id);
        }
    }
}
