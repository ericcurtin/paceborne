// SPDX-License-Identifier: Apache-2.0
//! Text for the map as a list, not as pixels. The user interface draws it over the tiles, because
//! the system then shapes every script and finds the glyphs, text stays sharp and upright while
//! the map is zoomed, nothing is cut at the edge of a tile, and no font has to be shipped.

use crate::{
    features::{Features, LineName, Place, Pt, Road, Spot, SIDE},
    maps::Missing,
    style::{css, Theme},
    tile::Tile,
    view::{Camera, TILE_PX},
};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Spot(Spot),
    Street(Road),
    /// Such as "A 4", drawn in a small frame.
    Number,
    River,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// One line, or two for a long name.
    pub lines: Vec<String>,
    pub class: Class,
    /// The middle of the text on the screen.
    pub x: f64,
    pub y: f64,
    /// Degrees clockwise.
    pub angle: f64,
    /// For text along a bend: the line below its middle as SVG path data.
    pub path: Option<String>,
    pub size: f64,
    pub weight: u16,
    /// Extra room between letters in parts of the size.
    pub spacing: f64,
    pub italic: bool,
    pub color: String,
    pub halo: String,
    /// The place of the sign that belongs to it, such as a drop for a tap.
    pub sign: Option<(f64, f64)>,
    /// The height of a peak in metres, which is its last line.
    pub height: Option<f64>,
}

/// About how wide a text is, in parts of its size. Good enough to keep texts apart in any font.
pub fn text_width(text: &str) -> f64 {
    text.chars()
        .map(|c| match c {
            'i' | 'j' | 'l' | 'I' | '.' | ',' | '\'' | '’' | '|' | ':' => 0.27,
            'f' | 't' | 'r' | ' ' | '-' | '(' | ')' => 0.34,
            'm' | 'w' | 'M' | 'W' => 0.86,
            c if ('\u{300}'..'\u{370}').contains(&c) => 0.0,
            c if (c as u32) >= 0x1100 => 1.0,
            c if c.is_uppercase() => 0.67,
            _ => 0.555,
        })
        .sum()
}

/// A part of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Area {
    pub fn around(x: f64, y: f64, r: f64) -> Area {
        Area { x0: x - r, y0: y - r, x1: x + r, y1: y + r }
    }
}

/// What is to be written at a zoom, the first thing first.
struct Want<'a> {
    order: f64,
    x: f64,
    y: f64,
    place: &'a Place,
}

struct Font {
    size: f64,
    weight: u16,
    spacing: f64,
    italic: bool,
}

/// Nothing where such a place is not named at the zoom.
fn font(spot: Spot, rank: u16, zoom: f64) -> Option<Font> {
    let f = |size: f64, weight| Some(Font { size, weight, spacing: 0.0, italic: false });
    let within = |from: f64, to: f64| (from..to).contains(&zoom);
    match spot {
        // The smallest countries have no room for a name on a map of the continent.
        Spot::Country if within(if rank <= 4 { 2.0 } else { 6.0 }, 7.0) => {
            Some(Font { spacing: 0.08, ..f(12.5, 600)? })
        }
        Spot::State if within(6.0, 8.5) => Some(Font { spacing: 0.08, ..f(11.0, 500)? }),
        Spot::City if within(4.0, 14.5) => {
            f((11.0 + (zoom - 5.0) * 0.8 - f64::from(rank.min(14)) * 0.15).clamp(11.0, 18.0), 650)
        }
        Spot::Town if within(8.5, 15.5) => f((10.5 + (zoom - 9.0) * 0.7).clamp(10.5, 15.0), 600),
        Spot::Village if within(10.5, 16.5) => f((10.5 + (zoom - 11.0) * 0.6).clamp(10.5, 13.5), 550),
        Spot::Suburb if within(12.0, 16.5) => Some(Font { spacing: 0.05, ..f(11.0, 600)? }),
        Spot::Hamlet if within(13.0, 17.5) => f(11.0, 500),
        Spot::Island if within(9.0, 15.0) => f(11.0, 500),
        // Small gardens and playgrounds come late.
        Spot::Park
            if within(
                if rank <= 3 {
                    12.5
                } else if rank <= 12 {
                    14.6
                } else {
                    15.6
                },
                19.0,
            ) =>
        {
            f(if rank <= 3 { 12.0 } else { 11.0 }, 600)
        }
        Spot::Water if rank == 0 && within(2.0, 12.0) || within(12.0, 20.5) => {
            Some(Font { italic: true, ..f(11.5, 500)? })
        }
        Spot::Peak if within(11.5, 20.5) => f(11.0, 600),
        Spot::Station if within(14.5, 20.5) => f(10.5, 500),
        Spot::Viewpoint | Spot::Shelter | Spot::Stadium | Spot::Sight if within(15.0, 20.5) => f(10.5, 500),
        Spot::Tap if within(14.5, 20.5) => f(10.0, 600),
        Spot::Toilets if within(15.5, 20.5) => f(10.0, 600),
        Spot::Cafe | Spot::BikeShop if within(16.5, 20.5) => f(10.0, 500),
        _ => None,
    }
}

