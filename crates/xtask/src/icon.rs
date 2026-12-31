// SPDX-License-Identifier: Apache-2.0
//! The app icon as code: a beam of light over a path that climbs to it, and the other symbols that
//! can be chosen. They are drawn from distances to each shape, so every size is sharp.

type P = (f32, f32);

fn segment(p: P, a: P, b: P) -> f32 {
    let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
    let h = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1)).clamp(0.0, 1.0);
    (pa.0 - ba.0 * h).hypot(pa.1 - ba.1 * h)
}

fn rounded_square(p: P, half: f32, radius: f32) -> f32 {
    let q = ((p.0 - 0.5).abs() - half + radius, (p.1 - 0.5).abs() - half + radius);
    q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - radius
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

type Rgb = [f32; 3];

const NIGHT: Rgb = [16.0, 24.0, 38.0];
const DUSK: Rgb = [34.0, 58.0, 84.0];
const PATH: Rgb = [240.0, 244.0, 248.0];
const LAMP: Rgb = [255.0, 176.0, 58.0];

#[derive(Clone, Copy, PartialEq)]
pub enum Art {
    /// A path that climbs to a light.
    Climb,
    /// The sun between two hills.
    Hills,
    /// The lanes of a running track, with somebody on it.
    Track,
}

/// A symbol that can be chosen. The first one is what a new install shows.
pub struct Look {
    pub key: &'static str,
    /// For the page in the app where it is chosen.
    #[allow(dead_code)]
    pub name: &'static str,
    art: Art,
    above: Rgb,
    below: Rgb,
    line: Rgb,
    light: Rgb,
}

pub const LOOKS: [Look; 5] = [
    Look { key: "evening", name: "Evening", art: Art::Climb, above: DUSK, below: NIGHT, line: PATH, light: LAMP },
    Look {
        key: "morning",
        name: "Morning",
        art: Art::Climb,
        above: [253.0, 246.0, 232.0],
        below: [214.0, 230.0, 232.0],
        line: [22.0, 92.0, 82.0],
        light: [240.0, 132.0, 40.0],
    },
    Look {
        key: "hills",
        name: "Hills",
        art: Art::Hills,
        above: [250.0, 214.0, 160.0],
        below: [236.0, 134.0, 92.0],
        line: [24.0, 78.0, 74.0],
        light: [255.0, 246.0, 220.0],
    },
    Look {
        key: "track",
        name: "Track",
        art: Art::Track,
        above: [204.0, 88.0, 62.0],
        below: [166.0, 58.0, 44.0],
        line: [252.0, 238.0, 224.0],
        light: [255.0, 204.0, 84.0],
    },
    Look {
        key: "ink",
        name: "Black and white",
        art: Art::Climb,
        above: [26.0, 26.0, 26.0],
        below: [0.0, 0.0, 0.0],
        line: [255.0, 255.0, 255.0],
        light: [255.0, 255.0, 255.0],
    },
];

/// The path: from the lower left over two bends up to the light.
fn path(t: f32) -> P {
    let ease = t * t * (3.0 - 2.0 * t);
    (0.27 + 0.43 * t, 0.76 - 0.42 * ease - 0.055 * (t * std::f32::consts::TAU * 1.25).sin())
}

fn path_distance(p: P) -> f32 {
    const PARTS: usize = 24;
    (0..PARTS)
        .map(|i| segment(p, path(i as f32 / PARTS as f32), path((i + 1) as f32 / PARTS as f32)))
        .fold(1.0, f32::min)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    /// A rounded square on a clear background.
    Rounded,
    /// A full square, for iOS, which rounds it.
    Full,
    /// A full square whose art fits inside Android's round mask.
    Masked,
}

/// The colour at a place of the art. `cover` says how much of a pixel lies inside a distance.
fn paint(look: &Look, a: P, ground: Rgb, cover: impl Fn(f32) -> f32) -> Rgb {
    let mut c = ground;
    match look.art {
        Art::Climb => {
            let end = path(1.0);
            // The beam opens to the left from the light.
            let (dx, dy) = (end.0 - a.0, a.1 - end.1);
            if dx > 0.0 {
                let spread = (dy + dx * 0.10).abs() / dx.max(1e-3);
                let beam = (1.0 - spread / 0.30).clamp(0.0, 1.0) * (1.0 - dx / 0.95).clamp(0.0, 1.0);
                c = mix(c, look.light, beam * 0.42);
            }
            let lamp = (a.0 - end.0).hypot(a.1 - end.1);
            let glow = (1.0 - lamp / 0.24).clamp(0.0, 1.0);
            c = mix(c, look.light, glow * glow * 0.55);
            c = mix(c, look.line, cover(path_distance(a) - 0.041));
            c = mix(c, look.below, cover(lamp - 0.108));
            mix(c, look.light, cover(lamp - 0.079))
        }
        Art::Hills => {
            let sun = (a.0 - 0.56).hypot(a.1 - 0.42);
            let glow = (1.0 - sun / 0.34).clamp(0.0, 1.0);
            c = mix(c, look.light, glow * glow * 0.6);
            c = mix(c, look.light, cover(sun - 0.125));
            // Each hill is the lower side of a wave.
            let far = 0.56 + 0.085 * (a.0 * 7.0 + 0.5).sin();
            let near = 0.68 + 0.075 * (a.0 * 5.4 + 3.0).sin();
            c = mix(c, mix(look.line, look.above, 0.35), cover((far - a.1) * 0.87));
            mix(c, look.line, cover((near - a.1) * 0.92))
        }
        Art::Track => {
            let middle = segment(a, (0.385, 0.5), (0.615, 0.5));
            for lane in [0.115, 0.185, 0.255] {
                c = mix(c, look.line, cover((middle - lane).abs() - 0.013));
            }
            let runner = (a.0 - 0.615).hypot(a.1 - 0.28);
            c = mix(c, look.below, cover(runner - 0.082));
            mix(c, look.light, cover(runner - 0.058))
        }
    }
}

/// RGBA pixels.
pub fn draw(look: &Look, size: u32, shape: Shape) -> Vec<u8> {
    let px = 1.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let zoom = match shape {
        Shape::Rounded => 1.0,
        Shape::Full => 1.05,
        Shape::Masked => 1.45,
    };
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
            let edge = rounded_square(p, 0.47, 0.22);
            let alpha = if shape == Shape::Rounded { (0.5 - edge / px).clamp(0.0, 1.0) } else { 1.0 };
            let ground = mix(look.above, look.below, (p.1 * 1.05 + p.0 * 0.15).min(1.0));
            let a = ((p.0 - 0.5) * zoom + 0.5, (p.1 - 0.5) * zoom + 0.5);
            let c = paint(look, a, ground, |d| (0.5 - d / (px * zoom)).clamp(0.0, 1.0));
            out.extend(c.map(|v| v.round() as u8));
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}
