// SPDX-License-Identifier: Apache-2.0
//! A body from the front and from the back. The parts that worked are shaded by their sets.

use dioxus::prelude::*;
use paceborne_words::{meant, rsx};

/// Half of a body, 50 wide and 216 tall. The other half is its mirror image.
const OUTLINE: &str = "M50.4 26L45 28L44 36C38 40 30 40 26 46C22 52 21 62 19 76C17 88 13 100 11 112C10 119 15 120 16.5 115C20 104 25 92 28 78L31.5 62C32.5 76 34 84 34 92C32 102 31 112 32 126C33 142 37 152 37 162C36 176 39 190 41 204L35 210C36 213 46 213 47 210L47.5 200C47 188 48 176 47 162C48 148 49.5 134 50.4 117Z";

/// A shape with the names of the parts of the body that it shows.
type Area = (&'static [&'static str], &'static str);

const SHOULDER: &str = "M39 40.5C31 41 26.5 46 25 56C30 56 35.5 50 39.5 44Z";
const UPPER_ARM: &str = "M24.6 58.5C28 58.5 30 57 30.8 60C30 68 28 75 26.8 79C23.5 79 21.6 77 21.6 74Z";
const LOWER_LEG: &str = "M38.5 164C41 162 44 163 46 164.5C47 176 46 190 45.6 202L42 202C39.5 190 37.3 177 38.5 164Z";

const FRONT: &[Area] = &[
    (&["neck"], "M49.3 28L46.4 30L46 37C47 39 48 40 49.3 40Z"),
    (&["shoulders"], SHOULDER),
    (&["chest"], "M49.3 43L41 43C36.5 48 33.4 54 34.4 60C39 66 46 65 49.3 61Z"),
    (&["front of the arms", "arms"], UPPER_ARM),
    (&["belly", "core"], "M49.3 65.5L42.3 67.5C41.3 78 41.3 90 43 100L49.3 109Z"),
    (&["side of the belly", "side of the body", "sides", "core"], "M40.3 67.5L34.6 65C35 75 37 83 36.6 91L41 98C39.6 88 39.4 78 40.3 67.5Z"),
    (&["front of the hips", "hips"], "M36.2 94L41.5 101.5L47.5 111.5C43 113.5 38 112.5 34 107.5C34 102 35 98 36.2 94Z"),
    (&["thighs", "front of the thighs", "legs"], "M33.8 110.5C37 115 43 116.5 48.6 114.5C49 130 47 145 46 156C43 159 40 158 38.6 155C35 142 32.6 124 33.8 110.5Z"),
    (&["ankles", "legs"], LOWER_LEG),
];

const BACK: &[Area] = &[
    (&["neck"], "M49.3 28L46.4 30L46 36L49.3 34.5Z"),
    (&["shoulders", "back of the shoulders"], SHOULDER),
    (
        &["back"],
        "M49.3 37L44.5 39.5C42 41 40.5 42 40 44C38 49 35 53 32.6 57C34 63 34.5 70 36 75C41 80.5 46 82.5 49.3 82.5Z",
    ),
    (&["back"], "M49.3 85C45 84 40 82 36.6 78C37.3 85 37 89 36.6 93C41 95 46 97 49.3 100.5Z"),
    (&["back of the arms", "arms"], UPPER_ARM),
    (&["bottom", "hips"], "M49.3 104C45 98.5 39 96 36 96.5C33.4 104 33.4 112 35 117C40 121 46 120 49.3 117Z"),
    (&["side of the hips"], "M35 96L33 109L36.4 106L38.4 97Z"),
    (
        &["back of the thighs", "back of the legs", "legs"],
        "M34.4 120C40 124 46 123 49 120C49 134 47 146 46 156C43 158 40 157 38.6 155C36 144 34 132 34.4 120Z",
    ),
    (
        &["calves", "back of the legs", "legs"],
        "M38 162C41 160 45 160 46.5 163C47.5 172 46.4 181 44.8 187C42 188.5 40 187 39.5 184C37.5 177 37 169 38 162Z",
    ),
    (&["ankles"], "M41 190L45.6 190L45.6 203L42.4 203Z"),
];

/// From 0 for a part that did nothing to 4 for the one with the most sets.
fn shade(names: &[&str], parts: &[(String, usize)]) -> usize {
    let most = parts.iter().map(|p| p.1).max().unwrap_or(0).max(1);
    let sets = parts.iter().filter(|p| names.contains(&p.0.as_str())).map(|p| p.1).max().unwrap_or(0);
    (sets * 4).div_ceil(most)
}

#[component]
pub fn Body(parts: Vec<(String, usize)>) -> Element {
    let said = parts.iter().map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(", ");
    rsx! {
        svg { class: "body", view_box: "0 0 200 230", role: "img", "aria-label": "Sets for each part of the body: {said}",
            for (side, areas, x) in [("Front", FRONT, 0), (meant("Back (of the body)"), BACK, 100)] {
                g { key: "{side}", transform: "translate({x} 0)",
                    ellipse { class: "body-base", cx: "50", cy: "15", rx: "9.5", ry: "12.5" }
                    for turn in ["", "matrix(-1 0 0 1 100 0)"] {
                        g { key: "{turn}", transform: "{turn}",
                            path { class: "body-base", d: OUTLINE }
                            for (i, (names, d)) in areas.iter().enumerate() {
                                path { key: "{i}", class: "body-part w{shade(names, &parts)}", d: *d }
                            }
                        }
                    }
                    text { x: "50", y: "226", "{side}" }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_that_an_exercise_names_is_on_the_figure() {
        for e in paceborne_gym::moves::all() {
            for part in e.works.split(',').map(|p| p.trim().to_lowercase()) {
                let shown = FRONT.iter().chain(BACK).any(|a| a.0.contains(&part.as_str()));
                let inside = ["heart", "breath", "rest", "posture", "balance"].contains(&part.as_str());
                assert!(shown || inside, "{}: {part}", e.name);
            }
        }
    }

    #[test]
    fn more_sets_are_darker() {
        let parts = [("back".to_string(), 8), ("chest".to_string(), 2), ("belly".to_string(), 1)];
        assert_eq!([&["back"], &["chest"], &["belly"], &["calves"]].map(|n| shade(n, &parts)), [4, 1, 1, 0]);
        assert_eq!(shade(&["back"], &[]), 0);
    }
}