fn is_sign(spot: Spot) -> bool {
    matches!(
        spot,
        Spot::Peak
            | Spot::Station
            | Spot::Viewpoint
            | Spot::Shelter
            | Spot::Tap
            | Spot::Toilets
            | Spot::Cafe
            | Spot::BikeShop
    )
}

/// The first thing to give way comes last.
fn order(p: &Place) -> f64 {
    let class = match p.spot {
        Spot::Country => 0.0,
        Spot::City => 1.0,
        Spot::State => 2.0,
        Spot::Town => 2.5,
        Spot::Peak => 3.0,
        Spot::Park => 3.2,
        Spot::Water => 3.5,
        Spot::Village => 3.6,
        Spot::Tap => 3.8,
        Spot::Suburb => 4.0,
        Spot::Island => 4.2,
        Spot::Hamlet => 4.5,
        Spot::Station => 5.0,
        Spot::Viewpoint => 5.2,
        Spot::Toilets => 5.5,
        Spot::Shelter | Spot::Stadium => 6.0,
        Spot::Sight => 6.5,
        Spot::BikeShop | Spot::Cafe => 7.0,
    };
    class + f64::from(p.rank.min(200)) / 60.0
}

/// Long names take two lines, split at a space or after a stroke near the middle.
pub(crate) fn split(name: &str, room: f64) -> Vec<String> {
    let all = text_width(name);
    if all <= room {
        return vec![name.into()];
    }
    let after = |(i, c): (usize, char)| match c {
        ' ' => Some(i),
        '/' if i + 1 < name.len() && !name[i + 1..].starts_with(' ') => Some(i + 1),
        _ => None,
    };
    let best = name.char_indices().filter_map(after).min_by(|a, b| {
        let off = |i: usize| (text_width(&name[..i]) - all / 2.0).abs();
        off(*a).total_cmp(&off(*b))
    });
    match best {
        Some(i) => vec![name[..i].into(), name[i..].trim_start().into()],
        None => vec![name.into()],
    }
}

struct Paper {
    taken: Vec<Area>,
    out: Vec<Label>,
}

impl Paper {
    fn is_free(&self, b: &Area, room: f64) -> bool {
        !self.taken.iter().any(|t| b.x0 - room < t.x1 && t.x0 < b.x1 + room && b.y0 - room < t.y1 && t.y0 < b.y1 + room)
    }
}

/// The text for one view. `data` holds the vector tiles below it; `hide` names kinds of places
/// that are not wanted. Names within `around` pixels outside of the screen are given as well, but
/// none is cut by its edge. They keep out of what is `taken`.
pub fn place(
    camera: &Camera,
    data: &[(Tile, &Features)],
    theme: Theme,
    hide: &[Spot],
    around: f64,
    taken: &[Area],
) -> Vec<Label> {
    let mut paper = Paper { taken: taken.to_vec(), out: Vec::new() };
    let mut wants: Vec<Want> = Vec::new();
    for (tile, features) in data {
        let at = Grid::new(camera, *tile);
        for place in &features.places {
            // Tiles overlap a little, and the neighbour has it as well.
            if !(0..SIDE).contains(&place.at.0) || !(0..SIDE).contains(&place.at.1) || hide.contains(&place.spot) {
                continue;
            }
            let (x, y) = at.screen(place.at);
            if x < -around || y < -around || x > camera.width + around || y > camera.height + around {
                continue;
            }
            wants.push(Want { order: order(place), x, y, place });
        }
    }
    wants.sort_by(|a, b| a.order.total_cmp(&b.order).then(a.y.total_cmp(&b.y)));
    // The large names first, then the rivers and streets, then small signs.
    let (large, small): (Vec<_>, Vec<_>) = wants.into_iter().partition(|w| w.order < 4.6);
    spots(&mut paper, camera, &large, theme);
    lines(&mut paper, camera, data, theme, around);
    spots(&mut paper, camera, &small, theme);
    paper.out
}

