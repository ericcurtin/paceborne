// SPDX-License-Identifier: Apache-2.0
//! A flight along a route over the map with its hills. The ground is drawn column by column from
//! near to far, as games did it before there were graphics chips, so it needs nothing but a
//! processor.

use crate::{
    draw::{Look, Picture},
    maps::Missing,
    style::{Rgb, Theme},
    tile::{cover, cover_count, world, Tile},
    Maps,
};
use paceborne_core::geo::{Bounds, Pos};
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Hills look flat from above, so they are drawn this much higher.
pub const TALLER: f32 = 1.6;
/// The angle that a picture shows from left to right.
const WIDE: f32 = 58.0;
/// Pixels between two heights of the ground.
const CELL: usize = 8;

/// A colour picture, each level half as large as the one before.
struct Level {
    wide: usize,
    high: usize,
    pixels: Vec<[u8; 3]>,
}

/// The map of an area with its heights, ready to fly over. It takes 4 bytes for a pixel.
pub struct Ground {
    /// The place of the upper left corner, and pixels for the whole world.
    left: f64,
    top: f64,
    world: f64,
    /// Metres of one pixel.
    meters: f32,
    levels: Vec<Level>,
    /// In pixels, one for each `CELL` pixels.
    heights: Vec<f32>,
    across: usize,
    theme: Theme,
}

fn rgb(c: Rgb) -> [f32; 3] {
    [(c >> 16) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32]
}

fn blend(a: [f32; 3], b: [f32; 3], part: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * part)
}

fn half(from: &Level) -> Level {
    let (wide, high) = (from.wide.div_ceil(2), from.high.div_ceil(2));
    let at = |x: usize, y: usize| from.pixels[y.min(from.high - 1) * from.wide + x.min(from.wide - 1)];
    let pixels = (0..wide * high)
        .map(|i| {
            let (x, y) = (i % wide * 2, i / wide * 2);
            let four = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
            std::array::from_fn(|c| (four.iter().map(|p| u32::from(p[c])).sum::<u32>() / 4) as u8)
        })
        .collect();
    Level { wide, high, pixels }
}

impl Maps {
    /// Loads and draws the ground of an area, with at most about `tiles` pictures of 256 pixels. 80
    /// are enough for a small screen. What is missing is empty, and flat without heights.
    pub fn ground(&self, area: Bounds, theme: Theme, tiles: u64) -> (Ground, Option<Missing>) {
        const SIDE: usize = 256;
        let z = (6..=16).rev().find(|z| cover_count(area, *z) <= tiles.max(4)).unwrap_or(6);
        let list = cover(area, z);
        // The first is the upper left one, also where the area goes over the end of the world.
        let first = list[0];
        let side = 1u32 << z;
        let spot = |t: &Tile| (((t.x + side - first.x) % side) as usize, (t.y - first.y) as usize);
        let (cols, rows) = list.iter().map(spot).fold((1, 1), |m, s| (m.0.max(s.0 + 1), m.1.max(s.1 + 1)));
        let (wide, high) = (cols * SIDE, rows * SIDE);
        let mut pixels = vec![rgb(theme.palette().land).map(|v| v as u8); wide * high];
        let mut missing = None;
        let look = Look { theme, side: SIDE as u32, hills: true, contours: None, ..Look::default() };
        for t in &list {
            let (picture, why) = self.render(*t, &look);
            missing = missing.or(why);
            let (x, y) = spot(t);
            for (row, line) in picture.pixels.as_chunks::<{ SIDE * 4 }>().0.iter().enumerate() {
                let from = (y * SIDE + row) * wide + x * SIDE;
                for (to, p) in pixels[from..from + SIDE].iter_mut().zip(line.as_chunks::<4>().0.iter()) {
                    *to = [p[0], p[1], p[2]];
                }
            }
        }
        let middle = first.pos(cols as f64 / 2.0, rows as f64 / 2.0);
        let across = wide / CELL + 1;
        let mut lost = false;
        let heights = (0..across * (high / CELL + 1))
            .map(|i| {
                if lost {
                    return 0.0;
                }
                let part = |v: usize| (v * CELL) as f64 / SIDE as f64;
                // The hills on the pictures need the same tiles.
                let height = self.height_from(first.pos(part(i % across), part(i / across)), z.saturating_sub(1));
                lost = height.is_err();
                height.unwrap_or(0.0) as f32
            })
            .collect::<Vec<f32>>();
        let (left, top, span) = first.square();
        let world = SIDE as f64 / span;
        let meters = (crate::tile::world_meters(middle.lat) / world) as f32;
        let heights =
            if lost { vec![0.0; heights.len()] } else { heights.iter().map(|h| h * TALLER / meters).collect() };
        let mut levels = vec![Level { wide, high, pixels }];
        while levels[levels.len() - 1].wide > 8 && levels[levels.len() - 1].high > 8 {
            levels.push(half(&levels[levels.len() - 1]));
        }
        (Ground { left: left * world, top: top * world, world, meters, levels, heights, across, theme }, missing)
    }
}

