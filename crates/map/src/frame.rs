// SPDX-License-Identifier: Apache-2.0
//! One picture of the map with everything on it, ready to be shown.
//!
//! A `View` says what is wanted. `Maps::frame` makes a `Frame` of it, and that comes out in three
//! ways: as HTML whose tiles are loaded one by one (the fastest way for a map that moves), as one
//! SVG that holds all of its tiles, or as plain pixels without names (for small pictures in lists).
//!
//! While fingers move the map nothing is drawn: `Frame::transform` moves the last frame, which the
//! web view does on its own. A new frame is needed when `Frame::covers` says so.

use crate::{
    draw::{Look, Picture},
    heat::Heat,
    labels::{escape, split, svg, text_width, Area},
    maps::{lock, Maps, Missing},
    overlay::{arrows, colored, line, marks, MarkKind, Ramp, Shade},
    source::Credit,
    style::{css, Kind, Rgb, Theme},
    tile::Tile,
    view::{Camera, Margin, Placed},
};
use paceborne_core::{
    geo::{Bounds, Pos},
    units::Units,
};
use std::{
    fmt::Write as _,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

/// The amber of a route. It is the loudest colour on both maps.
pub const ROUTE: Rgb = 0xf2a33a;
const DARK_ROUTE_EDGE: Rgb = 0x0e1217;
/// The route on the light map has a dark brown edge, because amber on pale ground is weak.
const LIGHT_ROUTE_EDGE: Rgb = 0x7a430a;
const FONTS: &str = "Inter,system-ui,-apple-system,Roboto,'Segoe UI','Noto Sans',sans-serif";

/// How a line looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The route or the track that the page is about.
    Strong,
    /// Another choice that can be picked.
    Quiet,
    /// Still to come, or not on a way.
    Dashed,
}

/// Something on top of the map.
#[derive(Clone, Debug)]
pub enum Overlay {
    /// `None` breaks the line, as after a pause in another place.
    Line { way: Arc<[Option<Pos>]>, tone: Tone },
    /// Coloured by a value at each place, such as the speed.
    Shaded { way: Arc<[(Pos, Option<f64>)]>, shade: Shade },
    /// Small arrows in the direction of the line.
    Arrows { way: Arc<[Pos]> },
    /// Start, finish and distance marks. Each place has its metres from the start.
    Marks { way: Arc<[(Pos, f64)]> },
    /// Where the user is: metres of accuracy and degrees clockwise from north, if known.
    Here { pos: Pos, accuracy: Option<f64>, heading: Option<f64> },
    /// A place that was picked, with one or two letters or none.
    Pin { pos: Pos, text: String },
    /// Such as a privacy zone, in metres.
    Circle { pos: Pos, radius: f64 },
    /// Such as an area that is saved.
    Rectangle { area: Bounds },
    /// Where somebody has been.
    Heat(Arc<Heat>),
}

impl Overlay {
    pub fn route(way: impl IntoIterator<Item = Pos>, tone: Tone) -> Overlay {
        Overlay::Line { way: way.into_iter().map(Some).collect(), tone }
    }
}

/// What is wanted on the screen.
#[derive(Clone, Debug)]
pub struct View {
    pub camera: Camera,
    pub look: Look,
    pub units: Units,
    pub overlays: Vec<Overlay>,
    /// Kinds of places that are not named.
    pub hide: Vec<crate::features::Spot>,
    /// Names, numbers and signs.
    pub names: bool,
    /// Pixels beyond the screen that are made as well, so that the map can be moved.
    pub around: f64,
    /// Room at the edges that other things cover. Credits and scale stay out of it.
    pub margin: Margin,
    /// Writes the credits on the map. Without it they have to be shown right beside the map.
    pub credits: bool,
    pub scale: bool,
    /// Another number loads tiles again that were missing before.
    pub retry: u32,
}

impl View {
    pub fn new(camera: Camera, look: Look) -> View {
        View {
            camera,
            look,
            units: look.contours.unwrap_or(Units::Metric),
            overlays: vec![],
            hide: vec![],
            names: true,
            around: 0.0,
            margin: Margin::default(),
            credits: true,
            scale: false,
            retry: 0,
        }
    }
}

/// A tile of a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub placed: Placed,
    /// What `Maps::serve` takes. It changes when the picture would.
    pub path: String,
}

impl Shown {
    /// Left, top, width and height in whole pixels, so that no seam shows between two tiles.
    pub fn place(&self) -> [i64; 4] {
        whole(&self.placed)
    }
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub camera: Camera,
    pub look: Look,
    pub around: f64,
    pub units: Units,
    /// Photos below the tiles.
    pub ground: Vec<Shown>,
    pub tiles: Vec<Shown>,
    pub heat: Vec<Shown>,
    /// Lines and areas below the names, names, and marks above, as the inside of an SVG element.
    pub drawing: String,
    pub credits: Vec<Credit>,
    /// Why the map is not complete, as far as the names tell. Tiles have their own answer.
    pub missing: Option<Missing>,
    shapes: Shapes,
}

/// A simple thing to draw, for SVG and for pixels alike.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    /// Path data with straight lines only.
    Line {
        d: String,
        color: Rgb,
        width: f64,
        alpha: f64,
        dash: bool,
    },
    Fill {
        d: String,
        color: Rgb,
        alpha: f64,
    },
    Dot {
        x: f64,
        y: f64,
        r: f64,
        color: Rgb,
        alpha: f64,
        edge: Option<(Rgb, f64)>,
    },
    Text {
        x: f64,
        y: f64,
        size: f64,
        text: String,
        color: Rgb,
    },
}