fn spots(paper: &mut Paper, camera: &Camera, wants: &[Want], theme: Theme) {
    let p = theme.palette();
    for want in wants {
        let spot = want.place.spot;
        let Some(font) = font(spot, want.place.rank, camera.zoom) else { continue };
        let ink = match spot {
            Spot::Water | Spot::Tap => p.water_ink,
            Spot::Park | Spot::Shelter | Spot::Viewpoint => p.green_ink,
            Spot::City | Spot::Town | Spot::Village | Spot::Peak => p.ink,
            _ => p.soft_ink,
        };
        let mut lines = match spot {
            Spot::Tap | Spot::Toilets => vec![],
            Spot::Country => split(&want.place.name.to_uppercase(), 12.0),
            Spot::Shelter | Spot::Viewpoint if camera.zoom < 16.0 => vec![],
            _ => split(&want.place.name, 9.5),
        };
        lines.retain(|l| !l.is_empty());
        if let (Spot::Peak, Some(h)) = (spot, want.place.height) {
            lines.push(format!("{} m", h.round()));
        }
        let sign = is_sign(spot);
        let wide = lines.iter().map(|l| text_width(l)).fold(0.0, f64::max) * font.size * (1.0 + font.spacing * 1.8);
        let high = lines.len() as f64 * font.size * 1.15;
        // The sign is on the place, and the text below it.
        let (x, y) = (want.x, if sign && !lines.is_empty() { want.y + 9.0 + high / 2.0 } else { want.y });
        let half = if sign { (wide / 2.0).max(7.0) } else { wide / 2.0 };
        let Some((x, y)) = inside(camera, want, (x, y), (half, high / 2.0), sign) else { continue };
        let top = if sign { want.y - 7.0 } else { y - high / 2.0 };
        let bottom = if lines.is_empty() { want.y + 7.0 } else { y + high / 2.0 };
        let area = Area { x0: x - half, y0: top, x1: x + half, y1: bottom };
        // Taps and toilets are many: a few that are far apart say enough.
        let apart = if camera.zoom < 16.0 { 90.0 } else { 45.0 };
        let same = |o: &Label| o.class == Class::Spot(spot) && (o.x - x).hypot(o.y - y) < apart;
        if lines.is_empty() && paper.out.iter().any(same) {
            continue;
        }
        let room = match spot {
            Spot::Tap | Spot::Toilets => 4.0,
            Spot::Station | Spot::Cafe | Spot::BikeShop | Spot::Sight => 14.0,
            _ => 8.0,
        };
        // The same name twice is one thing in two tiles or layers.
        let twice = !lines.is_empty() && paper.out.iter().any(|o| o.lines == lines && (o.x - x).hypot(o.y - y) < 260.0);
        if twice || !paper.is_free(&area, room) {
            continue;
        }
        paper.taken.push(area);
        paper.out.push(Label {
            lines,
            class: Class::Spot(spot),
            x,
            y,
            angle: 0.0,
            path: None,
            size: font.size,
            weight: font.weight,
            spacing: font.spacing,
            italic: font.italic,
            color: css(ink),
            halo: css(p.halo),
            sign: sign.then_some((want.x, want.y)),
            height: want.place.height.filter(|_| spot == Spot::Peak).map(f64::from),
        });
    }
}

/// A name that the edge of the screen would cut moves in when its place is on the screen, and is
/// left out when it is not.
fn inside(camera: &Camera, want: &Want, at: (f64, f64), half: (f64, f64), sign: bool) -> Option<(f64, f64)> {
    const EDGE: f64 = 3.0;
    let on = want.x >= 0.0 && want.y >= 0.0 && want.x <= camera.width && want.y <= camera.height;
    let (w, h) = (camera.width - EDGE, camera.height - EDGE);
    if !on {
        let apart = at.0 + half.0 < 0.0 || at.0 - half.0 > camera.width;
        let apart = apart || at.1 + half.1 < 0.0 || at.1 - half.1 > camera.height;
        return apart.then_some(at);
    }
    if half.0 * 2.0 > w - EDGE {
        return None;
    }
    let x = at.0.clamp(EDGE + half.0, w - half.0);
    // The text below a sign cannot go up.
    let y = if sign { at.1 } else { at.1.clamp(EDGE + half.1, (h - half.1).max(EDGE + half.1)) };
    (y + half.1 <= camera.height).then_some((x, y))
}

/// From the units of a vector tile to the screen.
struct Grid {
    left: f64,
    top: f64,
    scale: f64,
}

impl Grid {
    fn new(camera: &Camera, tile: Tile) -> Grid {
        let side = camera.world_px() / f64::from(1u32 << tile.z);
        let (left, top) = camera.screen(tile.pos(0.0, 0.0));
        // The corner of a wide tile may lie nearer the other way round the world.
        let left =
            if left > camera.width && left + side > camera.width + TILE_PX { left - camera.world_px() } else { left };
        let left = if left + side < -TILE_PX { left + camera.world_px() } else { left };
        Grid { left, top, scale: side / f64::from(SIDE) }
    }