/// Where somebody looks from, in pixels of the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Eye {
    x: f32,
    y: f32,
    up: f32,
    /// The direction of the look on the ground, and how far down the middle of the picture lies
    /// at one pixel ahead.
    dir: (f32, f32),
    down: f32,
}

/// A look at one place from the side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slant {
    pub middle: Pos,
    /// Degrees clockwise from north.
    pub heading: f64,
    /// Degrees that the look goes down, within `DOWN`.
    pub down: f64,
    /// Metres from the eye to the place.
    pub back: f64,
}

/// Flatter, and the hills hide each other. Steeper, and they are drawn out of shape.
pub const DOWN: std::ops::RangeInclusive<f64> = 12.0..=52.0;

/// The picture before the lines are drawn on it, and all that places them.
struct Shot {
    eye: Eye,
    focal: f32,
    horizon: f32,
    far: f32,
    wide: usize,
    depth: Vec<f32>,
    pixels: Pixmap,
}

/// The way of the camera along a route.
pub struct Flight {
    /// Places with metres from the start.
    line: Vec<(Pos, f64)>,
}

impl Flight {
    /// Nothing for a line without a length.
    pub fn new(line: &[Pos]) -> Option<Flight> {
        let mut dist = 0.0;
        let mut out: Vec<(Pos, f64)> = Vec::with_capacity(line.len());
        for p in line {
            dist += out.last().map_or(0.0, |l| l.0.distance(*p));
            out.push((*p, dist));
        }
        (dist > 1.0).then_some(Flight { line: out })
    }

    pub fn meters(&self) -> f64 {
        self.line[self.line.len() - 1].1
    }

    /// The area whose ground is needed.
    pub fn area(&self) -> Bounds {
        let all = Bounds::of(self.line.iter().map(|l| l.0)).unwrap_or(Bounds {
            south: 0.0,
            west: 0.0,
            north: 0.0,
            east: 0.0,
        });
        crate::tile::grow(all, self.back() * 2.2)
    }

    /// Seconds that suit the length: half a minute for a short run, up to a minute and a half.
    pub fn seconds(&self) -> f64 {
        (25.0 + self.meters() / 700.0).min(90.0)
    }

    /// Metres from the camera to the place that it looks at.
    fn back(&self) -> f64 {
        (self.meters() * 0.13).clamp(450.0, 4000.0)
    }

    fn at(&self, dist: f64) -> Pos {
        let i = self.line.partition_point(|l| l.1 < dist).clamp(1, self.line.len() - 1);
        let (a, b) = (self.line[i - 1], self.line[i]);
        let part = if b.1 > a.1 { ((dist - a.1) / (b.1 - a.1)).clamp(0.0, 1.0) } else { 0.0 };
        crate::tile::between(a.0, b.0, part)
    }

    /// The middle of the way around a place, so that the camera does not follow each corner.
    fn mean(&self, dist: f64, around: f64) -> Pos {
        let first = self.line[0].0;
        let (mut x, mut y) = (0.0, 0.0);
        for i in -6..=6 {
            let p = self.at((dist + around * f64::from(i) / 6.0).clamp(0.0, self.meters())).flat(first);
            (x, y) = (x + p.0 / 13.0, y + p.1 / 13.0);
        }
        Pos::from_flat(first, (x, y))
    }