#[derive(Clone, Debug, Default)]
struct Shapes {
    below: Vec<Shape>,
    above: Vec<Shape>,
    /// What the names keep out of.
    taken: Vec<Area>,
}

fn shapes(camera: &Camera, overlays: &[Overlay], theme: Theme, units: Units) -> Shapes {
    let mut s = Shapes::default();
    let p = theme.palette();
    let (route_edge, white) = match theme {
        Theme::Light => (LIGHT_ROUTE_EDGE, 0xffffff),
        Theme::Dark => (DARK_ROUTE_EDGE, 0xffffff),
    };
    let px = |meters: f64| meters / camera.meters_per_px();
    let ring = |x: f64, y: f64, r: f64| {
        let r = r.max(2.0);
        let mut d = String::new();
        for i in 0..72 {
            let (sin, cos) = (f64::from(i) * 5.0).to_radians().sin_cos();
            let _ = write!(d, "{}{:.1} {:.1}", if i == 0 { 'M' } else { 'L' }, x + r * cos, y + r * sin);
        }
        d + "Z"
    };
    for o in overlays {
        match o {
            Overlay::Line { way, tone } => {
                let d = line(camera, way.iter().copied());
                if d.is_empty() {
                    continue;
                }
                let l = |color, width, alpha, dash| Shape::Line { d: d.clone(), color, width, alpha, dash };
                match tone {
                    Tone::Strong => s.below.extend([l(route_edge, 7.0, 0.9, false), l(ROUTE, 4.6, 1.0, false)]),
                    Tone::Quiet => s.below.extend([l(p.halo, 6.0, 0.9, false), l(p.soft_ink, 3.4, 0.9, false)]),
                    Tone::Dashed => s.below.extend([l(p.halo, 5.5, 0.8, false), l(p.soft_ink, 3.0, 1.0, true)]),
                }
            }
            Overlay::Shaded { way, shade } => {
                let ramp = Ramp::fit(*shade, theme, way.iter().filter_map(|w| w.1));
                let runs = colored(camera, way, &ramp, theme);
                let edge = if theme == Theme::Light { 0xffffff } else { DARK_ROUTE_EDGE };
                s.below.extend(runs.iter().map(|r| Shape::Line {
                    d: r.d.clone(),
                    color: edge,
                    width: 7.6,
                    alpha: 0.95,
                    dash: false,
                }));
                s.below.extend(runs.into_iter().map(|r| {
                    let color = Rgb::from_str_radix(&r.color[1..], 16).unwrap_or(ROUTE);
                    Shape::Line { d: r.d, color, width: 4.6, alpha: 1.0, dash: false }
                }));
            }
            Overlay::Arrows { way } => {
                let d = arrows(camera, way, 90.0);
                let color = if theme == Theme::Light { 0x4a2704 } else { DARK_ROUTE_EDGE };
                s.below.push(Shape::Line { d, color, width: 1.4, alpha: 1.0, dash: false });
            }
            Overlay::Marks { way } => {
                for m in marks(camera, way, units, 64.0) {
                    let text = match m.kind {
                        MarkKind::Distance(n) => n.to_string(),
                        _ => String::new(),
                    };
                    let (x, y) = (m.x, m.y);
                    let r = if text.is_empty() { 6.5 } else { 7.0 + text.len() as f64 };
                    s.taken.push(Area::around(x, y, r + 1.5));
                    let dot = |r, color| Shape::Dot { x, y, r, color, alpha: 1.0, edge: None };
                    match m.kind {
                        MarkKind::Distance(_) => {
                            s.above.extend([dot(r + 1.2, white), dot(r, 0x171c23)]);
                            s.above.push(Shape::Text { x, y, size: 9.0, text, color: white });
                        }
                        // The start is a green dot, the end a dark ring, a loop both in one.
                        MarkKind::Start => s.above.extend([dot(8.0, white), dot(6.2, 0x1f8a5b)]),
                        MarkKind::Finish => s.above.extend([dot(8.0, white), dot(6.2, 0x171c23), dot(2.6, white)]),
                        MarkKind::Loop => s.above.extend([dot(8.6, white), dot(6.8, 0x171c23), dot(3.6, 0x35c184)]),
                    }
                }
            }
            Overlay::Here { pos, accuracy, heading } => {
                let (x, y) = camera.screen(*pos);
                let blue = if theme == Theme::Light { 0x2374b8 } else { 0x4f9fe0 };
                // A small circle would only be a blur around the dot.
                if let Some(r) = accuracy.map(px).filter(|r| *r > 14.0) {
                    s.below.push(Shape::Fill { d: ring(x, y, r.min(4000.0)), color: blue, alpha: 0.14 });
                }
                if let Some(h) = heading.filter(|h| h.is_finite()) {
                    let at = |turn: f64, r: f64| {
                        let (sin, cos) = (h + turn).to_radians().sin_cos();
                        (x + sin * r, y - cos * r)
                    };
                    let (a, tip, b) = (at(-38.0, 11.0), at(0.0, 19.0), at(38.0, 11.0));
                    let d = format!("M{:.1} {:.1}L{:.1} {:.1}L{:.1} {:.1}Z", a.0, a.1, tip.0, tip.1, b.0, b.1);
                    s.above.push(Shape::Fill { d, color: blue, alpha: 1.0 });
                }
                s.above.push(Shape::Dot { x, y, r: 7.5, color: blue, alpha: 1.0, edge: Some((white, 2.5)) });
                s.taken.push(Area::around(x, y, 12.0));
            }
            Overlay::Pin { pos, text } => {
                let (x, y) = camera.screen(*pos);
                let color = 0x171c23;
                s.above.push(Shape::Dot { x, y, r: 10.0, color, alpha: 1.0, edge: Some((white, 2.0)) });
                if text.is_empty() {
                    s.above.push(Shape::Dot { x, y, r: 3.6, color: ROUTE, alpha: 1.0, edge: None });
                } else {
                    s.above.push(Shape::Text { x, y, size: 10.5, text: text.clone(), color: white });
                }
                s.taken.push(Area::around(x, y, 12.0));
            }
            Overlay::Circle { pos, radius } => {
                let (x, y) = camera.screen(*pos);
                let d = ring(x, y, px(*radius));
                s.below.push(Shape::Fill { d: d.clone(), color: p.soft_ink, alpha: 0.18 });
                s.below.push(Shape::Line { d, color: p.soft_ink, width: 1.6, alpha: 0.9, dash: true });
            }
            Overlay::Rectangle { area } => {
                let (x0, y0) = camera.screen(Pos::new(area.north, area.west));
                let (x1, y1) = camera.screen(Pos::new(area.south, area.east));
                let d = format!("M{x0:.1} {y0:.1}L{x1:.1} {y0:.1}L{x1:.1} {y1:.1}L{x0:.1} {y1:.1}Z");
                s.below.push(Shape::Fill { d: d.clone(), color: ROUTE, alpha: 0.12 });
                s.below.push(Shape::Line { d, color: route_edge, width: 1.8, alpha: 0.9, dash: false });
            }
            Overlay::Heat(_) => {}
        }
    }
    s
}

