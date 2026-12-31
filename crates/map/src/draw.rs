// SPDX-License-Identifier: Apache-2.0
//! Draws one tile. Text is not drawn here, see `labels`.

use crate::{
    features::{Border, Features, Ground, Pt, Road, Surface, Way, SIDE},
    relief::{Relief, CELLS},
    style::{width, Kind, Palette, Rgb, Theme, FACING, STEEP},
    tile::Tile,
};
use paceborne_core::units::Units;
use std::{collections::BTreeMap, ops::Range};
use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke, StrokeDash,
    Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub theme: Theme,
    /// Pixels along one side of the picture.
    pub side: u32,
    /// Hills are shaded where heights are known.
    pub hills: bool,
    /// Contour lines, in steps that suit metres or feet.
    pub contours: Option<Units>,
    pub kind: Kind,
}

impl Default for Look {
    fn default() -> Look {
        Look { theme: Theme::Light, side: 512, hills: true, contours: Some(Units::Metric), kind: Kind::Street }
    }
}

/// Red, green, blue and alpha for each pixel. The colours are multiplied by the alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub wide: u32,
    /// Its height, for tiles the same.
    pub side: u32,
    pub pixels: Vec<u8>,
    pub opaque: bool,
}

impl Picture {
    /// A file without any packing, for pictures that follow each other quickly.
    pub fn bmp(&self) -> Vec<u8> {
        const HEAD: usize = 54;
        let (wide, high) = (self.wide as usize, self.side as usize);
        let row = (wide * 3).next_multiple_of(4);
        let size = HEAD + row * high;
        let mut out = Vec::with_capacity(size);
        out.extend(b"BM");
        for v in [size as u32, 0, HEAD as u32, 40, self.wide, self.side, 1 | 24 << 16, 0, (row * high) as u32] {
            out.extend(v.to_le_bytes());
        }
        out.resize(HEAD, 0);
        // The last row comes first, and blue before red.
        for line in self.pixels.chunks_exact((wide * 4).max(1)).rev() {
            let end = out.len() + row;
            out.extend(line.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]));
            out.resize(end, 0);
        }
        out
    }

    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() / 8);
        let mut encoder = png::Encoder::new(&mut out, self.wide, self.side);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let data: Vec<u8> = if self.opaque {
            encoder.set_color(png::ColorType::Rgb);
            self.pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()
        } else {
            encoder.set_color(png::ColorType::Rgba);
            let plain = |v: u8, a: u8| (u16::from(v) * 255 / u16::from(a.max(1))).min(255) as u8;
            self.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [plain(p[0], p[3]), plain(p[1], p[3]), plain(p[2], p[3]), p[3]])
                .collect()
        };
        // Writing to memory does not fail.
        if let Ok(mut writer) = encoder.write_header() {
            let _ = writer.write_image_data(&data);
        }
        out
    }
}

/// Metres between contour lines at a zoom, and how many lines make one strong line.
pub fn contour_step(zoom: u8, units: Units) -> Option<(f32, i32)> {
    let step = match (units, zoom) {
        (_, 0..=11) => return None,
        (Units::Metric, 12) => 100.0,
        (Units::Metric, 13) => 50.0,
        (Units::Metric, 14) => 20.0,
        (Units::Metric, _) => 10.0,
        (Units::Imperial, 12) => 400.0 * 0.3048,
        (Units::Imperial, 13) => 200.0 * 0.3048,
        (Units::Imperial, 14) => 100.0 * 0.3048,
        (Units::Imperial, _) => 40.0 * 0.3048,
    };
    Some((step, 5))
}

/// How much of the ways shows over a photo, of 256.
const OVER_PHOTO: u16 = 160;

