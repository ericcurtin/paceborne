// SPDX-License-Identifier: Apache-2.0
//! The figure that shows an exercise. The page moves it by itself, without a timer of ours.

use dioxus::prelude::*;
use paceborne_gym::{
    figure::{Joints, Point, Prop, HEAD_RADIUS},
    Exercise,
};
use paceborne_words::rsx;
use std::fmt::Write as _;

/// Points of the picture for one body height.
const SCALE: f32 = 100.0;

fn at(p: Point) -> String {
    format!("{:.1} {:.1}", p.0 * SCALE, -p.1 * SCALE)
}

fn line(points: &[Point]) -> String {
    let mut out = String::new();
    for (i, p) in points.iter().enumerate() {
        let _ = write!(out, "{}{}", if i == 0 { "M" } else { "L" }, at(*p));
    }
    out
}

/// Arm and leg of one side.
fn limbs(j: &Joints, i: usize) -> String {
    line(&[j.shoulder, j.elbow[i], j.hand[i]]) + &line(&[j.hip, j.knee[i], j.ankle[i], j.toe[i]])
}

fn body(j: &Joints) -> String {
    line(&[j.hip, j.waist, j.shoulder])
}

/// Something that stands still: its path, and whether it is filled.
fn thing(e: &Exercise, frames: &[Joints]) -> (String, bool) {
    let first = &frames[0];
    let low = frames.iter().min_by(|a, b| a.hip.1.total_cmp(&b.hip.1)).unwrap_or(first);
    let block = |x: f32, top: f32, wide: f32| {
        let (l, r) = (x - wide / 2.0, x + wide / 2.0);
        (line(&[(l, 0.0), (l, top), (r, top), (r, 0.0)]), false)
    };
    let most = |f: fn(&Joints) -> f32| frames.iter().map(f).fold(f32::MIN, f32::max);
    match e.moving.prop {
        Prop::Wall => {
            let x = frames.iter().flat_map(|j| [j.hip.0, j.shoulder.0]).fold(f32::MAX, f32::min) - 0.06;
            (line(&[(x, 0.0), (x, 1.05)]), false)
        }
        Prop::WallAhead => {
            let x = most(|j| j.hand[0].0) + 0.03;
            (line(&[(x, 0.0), (x, 1.1)]), false)
        }
        Prop::Chair => block(low.hip.0 - 0.04, (low.hip.1 - 0.05).max(0.05), 0.3),
        Prop::Bench => block(first.hand[0].0, (first.hand[0].1 - 0.02).max(0.05), 0.34),
        Prop::Step => {
            let foot = frames.iter().min_by(|a, b| a.toe[0].1.total_cmp(&b.toe[0].1)).unwrap_or(first);
            block((foot.ankle[0].0 + foot.toe[0].0) / 2.0, (foot.toe[0].1 - 0.02).max(0.05), 0.3)
        }
        Prop::Bar if e.moving.front => {
            let y = first.hand[0].1;
            (line(&[(-0.45, y), (0.45, y)]), false)
        }
        Prop::Bar => {
            let (x, y) = first.hand[0];
            (line(&[(x - 0.02, y), (x + 0.02, y)]), true)
        }
        Prop::None | Prop::Mat | Prop::Dumbbells | Prop::Band => (String::new(), false),
    }
}

/// What the hands hold or pull.
fn held(e: &Exercise, j: &Joints, hook: Point) -> String {
    let bell = |p: Point| line(&[(p.0 - 0.045, p.1), (p.0 + 0.045, p.1)]);
    match e.moving.prop {
        Prop::Dumbbells => bell(j.hand[1]) + &bell(j.hand[0]),
        Prop::Band => line(&[j.hand[0], hook]),
        _ => String::new(),
    }
}