fn write_shapes(out: &mut String, shapes: &[Shape]) {
    let alpha = |name: &str, a: f64| if a < 1.0 { format!(" {name}=\"{a}\"") } else { String::new() };
    for s in shapes {
        let _ = match s {
            Shape::Line { d, color, width, alpha: a, dash } => write!(
                out,
                "<path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\"{}{} stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                css(*color),
                alpha("stroke-opacity", *a),
                if *dash { format!(" stroke-dasharray=\"{} {}\"", width * 1.6, width * 2.0) } else { String::new() },
            ),
            Shape::Fill { d, color, alpha: a } => {
                write!(out, "<path d=\"{d}\" fill=\"{}\"{}/>", css(*color), alpha("fill-opacity", *a))
            }
            Shape::Dot { x, y, r, color, alpha: a, edge } => write!(
                out,
                "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"{r:.1}\" fill=\"{}\"{}{}/>",
                css(*color),
                alpha("fill-opacity", *a),
                edge.map_or_else(String::new, |(c, w)| format!(" stroke=\"{}\" stroke-width=\"{w}\"", css(c))),
            ),
            Shape::Text { x, y, size, text, color } => write!(
                out,
                "<text x=\"{x:.1}\" y=\"{:.1}\" font-size=\"{size}\" font-weight=\"700\" text-anchor=\"middle\" fill=\"{}\">{}</text>",
                y + size * 0.35,
                css(*color),
                escape(text),
            ),
        };
    }
}

/// The credits in the lower right corner on a pale ground, and the scale at the left above them.
/// Gives the SVG and what the names have to keep out of.
fn corner(view: &View, theme: Theme, credits: &[Credit]) -> (String, Vec<Area>) {
    const SIZE: f64 = 9.0;
    let (c, p, m) = (&view.camera, theme.palette(), view.margin);
    let (mut out, mut taken) = (String::new(), Vec::new());
    let mut foot = c.height - m.bottom;
    if view.credits && !credits.is_empty() {
        let text = credits.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(" · ");
        let room = (c.width - m.left - m.right - 14.0).max(40.0);
        let lines = split(&text, room / SIZE);
        let wide = lines.iter().map(|l| text_width(l)).fold(0.0, f64::max) * SIZE + 10.0;
        let high = lines.len() as f64 * 11.5 + 4.0;
        let (right, top) = (c.width - m.right, foot - high);
        let _ = write!(
            out,
            "<path d=\"M{:.1} {foot:.1}V{:.1}q0-5 5-5H{right:.1}V{foot:.1}z\" fill=\"{}\" fill-opacity=\"0.82\"/>",
            right - wide,
            top + 5.0,
            css(p.halo),
        );
        for (i, l) in lines.iter().enumerate() {
            let _ = write!(
                out,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{SIZE}\" text-anchor=\"end\" fill=\"{}\">{}</text>",
                right - 5.0,
                top + 10.5 + i as f64 * 11.5,
                css(p.soft_ink),
                escape(l),
            );
        }
        taken.push(Area { x0: right - wide, y0: top, x1: right, y1: foot });
        foot = top;
    }
    if view.scale {
        let (text, long) = c.scale_bar(90.0, view.units);
        let (x, y) = (m.left + 10.0, foot - 8.0);
        for (color, width) in [(p.halo, 4.0), (p.ink, 1.6)] {
            let _ = write!(
                out,
                "<path d=\"M{x:.1} {:.1}v5h{long:.1}v-5\" fill=\"none\" stroke=\"{}\" stroke-width=\"{width}\"/>",
                y - 5.0,
                css(color),
            );
        }
        let _ = write!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" font-weight=\"600\" fill=\"{}\" stroke=\"{}\" stroke-width=\"3\" paint-order=\"stroke\">{text}</text>",
            x + 4.0,
            y - 4.0,
            css(p.ink),
            css(p.halo),
        );
        taken.push(Area { x0: x - 4.0, y0: y - 18.0, x1: x + long + 4.0, y1: y + 4.0 });
    }
    (out, taken)
}