/// Draws `tile` from the vector tiles that cover it: one at the same or a lower zoom, or several
/// at a higher one.
pub fn draw(tile: Tile, data: &[(Tile, &Features)], relief: Option<&Relief>, look: &Look) -> Picture {
    let side = look.side.clamp(64, 2048);
    let Some(pixels) = Pixmap::new(side, side) else {
        return Picture { wide: 0, side: 0, pixels: vec![], opaque: true };
    };
    let mut pen = Pen {
        pixels,
        palette: look.theme.palette(),
        theme: look.theme,
        kind: look.kind,
        side: side as f32,
        scale: side as f32 / 256.0,
        zoom: f32::from(tile.z),
        data: data.iter().map(|(at, f)| (Fit::new(tile, *at, side as f32), *f)).collect(),
    };
    if look.kind == Kind::Photo {
        pen.palette = Theme::Light.palette();
        pen.theme = Theme::Light;
        [Deck::Below, Deck::Ground, Deck::Above].into_iter().for_each(|d| pen.roads(d));
        let mut pixels = pen.pixels.take();
        pixels.iter_mut().for_each(|p| *p = (u16::from(*p) * OVER_PHOTO / 256) as u8);
        return Picture { wide: side, side, pixels, opaque: false };
    }
    pen.pixels.fill(color(look.kind.over(pen.palette.land, look.theme), 1.0));
    pen.grounds(|g| g < Ground::Water);
    if let Some(relief) = relief {
        if look.hills {
            shade(&mut pen.pixels, &relief.shade(tile.z), pen.palette, look.theme);
        }
        if matches!(look.kind, Kind::Steep | Kind::Facing) {
            slopes(&mut pen.pixels, &relief.slopes(), look.kind);
        }
        if let Some((step, strong)) = look.contours.and_then(|u| contour_step(tile.z, u)) {
            pen.contours(relief, step, strong);
        }
    }
    pen.grounds(|g| (Ground::Water..=Ground::Pool).contains(&g));
    pen.streams();
    pen.grounds(|g| g > Ground::Pool && g < Ground::Building);
    pen.roads(Deck::Below);
    pen.buildings();
    pen.roads(Deck::Ground);
    pen.roads(Deck::Above);
    pen.borders();
    Picture { wide: side, side, pixels: pen.pixels.take(), opaque: true }
}

/// For squares of a grid over a vector tile: 1 where it is green, 2 at or near water, 3 for both.
pub fn surroundings(features: &Features, side: usize) -> Vec<u8> {
    let fit = Fit { scale: side as f32 / SIDE as f32, left: 0.0, top: 0.0 };
    let mask = |which: fn(Ground) -> bool, streams: bool| {
        let mut path = PathBuilder::new();
        for area in features.areas.iter().filter(|a| which(a.ground)) {
            features.parts(&area.parts).for_each(|p| add(&mut path, p, &fit, side as f32, 0.0, true));
        }
        let mut mask = Mask::new(side as u32, side as u32)?;
        if let Some(path) = path.finish() {
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        }
        let mut path = PathBuilder::new();
        for (_, parts) in features.streams.iter().filter(|s| streams && s.0) {
            features.parts(parts).for_each(|p| add(&mut path, p, &fit, side as f32, 2.0, false));
        }
        let line = Stroke { width: 1.0, ..Stroke::default() };
        if let Some(path) = path.finish().and_then(|p| p.stroke(&line, 1.0)) {
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        }
        Some(mask.take())
    };
    let mut out = vec![0u8; side * side];
    if let Some(green) = mask(Ground::is_green, false) {
        out.iter_mut().zip(&green).for_each(|(o, g)| *o |= u8::from(*g > 100));
    }
    if let Some(water) = mask(|g| g == Ground::Water, true) {
        for (i, _) in water.iter().enumerate().filter(|(_, w)| **w > 60) {
            let (x, y) = (i % side, i / side);
            for y in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                for x in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                    out[y * side + x] |= 2;
                }
            }
        }
    }
    out
}

/// Moves the units of a vector tile to the pixels of the drawn one.
#[derive(Clone, Copy)]
struct Fit {
    scale: f32,
    left: f32,
    top: f32,
}

impl Fit {
    fn new(tile: Tile, data: Tile, side: f32) -> Fit {
        let deep = f64::from(1u32 << tile.z);
        let (x, y, span) = data.square();
        let px = f64::from(side) * deep;
        Fit {
            scale: (span * px / f64::from(SIDE)) as f32,
            left: ((x * deep - f64::from(tile.x)) * f64::from(side)) as f32,
            top: ((y * deep - f64::from(tile.y)) * f64::from(side)) as f32,
        }
    }