    fn screen(&self, p: Pt) -> (f64, f64) {
        (self.left + f64::from(p.0) * self.scale, self.top + f64::from(p.1) * self.scale)
    }
}

fn street_font(road: Road, zoom: f64) -> Option<(f64, u16)> {
    let (from, weight) = match road {
        Road::Motorway | Road::Trunk | Road::Primary => (13.5, 500),
        Road::Secondary | Road::Tertiary => (14.2, 500),
        Road::Street | Road::Quiet | Road::Pedestrian => (15.3, 450),
        Road::Path | Road::Track | Road::Footway | Road::Cycleway | Road::Bridleway => (15.8, 500),
        _ => (16.8, 450),
    };
    (zoom >= from).then(|| ((9.6 + (zoom - from).min(3.0) * 0.7).min(12.0), weight))
}

fn lines(paper: &mut Paper, camera: &Camera, data: &[(Tile, &Features)], theme: Theme, around: f64) {
    let p = theme.palette();
    let mut wants = Vec::new();
    for (i, (tile, features)) in data.iter().enumerate() {
        for name in &features.names {
            let (font, order) = match name.line {
                LineName::Water if camera.zoom >= 11.5 => (Some((11.0, 500)), 0),
                LineName::Water => (None, 0),
                LineName::Road(road) => (street_font(road, camera.zoom), 1 + road as usize),
            };
            wants.push((order, i, *tile, name, font));
        }
    }
    wants.sort_by_key(|w| (w.0, w.1));
    for (_, i, tile, name, font) in wants {
        let grid = Grid::new(camera, tile);
        let features = data[i].1;
        let numbered = matches!(name.line, LineName::Road(r) if r <= Road::Primary);
        if numbered && !name.number.is_empty() && camera.zoom >= 9.5 && name.number.chars().count() <= 8 {
            number(paper, camera, features, &grid, name, theme);
        }
        let Some((size, weight)) = font.filter(|_| !name.text.is_empty()) else { continue };
        let long = text_width(&name.text) * size;
        for part in features.parts(&name.parts) {
            let line: Vec<(f64, f64)> = part.iter().map(|p| grid.screen(*p)).collect();
            let screen =
                |p: &(f64, f64)| p.0 > 4.0 && p.1 > 4.0 && p.0 < camera.width - 4.0 && p.1 < camera.height - 4.0;
            // Beyond the screen, but not over its edge.
            let beyond = |p: &(f64, f64)| {
                (p.0 < -6.0 || p.1 < -6.0 || p.0 > camera.width + 6.0 || p.1 > camera.height + 6.0)
                    && p.0.min(p.1) > -around
                    && p.0 < camera.width + around
                    && p.1 < camera.height + around
            };
            let way = best_stretch(&line, long + 8.0, screen).or_else(|| {
                if around > 0.0 {
                    best_stretch(&line, long + 8.0, beyond)
                } else {
                    None
                }
            });
            let Some(way) = way else { continue };
            let (x, y, angle, turn) = middle(&way);
            let near = |o: &Label| (o.x - x).hypot(o.y - y);
            if paper.out.iter().any(|o| o.lines.len() == 1 && o.lines[0] == name.text && near(o) < 280.0) {
                continue;
            }
            // Boxes along the line, so that a sloping text does not take all of its corner.
            let boxes: Vec<Area> = steps(&way, size)
                .into_iter()
                .map(|(x, y)| Area { x0: x - size * 0.6, y0: y - size * 0.6, x1: x + size * 0.6, y1: y + size * 0.6 })
                .collect();
            if !boxes.iter().all(|b| paper.is_free(b, 3.0)) {
                continue;
            }
            paper.taken.extend(boxes);
            let (ink, class) = match name.line {
                LineName::Water => (p.water_ink, Class::River),
                LineName::Road(r) if r.is_path() => (p.green_ink, Class::Street(r)),
                LineName::Road(r) => (p.soft_ink, Class::Street(r)),
            };
            paper.out.push(Label {
                lines: vec![name.text.clone()],
                class,
                x,
                y,
                angle,
                path: (turn > 4.0).then(|| smooth(&way)),
                size,
                weight,
                spacing: 0.0,
                italic: class == Class::River,
                color: css(ink),
                halo: css(p.halo),
                sign: None,
                height: None,
            });
        }
    }
}