/// The part of the path of a tile that says how it looks.
fn look_name(look: &Look) -> String {
    let contours = match look.contours {
        None => 'n',
        Some(Units::Metric) => 'm',
        Some(Units::Imperial) => 'f',
    };
    let theme = if look.theme == Theme::Light { 'l' } else { 'd' };
    format!("{theme}{}{contours}{}{}", if look.hills { 'h' } else { 'n' }, look.kind.letter(), look.side)
}

fn read_look(name: &str) -> Option<Look> {
    let mut c = name.chars();
    let theme = match c.next()? {
        'l' => Theme::Light,
        'd' => Theme::Dark,
        _ => return None,
    };
    let hills = c.next()? == 'h';
    let contours = match c.next()? {
        'n' => None,
        'm' => Some(Units::Metric),
        'f' => Some(Units::Imperial),
        _ => return None,
    };
    let kind = Kind::from_letter(c.next()?)?;
    let side = c.as_str().parse().ok().filter(|s| (64..=2048).contains(s))?;
    Some(Look { theme, side, hills, contours, kind })
}

impl Maps {
    /// Everything for a view but the tiles. With `names` it waits for the map data, so do not call
    /// it on the thread of the user interface.
    pub fn frame(&self, view: &View) -> Frame {
        let look = view.look;
        // Light words read best over a photo.
        let theme = if look.kind == Kind::Photo { Theme::Dark } else { look.theme };
        let shapes = shapes(&view.camera, &view.overlays, theme, view.units);
        let mut credits = self.credits();
        // No hills are drawn over a photo.
        if let Some(heights) = self.settings().heights.filter(|_| look.kind == Kind::Photo) {
            credits.retain(|c| !heights.credits.contains(c));
        }
        let (corner, mut taken) = corner(view, theme, &credits);
        let mut drawing = String::new();
        write_shapes(&mut drawing, &shapes.below);
        let mut missing = None;
        if view.names {
            taken.extend(&shapes.taken);
            let (mut labels, why) = self.names(&view.camera, theme, &view.hide, view.around, &taken);
            missing = why;
            for label in &mut labels {
                if let (Some(height), Some(line)) = (label.height, label.lines.last_mut()) {
                    *line = view.units.height(height);
                }
            }
            // Frames may lie over each other for a moment, so each has its own names for lines.
            static COUNT: AtomicU32 = AtomicU32::new(0);
            drawing += &svg(&labels, theme, &format!("p{}-", COUNT.fetch_add(1, Ordering::Relaxed)));
        }
        write_shapes(&mut drawing, &shapes.above);
        drawing += &corner;

        let placed = view.camera.visible(view.around);
        let shown = |start: &str| -> Vec<Shown> {
            let path = |t: Tile| format!("{start}/{}/{}/{}/{}.png", look_name(&look), t.z, t.x, t.y);
            placed.iter().map(|p| Shown { placed: *p, path: path(p.tile) }).collect()
        };
        let tiles = shown(&format!("map/{}.{}", self.version(), view.retry));
        let photos = self.settings().photos.filter(|_| look.kind == Kind::Photo);
        let ground = photos.map_or_else(Vec::new, |s| {
            let path = |t: Tile| format!("photo/{}.{}/{}/{}/{}.jpg", self.version(), view.retry, t.z, t.x, t.y);
            let all = view.camera.visible_to(view.around, s.deepest);
            all.into_iter().map(|p| Shown { placed: p, path: path(p.tile) }).collect()
        });
        let heat = view.overlays.iter().find_map(|o| if let Overlay::Heat(h) = o { Some(h) } else { None });
        let heat = heat.map_or_else(Vec::new, |h| {
            *lock(&self.heat) = Some(h.clone());
            shown(&format!("heat/{}", h.id())).into_iter().filter(|s| h.touches(s.placed.tile)).collect()
        });
        Frame {
            camera: view.camera,
            look,
            around: view.around,
            units: view.units,
            ground,
            tiles,
            heat,
            drawing,
            credits,
            missing,
            shapes,
        }
    }

    /// The PNG for the path of a tile in a frame, or nothing when the path is not one of these.
    /// Any thread may ask.
    pub fn serve(&self, path: &str) -> Option<crate::Drawn> {
        let path = path.trim_start_matches('/');
        if let Some(photo) = path.strip_prefix("photo/") {
            let mut parts = photo.strip_suffix(".jpg")?.split('/').skip(1);
            let mut next = || parts.next()?.parse::<u32>().ok();
            let tile = Tile::new(next()?.try_into().ok()?, next()?, next()?)?;
            return Some(self.photo(tile));
        }
        let mut parts = path.strip_suffix(".png")?.split('/');
        let (kind, version, look) = (parts.next()?, parts.next()?, read_look(parts.next()?)?);
        let (z, x, y) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let tile = Tile::new(z, x, y)?;
        match (kind, parts.next()) {
            ("map", None) => Some(self.picture(tile, &look)),
            ("heat", None) => {
                let heat = lock(&self.heat).clone().filter(|h| h.id().to_string() == version)?;
                // An empty one, because a web view draws a frame around a picture that is not there.
                let empty = || Picture { wide: 1, side: 1, pixels: vec![0; 4], opaque: false };
                let png = heat.tile(tile, look.theme, look.side).unwrap_or_else(empty).png();
                Some(crate::Drawn { png: Arc::new(png), missing: None })
            }
            _ => None,
        }
    }