    fn at(&self, p: Pt) -> (f32, f32) {
        (p.0 as f32 * self.scale + self.left, p.1 as f32 * self.scale + self.top)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Deck {
    Below,
    Ground,
    Above,
}

struct Pen<'a> {
    pixels: Pixmap,
    palette: &'static Palette,
    theme: Theme,
    kind: Kind,
    side: f32,
    /// Pixels for one CSS pixel.
    scale: f32,
    zoom: f32,
    data: Vec<(Fit, &'a Features)>,
}

fn color(rgb: Rgb, alpha: f32) -> Color {
    let part = |shift: u32| (rgb >> shift & 0xff) as f32 / 255.0;
    Color::from_rgba(part(16), part(8), part(0), alpha.clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

fn paint(rgb: Rgb, alpha: f32) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, blend_mode: BlendMode::SourceOver, ..Paint::default() };
    paint.set_color(color(rgb, alpha));
    paint
}

/// Adds a line or a ring to a path. What lies outside of the picture is left out, and so are
/// points that are too near to matter.
fn add(path: &mut PathBuilder, part: &[Pt], fit: &Fit, side: f32, room: f32, ring: bool) {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in part {
        let (x, y) = fit.at(*p);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    if part.len() < 2 || x1 < -room || y1 < -room || x0 > side + room || y0 > side + room {
        return;
    }
    if ring && (x1 - x0) * (y1 - y0) < 0.6 {
        return;
    }
    let mut last = fit.at(part[0]);
    path.move_to(last.0, last.1);
    for (i, p) in part.iter().enumerate().skip(1) {
        let at = fit.at(*p);
        let far = (at.0 - last.0).abs().max((at.1 - last.1).abs());
        if far >= 0.7 || !ring && i + 1 == part.len() {
            path.line_to(at.0, at.1);
            last = at;
        }
    }
    if ring {
        path.close();
    }
}

/// How a line is drawn: colour, strength, width in pixels and dashes in widths.
struct Line<'a> {
    rgb: Rgb,
    alpha: f32,
    width: f32,
    cap: LineCap,
    dash: Option<&'a [f32]>,
}

impl Pen<'_> {
    fn stroke(&mut self, path: &Path, line: &Line, mask: Option<&Mask>) {
        let stroke = Stroke {
            width: line.width,
            line_cap: line.cap,
            // Round corners only where they can be seen: they cost time.
            line_join: if line.width > 2.5 { LineJoin::Round } else { LineJoin::Bevel },
            dash: line.dash.and_then(|d| StrokeDash::new(d.iter().map(|d| d * line.width).collect(), 0.0)),
            ..Stroke::default()
        };
        self.pixels.stroke_path(path, &paint(line.rgb, line.alpha), &stroke, Transform::identity(), mask);
    }

    fn collect<'p>(
        &'p self,
        parts: impl Iterator<Item = (usize, &'p Range<u32>)>,
        room: f32,
        ring: bool,
    ) -> Option<Path> {
        let mut path = PathBuilder::new();
        for (i, range) in parts {
            let (fit, features) = &self.data[i];
            features.parts(range).for_each(|p| add(&mut path, p, fit, self.side, room, ring));
        }
        path.finish()
    }

    /// All areas of one kind as one path. The areas of a tile are sorted by kind.
    fn ground(&self, ground: Ground) -> Option<Path> {
        let areas = self
            .data
            .iter()
            .enumerate()
            .flat_map(|(i, (_, f))| f.areas.iter().filter(move |a| a.ground == ground).map(move |a| (i, &a.parts)));
        self.collect(areas, 0.0, true)
    }

    fn grounds(&mut self, which: impl Fn(Ground) -> bool) {
        let mut kinds: Vec<Ground> =
            self.data.iter().flat_map(|(_, f)| f.areas.iter().map(|a| a.ground)).filter(|g| which(*g)).collect();
        kinds.sort_unstable();
        kinds.dedup();
        for ground in kinds {
            let (Some(rgb), Some(path)) = (self.theme.ground(ground), self.ground(ground)) else { continue };
            let rgb =
                if (Ground::Water..=Ground::Pool).contains(&ground) { rgb } else { self.kind.over(rgb, self.theme) };
            let alpha = if ground == Ground::Reserve { 0.7 } else { 1.0 };
            self.pixels.fill_path(&path, &paint(rgb, alpha), FillRule::Winding, Transform::identity(), None);
            if self.zoom >= 15.0 && matches!(ground, Ground::Pitch | Ground::Track) {
                let line = Line {
                    rgb: self.palette.pitch_edge,
                    alpha: 0.8,
                    width: self.scale * 0.8,
                    cap: LineCap::Butt,
                    dash: None,
                };
                self.stroke(&path, &line, None);
            }
        }
    }

    fn buildings(&mut self) {
        if self.zoom < 14.0 {
            return;
        }
        let Some(path) = self.ground(Ground::Building) else { return };
        let strong = ((self.zoom - 13.0) / 2.0).clamp(0.4, 1.0);
        let fill = paint(self.theme.ground(Ground::Building).unwrap_or(0), strong);
        self.pixels.fill_path(&path, &fill, FillRule::Winding, Transform::identity(), None);
        // Tiles with several vector tiles would show the seams between them.
        if self.zoom >= 16.0 && self.data.len() == 1 {
            let rgb = self.palette.building_edge;
            self.stroke(
                &path,
                &Line { rgb, alpha: 0.9, width: self.scale * 0.5, cap: LineCap::Butt, dash: None },
                None,
            );
        }
    }

    fn contours(&mut self, relief: &Relief, step: f32, strong: i32) {
        let mut paths = [PathBuilder::new(), PathBuilder::new()];
        let cell = self.side / CELLS as f32;
        for (height, line) in relief.contours(step) {
            if height == 0.0 {
                continue;
            }
            let path = &mut paths[usize::from((height / step).round() as i32 % strong == 0)];
            for (i, (x, y)) in line.iter().enumerate() {
                if i == 0 {
                    path.move_to(x * cell, y * cell)
                } else {
                    path.line_to(x * cell, y * cell)
                }
            }
        }
        for (path, (alpha, width)) in paths.into_iter().zip([(0.32, 0.6), (0.5, 0.95)]) {
            if let Some(path) = path.finish() {
                let rgb = self.palette.contour;
                self.stroke(
                    &path,
                    &Line { rgb, alpha, width: width * self.scale, cap: LineCap::Butt, dash: None },
                    None,
                );
            }
        }
    }

    fn streams(&mut self) {
        for wide in [false, true] {
            let lines = self
                .data
                .iter()
                .enumerate()
                .flat_map(|(i, (_, f))| f.streams.iter().filter(move |s| s.0 == wide).map(move |s| (i, &s.1)));
            let Some(path) = self.collect(lines, 8.0, false) else { continue };
            let grow = (self.zoom - 9.0).max(0.0);
            let width = if wide { 0.8 + grow * 0.35 } else { 0.4 + grow * 0.16 } * self.scale;
            let rgb = self.palette.stream;
            self.stroke(&path, &Line { rgb, alpha: 1.0, width, cap: LineCap::Round, dash: None }, None);
        }
    }

    fn borders(&mut self) {
        for (border, width) in [(Border::State, 0.8), (Border::Country, 1.5)] {
            let lines = self
                .data
                .iter()
                .enumerate()
                .flat_map(|(i, (_, f))| f.borders.iter().filter(move |b| b.0 == border).map(move |b| (i, &b.1)));
            let Some(path) = self.collect(lines, 8.0, false) else { continue };
            let dash: &[f32] = if border == Border::Country { &[5.0, 2.0, 1.0, 2.0] } else { &[4.0, 3.0] };
            let line = Line {
                rgb: self.palette.border,
                alpha: 0.75,
                width: width * self.scale,
                cap: LineCap::Butt,
                dash: Some(dash),
            };
            self.stroke(&path, &line, None);
        }
    }

    /// One path for each kind of way, the most important kind last.
    fn ways(&self, deck: Deck) -> BTreeMap<Sort, Path> {
        let mut paths: BTreeMap<Sort, PathBuilder> = BTreeMap::new();
        for (fit, features) in &self.data {
            for way in &features.ways {
                if deck_of(way) != deck {
                    continue;
                }
                let sort = Sort::of(way);
                let px = self.width(sort);
                if px <= 0.0 {
                    continue;
                }
                let path = paths.entry(sort).or_default();
                features.parts(&way.parts).for_each(|p| add(path, p, fit, self.side, px * 2.0 + 4.0, false));
            }
        }
        paths.into_iter().filter_map(|(k, p)| Some((k, p.finish()?))).collect()
    }

    fn width(&self, sort: Sort) -> f32 {
        let css = width(sort.road, self.zoom);
        let part = match () {
            () if sort.minor && sort.road == Road::Service => 0.7,
            () if sort.minor => 0.6,
            () if sort.link => 0.62,
            () => 1.0,
        };
        css * part * self.scale
    }

    fn roads(&mut self, deck: Deck) {
        let ways = self.ways(deck);
        let fade = if deck == Deck::Below { 0.4 } else { 1.0 };
        let p = self.palette;
        // Far away, the edges would fill the map.
        let edge = if self.zoom >= 13.0 { 0.75 * self.scale } else { 0.0 };
        if edge > 0.0 {
            for (sort, path) in &ways {
                let width = self.width(*sort);
                let large = sort.road <= Road::Secondary;
                let rgb = if large { p.large_edge } else { p.edge };
                let min = if large { 1.0 } else { 1.4 };
                if sort.road <= Road::Pedestrian && width >= min * self.scale {
                    let edge = if width > 4.0 * self.scale { edge } else { edge * 0.8 };
                    let cap = if deck == Deck::Above { LineCap::Butt } else { LineCap::Round };
                    self.stroke(path, &Line { rgb, alpha: fade, width: width + 2.0 * edge, cap, dash: None }, None);
                } else if sort.road == Road::Pier {
                    let rgb = p.building_edge;
                    self.stroke(
                        path,
                        &Line { rgb, alpha: fade, width: width + edge, cap: LineCap::Butt, dash: None },
                        None,
                    );
                }
            }
        }
        for (sort, path) in &ways {
            if matches!(sort.road, Road::Runway | Road::Taxiway) {
                let (rgb, width) = (if self.theme == Theme::Light { 0xd9d6d1 } else { 0x27303a }, self.width(*sort));
                self.stroke(path, &Line { rgb, alpha: 1.0, width, cap: LineCap::Butt, dash: None }, None);
            }
        }
        for (sort, path) in ways.iter().rev() {
            if sort.road <= Road::Pedestrian || sort.road == Road::Pier {
                let rgb = match sort.road {
                    Road::Motorway | Road::Trunk => p.motorway,
                    Road::Primary | Road::Secondary => p.large,
                    _ => p.roads,
                };
                // Without edges a white road does not show on light ground.
                let (rgb, alpha) = if self.zoom < 13.0 && self.theme == Theme::Light && sort.road >= Road::Primary {
                    (p.edge, fade)
                } else if sort.road <= Road::Trunk && self.zoom < 13.0 {
                    (p.large_edge, fade)
                } else {
                    (rgb, fade)
                };
                self.stroke(
                    path,
                    &Line { rgb, alpha, width: self.width(*sort), cap: LineCap::Round, dash: None },
                    None,
                );
            }
        }
        self.rails(&ways, fade);
        self.paths(&ways, deck, fade);
    }

    fn rails(&mut self, ways: &BTreeMap<Sort, Path>, fade: f32) {
        for (sort, path) in ways {
            let width = self.width(*sort);
            let p = self.palette;
            let plain = |rgb, alpha| Line { rgb, alpha, width, cap: LineCap::Butt, dash: None };
            match sort.road {
                Road::Rail => {
                    self.stroke(path, &plain(p.rail, fade), None);
                    if self.zoom >= 15.0 && !sort.minor {
                        let ties = Line { width: width * 3.2, dash: Some(&[0.35, 2.4]), ..plain(p.rail, fade * 0.8) };
                        self.stroke(path, &ties, None);
                    }
                }
                Road::Metro if self.zoom >= 15.0 => {
                    self.stroke(path, &Line { dash: Some(&[4.0, 3.0]), ..plain(p.rail, fade * 0.8) }, None);
                }
                Road::Ferry => self.stroke(path, &Line { dash: Some(&[5.0, 4.0]), ..plain(p.ferry, 0.9) }, None),
                Road::Lift => {
                    self.stroke(path, &plain(p.soft_ink, 0.55), None);
                    let marks = Line { width: width * 4.0, dash: Some(&[0.35, 6.0]), ..plain(p.soft_ink, 0.55) };
                    self.stroke(path, &marks, None);
                }
                _ => {}
            }
        }
    }

    /// Paths in parks, woods and fields are strong, pavements along streets are not.
    fn paths(&mut self, ways: &BTreeMap<Sort, Path>, deck: Deck, fade: f32) {
        let p = self.palette;
        let mine: Vec<(&Sort, &Path)> =
            ways.iter().rev().filter(|(s, _)| s.road.is_path() && s.road != Road::Pier).collect();
        if mine.is_empty() {
            return;
        }
        let green = self.green();
        if deck == Deck::Above {
            // A bridge is seen by its edges.
            for (sort, path) in &mine {
                let width = self.width(**sort) + 2.6 * self.scale;
                let (rgb, cap) = (p.rail, LineCap::Butt);
                self.stroke(path, &Line { rgb, alpha: 0.9, width, cap, dash: None }, None);
                let width = width - 1.0 * self.scale;
                self.stroke(path, &Line { rgb: p.roads, alpha: 1.0, width, cap, dash: None }, None);
            }
        }
        // First the light edge around all, then the lines.
        for halo in [true, false] {
            for (sort, path) in &mine {
                let width = self.width(**sort);
                let quiet = sort.road == Road::Footway && deck != Deck::Above;
                let mask = if quiet { green.as_ref() } else { None };
                if quiet && !halo {
                    let line =
                        Line { rgb: p.pavement, alpha: fade, width: width * 0.75, cap: LineCap::Butt, dash: None };
                    self.stroke(path, &line, None);
                }
                if quiet && green.is_none() {
                    continue;
                }
                if halo {
                    if self.zoom >= 14.0 && deck == Deck::Ground {
                        let width = width + 1.5 * self.scale;
                        let line = Line { rgb: p.path_edge, alpha: 0.6, width, cap: LineCap::Round, dash: None };
                        self.stroke(path, &line, mask);
                    }
                    continue;
                }
                let rgb = match sort.road {
                    Road::Track => p.track,
                    Road::Cycleway => p.cycle,
                    Road::Steps => p.steps,
                    _ => p.path,
                };
                let dash: Option<&[f32]> = match (sort.road, sort.surface) {
                    _ if self.zoom < 14.0 => None,
                    (Road::Steps, _) => Some(&[0.42, 0.42]),
                    (Road::Track, Surface::Paved) => None,
                    (Road::Track, _) => Some(&[4.5, 1.6]),
                    (Road::Bridleway, _) => Some(&[4.0, 1.4, 1.2, 1.4]),
                    (Road::Path, Surface::Paved) => None,
                    (Road::Path, _) | (Road::Footway | Road::Cycleway, Surface::Unpaved) => Some(&[2.6, 1.3]),
                    _ => None,
                };
                let cap = if dash.is_some() { LineCap::Butt } else { LineCap::Round };
                self.stroke(path, &Line { rgb, alpha: fade, width, cap, dash }, mask);
            }
        }
    }

    /// Where it is green.
    fn green(&self) -> Option<Mask> {
        let areas = self
            .data
            .iter()
            .enumerate()
            .flat_map(|(i, (_, f))| f.areas.iter().filter(|a| a.ground.is_green()).map(move |a| (i, &a.parts)));
        let path = self.collect(areas, 0.0, true)?;
        let mut mask = Mask::new(self.side as u32, self.side as u32)?;
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
        Some(mask)
    }
}

fn deck_of(way: &Way) -> Deck {
    match () {
        () if way.tunnel || way.road == Road::Metro => Deck::Below,
        () if way.bridge => Deck::Above,
        () => Deck::Ground,
    }
}

/// What is drawn together. The order is that of importance.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Sort {
    road: Road,
    link: bool,
    minor: bool,
    surface: Surface,
}