#[component]
pub fn Figure(
    exercise: &'static str,
    #[props(default)] mirror: bool,
    #[props(default)] still: bool,
    #[props(default = 220)] height: u32,
) -> Element {
    let Some(e) = paceborne_gym::find(exercise) else { return rsx! {} };
    let whole = e.moving.seconds().max(0.5);
    let count = if still { 2 } else { ((whole / 0.12).ceil() as usize).clamp(8, 60) };
    let frames: Vec<Joints> =
        (0..=count).map(|i| e.moving.at((whole * i as f32 / count as f32).min(whole - 0.001), mirror)).collect();
    let (mut left, mut right, top) = e.moving.frame();
    if mirror {
        (left, right) = (-right, -left);
    }
    let hook = (if mirror { left - 0.3 } else { right + 0.3 }, frames[0].shoulder.1);
    match e.moving.prop {
        Prop::Band if mirror => left -= 0.3,
        Prop::Band => right += 0.3,
        Prop::Chair | Prop::Bench | Prop::Step | Prop::Bar => (left, right) = (left - 0.1, right + 0.1),
        _ => {}
    }
    let (thing, dot) = thing(e, &frames);
    let (x, wide) = ((left - 0.06) * SCALE, (right - left + 0.12) * SCALE);
    let tall = (top + 0.1) * SCALE;
    let view = format!("{x:.0} {:.0} {wide:.0} {:.0}", -(top + 0.04) * SCALE, tall);
    let all = |f: &dyn Fn(&Joints) -> String| frames.iter().map(f).collect::<Vec<_>>().join(";");
    let mid = &frames[count / 2];
    let time = format!("{whole:.2}s");
    let mat = e.moving.prop == Prop::Mat;
    let floor = format!("M{x:.0} 3H{:.0}", x + wide);
    let radius = HEAD_RADIUS * SCALE;
    rsx! {
        div { class: "figure", style: "height:{height}px", role: "img", "aria-label": "{e.name}, shown by a drawn figure",
            if !still {
                svg { class: "moves", view_box: "{view}", "aria-hidden": "true",
                    path { class: if mat { "floor mat" } else { "floor" }, d: "{floor}" }
                    path { class: if dot { "thing dot" } else { "thing" }, d: "{thing}" }
                    path { class: "far", d: limbs(&frames[0], 1), animate { attribute_name: "d", dur: "{time}", repeat_count: "indefinite", values: all(&|j| limbs(j, 1)) } }
                    path { class: "trunk", d: body(&frames[0]), animate { attribute_name: "d", dur: "{time}", repeat_count: "indefinite", values: all(&body) } }
                    circle { class: "skull", r: "{radius}", cx: "{frames[0].head.0 * SCALE:.1}", cy: "{-frames[0].head.1 * SCALE:.1}",
                        animate { attribute_name: "cx", dur: "{time}", repeat_count: "indefinite", values: all(&|j| format!("{:.1}", j.head.0 * SCALE)) }
                        animate { attribute_name: "cy", dur: "{time}", repeat_count: "indefinite", values: all(&|j| format!("{:.1}", -j.head.1 * SCALE)) }
                    }
                    path { class: "near", d: limbs(&frames[0], 0), animate { attribute_name: "d", dur: "{time}", repeat_count: "indefinite", values: all(&|j| limbs(j, 0)) } }
                    if matches!(e.moving.prop, Prop::Dumbbells | Prop::Band) {
                        path { class: if e.moving.prop == Prop::Band { "held band" } else { "held" }, d: held(e, &frames[0], hook), animate { attribute_name: "d", dur: "{time}", repeat_count: "indefinite", values: all(&|j| held(e, j, hook)) } }
                    }
                }
            }
            svg { class: if still { "stays" } else { "stays instead" }, view_box: "{view}", "aria-hidden": "true",
                path { class: if mat { "floor mat" } else { "floor" }, d: "{floor}" }
                path { class: if dot { "thing dot" } else { "thing" }, d: "{thing}" }
                path { class: "far", d: limbs(mid, 1) }
                path { class: "trunk", d: body(mid) }
                circle { class: "skull", r: "{radius}", cx: "{mid.head.0 * SCALE:.1}", cy: "{-mid.head.1 * SCALE:.1}" }
                path { class: "near", d: limbs(mid, 0) }
                path { class: if e.moving.prop == Prop::Band { "held band" } else { "held" }, d: held(e, mid, hook) }
            }
        }
    }
}