    /// Several things at once on a few threads, in order.
    fn at_once<T: Sync, R: Send>(&self, all: &[T], make: impl Fn(&T) -> R + Sync) -> Vec<R> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let cores = std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 4);
        let mut out: Vec<(usize, R)> = std::thread::scope(|scope| {
            let work = || {
                let mut mine = Vec::new();
                while let Some((i, item)) =
                    Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, all.get(i)?)))
                {
                    mine.push((i, make(item)));
                }
                mine
            };
            let threads: Vec<_> = (1..cores.min(all.len())).map(|_| scope.spawn(work)).collect();
            let mut out = work();
            for t in threads {
                out.extend(t.join().unwrap_or_default());
            }
            out
        });
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|o| o.1).collect()
    }

    /// The whole frame as one SVG that needs nothing else. The second value says why something is
    /// missing in it.
    pub fn svg(&self, frame: &Frame) -> (String, Option<Missing>) {
        let c = &frame.camera;
        let ground = self.at_once(&frame.ground, |t| self.serve(&t.path));
        let drawn = self.at_once(&frame.tiles, |t| self.serve(&t.path));
        let heat = self.at_once(&frame.heat, |t| self.serve(&t.path));
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}\" height=\"{1}\" viewBox=\"0 0 {0} {1}\" font-family=\"{FONTS}\"><rect width=\"100%\" height=\"100%\" fill=\"{2}\"/>",
            c.width, c.height, css(frame.look.theme.palette().land),
        );
        let mut missing = frame.missing.clone();
        let all = frame.ground.iter().chain(&frame.tiles).chain(&frame.heat);
        let below = if frame.ground.is_empty() { frame.tiles.len() } else { frame.ground.len() };
        for (i, (t, drawn)) in all.zip(ground.into_iter().chain(drawn).chain(heat)).enumerate() {
            let Some(drawn) = drawn else { continue };
            let kind = drawn.kind();
            missing = missing.or(drawn.missing);
            let [left, top, wide, high] = whole(&t.placed);
            // The ground overlaps a little, or a picture that is made larger shows seams.
            let more = if i < below { 0.5 } else { 0.0 };
            let (wide, high) = (wide as f64 + more, high as f64 + more);
            let _ = write!(
                out,
                "<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" href=\"data:{};base64,{}\"/>",
                left,
                top,
                wide,
                high,
                kind,
                base64(&drawn.png),
            );
        }
        out += &frame.drawing;
        out += "</svg>";
        (out, missing)
    }

    /// The map and what lies on it as pixels, `scale` for each CSS pixel. It has no text, so the
    /// credits have to stand beside it. In place of photos it shows the streets.
    pub fn still(&self, frame: &Frame, scale: f64) -> (Picture, Option<Missing>) {
        let scale = scale.clamp(0.25, 4.0);
        let size = |v: f64| ((v * scale).round() as u32).clamp(1, 4096);
        let (wide, side) = (size(frame.camera.width), size(frame.camera.height));
        let Some(mut pixels) = Pixmap::new(wide, side) else {
            return (Picture { wide: 0, side: 0, pixels: vec![], opaque: true }, None);
        };
        pixels.fill(solid(frame.look.theme.palette().land, 1.0));
        let plain = match frame.look.kind {
            Kind::Photo => Look { kind: Kind::Street, contours: None, ..frame.look },
            _ => frame.look,
        };
        let look = |p: &Placed| Look { side: ((p.side * scale).ceil() as u32).clamp(64, 2048), ..plain };
        let tiles = self.at_once(&frame.tiles, |t| self.render(t.placed.tile, &look(&t.placed)));
        let heat = lock(&self.heat).clone();
        let heat = self.at_once(&frame.heat, |t| {
            heat.as_ref().and_then(|h| h.tile(t.placed.tile, frame.look.theme, look(&t.placed).side))
        });
        let mut missing = frame.missing.clone();
        let mut put = |t: &Shown, picture: Picture| {
            let at = |v: f64| (v * scale).floor() as i32;
            let size = tiny_skia::IntSize::from_wh(picture.wide, picture.side);
            if let Some(tile) = size.and_then(|s| Pixmap::from_vec(picture.pixels, s)) {
                let (left, top) = (at(t.placed.left), at(t.placed.top));
                pixels.draw_pixmap(left, top, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }
        };
        for (t, (picture, why)) in frame.tiles.iter().zip(tiles) {
            missing = missing.or(why);
            put(t, picture);
        }
        for (t, picture) in frame.heat.iter().zip(heat) {
            if let Some(picture) = picture {
                put(t, picture);
            }
        }
        let grow = Transform::from_scale(scale as f32, scale as f32);
        for s in frame.shapes.below.iter().chain(&frame.shapes.above) {
            paint(&mut pixels, s, grow);
        }
        (Picture { wide, side, pixels: pixels.take(), opaque: true }, missing)
    }
}

/// Left, top, width and height in whole pixels. Two tiles side by side share an edge, so that no
/// seam shows between them and neither lies over the other.
fn whole(p: &Placed) -> [i64; 4] {
    let edge = |v: f64| v.round() as i64;
    let (left, top) = (edge(p.left), edge(p.top));
    [left, top, edge(p.left + p.side) - left, edge(p.top + p.side) - top]
}