impl Sort {
    fn of(way: &Way) -> Sort {
        // The surface shows on paths only.
        let surface = if way.road.is_path() { way.surface } else { Surface::Unknown };
        let road = if way.road == Road::Quiet { Road::Street } else { way.road };
        Sort { road, link: way.link, minor: way.minor, surface }
    }
}

/// The colour of a slope and how strong it is. `east` and `south` are metres up for each metre.
fn tone(kind: Kind, east: f32, south: f32) -> Option<(Rgb, f32)> {
    let steep = east.hypot(south).atan().to_degrees();
    if kind == Kind::Steep {
        return STEEP.iter().rev().find(|s| steep >= s.0).map(|s| (s.1, 0.55));
    }
    // It faces to where the water runs.
    let way = (-east).atan2(south).to_degrees().rem_euclid(360.0);
    (steep >= 3.0).then(|| (FACING[(way / 45.0).round() as usize % 8], (steep / 15.0).clamp(0.25, 0.6)))
}

/// Colours the ground by how steep it is or by where it faces.
fn slopes(pixels: &mut Pixmap, slopes: &[(f32, f32)], kind: Kind) {
    let side = pixels.width() as usize;
    let step = CELLS as f32 / side as f32;
    let spot = |i: usize| {
        let at = (i as f32 + 0.5) * step;
        ((at as usize).min(CELLS - 1), at.fract())
    };
    let between = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    for (i, line) in pixels.data_mut().chunks_exact_mut(side * 4).enumerate() {
        let (y, fy) = spot(i);
        let (a, b) = (&slopes[y * (CELLS + 1)..], &slopes[(y + 1) * (CELLS + 1)..]);
        for (i, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, fx) = spot(i);
            let (east, south) = between(between(a[x], a[x + 1], fx), between(b[x], b[x + 1], fx), fy);
            let Some((rgb, much)) = tone(kind, east, south) else { continue };
            for (p, shift) in p.iter_mut().zip([16, 8, 0]) {
                let old = f32::from(*p);
                *p = (old + ((rgb >> shift & 0xff) as f32 - old) * much + 0.5) as u8;
            }
        }
    }
}

