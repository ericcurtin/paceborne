// SPDX-License-Identifier: Apache-2.0
//! What part of the world is on the screen, and how fingers and wheels change it. All numbers on
//! the screen are CSS pixels from the upper left corner.

use crate::tile::{place, world, world_meters, Tile, MAX_ZOOM};
use paceborne_core::{
    geo::{Bounds, Pos},
    units::Units,
};
use serde::{Deserialize, Serialize};

/// The side of a drawn tile on the screen at a whole zoom.
pub const TILE_PX: f64 = 256.0;
pub const MIN_ZOOM: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub center: Pos,
    /// 0 shows the world in one tile of 256 pixels. Any fraction is allowed.
    pub zoom: f64,
    pub width: f64,
    pub height: f64,
}

/// A tile with its place on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub tile: Tile,
    pub left: f64,
    pub top: f64,
    pub side: f64,
}

/// Room at the edges that other things cover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margin {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Margin {
    pub fn all(px: f64) -> Margin {
        Margin { top: px, right: px, bottom: px, left: px }
    }
}

impl Camera {
    pub fn new(center: Pos, zoom: f64, width: f64, height: f64) -> Camera {
        Camera { center, zoom, width: width.max(1.0), height: height.max(1.0) }.kept()
    }

    /// Shows all of the area, no nearer than `max_zoom`.
    pub fn fit(area: Bounds, width: f64, height: f64, margin: Margin, max_zoom: f64) -> Camera {
        let (left, top) = world(Pos::new(area.north, area.west));
        let (right, bottom) = world(Pos::new(area.south, area.east));
        let right = if right < left { right + 1.0 } else { right };
        let room = |all: f64, a: f64, b: f64| (all - a - b).max(16.0);
        let across = room(width, margin.left, margin.right) / (right - left).max(1e-12);
        let down = room(height, margin.top, margin.bottom) / (bottom - top).max(1e-12);
        let zoom = (across.min(down) / TILE_PX).log2().clamp(MIN_ZOOM, max_zoom);
        let px = TILE_PX * zoom.exp2();
        let x = (left + right) / 2.0 + (margin.right - margin.left) / 2.0 / px;
        let y = (top + bottom) / 2.0 + (margin.bottom - margin.top) / 2.0 / px;
        Camera::new(place((x.rem_euclid(1.0), y)), zoom, width, height)
    }

    /// Pixels along the side of the whole world.
    pub fn world_px(&self) -> f64 {
        TILE_PX * self.zoom.exp2()
    }

    pub fn meters_per_px(&self) -> f64 {
        world_meters(self.center.lat) / self.world_px()
    }

    pub fn screen(&self, pos: Pos) -> (f64, f64) {
        let (cx, cy) = world(self.center);
        let (x, y) = world(pos);
        // The shorter way round the world.
        let dx = (x - cx + 0.5).rem_euclid(1.0) - 0.5;
        (self.width / 2.0 + dx * self.world_px(), self.height / 2.0 + (y - cy) * self.world_px())
    }

    pub fn pos_at(&self, x: f64, y: f64) -> Pos {
        let (cx, cy) = world(self.center);
        let wx = cx + (x - self.width / 2.0) / self.world_px();
        let wy = cy + (y - self.height / 2.0) / self.world_px();
        place((wx.rem_euclid(1.0), wy.clamp(0.0, 1.0)))
    }

    /// The area on the screen. Its west is above its east when it lies over the date line.
    pub fn bounds(&self) -> Bounds {
        let (a, b) = (self.pos_at(0.0, self.height), self.pos_at(self.width, 0.0));
        if self.width >= self.world_px() {
            return Bounds { south: a.lat, west: -180.0, north: b.lat, east: 180.0 };
        }
        Bounds { south: a.lat, west: a.lon, north: b.lat, east: b.lon }
    }

    /// The map moves with the finger.
    pub fn pan(&self, dx: f64, dy: f64) -> Camera {
        let center = self.pos_at(self.width / 2.0 - dx, self.height / 2.0 - dy);
        Camera { center, ..*self }.kept()
    }

    /// Zooms while the place at `x`, `y` stays where it is.
    pub fn zoom_at(&self, x: f64, y: f64, by: f64) -> Camera {
        self.hold(self.pos_at(x, y), x, y, self.zoom + by)
    }

    /// Two fingers from their old to their new places. The ground stays under their middle.
    pub fn pinch(&self, from: [(f64, f64); 2], to: [(f64, f64); 2]) -> Camera {
        let middle = |p: [(f64, f64); 2]| ((p[0].0 + p[1].0) / 2.0, (p[0].1 + p[1].1) / 2.0);
        let apart = |p: [(f64, f64); 2]| (p[0].0 - p[1].0).hypot(p[0].1 - p[1].1).max(8.0);
        let (a, b) = (middle(from), middle(to));
        self.hold(self.pos_at(a.0, a.1), b.0, b.1, self.zoom + (apart(to) / apart(from)).log2())
    }