impl Frame {
    /// The inside of an element with the size of the camera and `position: relative; overflow:
    /// hidden`. `base` comes before the path of each tile, such as "/tiles/".
    pub fn html(&self, base: &str) -> String {
        let c = &self.camera;
        let mut out = String::with_capacity(self.drawing.len() + self.tiles.len() * 200);
        for t in self.ground.iter().chain(&self.tiles).chain(&self.heat) {
            let [left, top, wide, high] = whole(&t.placed);
            let _ = write!(
                out,
                "<img alt=\"\" draggable=\"false\" decoding=\"async\" src=\"{base}{}\" style=\"position:absolute;max-width:none;left:{}px;top:{}px;width:{}px;height:{}px\">",
                t.path,
                left,
                top,
                wide,
                high,
            );
        }
        out += &self.names();
        debug_assert!(c.width > 0.0);
        out
    }

    /// Everything but the tiles as one SVG element, for those who place the tiles themselves.
    pub fn names(&self) -> String {
        format!("{}{}</svg>", self.sheet(), self.drawing)
    }

    fn sheet(&self) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{0}\" height=\"{1}\" viewBox=\"0 0 {0} {1}\" style=\"position:absolute;left:0;top:0;overflow:visible;pointer-events:none\" font-family=\"{FONTS}\">",
            self.camera.width, self.camera.height,
        )
    }

    /// More things in one SVG element that lies over this frame. A run in progress is drawn so
    /// each second, and the frame below stays.
    pub fn over(&self, overlays: &[Overlay]) -> String {
        let shapes = shapes(&self.camera, overlays, self.look.theme, self.units);
        let mut out = self.sheet();
        write_shapes(&mut out, &shapes.below);
        write_shapes(&mut out, &shapes.above);
        out + "</svg>"
    }

    /// Scale and shift in pixels that bring this frame to where `now` wants it, for an origin in
    /// the upper left corner.
    pub fn shift(&self, now: &Camera) -> (f64, f64, f64) {
        let scale = (now.zoom - self.camera.zoom).exp2();
        let (x, y) = now.screen(self.camera.center);
        (scale, x - scale * self.camera.width / 2.0, y - scale * self.camera.height / 2.0)
    }

    /// The same as CSS. The element also needs `transform-origin: 0 0`.
    pub fn transform(&self, now: &Camera) -> String {
        let (scale, x, y) = self.shift(now);
        format!("translate3d({x:.2}px,{y:.2}px,0) scale({scale:.5})")
    }

    /// False when the camera has gone so far that a new frame is needed.
    pub fn covers(&self, now: &Camera) -> bool {
        let (scale, x, y) = self.shift(now);
        let room = self.around * scale;
        (now.zoom - self.camera.zoom).abs() < 0.35
            && (now.width - self.camera.width).abs() < 0.5
            && (now.height - self.camera.height).abs() < 0.5
            && x - room <= 0.5
            && y - room <= 0.5
            && x + self.camera.width * scale + room >= now.width - 0.5
            && y + self.camera.height * scale + room >= now.height - 0.5
    }
}

fn solid(rgb: Rgb, alpha: f64) -> Color {
    let part = |shift: u32| (rgb >> shift & 255) as f32 / 255.0;
    Color::from_rgba(part(16), part(8), part(0), alpha.clamp(0.0, 1.0) as f32).unwrap_or(Color::BLACK)
}

/// Reads the path data that this crate writes: `M x y`, `L x y` and `Z`.
fn read_path(d: &str) -> Option<Path> {
    let mut path = PathBuilder::new();
    let mut open = false;
    for part in d.split_inclusive(['M', 'L', 'Z']) {
        // Each part ends with the letter of the next one.
        let (numbers, letter) = part.split_at(part.len() - usize::from(part.ends_with(['M', 'L', 'Z'])));
        if let Some((x, y)) = numbers.trim().split_once(' ') {
            let (x, y) = (x.parse().ok()?, y.parse().ok()?);
            if open {
                path.line_to(x, y);
            } else {
                path.move_to(x, y);
            }
        }
        match letter {
            "M" => open = false,
            "L" => open = true,
            "Z" => path.close(),
            _ => {}
        }
    }
    path.finish()
}

fn paint(pixels: &mut Pixmap, shape: &Shape, grow: Transform) {
    let ink = |color: Rgb, alpha: f64| {
        let mut ink = Paint { anti_alias: true, ..Paint::default() };
        ink.set_color(solid(color, alpha));
        ink
    };
    match shape {
        Shape::Line { d, color, width, alpha, dash } => {
            let Some(path) = read_path(d) else { return };
            let w = *width as f32;
            let stroke = Stroke {
                width: w,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                dash: if *dash { tiny_skia::StrokeDash::new(vec![w * 1.6, w * 2.0], 0.0) } else { None },
                ..Stroke::default()
            };
            pixels.stroke_path(&path, &ink(*color, *alpha), &stroke, grow, None);
        }
        Shape::Fill { d, color, alpha } => {
            if let Some(path) = read_path(d) {
                pixels.fill_path(&path, &ink(*color, *alpha), FillRule::Winding, grow, None);
            }
        }
        Shape::Dot { x, y, r, color, alpha, edge } => {
            let circle = |r: f64| PathBuilder::from_circle(*x as f32, *y as f32, r as f32);
            if let Some((path, color)) = edge.and_then(|(c, w)| Some((circle(r + w / 2.0)?, c))) {
                pixels.fill_path(&path, &ink(color, *alpha), FillRule::Winding, grow, None);
            }
            if let Some(path) = circle(r - edge.map_or(0.0, |e| e.1 / 2.0)) {
                pixels.fill_path(&path, &ink(*color, *alpha), FillRule::Winding, grow, None);
            }
        }
        Shape::Text { .. } => {}
    }
}