/// A road number in the middle of its line.
fn number(
    paper: &mut Paper,
    camera: &Camera,
    features: &Features,
    grid: &Grid,
    name: &crate::features::Name,
    theme: Theme,
) {
    let p = theme.palette();
    for part in features.parts(&name.parts) {
        let line: Vec<(f64, f64)> = part.iter().map(|p| grid.screen(*p)).collect();
        if length(&line) < 60.0 {
            continue;
        }
        let (x, y) = along(&line, length(&line) / 2.0);
        if x < 12.0 || y < 12.0 || x > camera.width - 12.0 || y > camera.height - 12.0 {
            continue;
        }
        let half = text_width(&name.number) * 4.75 + 4.0;
        let area = Area { x0: x - half, y0: y - 7.5, x1: x + half, y1: y + 7.5 };
        let near = |o: &Label| {
            o.class == Class::Number && (o.x - x).hypot(o.y - y) < if o.lines[0] == name.number { 240.0 } else { 60.0 }
        };
        if paper.out.iter().any(near) || !paper.is_free(&area, 6.0) {
            continue;
        }
        paper.taken.push(area);
        paper.out.push(Label {
            lines: vec![name.number.clone()],
            class: Class::Number,
            x,
            y,
            angle: 0.0,
            path: None,
            size: 9.5,
            weight: 600,
            spacing: 0.0,
            italic: false,
            color: css(p.soft_ink),
            halo: css(p.halo),
            sign: None,
            height: None,
        });
    }
}

