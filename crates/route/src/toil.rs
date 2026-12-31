// SPDX-License-Identifier: Apache-2.0
//! How hard a walk is, from its length and climb.
//!
//! The square root of twice the climb in feet times the miles, with the five levels of the United
//! States National Park Service, Shenandoah National Park, "How to Determine Hiking Difficulty".
//!
//! Rough paths add to it. The levels say nothing of the ground, so this part is a rule of our own on
//! top: one level more on paths that the map grades 2 or 3 in `mtb:scale` of OpenStreetMap (large
//! stones, loose ground, steps), and two on those from 4 on (boulders, very steep). Where the map has
//! no grade nothing is added. It knows nothing of the weather or of the walker.

use crate::search::Mix;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Toil {
    Easy,
    Moderate,
    Demanding,
    Hard,
    VeryHard,
}

impl Toil {
    pub fn of(meters: f64, up: f64) -> Toil {
        let value = (up.max(0.0) / 0.3048 * 2.0 * meters.max(0.0) / 1609.344).sqrt();
        match value {
            v if v < 50.0 => Toil::Easy,
            v if v < 100.0 => Toil::Moderate,
            v if v < 150.0 => Toil::Demanding,
            v if v < 200.0 => Toil::Hard,
            _ => Toil::VeryHard,
        }
    }

    /// With the ground of the way.
    pub fn on(self, mix: &Mix) -> Toil {
        const ALL: [Toil; 5] = [Toil::Easy, Toil::Moderate, Toil::Demanding, Toil::Hard, Toil::VeryHard];
        let more = match mix.roughest() {
            Some((4.., _)) => 2,
            Some((2.., _)) => 1,
            _ => 0,
        };
        ALL[(self as usize + more).min(4)]
    }

    pub fn name(self) -> &'static str {
        match self {
            Toil::Easy => "Easy",
            Toil::Moderate => "Moderate",
            Toil::Demanding => "Demanding",
            Toil::Hard => "Hard",
            Toil::VeryHard => "Very hard",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_and_steep_walks_are_harder() {
        // 1000 feet and 4 miles give the root of 8000, about 89.
        assert_eq!(Toil::of(4.0 * 1609.344, 304.8), Toil::Moderate);
        assert_eq!(Toil::of(5000.0, 10.0), Toil::Easy);
        assert_eq!(Toil::of(20_000.0, 1200.0), Toil::VeryHard);
        assert!(Toil::of(12_000.0, 400.0) < Toil::of(12_000.0, 900.0));
    }

    #[test]
    fn rough_paths_are_harder() {
        let mut mix = Mix { meters: 5000.0, ..Mix::default() };
        assert_eq!(Toil::Easy.on(&mix), Toil::Easy);
        mix.graded[1] = 4000.0;
        assert_eq!(Toil::Easy.on(&mix), Toil::Easy);
        mix.graded[2] = 300.0;
        // A few steps over a boulder are no reason.
        mix.graded[5] = 20.0;
        assert_eq!(Toil::Easy.on(&mix), Toil::Moderate);
        mix.graded[4] = 500.0;
        assert_eq!((Toil::Easy.on(&mix), Toil::VeryHard.on(&mix)), (Toil::Demanding, Toil::VeryHard));
    }
}