    /// The camera with `pos` at `x`, `y` on the screen.
    pub fn hold(&self, pos: Pos, x: f64, y: f64, zoom: f64) -> Camera {
        let next = Camera { zoom: self.kept_zoom(zoom), ..*self };
        let (wx, wy) = world(pos);
        let center = (
            (wx - (x - self.width / 2.0) / next.world_px()).rem_euclid(1.0),
            wy - (y - self.height / 2.0) / next.world_px(),
        );
        Camera { center: place(center), ..next }.kept()
    }

    /// One turn of a wheel is about 100 to 120. Touch pads send many small steps.
    pub fn wheel(&self, x: f64, y: f64, delta: f64) -> Camera {
        self.zoom_at(x, y, (-delta / 240.0).clamp(-1.0, 1.0))
    }

    /// On the way from one camera to another, for `part` from 0 to 1. The ground moves evenly on
    /// the screen, also when the zoom changes.
    pub fn toward(&self, to: &Camera, part: f64) -> Camera {
        let part = part.clamp(0.0, 1.0);
        let zoom = self.zoom + (to.zoom - self.zoom) * part;
        let (a, b) = (world(self.center), world(to.center));
        let dx = (b.0 - a.0 + 0.5).rem_euclid(1.0) - 0.5;
        let (from, all, now) = ((-self.zoom).exp2(), (-to.zoom).exp2(), (-zoom).exp2());
        let way = if (from - all).abs() < 1e-12 { part } else { (from - now) / (from - all) };
        Camera { center: place(((a.0 + dx * way).rem_euclid(1.0), a.1 + (b.1 - a.1) * way)), zoom, ..*to }.kept()
    }

    /// The zoom of the tiles that fit best.
    pub fn level(&self) -> u8 {
        (self.zoom.round() as u8).clamp(0, MAX_ZOOM)
    }

    /// The tiles on the screen and `around` pixels beyond, those in the middle first.
    pub fn visible(&self, around: f64) -> Vec<Placed> {
        self.visible_to(around, MAX_ZOOM)
    }

    /// The same with none finer than `deepest`. They are larger then.
    pub fn visible_to(&self, around: f64, deepest: u8) -> Vec<Placed> {
        let z = self.level().min(deepest);
        let count = i64::from(1u32 << z);
        let side = self.world_px() / count as f64;
        let (cx, cy) = world(self.center);
        let (left, top) = (cx * self.world_px() - self.width / 2.0, cy * self.world_px() - self.height / 2.0);
        let first = |start: f64| ((start - around) / side).floor() as i64;
        let last = |start: f64, long: f64| ((start + long + around) / side).ceil() as i64;
        let mut out = Vec::new();
        for y in first(top).max(0)..last(top, self.height).min(count) {
            for x in first(left)..last(left, self.width) {
                out.push(Placed {
                    tile: Tile { z, x: x.rem_euclid(count) as u32, y: y as u32 },
                    left: x as f64 * side - left,
                    top: y as f64 * side - top,
                    side,
                });
            }
        }
        let far = |p: &Placed| {
            (p.left + side / 2.0 - self.width / 2.0).powi(2) + (p.top + side / 2.0 - self.height / 2.0).powi(2)
        };
        out.sort_by(|a, b| far(a).total_cmp(&far(b)));
        out
    }

    /// A round length for the scale bar and its pixels, at most `room` wide.
    pub fn scale_bar(&self, room: f64, units: Units) -> (String, f64) {
        const FOOT: f64 = 0.3048;
        const MILE: f64 = 1609.344;
        let most = room * self.meters_per_px();
        let (unit, name) = match units {
            Units::Metric if most >= 1000.0 => (1000.0, "km"),
            Units::Metric => (1.0, "m"),
            Units::Imperial if most >= MILE => (MILE, "mi"),
            Units::Imperial => (FOOT, "ft"),
        };
        let ten = 10f64.powf((most / unit).log10().floor());
        let step = [5.0, 2.0, 1.0].into_iter().find(|s| s * ten * unit <= most).unwrap_or(1.0) * ten;
        (format!("{step} {name}"), step * unit / self.meters_per_px())
    }

    fn kept_zoom(&self, zoom: f64) -> f64 {
        let whole = (self.height / TILE_PX).log2().max(MIN_ZOOM);
        if zoom.is_finite() {
            zoom.clamp(whole, f64::from(MAX_ZOOM))
        } else {
            self.zoom
        }
    }

    /// Never shows anything beyond the poles.
    fn kept(mut self) -> Camera {
        self.zoom = self.kept_zoom(self.zoom);
        let (x, y) = world(self.center);
        let half = (self.height / 2.0 / self.world_px()).min(0.5);
        self.center = place((x, y.clamp(half, 1.0 - half)));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera::new(Pos::new(48.2, 16.37), 14.3, 393.0, 700.0)
    }