    /// The direction of the look: along the way, turning slowly.
    fn heading(&self, dist: f64) -> f64 {
        let wide = (self.meters() * 0.07).clamp(120.0, 1500.0);
        let (mut x, mut y) = (0.0, 0.0);
        for i in -8..=8 {
            let d = dist + wide * f64::from(i) / 4.0;
            let (a, b) = (self.mean(d - wide, wide / 2.0), self.mean(d + wide, wide / 2.0));
            let step = b.flat(a);
            (x, y) = (x + step.0, y + step.1);
        }
        // A way that comes back to itself may have no direction.
        if x.hypot(y) < 1.0 {
            0.0
        } else {
            x.atan2(y).to_degrees()
        }
    }
}

impl Ground {
    fn spot(&self, pos: Pos) -> (f32, f32) {
        let (x, y) = world(pos);
        let x = (x * self.world - self.left).rem_euclid(self.world);
        (x as f32, (y * self.world - self.top) as f32)
    }

    /// The height in pixels. Outside of the area it is that of the edge.
    fn height(&self, x: f32, y: f32) -> f32 {
        let rows = self.heights.len() / self.across;
        let (px, py) = (x / CELL as f32, y / CELL as f32);
        let (px, py) = (px.clamp(0.0, (self.across - 1) as f32), py.clamp(0.0, (rows - 1) as f32));
        let (x0, y0) = (px as usize, py as usize);
        let (x1, y1) = ((x0 + 1).min(self.across - 1), (y0 + 1).min(rows - 1));
        let (fx, fy) = (px.fract(), py.fract());
        let at = |x: usize, y: usize| self.heights[y * self.across + x];
        (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
    }

    /// The colour at a place, from the level whose pixels are about `size` wide.
    fn color(&self, x: f32, y: f32, size: f32) -> Option<[f32; 3]> {
        let n = (size.max(1.0).log2().round() as usize).min(self.levels.len() - 1);
        let level = &self.levels[n];
        let scale = 1.0 / (1u32 << n) as f32;
        if x < 0.0 || y < 0.0 || x >= self.levels[0].wide as f32 || y >= self.levels[0].high as f32 {
            return None;
        }
        let (px, py) = ((x * scale - 0.5).max(0.0), (y * scale - 0.5).max(0.0));
        let (x0, y0) = ((px as usize).min(level.wide - 1), (py as usize).min(level.high - 1));
        let (x1, y1) = ((x0 + 1).min(level.wide - 1), (y0 + 1).min(level.high - 1));
        let at = |x: usize, y: usize| level.pixels[y * level.wide + x].map(f32::from);
        let upper = blend(at(x0, y0), at(x1, y0), px.fract());
        Some(blend(upper, blend(at(x0, y1), at(x1, y1), px.fract()), py.fract()))
    }

    fn eye(&self, flight: &Flight, dist: f64) -> Eye {
        let look = flight.mean(dist, (flight.meters() * 0.02).clamp(25.0, 400.0));
        let heading = flight.heading(dist);
        let (x, y) = self.spot(look);
        let back = flight.back() as f32 / self.meters;
        let dir = ((heading.to_radians().sin()) as f32, -(heading.to_radians().cos()) as f32);
        let (ex, ey) = (x - dir.0 * back, y - dir.1 * back);
        // Never below a hill behind.
        let up = (self.height(x, y) + back * 0.62).max(self.height(ex, ey) + back * 0.2);
        Eye { x: ex, y: ey, up, dir, down: (up - self.height(x, y)) / back }
    }

    fn beside(&self, slant: &Slant) -> Eye {
        let down = slant.down.clamp(*DOWN.start(), *DOWN.end()).to_radians();
        let (x, y) = self.spot(slant.middle);
        let slope = slant.back.max(50.0) as f32 / self.meters;
        let back = slope * down.cos() as f32;
        let heading = slant.heading.to_radians();
        let dir = (heading.sin() as f32, -heading.cos() as f32);
        let (ex, ey) = (x - dir.0 * back, y - dir.1 * back);
        let up = (self.height(x, y) + slope * down.sin() as f32).max(self.height(ex, ey) + back * 0.06);
        Eye { x: ex, y: ey, up, dir, down: (up - self.height(x, y)) / back }
    }

    /// The highest and the lowest place with their metres. Nothing without heights.
    pub fn range(&self) -> Option<[(Pos, f64); 2]> {
        let order = |a: &usize, b: &usize| self.heights[*a].total_cmp(&self.heights[*b]);
        let all = 0..self.heights.len();
        let (high, low) = (all.clone().max_by(order)?, all.min_by(order)?);
        let of = |i: usize| {
            let at = |v: usize, from: f64| ((v * CELL) as f64 + from) / self.world;
            let pos = crate::tile::place((at(i % self.across, self.left), at(i / self.across, self.top)));
            (pos, f64::from(self.heights[i] * self.meters / TALLER))
        };
        (self.heights[high] != self.heights[low]).then(|| [of(high), of(low)])
    }

    /// The ground from the side, with a dot on each of the places.
    pub fn view(&self, slant: &Slant, places: &[Pos], wide: u32, high: u32) -> Picture {
        let eye = self.beside(slant);
        let far = (slant.back as f32 / self.meters) * 1.5 + (self.levels[0].wide as f32) * 0.6;
        let Some(mut shot) = self.shoot(eye, far, wide, high) else { return nothing() };
        let casing = self.casing();
        let dot = shot.wide as f32 / 400.0;
        for p in places {
            if let Some((x, y, _)) = self.project(&shot, *p) {
                stroke(&mut shot.pixels, (x, y), (x, y), 14.0 * dot, casing);
                stroke(&mut shot.pixels, (x, y), (x, y), 9.0 * dot, 0xf2a33a);
            }
        }
        shot.picture()
    }

    fn casing(&self) -> Rgb {
        if self.theme == Theme::Light {
            0xffffff
        } else {
            0x0e1217
        }
    }

    /// The ground as one sees it, up to `far` pixels of the ground away.
    fn shoot(&self, eye: Eye, far: f32, wide: u32, high: u32) -> Option<Shot> {
        let (w, h) = (wide.clamp(16, 4096) as usize, high.clamp(16, 4096) as usize);
        let focal = w as f32 / 2.0 / (WIDE.to_radians() / 2.0).tan();
        // The place that is looked at lies a little below the middle.
        let horizon = h as f32 * 0.56 - eye.down * focal;
        let palette = self.theme.palette();
        let sky = match self.theme {
            Theme::Light => [rgb(0xcfe0ea), rgb(0xf6f5f2)],
            Theme::Dark => [rgb(0x0a0d12), rgb(0x1a222c)],
        };
        let mut colors = vec![[0f32; 3]; w * h];
        for (y, row) in colors.chunks_exact_mut(w).enumerate() {
            let part = (y as f32 / horizon.max(h as f32 * 0.2)).clamp(0.0, 1.0);
            row.fill(blend(sky[0], sky[1], part));
        }
        let mut depth = vec![f32::INFINITY; w * h];
        for x in 0..w {
            let side = (x as f32 + 0.5 - w as f32 / 2.0) / focal;
            let dir = (eye.dir.0 - eye.dir.1 * side, eye.dir.1 + eye.dir.0 * side);
            let mut z = (eye.up * 0.05).max(1.0);
            let mut below = h;
            while z < far && below > 0 {
                let (px, py) = (eye.x + dir.0 * z, eye.y + dir.1 * z);
                let ground = self.height(px, py);
                let row = horizon + (eye.up - ground) / z * focal;
                if row < below as f32 {
                    let top = row.max(0.0) as usize;
                    let color = self.color(px, py, z / focal).unwrap_or(rgb(palette.land));
                    let haze = ((z / far - 0.45) / 0.55).clamp(0.0, 1.0);
                    let color = blend(color, sky[1], haze * haze * (3.0 - 2.0 * haze));
                    for y in top..below {
                        colors[y * w + x] = color;
                        depth[y * w + x] = z;
                    }
                    below = top;
                }
                // About one row of the picture for each step.
                z += (z * z / ((eye.up - ground).abs().max(1.0) * focal)).clamp(0.3, far / 200.0);
            }
        }
        let mut pixels = Pixmap::new(w as u32, h as u32)?;
        for (to, c) in pixels.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(&colors) {
            to.copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
        Some(Shot { eye, focal, horizon, far, wide: w, depth, pixels })
    }

    /// Where a place is in the picture and how far, if no hill is before it.
    fn project(&self, shot: &Shot, p: Pos) -> Option<(f32, f32, f32)> {
        let (eye, w, h) = (shot.eye, shot.wide, shot.depth.len() / shot.wide);
        let (x, y) = self.spot(p);
        let (dx, dy) = (x - eye.x, y - eye.y);
        let z = dx * eye.dir.0 + dy * eye.dir.1;
        if z < 1.0 || z > shot.far {
            return None;
        }
        let sx = w as f32 / 2.0 + (dy * eye.dir.0 - dx * eye.dir.1) / z * shot.focal;
        let sy = shot.horizon + (eye.up - self.height(x, y)) / z * shot.focal;
        let seen = (sx as usize) < w && (sy as usize) < h && sx >= 0.0 && sy >= 0.0;
        let hidden = seen && shot.depth[sy as usize * w + sx as usize] < z * 0.97 - 2.0;
        (!hidden && sx.abs() < 2.0 * w as f32 + 500.0 && sy < 2.0 * h as f32).then_some((sx, sy, z))
    }

    /// The picture after some part of the flight, 0 to 1, with the route and the place on it.
    pub fn frame(&self, flight: &Flight, part: f64, wide: u32, high: u32) -> Picture {
        let dist = part.clamp(0.0, 1.0) * flight.meters();
        let far = flight.back() as f32 / self.meters * 5.0;
        let Some(mut shot) = self.shoot(self.eye(flight, dist), far, wide, high) else { return nothing() };
        let w = shot.wide;
        let near = flight.back() as f32 / self.meters * 1.1;
        let size = |z: f32| w as f32 / 400.0 * (near / z).clamp(0.35, 1.8);
        let step = (flight.meters() / 3000.0).clamp(4.0, 60.0);
        let count = (flight.meters() / step).ceil() as usize;
        let spots: Vec<_> =
            (0..=count).map(|i| (i as f64 * step, self.project(&shot, flight.at(i as f64 * step)))).collect();
        let here = self.project(&shot, flight.at(dist));
        let (casing, soft) = (self.casing(), self.theme.palette().soft_ink);
        let mut line = |a: (f32, f32, f32), b: (f32, f32, f32), width: f32, color: Rgb| {
            stroke(&mut shot.pixels, (a.0, a.1), (b.0, b.1), width * size((a.2 + b.2) / 2.0), color);
        };
        for (width, color) in [(6.5, casing), (4.0, 0xf2a33a)] {
            for s in spots.windows(2) {
                if let (Some(a), Some(b)) = (s[0].1, s[1].1) {
                    // What is still to come is grey.
                    let color = if color != casing && s[0].0 > dist { soft } else { color };
                    line(a, b, width, color);
                }
            }
        }
        if let Some(p) = here {
            line(p, p, 17.0, casing);
            line(p, p, 12.0, 0xf2a33a);
        }
        shot.picture()
    }
}

impl Shot {
    fn picture(self) -> Picture {
        let high = self.depth.len() / self.wide;
        Picture { wide: self.wide as u32, side: high as u32, pixels: self.pixels.take(), opaque: true }
    }
}

fn nothing() -> Picture {
    Picture { wide: 0, side: 0, pixels: vec![], opaque: true }
}

fn stroke(pixels: &mut Pixmap, a: (f32, f32), b: (f32, f32), width: f32, color: Rgb) {
    let mut path = PathBuilder::new();
    path.move_to(a.0, a.1);
    path.line_to(b.0, b.1);
    let [red, green, blue] = rgb(color).map(|v| v / 255.0);
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(Color::from_rgba(red, green, blue, 1.0).unwrap_or(Color::BLACK));
    let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    if let Some(path) = path.finish() {
        pixels.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::tests::maps;

    const HOME: Pos = Pos { lat: 47.0, lon: 8.0 };

    fn round() -> Vec<Pos> {
        (0..=60).map(|i| HOME.moved(f64::from(i) * 6.0, 600.0)).collect()
    }

    #[test]
    fn flies_along_a_route() {
        let (_, maps) = maps(true);
        let flight = Flight::new(&round()).unwrap();
        assert!((flight.meters() - 3769.0).abs() < 10.0);
        let (ground, missing) = maps.ground(flight.area(), Theme::Light, 40);
        assert_eq!(missing, None);
        let frames: Vec<Picture> = [0.0, 0.3, 1.0].iter().map(|p| ground.frame(&flight, *p, 200, 120)).collect();
        for f in &frames {
            assert_eq!((f.wide, f.side, f.pixels.len()), (200, 120, 200 * 120 * 4));
            // The route is there, and so is its place below the middle.
            let lamp = f
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 220 && (130..190).contains(&p[1]) && p[2] < 110)
                .count();
            assert!(lamp > 8, "{lamp}");
        }
        assert_ne!(frames[0], frames[1]);
        assert!(frames[0].png().starts_with(b"\x89PNG"));
    }

    #[test]
    fn turns_slowly() {
        let flight = Flight::new(&round()).unwrap();
        let step = flight.meters() / 500.0;
        for i in 20..480 {
            let (a, b) = (flight.heading(f64::from(i) * step), flight.heading(f64::from(i + 1) * step));
            let turn = (b - a + 540.0).rem_euclid(360.0) - 180.0;
            assert!(turn.abs() < 4.0, "{i}: {a} {b}");
        }
        assert!(Flight::new(&[HOME, HOME]).is_none() && Flight::new(&[]).is_none());
    }

    #[test]
    fn looks_from_the_side() {
        let (_, maps) = maps(true);
        let area =
            crate::tile::grow(Bounds { south: HOME.lat, west: HOME.lon, north: HOME.lat, east: HOME.lon }, 2000.0);
        let (ground, missing) = maps.ground(area, Theme::Light, 40);
        assert_eq!(missing, None);
        let slant = Slant { middle: HOME, heading: 0.0, down: 35.0, back: 2500.0 };
        let eye = ground.beside(&slant);
        assert!((eye.down - 35f32.to_radians().tan()).abs() < 0.1, "{}", eye.down);
        let shot = ground.shoot(eye, 3000.0, 200, 120).unwrap();
        let (x, y, _) = ground.project(&shot, HOME).unwrap();
        assert!((x - 100.0).abs() < 1.0 && (55.0..80.0).contains(&y), "{x} {y}");
        let one = ground.view(&slant, &[HOME], 200, 120);
        assert_eq!((one.wide, one.side), (200, 120));
        assert_ne!(one, ground.view(&Slant { heading: 90.0, ..slant }, &[HOME], 200, 120));
        let [high, low] = ground.range().unwrap();
        assert!(high.1 > low.1);
        let there = maps.height(high.0).unwrap();
        assert!((there - high.1).abs() < 5.0, "{there} {}", high.1);
    }

    #[test]
    fn a_place_is_where_it_looks() {
        let (_, maps) = maps(false);
        let flight = Flight::new(&[HOME, HOME.moved(90.0, 3000.0)]).unwrap();
        let (ground, missing) = maps.ground(flight.area(), Theme::Dark, 40);
        assert!(missing.is_some());
        let eye = ground.eye(&flight, 1500.0);
        assert!((eye.dir.0 - 1.0).abs() < 0.01 && eye.dir.1.abs() < 0.01);
        assert!(eye.x < ground.spot(HOME.moved(90.0, 1500.0)).0 && eye.up > 0.0);
    }
}
