// SPDX-License-Identifier: Apache-2.0
//! Badges as shapes. The app paints them at any size; there is no picture file.

use crate::What;
use std::f32::consts::{PI, TAU};

/// The part of the palette that a shape takes its colour from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The outer edge, by level.
    Rim,
    /// The face behind the sign.
    Face,
    /// Fine lines on the face.
    Fine,
    /// The sign itself.
    Sign,
}

/// Points lie in a circle of the radius 1 around 0, y down.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A filled outline. It is convex unless `Sign` says otherwise by using lines.
    Fill(Tone, Vec<[f32; 2]>),
    /// Joined points with a width, round at the ends.
    Line(Tone, f32, Vec<[f32; 2]>),
    /// Middle and radius.
    Dot(Tone, [f32; 2], f32),
}

/// Colours for the rim as red, green and blue: clay, copper, steel, gold, mint, violet.
pub const RIMS: [[u8; 3]; 6] =
    [[168, 104, 78], [196, 128, 74], [142, 158, 176], [222, 178, 74], [84, 190, 160], [150, 120, 214]];

pub fn rim(level: usize) -> [u8; 3] {
    RIMS[level.min(RIMS.len() - 1)]
}

fn ring(corners: usize, radius: f32, turn: f32) -> Vec<[f32; 2]> {
    (0..corners).map(|i| on(radius, turn + TAU * i as f32 / corners as f32)).collect()
}

fn on(radius: f32, angle: f32) -> [f32; 2] {
    [radius * angle.sin(), -radius * angle.cos()]
}

/// A badge: more corners and more rays with each level.
pub fn badge(what: What, level: usize) -> Vec<Shape> {
    let corners = 5 + level.min(7);
    let mut out =
        vec![Shape::Fill(Tone::Rim, ring(corners, 1.0, 0.0)), Shape::Fill(Tone::Face, ring(corners, 0.86, 0.0))];
    let rays = 6 * (1 + level.min(5));
    for i in 0..rays {
        let angle = TAU * (i as f32 + 0.5) / rays as f32;
        out.push(Shape::Line(Tone::Fine, 0.02, vec![on(0.62, angle), on(0.72, angle)]));
    }
    out.extend(sign(what));
    out
}

/// The sign in the middle.
pub fn sign(what: What) -> Vec<Shape> {
    let line = |points: &[[f32; 2]]| Shape::Line(Tone::Sign, 0.08, points.to_vec());
    let dot = |x: f32, y: f32, r: f32| Shape::Dot(Tone::Sign, [x, y], r);
    let arc = |middle: [f32; 2], r: f32, from: f32, to: f32| {
        let points = (0..=16).map(|i| {
            let p = on(r, from + (to - from) * i as f32 / 16.0);
            [p[0] + middle[0], p[1] + middle[1]]
        });
        Shape::Line(Tone::Sign, 0.08, points.collect())
    };
    match what {
        // Two soles, one ahead of the other.
        What::Steps => vec![dot(-0.2, -0.02, 0.15), dot(-0.2, 0.3, 0.1), dot(0.2, -0.28, 0.15), dot(0.2, 0.04, 0.1)],
        // A road that narrows.
        What::Distance | What::Meters => vec![
            line(&[[-0.38, 0.4], [-0.1, -0.36]]),
            line(&[[0.38, 0.4], [0.1, -0.36]]),
            line(&[[0.0, 0.36], [0.0, 0.18]]),
            line(&[[0.0, 0.02], [0.0, -0.12]]),
        ],
        What::Floors => {
            vec![line(&[[-0.42, 0.34], [-0.14, 0.34], [-0.14, 0.08], [0.14, 0.08], [0.14, -0.18], [0.42, -0.18]])]
        }
        // A beat.
        What::Active => {
            vec![line(&[[-0.46, 0.04], [-0.2, 0.04], [-0.08, -0.32], [0.1, 0.34], [0.22, 0.04], [0.46, 0.04]])]
        }
        // A flame.
        What::Energy => vec![line(&[
            [0.04, -0.46],
            [0.28, -0.06],
            [0.28, 0.2],
            [0.0, 0.42],
            [-0.28, 0.2],
            [-0.26, -0.04],
            [-0.1, 0.06],
            [0.04, -0.46],
        ])],
        What::Hours | What::Minutes => {
            vec![arc([0.0, 0.0], 0.4, 0.0, TAU), line(&[[0.0, -0.24], [0.0, 0.0], [0.17, 0.12]])]
        }
        // A moon from two arcs.
        What::Sleep => vec![arc([0.0, 0.0], 0.4, 0.3 * PI, 1.95 * PI), arc([0.22, -0.16], 0.27, 0.62 * PI, 1.72 * PI)],
        What::Water => {
            vec![
                line(&[[0.0, -0.44], [-0.2, -0.08]]),
                line(&[[0.0, -0.44], [0.2, -0.08]]),
                arc([0.0, 0.1], 0.27, 0.27 * PI, 1.73 * PI),
            ]
        }
        // Three slow waves.
        What::Calm => [-0.22f32, 0.0, 0.22]
            .iter()
            .map(|y| {
                let points = (0..=20).map(|i| {
                    let x = -0.42 + 0.042 * i as f32;
                    [x, y + 0.07 * (x * 11.0).sin()]
                });
                Shape::Line(Tone::Sign, 0.07, points.collect())
            })
            .collect(),
        // A bar with weights.
        What::Sets => vec![
            line(&[[-0.44, 0.0], [0.44, 0.0]]),
            line(&[[-0.3, -0.26], [-0.3, 0.26]]),
            line(&[[0.3, -0.26], [0.3, 0.26]]),
            line(&[[-0.42, -0.14], [-0.42, 0.14]]),
            line(&[[0.42, -0.14], [0.42, 0.14]]),
        ],
        What::Activities => vec![line(&[[-0.34, 0.04], [-0.1, 0.28], [0.36, -0.26]])],
        What::Ascent => {
            vec![line(&[[-0.46, 0.32], [-0.14, -0.2], [0.04, 0.06], [0.18, -0.12], [0.46, 0.32], [-0.46, 0.32]])]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_stays_on_the_badge() {
        for what in What::ALL {
            for level in [0, 3, 11] {
                let all = badge(what, level);
                assert!(all.len() > 8);
                for shape in &all {
                    let (reach, points) = match shape {
                        Shape::Fill(_, p) => (0.0, p.clone()),
                        Shape::Line(_, w, p) => (w / 2.0, p.clone()),
                        Shape::Dot(_, m, r) => (*r, vec![*m]),
                    };
                    let limit = if matches!(shape, Shape::Fill(..)) { 1.001 } else { 0.8 };
                    assert!(points.iter().all(|p| p[0].hypot(p[1]) + reach <= limit), "{what:?} {shape:?}");
                }
            }
        }
        let signs: Vec<_> = What::ALL.iter().map(|w| format!("{:?}", sign(*w))).collect();
        assert_eq!(
            signs.iter().collect::<std::collections::BTreeSet<_>>().len(),
            What::ALL.len() - 2,
            "two pairs share a sign"
        );
    }
}