fn length(line: &[(f64, f64)]) -> f64 {
    line.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

/// The point at some way along the line.
fn along(line: &[(f64, f64)], way: f64) -> (f64, f64) {
    let mut left = way;
    for w in line.windows(2) {
        let long = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
        if left <= long && long > 0.0 {
            let part = left / long;
            return (w[0].0 + (w[1].0 - w[0].0) * part, w[0].1 + (w[1].1 - w[0].1) * part);
        }
        left -= long;
    }
    line.last().copied().unwrap_or_default()
}

/// The straightest stretch of a line that has the wanted length and is all on good ground. It runs
/// from left to right.
fn best_stretch(line: &[(f64, f64)], long: f64, on: impl Fn(&(f64, f64)) -> bool) -> Option<Vec<(f64, f64)>> {
    let all = length(line);
    if all < long || line.iter().any(|p| !p.0.is_finite()) {
        return None;
    }
    let tries = ((all - long) / 40.0).ceil().clamp(1.0, 24.0) as usize;
    let mut best: Option<(f64, Vec<(f64, f64)>)> = None;
    for i in 0..=tries {
        let from = (all - long) * i as f64 / tries as f64;
        // Small steps hide the noise of the line.
        let count = (long / 9.0).ceil().max(3.0) as usize;
        let way: Vec<(f64, f64)> = (0..=count).map(|k| along(line, from + long * k as f64 / count as f64)).collect();
        if !way.iter().all(&on) {
            continue;
        }
        let (sharp, turn) = bends(&way);
        if sharp > 24.0 || turn > 75.0 {
            continue;
        }
        let off = (i as f64 / tries as f64 - 0.5).abs() * 12.0;
        let score = turn + sharp * 2.0 + off;
        if best.as_ref().is_none_or(|b| score < b.0) {
            best = Some((score, way));
        }
    }
    let mut way = best?.1;
    if way[0].0 > way[way.len() - 1].0 {
        way.reverse();
    }
    Some(way)
}

/// The sharpest bend and the sum of all in degrees.
fn bends(way: &[(f64, f64)]) -> (f64, f64) {
    let mut out = (0.0f64, 0.0);
    for w in way.windows(3) {
        let a = (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0);
        let b = (w[2].1 - w[1].1).atan2(w[2].0 - w[1].0);
        let d = ((b - a).to_degrees() + 540.0).rem_euclid(360.0) - 180.0;
        out = (out.0.max(d.abs()), out.1 + d.abs());
    }
    out
}

/// The middle of the text, its angle, and how much the line turns.
fn middle(way: &[(f64, f64)]) -> (f64, f64, f64, f64) {
    let (a, b) = (way[0], way[way.len() - 1]);
    let (x, y) = along(way, length(way) / 2.0);
    let angle = (b.1 - a.1).atan2(b.0 - a.0).to_degrees();
    let (sharp, _) = bends(way);
    let off = (length(way) - (b.0 - a.0).hypot(b.1 - a.1)).max(0.0);
    (x, y, angle, sharp.max(off * 4.0))
}

fn steps(way: &[(f64, f64)], size: f64) -> Vec<(f64, f64)> {
    let long = length(way);
    let count = (long / size).ceil().max(1.0) as usize;
    (0..=count).map(|i| along(way, long * i as f64 / count as f64)).collect()
}

/// A soft curve through the points as path data.
fn smooth(way: &[(f64, f64)]) -> String {
    let mut out = format!("M{:.1} {:.1}", way[0].0, way[0].1);
    for w in way.windows(3).step_by(1) {
        let mid = ((w[1].0 + w[2].0) / 2.0, (w[1].1 + w[2].1) / 2.0);
        let _ = write!(out, "Q{:.1} {:.1} {:.1} {:.1}", w[1].0, w[1].1, mid.0, mid.1);
    }
    let last = way[way.len() - 1];
    let _ = write!(out, "L{:.1} {:.1}", last.0, last.1);
    out
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// All text as the inside of an SVG element that has the size of the camera. `id` starts the names
/// of the lines, so that several maps can be on one page.
pub fn svg(labels: &[Label], theme: Theme, id: &str) -> String {
    let p = theme.palette();
    let mut out = String::with_capacity(labels.len() * 200);
    for (i, l) in labels.iter().enumerate() {
        if let (Some((x, y)), Class::Spot(spot)) = (l.sign, l.class) {
            sign(&mut out, spot, x, y, theme);
        }
        if l.lines.is_empty() {
            continue;
        }
        let style = format!(
            "font-size=\"{:.1}\" font-weight=\"{}\"{}{} fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.1}\" stroke-linejoin=\"round\" paint-order=\"stroke\" text-anchor=\"middle\"",
            l.size,
            l.weight,
            if l.italic { " font-style=\"italic\"" } else { "" },
            if l.spacing > 0.0 { format!(" letter-spacing=\"{:.2}em\"", l.spacing) } else { String::new() },
            l.color,
            l.halo,
            (l.size * 0.27).max(2.6),
        );
        if l.class == Class::Number {
            let half = text_width(&l.lines[0]) * l.size / 2.0 + 3.5;
            let _ = write!(
                out,
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"14\" rx=\"3.5\" fill=\"{}\" stroke=\"{}\" stroke-width=\"0.8\"/>",
                l.x - half, l.y - 7.0, half * 2.0, css(p.halo), css(p.large_edge),
            );
        }
        // The baseline lies about a third of the size below the middle.
        let drop = l.size * 0.34;
        if let Some(path) = &l.path {
            let _ = write!(
                out,
                "<path id=\"{id}{i}\" d=\"{path}\" fill=\"none\"/><text {style} dy=\"{drop:.1}\"><textPath href=\"#{id}{i}\" startOffset=\"50%\">{}</textPath></text>",
                escape(&l.lines[0]),
            );
            continue;
        }
        let turn = if l.angle == 0.0 {
            String::new()
        } else {
            format!(" transform=\"rotate({:.1} {:.1} {:.1})\"", l.angle, l.x, l.y)
        };
        for (n, line) in l.lines.iter().enumerate() {
            let y = l.y + (n as f64 - (l.lines.len() - 1) as f64 / 2.0) * l.size * 1.15 + drop;
            let _ = write!(out, "<text x=\"{:.1}\" y=\"{y:.1}\" {style}{turn}>{}</text>", l.x, escape(line));
        }
    }
    out
}

/// Small signs made of simple shapes.
fn sign(out: &mut String, spot: Spot, x: f64, y: f64, theme: Theme) {
    let p = theme.palette();
    let (halo, water, green, ink, soft) =
        (css(p.halo), css(p.water_ink), css(p.green_ink), css(p.ink), css(p.soft_ink));
    let round = |out: &mut String, fill: &str| {
        let _ = write!(
            out,
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"6.5\" fill=\"{fill}\" stroke=\"{halo}\" stroke-width=\"1.5\"/>"
        );
    };
    let _ = match spot {
        Spot::Peak => write!(
            out,
            "<path d=\"M{:.1} {:.1}l4.6 8h-9.2z\" fill=\"{ink}\" stroke=\"{halo}\" stroke-width=\"1.5\" stroke-linejoin=\"round\" paint-order=\"stroke\"/>",
            x, y - 5.0,
        ),
        Spot::Station => write!(
            out,
            "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"3.6\" fill=\"{halo}\" stroke=\"{soft}\" stroke-width=\"1.8\"/>",
        ),
        Spot::Tap => {
            round(out, &water);
            write!(out, "<path d=\"M{x:.1} {:.1}c2 2.6 2.9 3.8 2.9 5a2.9 2.9 0 0 1-5.8 0c0-1.2.9-2.4 2.9-5z\" fill=\"{halo}\"/>", y - 4.2)
        }
        Spot::Toilets => {
            round(out, &soft);
            write!(out, "<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"6.6\" font-weight=\"800\" text-anchor=\"middle\" fill=\"{halo}\">WC</text>", y + 2.4)
        }
        Spot::Viewpoint => {
            round(out, &green);
            write!(out, "<path d=\"M{:.1} {:.1}l3.3-5.6 3.3 5.6z\" fill=\"{halo}\"/>", x - 3.3, y + 2.4)
        }
        Spot::Shelter => {
            round(out, &green);
            write!(out, "<path d=\"M{:.1} {:.1}l3.8-3.2 3.8 3.2M{:.1} {:.1}v3.4M{:.1} {:.1}v3.4\" fill=\"none\" stroke=\"{halo}\" stroke-width=\"1.3\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>", x - 3.8, y - 0.4, x - 2.2, y, x + 2.2, y)
        }
        Spot::Cafe => {
            round(out, &soft);
            write!(out, "<path d=\"M{:.1} {:.1}h4.8v2.6a2.4 2.4 0 0 1-4.8 0zM{:.1} {:.1}h1a1.1 1.1 0 0 1 0 2.2h-1\" fill=\"none\" stroke=\"{halo}\" stroke-width=\"1.1\"/>", x - 3.1, y - 2.4, x + 1.7, y - 1.9)
        }
        Spot::BikeShop => {
            round(out, &soft);
            write!(out, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"1.7\" fill=\"none\" stroke=\"{halo}\"/><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"1.7\" fill=\"none\" stroke=\"{halo}\"/><path d=\"M{:.1} {:.1}l1.6-3h2.4l1.4 3\" fill=\"none\" stroke=\"{halo}\"/>", x - 2.6, y + 1.0, x + 2.6, y + 1.0, x - 2.6, y + 1.0)
        }
        _ => Ok(()),
    };
}

impl crate::Maps {
    /// The text for a view, from the vector tiles that are here or can be fetched, and why some of
    /// it is missing.
    pub fn names(
        &self,
        camera: &Camera,
        theme: Theme,
        hide: &[Spot],
        around: f64,
        taken: &[Area],
    ) -> (Vec<Label>, Option<Missing>) {
        let z = self.data_zoom(camera.level());
        let mut tiles: Vec<Tile> = camera.visible(around).iter().map(|p| p.tile.up_to(z)).collect();
        tiles.sort_unstable();
        tiles.dedup();
        let mut missing = None;
        let data: Vec<_> = tiles
            .into_iter()
            .filter_map(|t| match self.features(t) {
                Ok(f) => Some((t, f)),
                Err(why) => {
                    missing = Some(why);
                    None
                }
            })
            .collect();
        let data: Vec<(Tile, &Features)> = data.iter().map(|(t, f)| (*t, &**f)).collect();
        (place(camera, &data, theme, hide, around, taken), missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::{Geometry, Value, Writer};

    const T: Tile = Tile { z: 14, x: 8700, y: 5700 };

    fn camera(zoom: f64) -> Camera {
        Camera::new(T.pos(0.5, 0.5), zoom, 400.0, 400.0)
    }

    fn read(w: Writer) -> Features {
        Features::read(&w.finish(), "").unwrap()
    }

    #[test]
    fn names_keep_apart() {
        let mut w = Writer::default();
        for i in 0..40 {
            let name = format!("Place {i}");
            let tags = [
                ("class", Value::Text("village")),
                ("name", Value::Text(&name)),
                ("rank", Value::Number(f64::from(i))),
            ];
            w.add("place", Geometry::Points, &tags, &[vec![(1800 + i * 12, 1900 + i * 9)]]);
        }
        let f = read(w);
        let labels = place(&camera(15.0), &[(T, &f)], Theme::Light, &[], 0.0, &[]);
        assert!((2..20).contains(&labels.len()), "{}", labels.len());
        assert_eq!(labels[0].lines, ["Place 0"], "the most important one is there");
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                let wide = (text_width(&a.lines[0]) * a.size + text_width(&b.lines[0]) * b.size) / 2.0;
                assert!((a.x - b.x).abs() >= wide || (a.y - b.y).abs() >= a.size);
            }
        }
        assert!(place(&camera(9.0), &[(T, &f)], Theme::Light, &[], 0.0, &[]).is_empty());
        assert!(place(&camera(15.0), &[(T, &f)], Theme::Light, &[Spot::Village], 0.0, &[]).is_empty());
    }

    #[test]
    fn street_names_follow_their_street() {
        let mut w = Writer::default();
        let tags = [("class", Value::Text("minor")), ("name", Value::Text("Mill & Lane"))];
        // From right to left and rising; the text still runs from left to right.
        w.add("transportation_name", Geometry::Lines, &tags, &[vec![(2600, 1800), (1500, 2300)]]);
        let bend = (0..=20).map(|i| {
            let a = f64::from(i) / 20.0 * 1.4;
            (2048 + (a.sin() * 500.0) as i32, 3000 - (a.cos() * 500.0) as i32)
        });
        w.add(
            "transportation_name",
            Geometry::Lines,
            &[("class", Value::Text("minor")), ("name", Value::Text("Bend Row"))],
            &[bend.collect()],
        );
        w.add(
            "transportation_name",
            Geometry::Lines,
            &[("class", Value::Text("minor")), ("name", Value::Text("Too short"))],
            &[vec![(1000, 1000), (1010, 1000)]],
        );
        let f = read(w);
        let labels = place(&camera(16.0), &[(T, &f)], Theme::Dark, &[], 0.0, &[]);
        assert_eq!(labels.len(), 2, "{labels:?}");
        let mill = labels.iter().find(|l| l.lines[0].starts_with("Mill")).unwrap();
        assert!((mill.angle + 24.4).abs() < 1.0 && mill.path.is_none(), "{}", mill.angle);
        let bend = labels.iter().find(|l| l.lines[0].starts_with("Bend")).unwrap();
        assert!(bend.path.as_ref().unwrap().starts_with('M'));
        let svg = svg(&labels, Theme::Dark, "m");
        assert!(svg.contains("Mill &amp; Lane") && svg.contains("<textPath href=\"#m"));
        assert_eq!(svg.matches("<text ").count(), svg.matches("</text>").count());
    }

    #[test]
    fn signs_and_heights() {
        let mut w = Writer::default();
        w.add("poi", Geometry::Points, &[("class", Value::Text("drinking_water"))], &[vec![(2048, 2048)]]);
        let tags = [("class", Value::Text("peak")), ("name", Value::Text("High Top")), ("ele", Value::Number(812.4))];
        w.add("mountain_peak", Geometry::Points, &tags, &[vec![(2300, 2300)]]);
        let f = read(w);
        let labels = place(&camera(16.0), &[(T, &f)], Theme::Light, &[], 0.0, &[]);
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].lines, ["High Top", "812 m"]);
        assert_eq!((labels[1].lines.len(), labels[1].sign.is_some()), (0, true));
        assert!(svg(&labels, Theme::Light, "m").contains("812 m"));
    }

    #[test]
    fn nothing_is_cut_or_covered() {
        let mut w = Writer::default();
        let c = camera(15.0);
        let grid = Grid::new(&c, T);
        // A place at the left edge, one beyond it, and one below the credits.
        let at = |x: f64, y: f64| (((x - grid.left) / grid.scale) as i32, ((y - grid.top) / grid.scale) as i32);
        for (name, spot) in
            [("Upper Longname", at(5.0, 100.0)), ("Lower Longname", at(-9.0, 200.0)), ("Foot", at(300.0, 392.0))]
        {
            w.add(
                "place",
                Geometry::Points,
                &[("class", Value::Text("village")), ("name", Value::Text(name))],
                &[vec![spot]],
            );
        }
        let f = read(w);
        let names = |around, taken: &[Area]| -> Vec<(String, f64)> {
            let all = place(&c, &[(T, &f)], Theme::Light, &[], around, taken);
            all.into_iter().map(|l| (l.lines.join(" "), l.x - text_width(&l.lines[0]) * l.size / 2.0)).collect()
        };
        let all = names(50.0, &[]);
        assert_eq!(all.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["Upper Longname", "Foot"]);
        assert!((0.0..10.0).contains(&all[0].1), "{all:?}");
        assert_eq!(names(0.0, &[Area { x0: 200.0, y0: 385.0, x1: 400.0, y1: 400.0 }]).len(), 1);
    }

    #[test]
    fn long_names_take_two_lines() {
        assert_eq!(split("Short", 9.0), ["Short"]);
        assert_eq!(split("The Long Garden of the North", 9.0), ["The Long Garden", "of the North"]);
        assert_eq!(split("Llanfairpwllgwyngyll", 5.0), ["Llanfairpwllgwyngyll"]);
        assert_eq!(split("Bozen/Bolzano/Bulsan/Balsan", 9.0), ["Bozen/Bolzano/", "Bulsan/Balsan"]);
        assert_eq!(split("Bozen / Bolzano und Meran", 9.0), ["Bozen / Bolzano", "und Meran"]);
        assert_eq!(split("Bridge/", 1.0), ["Bridge/"]);
        assert!(text_width("東京") > text_width("il"));
    }
}
