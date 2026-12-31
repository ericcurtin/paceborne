// SPDX-License-Identifier: Apache-2.0
//! The app icon as code: a beam of light over a path that climbs to it. It is drawn from distances
//! to each shape, so every size is sharp.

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

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

const NIGHT: [f32; 3] = [16.0, 24.0, 38.0];
const DUSK: [f32; 3] = [34.0, 58.0, 84.0];
const PATH: [f32; 3] = [240.0, 244.0, 248.0];
const LAMP: [f32; 3] = [255.0, 176.0, 58.0];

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

/// RGBA pixels.
pub fn draw(size: u32, shape: Shape) -> Vec<u8> {
    let px = 1.0 / size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    let zoom = match shape {
        Shape::Rounded => 1.0,
        Shape::Full => 1.05,
        Shape::Masked => 1.45,
    };
    let end = path(1.0);
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
            let cover = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
            let alpha = if shape != Shape::Rounded { 1.0 } else { cover(rounded_square(p, 0.47, 0.22)) };
            let mut c = mix(DUSK, NIGHT, (p.1 * 1.05 + p.0 * 0.15).min(1.0));

            let a = ((p.0 - 0.5) * zoom + 0.5, (p.1 - 0.5) * zoom + 0.5);
            let cover = |d: f32| (0.5 - d / (px * zoom)).clamp(0.0, 1.0);
            // The beam opens to the left from the light.
            let (dx, dy) = (end.0 - a.0, a.1 - end.1);
            if dx > 0.0 {
                let spread = (dy + dx * 0.10).abs() / dx.max(1e-3);
                let beam = (1.0 - spread / 0.30).clamp(0.0, 1.0) * (1.0 - dx / 0.95).clamp(0.0, 1.0);
                c = mix(c, LAMP, beam * 0.42);
            }
            let glow = (1.0 - (a.0 - end.0).hypot(a.1 - end.1) / 0.24).clamp(0.0, 1.0);
            c = mix(c, LAMP, glow * glow * 0.55);
            c = mix(c, PATH, cover(path_distance(a) - 0.041));
            let lamp = (a.0 - end.0).hypot(a.1 - end.1);
            c = mix(c, NIGHT, cover(lamp - 0.108));
            c = mix(c, LAMP, cover(lamp - 0.079));

            out.extend(c.map(|v| v.round() as u8));
            out.push((alpha * 255.0).round() as u8);
        }
    }
    out
}
