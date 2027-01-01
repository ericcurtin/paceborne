// SPDX-License-Identifier: Apache-2.0
//! Is a rider a sprinter, an attacker, a climber or made for long efforts? The best power for each
//! kilogram over four lengths of time is held against the best riders of the world in the power
//! profile of Allen and Coggan, Training and Racing with a Power Meter.

/// Name, seconds and watts for a kilogram of the best women and men of the world.
const TOP: [(&str, u32, f64, f64); 4] = [
    ("Sprints", 5, 19.42, 24.04),
    ("Attacks", 60, 9.29, 11.50),
    ("Climbs", 300, 6.61, 7.60),
    ("Long efforts", 1200, 5.69, 6.40),
];
/// An hour is held at this part of the power of 20 minutes.
const HOUR: f64 = 0.95;
/// Shares that differ by less than this are the same.
const EVEN: f64 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    pub name: &'static str,
    pub seconds: u32,
    /// Watts for each kilogram.
    pub rate: f64,
    /// Of the best in the world.
    pub share: f64,
}

/// `male` is 0.0 for women and 1.0 for men. `None` when one of the four times is missing.
pub fn strengths(curve: &[(u32, f64)], kg: f64, male: f64) -> Option<[Strength; 4]> {
    let mut out = [Strength { name: "", seconds: 0, rate: 0.0, share: 0.0 }; 4];
    for (o, (name, seconds, woman, man)) in out.iter_mut().zip(TOP) {
        let watts = curve.iter().find(|c| c.0 == seconds)?.1 * if seconds == 1200 { HOUR } else { 1.0 };
        let rate = watts / kg.max(30.0);
        *o = Strength { name, seconds, rate, share: rate / (woman + (man - woman) * male) };
    }
    Some(out)
}

/// The strongest and the weakest, when they are clearly apart.
pub fn apart(all: &[Strength; 4]) -> Option<(Strength, Strength)> {
    let by = |a: &&Strength, b: &&Strength| a.share.total_cmp(&b.share);
    let (most, least) = (all.iter().max_by(by)?, all.iter().min_by(by)?);
    (most.share - least.share > EVEN).then_some((*most, *least))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_a_rider_is_good_at() {
        let sprinter = [(5, 1200.0), (60, 500.0), (300, 300.0), (1200, 280.0)];
        let all = strengths(&sprinter, 70.0, 1.0).unwrap();
        assert!((all[0].share - 1200.0 / 70.0 / 24.04).abs() < 1e-9);
        assert_eq!(apart(&all).map(|(a, b)| (a.name, b.name)), Some(("Sprints", "Climbs")));
        let woman = strengths(&sprinter, 70.0, 0.0).unwrap();
        assert!(woman[2].share > all[2].share);
        assert_eq!(strengths(&sprinter[1..], 70.0, 1.0), None);
    }

    #[test]
    fn even_riders_have_no_strongest_side() {
        let even = TOP.map(|(_, s, _, man)| (s, man * 30.0 / if s == 1200 { HOUR } else { 1.0 }));
        assert_eq!(apart(&strengths(&even, 60.0, 1.0).unwrap()), None);
    }
}