    fn near(a: (f64, f64), b: (f64, f64)) {
        assert!((a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4, "{a:?} {b:?}");
    }

    #[test]
    fn screen_and_ground_agree() {
        let c = camera();
        near(c.screen(c.center), (196.5, 350.0));
        for p in [(0.0, 0.0), (393.0, 700.0), (100.0, 612.5)] {
            near(c.screen(c.pos_at(p.0, p.1)), p);
        }
        let (a, b) = (c.pos_at(100.0, 350.0), c.pos_at(200.0, 350.0));
        assert!((a.distance(b) / c.meters_per_px() - 100.0).abs() < 0.1);
    }

    #[test]
    fn fingers_keep_their_ground() {
        let c = camera();
        let under = c.pos_at(80.0, 90.0);
        near(c.zoom_at(80.0, 90.0, 1.7).screen(under), (80.0, 90.0));
        near(c.wheel(80.0, 90.0, 120.0).screen(under), (80.0, 90.0));
        assert!(c.wheel(80.0, 90.0, 120.0).zoom < c.zoom);
        near(c.pan(30.0, -12.0).screen(under), (110.0, 78.0));
        let from = [(100.0, 200.0), (200.0, 300.0)];
        let to = [(80.0, 220.0), (280.0, 420.0)];
        let p = c.pinch(from, to);
        assert!((p.zoom - c.zoom - 1.0).abs() < 1e-9);
        near(p.screen(c.pos_at(100.0, 200.0)), to[0]);
        near(p.screen(c.pos_at(200.0, 300.0)), to[1]);
    }

    #[test]
    fn stays_on_the_world() {
        let c = camera().zoom_at(0.0, 0.0, -30.0);
        assert!(c.world_px() >= c.height - 1e-6);
        assert!(c.pan(0.0, 1e7).pos_at(0.0, 0.0).lat <= crate::tile::MAX_LAT + 1e-6);
        assert_eq!(camera().zoom_at(0.0, 0.0, 30.0).zoom, f64::from(MAX_ZOOM));
        assert_eq!(camera().zoom_at(0.0, 0.0, f64::NAN).zoom, 14.3);
        let edge = Camera::new(Pos::new(0.0, 179.9), 8.0, 800.0, 600.0);
        let b = edge.bounds();
        assert!(b.west > b.east);
        let (x, _) = edge.screen(Pos::new(0.0, -179.9));
        assert!((400.0..800.0).contains(&x));
    }

    #[test]
    fn fits_an_area() {
        let area = Bounds { south: 48.1, west: 16.2, north: 48.3, east: 16.6 };
        let margin = Margin { top: 80.0, right: 20.0, bottom: 200.0, left: 20.0 };
        let c = Camera::fit(area, 393.0, 700.0, margin, 17.0);
        let a = c.screen(Pos::new(area.north, area.west));
        let b = c.screen(Pos::new(area.south, area.east));
        assert!(a.0 >= 19.99 && a.1 >= 79.99 && b.0 <= 373.01 && b.1 <= 500.01, "{a:?} {b:?}");
        assert!((b.0 - a.0 - 353.0).abs() < 0.01 || (b.1 - a.1 - 420.0).abs() < 0.01);
        let dot = Bounds { south: 48.1, west: 16.2, north: 48.1, east: 16.2 };
        assert_eq!(Camera::fit(dot, 393.0, 700.0, Margin::all(20.0), 17.0).zoom, 17.0);
    }

    #[test]
    fn tiles_fill_the_screen() {
        for zoom in [1.6, 5.0, 13.49, 13.51, 17.9] {
            let c = Camera::new(Pos::new(-33.9, 151.2), zoom, 393.0, 700.0);
            let tiles = c.visible(0.0);
            for (x, y) in [(0.5, 0.5), (392.5, 699.5), (200.0, 350.0)] {
                let on = tiles
                    .iter()
                    .filter(|t| (t.left..t.left + t.side).contains(&x) && (t.top..t.top + t.side).contains(&y));
                let on: Vec<_> = on.collect();
                assert_eq!(on.len(), 1);
                assert_eq!(on[0].tile, Tile::at(c.pos_at(x, y), c.level()));
            }
            assert!(tiles.iter().all(|t| (181.0..=363.0).contains(&t.side)));
        }
        // The middle comes first.
        let c = camera();
        assert_eq!(c.visible(0.0)[0].tile, Tile::at(c.center, c.level()));
        assert!(c.visible(256.0).len() > c.visible(0.0).len());
    }

    #[test]
    fn moves_smoothly_between_two_views() {
        let (a, b) = (camera(), Camera::new(Pos::new(48.25, 16.5), 11.0, 393.0, 700.0));
        assert!(a.toward(&b, 0.0).center.distance(a.center) < 0.01);
        assert!(a.toward(&b, 1.0).center.distance(b.center) < 0.01);
        let half = a.toward(&b, 0.5);
        assert!((half.zoom - 12.65).abs() < 1e-9);
    }

    #[test]
    fn scale_bars_are_round() {
        let (text, px) = camera().scale_bar(100.0, Units::Metric);
        assert_eq!(text, "500 m");
        assert!((px * camera().meters_per_px() - 500.0).abs() < 1e-6 && px <= 100.0);
        assert_eq!(camera().scale_bar(100.0, Units::Imperial).0, "1000 ft");
        assert_eq!(camera().zoom_at(0.0, 0.0, -5.0).scale_bar(100.0, Units::Metric).0, "10 km");
    }
}
