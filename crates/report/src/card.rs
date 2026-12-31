// SPDX-License-Identifier: Apache-2.0
//! A picture to send to others: a name, some values and the shape of the way, or bars for a longer
//! time. Unless a map is asked for, it has no names of places, so it does not say where it was.

use paceborne_core::geo::Pos;
use std::fmt::Write as _;

/// Pixels of the picture for each one of the map, so that its names can be read on a phone.
pub const MAP_SCALE: f64 = 2.0;
const MARGIN: f64 = 80.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    #[default]
    Dark,
    Light,
    /// Nothing behind it, to lay over something else.
    Clear,
    /// A photo is drawn below it.
    Photo,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value {
    pub name: String,
    pub text: String,
    pub unit: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shape {
    #[default]
    Post,
    /// The full height of a phone.
    Tall,
    Wide,
}

impl Shape {
    pub fn size(self) -> (u32, u32) {
        match self {
            Shape::Post => (1080, 1350),
            Shape::Tall => (1080, 1920),
            Shape::Wide => (1920, 1080),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    pub sub: String,
    /// At most six are drawn.
    pub values: Vec<Value>,
    /// Pieces, because a private place can lie in the middle.
    pub way: Vec<Vec<Pos>>,
    /// SVG of a map in place of the shape, made for [`Card::room`].
    pub map: Option<String>,
    /// Bars in place of the way, each with a short name below it. What they show is in `bars_name`.
    pub bars: Vec<(String, f64)>,
    pub bars_name: String,
    /// A dot on the way.
    pub at: Option<Pos>,
    /// The way in a corner, so that what is below can be seen.
    pub small: bool,
    pub ground: Ground,
    pub shape: Shape,
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Lines of at most `most` letters. What does not fit in the last one ends with dots.
fn wrap(text: &str, most: usize, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= most => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.into()),
        }
    }
    let more = out.len() > lines;
    out.truncate(lines);
    let last = out.len().saturating_sub(1);
    for (i, line) in out.iter_mut().enumerate() {
        if line.chars().count() > most || (more && i == last) {
            *line = line.chars().take(most - 1).collect::<String>().trim_end().to_string() + "\u{2026}";
        }
    }
    out
}

type Spot = (f64, f64);

/// How a place becomes a spot in a box that holds the whole way, north up, as large as it goes.
fn fit(way: &[Vec<Pos>], (left, top, wide, high): (f64, f64, f64, f64)) -> Option<impl Fn(&Pos) -> Spot> {
    let first = *way.iter().flatten().next()?;
    // Around the world on the short side.
    let east = move |p: &Pos| (p.lon - first.lon + 540.0).rem_euclid(360.0) - 180.0;
    let narrow = first.lat.to_radians().cos().max(0.01);
    let flat = move |p: &Pos| (east(p) * narrow, first.lat - p.lat);
    let (mut a, mut b) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for (x, y) in way.iter().flatten().map(flat) {
        (a, b) = ((a.0.min(x), a.1.min(y)), (b.0.max(x), b.1.max(y)));
    }
    let scale = (wide / (b.0 - a.0).max(1e-7)).min(high / (b.1 - a.1).max(1e-7));
    let (dx, dy) = (left + (wide - (b.0 - a.0) * scale) / 2.0, top + (high - (b.1 - a.1) * scale) / 2.0);
    Some(move |p: &Pos| {
        let (x, y) = flat(p);
        (dx + (x - a.0) * scale, dy + (y - a.1) * scale)
    })
}

/// The pieces of the way as lines, without spots that lie too close to be seen.
fn shape(way: &[Vec<Pos>], place: impl Fn(&Pos) -> Spot) -> Vec<Vec<Spot>> {
    way.iter()
        .map(|piece| {
            let mut out: Vec<Spot> = Vec::new();
            for at in piece.iter().map(&place) {
                if out.last().is_none_or(|l| (l.0 - at.0).hypot(l.1 - at.1) > 1.5) {
                    out.push(at);
                }
            }
            out
        })
        .filter(|piece| piece.len() > 1)
        .collect()
}

impl Card {
    /// Room for the bars that apps lay over a full-height picture.
    fn rim(&self) -> f64 {
        if self.shape == Shape::Tall {
            230.0
        } else {
            MARGIN
        }
    }

    fn values(&self) -> &[Value] {
        &self.values[..self.values.len().min(6)]
    }

    /// How many values stand beside each other.
    fn across(&self) -> usize {
        if self.shape == Shape::Wide {
            4
        } else {
            2
        }
    }

    /// The top of the values.
    fn first(&self) -> f64 {
        let rows = self.values().len().div_ceil(self.across());
        f64::from(self.shape.size().1) - self.rim() - 90.0 - rows as f64 * 170.0
    }

    /// Where the way or the map goes: left, top, width and height.
    pub fn room(&self) -> (f64, f64, f64, f64) {
        let sub = if self.sub.is_empty() { 0.0 } else { 54.0 };
        let top = self.rim() + wrap(&self.title, 26, 2).len() as f64 * 68.0 + sub + 70.0;
        let (right, bottom) = (f64::from(self.shape.size().0) - MARGIN, self.first() - 40.0);
        match (self.shape, self.small) {
            (Shape::Wide, true) => (right - 360.0, self.rim(), 360.0, 360.0),
            (Shape::Wide, false) => (1080.0, self.rim(), right - 1080.0, bottom - self.rim()),
            (_, true) => (MARGIN, bottom - 360.0, 360.0, 360.0),
            (_, false) => (MARGIN, top, right - MARGIN, bottom - top),
        }
    }

    pub fn svg(&self) -> String {
        let (w, h) = self.shape.size();
        let (wide, high) = (f64::from(w), f64::from(h));
        let (ink, soft, line) = match self.ground {
            Ground::Light => ("#171c23", "#545c66", "#c26a00"),
            _ => ("#ffffff", "#d5dbe1", "#f5ad4b"),
        };
        let over = matches!(self.ground, Ground::Clear | Ground::Photo);
        // Readable on anything.
        let edge = if over {
            " stroke=\"#0e1217\" stroke-opacity=\".55\" stroke-width=\"8\" paint-order=\"stroke\" stroke-linejoin=\"round\""
        } else {
            ""
        };
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
             font-family=\"Inter, system-ui, -apple-system, 'Segoe UI', Roboto, 'Noto Sans', sans-serif\">"
        );
        match self.ground {
            Ground::Dark => out += "<rect width=\"100%\" height=\"100%\" fill=\"#0e1217\"/>",
            Ground::Light => out += "<rect width=\"100%\" height=\"100%\" fill=\"#f6f5f2\"/>",
            Ground::Photo => {
                out += "<defs><linearGradient id=\"g\" x2=\"0\" y2=\"1\"><stop stop-color=\"#0e1217\" stop-opacity=\".6\"/>\
                        <stop offset=\".3\" stop-color=\"#0e1217\" stop-opacity=\".1\"/><stop offset=\".6\" stop-color=\"#0e1217\" stop-opacity=\".1\"/>\
                        <stop offset=\"1\" stop-color=\"#0e1217\" stop-opacity=\".75\"/></linearGradient></defs>\
                        <rect width=\"100%\" height=\"100%\" fill=\"url(#g)\"/>";
            }
            Ground::Clear => {}
        }
        let (margin, rim) = (MARGIN, self.rim());
        let mut bars = String::new();
        let mut text = |x: f64, y: f64, size: f64, weight: u16, color: &str, words: &str| {
            let _ = write!(
                out,
                "<text x=\"{x:.0}\" y=\"{y:.0}\" font-size=\"{size:.0}\" font-weight=\"{weight}\" fill=\"{color}\"{edge}>{words}</text>"
            );
        };
        let mut y = rim;
        for part in wrap(&self.title, if self.shape == Shape::Wide { 32 } else { 26 }, 2) {
            y += 68.0;
            text(margin, y, 64.0, 700, ink, &escape(&part));
        }
        if !self.sub.is_empty() {
            y += 54.0;
            text(margin, y, 36.0, 400, soft, &escape(&self.sub));
        }
        let foot = high - rim;
        text(margin, foot, 32.0, 600, soft, "Paceborne");
        let (first, across) = (self.first(), self.across());
        for (i, v) in self.values().iter().enumerate() {
            let (x, y) = (margin + (i % across) as f64 * 480.0, first + (i / across) as f64 * 170.0 + 40.0);
            text(x, y, 34.0, 500, soft, &escape(&v.name));
            let unit = if v.unit.is_empty() {
                String::new()
            } else {
                format!("<tspan font-size=\"40\" font-weight=\"500\" dx=\"10\">{}</tspan>", escape(&v.unit))
            };
            // Long numbers stay in their half.
            let size =
                96.0 * (440.0 / (v.text.chars().count() as f64 * 56.0 + v.unit.chars().count() as f64 * 24.0)).min(1.0);
            text(x, y + 94.0, size, 700, ink, &format!("{}{unit}", escape(&v.text)));
        }
        let (left, top, wide, high) = self.room();
        let most = self.bars.iter().map(|b| b.1).fold(0.0, f64::max);
        if most > 0.0 && high > 150.0 {
            text(left, top + 10.0, 34.0, 500, soft, &escape(&self.bars_name));
            let step = wide / self.bars.len() as f64;
            let (base, full) = (top + high - 60.0, high - 130.0);
            for (i, (name, value)) in self.bars.iter().enumerate() {
                let (x, tall) = (left + i as f64 * step, (value / most * full).max(6.0));
                let color = if *value > 0.0 { line } else { soft };
                bars += &format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{tall:.1}\" rx=\"{:.1}\" fill=\"{color}\"/>",
                    x + step * 0.14,
                    base - tall,
                    step * 0.72,
                    (step * 0.2).min(12.0).min(tall / 2.0)
                );
                text(x + step * 0.14, base + 46.0, 32.0, 500, soft, &escape(name));
            }
            out += &bars;
        } else if let Some(map) = self.map.as_ref().filter(|_| high > 150.0) {
            let _ = write!(
                out,
                "<clipPath id=\"m\"><rect x=\"{left}\" y=\"{top}\" width=\"{wide}\" height=\"{high}\" rx=\"36\"/></clipPath>\
                 <g clip-path=\"url(#m)\"><g transform=\"translate({left} {top}) scale({MAP_SCALE})\">{map}</g></g>"
            );
        } else if let Some(place) =
            fit(&self.way, (left + 20.0, top + 20.0, wide - 40.0, high - 40.0)).filter(|_| high > 150.0)
        {
            let pieces = shape(&self.way, &place);
            let mut d = String::new();
            for piece in &pieces {
                for (i, (x, y)) in piece.iter().enumerate() {
                    let _ = write!(d, "{}{x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' });
                }
            }
            if !d.is_empty() {
                let draw = |color: &str, width: u8, more: &str| {
                    format!("<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{more}/>")
                };
                if over {
                    out += &draw("#0e1217", 22, " stroke-opacity=\".55\"");
                }
                out += &draw(line, 12, "");
            }
            if let Some((x, y)) = self.at.as_ref().map(&place) {
                let _ = write!(
                    out,
                    "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"20\" fill=\"{line}\" stroke=\"#ffffff\" stroke-width=\"8\"/>"
                );
            }
        }
        out + "</svg>"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        let value =
            |name: &str, text: &str, unit: &str| Value { name: name.into(), text: text.into(), unit: unit.into() };
        Card {
            title: "Hills & <wind> along the old harbour road before breakfast on Sunday".into(),
            sub: "29 December 2026".into(),
            values: vec![value("Distance", "12.40", "km"), value("Time", "1:04:10", ""), value("Pace", "5:10", "/km")],
            way: vec![vec![
                Pos { lat: -48.9, lon: 179.99 },
                Pos { lat: -48.91, lon: -179.99 },
                Pos { lat: -48.92, lon: 179.99 },
            ]],
            ..Card::default()
        }
    }

    #[test]
    fn draws_a_card() {
        for ground in [Ground::Dark, Ground::Light, Ground::Clear, Ground::Photo] {
            for (shape, small) in [(Shape::Post, false), (Shape::Tall, true), (Shape::Wide, false), (Shape::Wide, true)]
            {
                let at = small.then(|| card().way[0][1]);
                let svg = Card { ground, shape, small, at, ..card() }.svg();
                assert_eq!(svg.contains("<circle"), small);
                assert!(svg.starts_with("<svg") && svg.ends_with("</svg>") && svg.contains("<path"));
                assert!(svg.contains("12.40") && svg.contains("Hills &amp; &lt;wind&gt;") && !svg.contains("<wind>"));
                assert_eq!(svg.matches("<text").count(), svg.matches("</text>").count());
                assert_eq!(svg.contains("<rect"), ground != Ground::Clear);
            }
        }
        let bare = Card { title: "Yoga".into(), ..Card::default() }.svg();
        assert!(!bare.contains("<path") && bare.contains("Yoga"));
    }

    #[test]
    fn the_way_stays_in_its_box_and_says_no_place() {
        let card = card();
        let place = fit(&card.way, (100.0, 200.0, 800.0, 400.0)).expect("a way");
        let line = &shape(&card.way, place)[0];
        assert!(line.iter().all(|(x, y)| (99.9..=900.1).contains(x) && (199.9..=600.1).contains(y)), "{line:?}");
        // Over the date line it is short, and north is up.
        assert!(line[0].1 < line[2].1 && (line[0].0 - line[2].0).abs() < 1.0);
        let svg = card.svg();
        assert!(!svg.contains("48.9") && !svg.contains("179"));
    }

    #[test]
    fn a_map_takes_the_room_of_the_way() {
        let with = Card { map: Some("<svg id=\"map\"></svg>".into()), ..card() };
        let (left, top, wide, high) = with.room();
        assert!(left >= 80.0 && top > 250.0 && left + wide <= 1000.0 && top + high < 1350.0 - 80.0 - 340.0);
        let svg = with.svg();
        assert!(svg.contains("id=\"map\"") && !svg.contains("<path"));
        assert!(Card { shape: Shape::Tall, ..card() }.room().3 > high);
    }

    #[test]
    fn bars_take_the_room_of_the_way() {
        let bars = vec![("J".to_string(), 0.0), ("F".into(), 300.0), ("M".into(), 150.0)];
        let svg = Card { bars, bars_name: "Hours".into(), ground: Ground::Clear, ..card() }.svg();
        assert!(svg.matches("<rect").count() == 3 && !svg.contains("<path") && svg.contains(">Hours<"));
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(wrap("One two three four", 9, 2), ["One two", "three\u{2026}"].map(String::from));
        assert_eq!(wrap("Donaudampfschifffahrt", 9, 2), ["Donaudam\u{2026}".to_string()]);
        assert!(wrap("", 9, 2).is_empty());
    }
}