/// Bytes as text for a data address.
pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = three.iter().fold(0u32, |a, b| a << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for i in 0..4 {
            let letter = LETTERS[(all >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= three.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

/// A picture as the address of an image, for `<img src=...>`.
pub fn data_url(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", base64(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::tests::maps;

    const HOME: Pos = Pos { lat: 47.0, lon: 8.0 };

    fn view(zoom: f64) -> View {
        let look = Look { side: 128, ..Look::default() };
        View::new(Camera::new(HOME, zoom, 390.0, 600.0), look)
    }

    fn way() -> Vec<Pos> {
        (0..=40).map(|i| HOME.moved(90.0, f64::from(i) * 25.0 - 500.0)).collect()
    }

    fn pixel(p: &Picture, x: f64, y: f64) -> [u8; 4] {
        let i = (y as usize * p.wide as usize + x as usize) * 4;
        p.pixels[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn one_picture_holds_everything() {
        let (_, maps) = maps(true);
        let mut v = view(14.3);
        v.overlays = vec![
            Overlay::route(way(), Tone::Strong),
            Overlay::Marks { way: way().into_iter().enumerate().map(|(i, p)| (p, i as f64 * 25.0)).collect() },
            Overlay::Here { pos: HOME, accuracy: Some(300.0), heading: Some(90.0) },
            Overlay::Pin { pos: HOME.moved(0.0, 400.0), text: "A&".into() },
            Overlay::Circle { pos: HOME.moved(180.0, 900.0), radius: 300.0 },
        ];
        v.scale = true;
        let frame = maps.frame(&v);
        let (svg, missing) = maps.svg(&frame);
        assert_eq!(missing, None);
        assert_eq!(svg.matches("<image ").count(), frame.tiles.len());
        assert!(frame.tiles.len() >= 6 && svg.contains("OpenStreetMap") && svg.contains("A&amp;"));
        assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>") && svg.matches("<svg").count() == 1);
        assert!(svg.contains("href=\"data:image/png;base64,iVBORw0KGgo"), "a PNG");
        let page = frame.html("/tiles/");
        assert_eq!(page.matches("src=\"/tiles/map/").count(), frame.tiles.len());
        assert!(!page.contains("base64"));
    }

    #[test]
    fn tiles_meet_without_a_gap_or_an_overlap() {
        for zoom in [13.0, 14.3, 15.71] {
            let all: Vec<[i64; 4]> = view(zoom).camera.visible(0.0).iter().map(whole).collect();
            assert!(all.iter().all(|t| t[0] <= 0 || all.iter().any(|o| o[0] + o[2] == t[0])), "{all:?}");
            assert!(all.iter().all(|t| t[1] <= 0 || all.iter().any(|o| o[1] + o[3] == t[1])), "{all:?}");
            assert!(all.iter().any(|t| t[0] + t[2] >= 390) && all.iter().any(|t| t[1] + t[3] >= 600));
        }
    }

    #[test]
    fn a_still_shows_the_route_where_it_is() {
        let (_, maps) = maps(true);
        let mut v = view(14.0);
        v.overlays = vec![Overlay::route(way(), Tone::Strong)];
        let frame = maps.frame(&v);
        let (still, missing) = maps.still(&frame, 0.5);
        assert_eq!((still.wide, still.side, missing), (195, 300, None));
        // The middle of the line lies in the middle of the picture, and it is amber.
        assert_eq!(pixel(&still, 97.0, 150.0), [0xf2, 0xa3, 0x3a, 255]);
        assert_ne!(pixel(&still, 97.0, 160.0)[..3], [0xf2, 0xa3, 0x3a]);
        let end = v.camera.screen(HOME.moved(90.0, 500.0)).0 / 2.0;
        assert_eq!(pixel(&still, end - 3.0, 150.0)[..3], [0xf2, 0xa3, 0x3a]);
        assert_ne!(pixel(&still, end + 8.0, 150.0)[..3], [0xf2, 0xa3, 0x3a]);
    }

    #[test]
    fn tiles_are_served_by_their_path() {
        let (_, maps) = maps(true);
        let frame = maps.frame(&view(13.0));
        let t = &frame.tiles[0];
        let drawn = maps.serve(&t.path).unwrap();
        assert!(drawn.missing.is_none());
        assert_eq!(drawn.png, maps.picture(t.placed.tile, &frame.look).png);
        for bad in ["", "map", "map/1.0/lhms128/3/9/1.png", "map/1.0/lhmx128/3/1/1.png", "map/1.0/lhms9/3/1/1.png"] {
            assert!(maps.serve(bad).is_none(), "{bad}");
        }
        assert!(maps.serve(&t.path.replace(".png", "/1.png")).is_none());
        // Other settings give other paths, so that no old picture stays.
        let mut settings = maps.settings();
        settings.heights = None;
        maps.change(settings).unwrap();
        assert_ne!(maps.frame(&view(13.0)).tiles[0].path, t.path);
        for look in [
            Look::default(),
            Look { theme: Theme::Dark, side: 256, hills: false, contours: None, kind: Kind::Facing },
            Look { contours: Some(Units::Imperial), ..Look::default() },
        ] {
            assert_eq!(read_look(&look_name(&look)), Some(look));
        }
    }

    #[test]
    fn photos_lie_below_the_ways() {
        let (fake, maps) = maps(true);
        let mut v = view(16.0);
        assert!(maps.frame(&v).ground.is_empty() && maps.credits().iter().all(|c| !c.text.contains("EOX")));
        v.look.kind = Kind::Photo;
        maps.change(crate::Settings { kind: Kind::Photo, ..maps.settings() }).unwrap();
        let frame = maps.frame(&v);
        assert!(frame.credits.iter().any(|c| c.text.contains("EOX")));
        assert!(frame.credits.iter().all(|c| !c.text.contains("Terrain")));
        // The source ends at 14, so these are four times as wide as those of the ways.
        assert!(frame.ground.iter().all(|t| t.placed.tile.z == 14) && frame.ground.len() < frame.tiles.len());
        let photo = maps.serve(&frame.ground[0].path).unwrap();
        assert_eq!((photo.kind(), photo.missing), ("image/jpeg", None));
        let t = frame.ground[0].placed.tile;
        assert!(fake.log.lock().unwrap().iter().any(|l| l.0.ends_with(&format!("/g/14/{}/{}.jpg", t.y, t.x))));
        let ways = maps.render(frame.tiles[0].placed.tile, &frame.look).0;
        assert!(!ways.opaque && ways.pixels.chunks(4).any(|p| p[3] == 0));
        let (svg, missing) = maps.svg(&frame);
        assert_eq!((svg.matches("data:image/jpeg").count(), missing), (frame.ground.len(), None));
        // Without the network nothing is asked, and an empty picture takes the place.
        maps.change(crate::Settings { online: false, ..maps.settings() }).unwrap();
        let far = maps.serve("photo/1.0/14/1/1.jpg").unwrap();
        assert_eq!((far.kind(), far.missing), ("image/png", Some(Missing::Off)));
        // Small pictures in lists have no photos.
        assert_eq!(pixel(&maps.still(&frame, 1.0).0, 5.0, 5.0)[3], 255);
    }

    #[test]
    fn heat_has_tiles_only_where_somebody_was() {
        let (_, maps) = maps(true);
        let mut v = view(15.0);
        let heat = Arc::new(Heat::new([way()]));
        v.overlays = vec![Overlay::Heat(heat)];
        let frame = maps.frame(&v);
        assert!(!frame.heat.is_empty() && frame.heat.len() < frame.tiles.len());
        let served = frame.heat.iter().filter_map(|h| maps.serve(&h.path)).count();
        assert_eq!(served, frame.heat.len());
        assert_eq!(maps.svg(&frame).0.matches("<image ").count(), frame.tiles.len() + served);
        let plain = maps.still(&maps.frame(&view(15.0)), 1.0).0;
        assert_ne!(pixel(&maps.still(&frame, 1.0).0, 195.0, 300.0), pixel(&plain, 195.0, 300.0));
    }

    #[test]
    fn an_old_frame_moves_with_the_fingers() {
        let (_, maps) = maps(false);
        let mut v = view(14.0);
        (v.around, v.names) = (120.0, false);
        let frame = maps.frame(&v);
        assert!(frame.covers(&v.camera));
        assert_eq!(frame.transform(&v.camera), "translate3d(0.00px,0.00px,0) scale(1.00000)");
        let near = v.camera.pan(100.0, -50.0);
        let (scale, x, y) = frame.shift(&near);
        assert!((scale - 1.0).abs() < 1e-9 && (x - 100.0).abs() < 0.01 && (y + 50.0).abs() < 0.01);
        assert!(frame.covers(&near) && !frame.covers(&v.camera.pan(125.0, 0.0)));
        // A place stays under the finger while the map grows.
        let large = v.camera.zoom_at(100.0, 200.0, 0.3);
        let (scale, x, y) = frame.shift(&large);
        assert!((100.0 * scale + x - 100.0).abs() < 0.01 && (200.0 * scale + y - 200.0).abs() < 0.01);
        assert!(frame.covers(&large) && !frame.covers(&v.camera.zoom_at(100.0, 200.0, 0.6)));
        // Smaller than the screen: the edges would show.
        assert!(!frame.covers(&v.camera.zoom_at(0.0, 0.0, -0.34)));
    }

    #[test]
    fn a_run_in_progress_lies_over_the_frame() {
        let (_, maps) = maps(false);
        let mut v = view(16.0);
        v.names = false;
        let frame = maps.frame(&v);
        let here = Overlay::Here { pos: HOME, accuracy: Some(3.0), heading: None };
        let over = frame.over(&[Overlay::route(way(), Tone::Strong), here]);
        assert!(over.contains("cx=\"195.0\" cy=\"300.0\"") && over.contains("stroke=\"#f2a33a\""));
        assert_eq!(over.matches("<svg").count(), over.matches("</svg>").count());
        assert!(!over.contains("fill-opacity"), "no circle for a good position");
    }

    #[test]
    fn without_a_network_it_says_so() {
        let (_, maps) = maps(false);
        let frame = maps.frame(&view(14.0));
        assert_eq!(frame.missing, Some(Missing::Off));
        assert_eq!(maps.svg(&frame).1, Some(Missing::Off));
    }

    #[test]
    fn credits_stay_on_a_narrow_screen() {
        let (_, maps) = maps(false);
        for wide in [240.0, 320.0, 393.0, 1280.0] {
            let v = View::new(Camera::new(HOME, 12.0, wide, 500.0), Look::default());
            let (_, taken) = corner(&v, Theme::Light, &maps.credits());
            assert!(taken[0].x0 >= 0.0 && taken[0].x1 <= wide && taken[0].y1 <= 500.0, "{wide}: {taken:?}");
        }
    }

    #[test]
    fn writes_base64_as_the_standard_does() {
        // The examples of RFC 4648.
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
        assert_eq!(data_url("text/plain", b"foo"), "data:text/plain;base64,Zm9v");
    }
}