fn shade(pixels: &mut Pixmap, shade: &[f32], palette: &Palette, theme: Theme) {
    let side = pixels.width() as usize;
    let (dark, bright) = if theme == Theme::Light { (0.62, 0.55) } else { (0.85, 0.16) };
    let parts = |c: Rgb| [(c >> 16 & 0xff) as f32, (c >> 8 & 0xff) as f32, (c & 0xff) as f32];
    let (shadow, light) = (parts(palette.shadow), parts(palette.light));
    let step = CELLS as f32 / side as f32;
    let spots: Vec<(usize, f32)> = (0..side)
        .map(|i| {
            let at = (i as f32 + 0.5) * step;
            ((at as usize).min(CELLS - 1), at.fract())
        })
        .collect();
    let mut row = vec![0f32; CELLS + 1];
    for (line, &(y, fy)) in pixels.data_mut().chunks_exact_mut(side * 4).zip(&spots) {
        let (a, b) = (&shade[y * (CELLS + 1)..][..=CELLS], &shade[(y + 1) * (CELLS + 1)..][..=CELLS]);
        for ((r, a), b) in row.iter_mut().zip(a).zip(b) {
            *r = a + (b - a) * fy;
        }
        if row.iter().all(|r| r.abs() < 0.01) {
            continue;
        }
        for (p, &(x, fx)) in line.as_chunks_mut::<4>().0.iter_mut().zip(&spots) {
            let v = row[x] + (row[x + 1] - row[x]) * fx;
            let (to, much) = if v < 0.0 { (&shadow, (-v * dark).min(0.55)) } else { (&light, (v * bright).min(0.5)) };
            for (p, to) in p.iter_mut().zip(to) {
                let old = f32::from(*p);
                *p = (old + (to - old) * much + 0.5) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::{Geometry, Value, Writer};

    fn square(from: i32, to: i32) -> Vec<Vec<Pt>> {
        vec![vec![(from, from), (to, from), (to, to), (from, to)]]
    }

    fn pixel(p: &Picture, x: u32, y: u32) -> Rgb {
        let i = ((y * p.side + x) * 4) as usize;
        u32::from(p.pixels[i]) << 16 | u32::from(p.pixels[i + 1]) << 8 | u32::from(p.pixels[i + 2])
    }

    const T: Tile = Tile { z: 14, x: 100, y: 200 };

    #[test]
    fn a_plain_file_has_whole_rows() {
        // Red above green, three pixels wide.
        let pixels = [[255, 0, 0, 255]; 3].into_iter().chain([[0, 255, 0, 255]; 3]).flatten().collect();
        let bmp = Picture { wide: 3, side: 2, pixels, opaque: true }.bmp();
        assert_eq!((bmp.len(), &bmp[..2], bmp[2], bmp[10], bmp[18], bmp[22]), (54 + 24, &b"BM"[..], 78, 54, 3, 2));
        assert_eq!((bmp[26], bmp[28]), (1, 24));
        assert_eq!((&bmp[54..57], &bmp[66..69]), (&[0, 255, 0][..], &[0, 0, 255][..]), "from below, blue first");
    }

    #[test]
    fn slopes_have_the_colour_of_their_side() {
        assert_eq!(tone(Kind::Steep, 0.02, 0.0), None);
        assert_eq!(tone(Kind::Steep, 0.0, 0.7).unwrap().0, STEEP[3].1, "35 degrees begin a little later");
        assert_eq!(tone(Kind::Steep, 1.0, 1.0).unwrap().0, STEEP[5].1);
        // Higher in the south: it faces north.
        assert_eq!(tone(Kind::Facing, 0.0, 0.3).unwrap().0, FACING[0]);
        assert_eq!(tone(Kind::Facing, -0.3, 0.0).unwrap().0, FACING[2], "higher in the west: east");
        assert_eq!(tone(Kind::Facing, 0.0, -0.3).unwrap().0, FACING[4]);
        assert_eq!(tone(Kind::Facing, 0.3, 0.3).unwrap().0, FACING[7]);
        assert_eq!(tone(Kind::Facing, 0.01, 0.0), None);
    }

    #[test]
    fn draws_what_is_there() {
        let mut w = Writer::default();
        w.add("water", Geometry::Polygons, &[("class", Value::Text("lake"))], &square(0, 2048));
        let tags = [("class", Value::Text("path")), ("subclass", Value::Text("cycleway"))];
        w.add("transportation", Geometry::Lines, &tags, &[vec![(-64, 3072), (4160, 3072)]]);
        let f = Features::read(&w.finish(), "").unwrap();
        for theme in [Theme::Light, Theme::Dark] {
            let look = Look { theme, ..Look::default() };
            let p = draw(T, &[(T, &f)], None, &look);
            assert_eq!(pixel(&p, 100, 100), theme.ground(Ground::Water).unwrap());
            assert_eq!(pixel(&p, 400, 100), theme.palette().land);
            assert_eq!(pixel(&p, 256, 384), theme.palette().cycle);
            assert!(p.pixels.chunks(4).all(|p| p[3] == 255));
            // The lower right quarter, two zooms deeper: only the way is left, and it is in its place.
            let deep = Tile { z: 15, x: 201, y: 401 };
            let q = draw(deep, &[(T, &f)], None, &look);
            assert_eq!(pixel(&q, 256, 256), theme.palette().cycle);
            assert_eq!(pixel(&q, 10, 10), theme.palette().land);
        }
    }

    #[test]
    fn four_tiles_make_one() {
        let mut w = Writer::default();
        w.add("water", Geometry::Polygons, &[], &square(-64, 4160));
        let f = Features::read(&w.finish(), "").unwrap();
        let empty = Features::default();
        let parts = T.children().map(|t| (t, if t.x % 2 == 0 { &f } else { &empty }));
        let p = draw(T, &parts, None, &Look::default());
        let water = Theme::Light.ground(Ground::Water).unwrap();
        assert_eq!((pixel(&p, 128, 10), pixel(&p, 128, 500), pixel(&p, 400, 300)), (water, water, 0xf5f3ee));
    }

    #[test]
    fn pictures_become_png() {
        let p = draw(T, &[], None, &Look::default());
        let data = p.png();
        assert!(data.starts_with(b"\x89PNG") && data.len() < 20_000, "{}", data.len());
        let glass = Picture { wide: 1, side: 1, pixels: vec![64, 0, 0, 128], opaque: false };
        let mut reader = png::Decoder::new(std::io::Cursor::new(glass.png())).read_info().unwrap();
        let mut back = [0; 4];
        reader.next_frame(&mut back).unwrap();
        assert_eq!(back, [127, 0, 0, 128]);
    }

    #[test]
    fn steps_between_contours_fit_the_zoom() {
        assert_eq!(contour_step(10, Units::Metric), None);
        assert_eq!(contour_step(15, Units::Metric), Some((10.0, 5)));
        assert!((contour_step(14, Units::Imperial).unwrap().0 - 30.48).abs() < 0.01);
    }
}
