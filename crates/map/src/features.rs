// SPDX-License-Identifier: Apache-2.0
//! What a vector tile shows, in our own words. Three open tile layouts are understood:
//! OpenMapTiles, Shortbread and the Protomaps basemap. Which one it is shows in the layers.

use crate::{
    mvt::{self, Damaged, Feature, Geometry, Value},
    trails::Net,
};
use std::ops::Range;

/// Units along one side of a tile, whatever the tile itself uses.
pub const SIDE: i32 = 4096;

pub type Pt = (i32, i32);

/// Areas, in the order in which they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ground {
    Land,
    Built,
    Works,
    Campus,
    Military,
    Farm,
    Reserve,
    Grass,
    Scrub,
    Park,
    Golf,
    Cemetery,
    Garden,
    Wood,
    Wetland,
    Sand,
    Rock,
    Ice,
    Zoo,
    Water,
    Pool,
    Apron,
    Parking,
    Playground,
    Pitch,
    Track,
    Plaza,
    Pier,
    Bridge,
    Building,
}

impl Ground {
    /// Paths here are what a runner looks for.
    pub fn is_green(self) -> bool {
        matches!(
            self,
            Ground::Grass
                | Ground::Scrub
                | Ground::Park
                | Ground::Garden
                | Ground::Wood
                | Ground::Wetland
                | Ground::Reserve
                | Ground::Cemetery
                | Ground::Farm
                | Ground::Sand
        )
    }
}

/// Lines, from the largest road to the smallest path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Road {
    Motorway,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Street,
    /// Streets where people on foot come first.
    Quiet,
    Service,
    Pedestrian,
    /// Farm and forest roads.
    Track,
    Path,
    Bridleway,
    Cycleway,
    Footway,
    Steps,
    Pier,
    Rail,
    Metro,
    Ferry,
    Lift,
    Runway,
    Taxiway,
}

impl Road {
    pub fn is_path(self) -> bool {
        matches!(
            self,
            Road::Track | Road::Path | Road::Bridleway | Road::Cycleway | Road::Footway | Road::Steps | Road::Pier
        )
    }

    /// Something one can go along on foot or by bicycle, if it is allowed.
    pub fn is_way(self) -> bool {
        self <= Road::Pier
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Surface {
    #[default]
    Unknown,
    Paved,
    Unpaved,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Access {
    #[default]
    Unknown,
    No,
    Yes,
    Designated,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub ground: Ground,
    pub parts: Range<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub road: Road,
    /// A slip road.
    pub link: bool,
    /// A drive, an alley or a parking aisle.
    pub minor: bool,
    pub surface: Surface,
    pub tunnel: bool,
    pub bridge: bool,
    pub level: i8,
    /// 1 along the line, -1 against it, 0 for both ways.
    pub oneway: i8,
    pub access: Access,
    pub foot: Access,
    pub bicycle: Access,
    /// How rough a path is, from 0 to 6: `mtb:scale` of OpenStreetMap. Most ways have none.
    pub grade: Option<u8>,
    pub parts: Range<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineName {
    Road(Road),
    Water,
}

/// A name that is written along a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub line: LineName,
    pub text: String,
    /// Such as "A 4".
    pub number: String,
    pub parts: Range<u32>,
}

/// A marked trail that goes along a line. Several can share one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Marked {
    pub name: String,
    pub number: String,
    pub net: Net,
    pub parts: Range<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot {
    Country,
    State,
    City,
    Town,
    Village,
    Suburb,
    Hamlet,
    Island,
    Park,
    Water,
    Peak,
    Station,
    Tap,
    Toilets,
    Viewpoint,
    BikeShop,
    Cafe,
    Shelter,
    Stadium,
    Sight,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub spot: Spot,
    pub name: String,
    /// The lower, the more important.
    pub rank: u16,
    /// Metres above the sea for a peak.
    pub height: Option<f32>,
    pub at: Pt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Border {
    #[default]
    State,
    Country,
}

/// Everything of one tile. Items hold ranges of parts, and parts are runs of points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Features {
    points: Vec<Pt>,
    ends: Vec<u32>,
    pub areas: Vec<Area>,
    pub ways: Vec<Way>,
    /// Rivers, streams and ditches, true for the wide ones.
    pub streams: Vec<(bool, Range<u32>)>,
    pub borders: Vec<(Border, Range<u32>)>,
    pub names: Vec<Name>,
    pub trails: Vec<Marked>,
    pub places: Vec<Place>,
}

/// Tags of a feature that matter to more than one layout.
#[derive(Default)]
struct Tags<'a> {
    kind: &'a str,
    detail: &'a str,
    name: &'a str,
    latin: &'a str,
    wanted: &'a str,
    number: &'a str,
    surface: &'a str,
    service: &'a str,
    brunnel: &'a str,
    rank: Option<f64>,
    size: Option<f64>,
    height: Option<f64>,
    level: f64,
    oneway: i8,
    border: f64,
    sea: bool,
    tiny: bool,
    link: bool,
    tunnel: bool,
    bridge: bool,
    rail: bool,
    access: Access,
    foot: Access,
    bicycle: Access,
    grade: Option<u8>,
    /// `route_1_name` and its like: the number, the field and the value.
    routes: Vec<(&'a str, &'a str, &'a str)>,
}

/// Countries that are smaller than their name on a map of the continent. Their rank does not say so.
const TINY: [&str; 6] = ["AD", "GI", "LI", "MC", "SM", "VA"];

fn access(v: Value) -> Access {
    match v {
        Value::Text("no" | "private" | "use_sidepath" | "customers" | "delivery" | "agricultural" | "forestry") => {
            Access::No
        }
        Value::Text("designated" | "official") => Access::Designated,
        Value::Text(_) => Access::Yes,
        v if v.is_set() => Access::Yes,
        _ => Access::No,
    }
}

/// Also "2+" and "1-", which lie between two grades.
fn grade(v: Value) -> Option<u8> {
    let n = match v {
        Value::Number(n) => n as u8,
        v => v.text()?.trim_start().bytes().next()?.checked_sub(b'0')?,
    };
    (n <= 6).then_some(n)
}

impl<'a> Tags<'a> {
    fn read(feature: &Feature<'a, '_>, language: &str) -> Tags<'a> {
        let mut t = Tags::default();
        for (key, value) in feature.tags() {
            let text = value.text().unwrap_or("");
            match key {
                "class" | "kind" => t.kind = text,
                "subclass" | "kind_detail" => t.detail = text,
                "amenity" | "leisure" | "tourism" | "shop" if t.kind.is_empty() => t.kind = text,
                "name" => t.name = text,
                "name:latin" => t.latin = text,
                "name:en" | "name_en" | "name_int" if t.latin.is_empty() => t.latin = text,
                "ref" => t.number = text,
                "surface" => t.surface = text,
                "service" => t.service = text,
                "brunnel" => t.brunnel = text,
                "iso_a2" => t.tiny = TINY.contains(&text),
                "rank" | "min_zoom" => t.rank = value.number(),
                "population" | "population_rank" | "way_area" => t.size = value.number(),
                "ele" | "elevation" => t.height = value.number(),
                "layer" => t.level = value.number().unwrap_or(0.0),
                "oneway" => {
                    t.oneway = match value {
                        Value::Text("-1") => -1,
                        Value::Number(n) => n.clamp(-1.0, 1.0) as i8,
                        v => i8::from(v.is_set()),
                    }
                }
                "oneway_reverse" if value.is_set() => t.oneway = -1,
                "admin_level" => t.border = value.number().unwrap_or(0.0),
                "maritime" => t.sea = value.is_set(),
                "ramp" | "link" | "is_link" => t.link = value.is_set(),
                "tunnel" | "is_tunnel" => t.tunnel = value.is_set(),
                "bridge" | "is_bridge" => t.bridge = value.is_set(),
                "rail" => t.rail = value.is_set(),
                "access" => t.access = access(value),
                "foot" => t.foot = access(value),
                "bicycle" => t.bicycle = access(value),
                "mtb_scale" => t.grade = grade(value),
                _ => {
                    if let Some(rest) = key.strip_prefix("name") {
                        if !language.is_empty() && rest.get(1..) == Some(language) {
                            t.wanted = text;
                        }
                    } else if let Some((number, field)) = key.strip_prefix("route_").and_then(|k| k.split_once('_')) {
                        t.routes.push((number, field, text));
                    }
                }
            }
        }
        t.tunnel |= t.brunnel == "tunnel";
        t.bridge |= t.brunnel == "bridge";
        t
    }

    /// In the wanted language, else as people there write it, with Latin letters when that is
    /// asked for by the language.
    fn name(&self, language: &str) -> String {
        let latin = |s: &str| {
            s.chars().all(|c| !c.is_alphabetic() || (c as u32) < 0x250 || ('\u{1e00}'..'\u{1f00}').contains(&c))
        };
        let own = !language.is_empty()
            && !["ar", "be", "bg", "el", "fa", "he", "hi", "ja", "ko", "ru", "sr", "th", "uk", "zh"]
                .contains(&language);
        let name = match () {
            () if !self.wanted.is_empty() => self.wanted,
            () if own && !latin(self.name) && !self.latin.is_empty() => self.latin,
            () => self.name,
        };
        name.trim().to_string()
    }

    /// The marked trails with a name. The numbers of roads come in the same tags.
    fn trails(&self) -> impl Iterator<Item = (&'a str, &'a str, Net)> + '_ {
        let of = |number: &str, field: &str| {
            self.routes.iter().find(|r| r.0 == number && r.1 == field).map_or("", |r| r.2.trim())
        };
        self.routes.iter().filter(|r| r.1 == "network").filter_map(move |r| {
            let (net, name) = (Net::read(r.2)?, of(r.0, "name"));
            (!name.is_empty()).then(|| (name, of(r.0, "ref"), net))
        })
    }

    fn surface(&self) -> Surface {
        match self.surface {
            "paved" | "asphalt" | "concrete" | "paving_stones" | "sett" | "cobblestone" | "metal" | "wood"
            | "concrete:plates" | "concrete:lanes" | "tartan" | "unhewn_cobblestone" => Surface::Paved,
            "" => Surface::Unknown,
            _ => Surface::Unpaved,
        }
    }

    fn way(&self, road: Road) -> Way {
        Way {
            road,
            link: self.link,
            minor: matches!(
                self.service,
                "driveway" | "parking_aisle" | "alley" | "drive-through" | "yard" | "siding" | "spur" | "crossover"
            ),
            surface: self.surface(),
            tunnel: self.tunnel,
            bridge: self.bridge,
            level: self.level.clamp(-9.0, 9.0) as i8,
            oneway: self.oneway,
            access: self.access,
            foot: self.foot,
            bicycle: self.bicycle,
            grade: self.grade,
            parts: 0..0,
        }
    }
}

impl Features {
    /// `language` is a code such as `de`; empty for the names as they are written there.
    pub fn read(data: &[u8], language: &str) -> Result<Features, Damaged> {
        let data = mvt::plain(data)?;
        let layers = mvt::layers(&data)?;
        let has = |name: &str| layers.iter().any(|l| l.name == name);
        let layout = if has("transportation") || has("landcover") && has("water") && !has("earth") {
            Layout::OpenMapTiles
        } else if has("earth") || has("roads") {
            Layout::Protomaps
        } else if has("streets") || has("ocean") || has("land") || has("water_polygons") || has("boundaries") {
            Layout::Shortbread
        } else {
            Layout::OpenMapTiles
        };
        let mut out = Features::default();
        for layer in &layers {
            for feature in layer.features() {
                let tags = Tags::read(&feature, language);
                match layout {
                    Layout::OpenMapTiles => out.open_map_tiles(layer, &feature, &tags, language),
                    Layout::Shortbread => out.shortbread(layer, &feature, &tags, language),
                    Layout::Protomaps => out.protomaps(layer, &feature, &tags, language),
                }
            }
        }
        out.areas.sort_by_key(|a| a.ground);
        Ok(out)
    }

    pub fn parts(&self, range: &Range<u32>) -> impl Iterator<Item = &[Pt]> {
        let mut from = range.start.checked_sub(1).map_or(0, |i| self.ends[i as usize]) as usize;
        self.ends[range.start as usize..range.end as usize].iter().map(move |&end| {
            let part = &self.points[from..end as usize];
            from = end as usize;
            part
        })
    }

    /// About how many bytes it takes in memory.
    pub fn size(&self) -> usize {
        self.points.len() * 8
            + self.ends.len() * 4
            + self.ways.len() * 24
            + self.names.len() * 80
            + self.trails.len() * 100
            + self.places.len() * 64
    }

    pub fn is_empty(&self) -> bool {
        self.areas.is_empty() && self.ways.is_empty() && self.places.is_empty()
    }

    fn keep(&mut self, layer: &mvt::Layer, feature: &Feature) -> Range<u32> {
        let from = self.ends.len() as u32;
        let extent = layer.extent as i32;
        feature.parts(|part| {
            if extent == SIDE {
                self.points.extend_from_slice(part);
            } else {
                let scale = |v: i32| (i64::from(v) * i64::from(SIDE) / i64::from(extent)) as i32;
                self.points.extend(part.iter().map(|p| (scale(p.0), scale(p.1))));
            }
            self.ends.push(self.points.len() as u32);
        });
        from..self.ends.len() as u32
    }

    fn area(&mut self, layer: &mvt::Layer, feature: &Feature, ground: Ground) {
        if feature.geometry == Geometry::Polygons {
            let parts = self.keep(layer, feature);
            self.areas.push(Area { ground, parts });
        }
    }

    fn line(&mut self, layer: &mvt::Layer, feature: &Feature, mut way: Way) {
        if feature.geometry == Geometry::Lines {
            way.parts = self.keep(layer, feature);
            self.ways.push(way);
        }
    }

    fn name(&mut self, layer: &mvt::Layer, feature: &Feature, line: LineName, text: String, number: &str) {
        if feature.geometry == Geometry::Lines && !(text.is_empty() && number.is_empty()) {
            let parts = self.keep(layer, feature);
            self.names.push(Name { line, text, number: number.replace('\n', ", "), parts });
        }
    }

    fn marked(&mut self, layer: &mvt::Layer, feature: &Feature, tags: &Tags) {
        let mut trails = tags.trails().peekable();
        if feature.geometry == Geometry::Lines && trails.peek().is_some() {
            let parts = self.keep(layer, feature);
            self.trails.extend(trails.map(|(name, number, net)| Marked {
                name: name.into(),
                number: number.into(),
                net,
                parts: parts.clone(),
            }));
        }
    }

    fn place(
        &mut self,
        layer: &mvt::Layer,
        feature: &Feature,
        spot: Spot,
        name: String,
        rank: f64,
        height: Option<f64>,
    ) {
        let needs_name = !matches!(spot, Spot::Tap | Spot::Toilets | Spot::Shelter | Spot::Viewpoint | Spot::Peak);
        if name.is_empty() && (needs_name || height.is_none() && spot == Spot::Peak) {
            return;
        }
        let mut at = None;
        let mut sum = (0i64, 0i64, 0i64);
        feature.parts(|p| {
            at = at.or(p.first().copied());
            p.iter().for_each(|p| sum = (sum.0 + i64::from(p.0), sum.1 + i64::from(p.1), sum.2 + 1));
        });
        let Some(first) = at else { return };
        let at =
            if feature.geometry == Geometry::Points { first } else { ((sum.0 / sum.2) as i32, (sum.1 / sum.2) as i32) };
        let scale = |v: i32| (i64::from(v) * i64::from(SIDE) / i64::from(layer.extent)) as i32;
        self.places.push(Place {
            spot,
            name,
            rank: rank.clamp(0.0, 9999.0) as u16,
            height: height.map(|h| h as f32),
            at: (scale(at.0), scale(at.1)),
        });
    }

    fn open_map_tiles(&mut self, layer: &mvt::Layer, f: &Feature, t: &Tags, language: &str) {
        match layer.name {
            "water" => self.area(layer, f, if t.kind == "swimming_pool" { Ground::Pool } else { Ground::Water }),
            "landcover" => {
                let ground = match (t.kind, t.detail) {
                    (_, "park" | "village_green" | "recreation_ground") => Ground::Park,
                    (_, "garden" | "allotments" | "flowerbed" | "plant_nursery") => Ground::Garden,
                    (_, "golf_course") => Ground::Golf,
                    (_, "scrub" | "heath" | "fell" | "tundra") => Ground::Scrub,
                    ("wood", _) => Ground::Wood,
                    ("grass", _) => Ground::Grass,
                    ("farmland", _) => Ground::Farm,
                    ("wetland", _) => Ground::Wetland,
                    ("sand", _) => Ground::Sand,
                    ("rock", _) => Ground::Rock,
                    ("ice", _) => Ground::Ice,
                    _ => return,
                };
                self.area(layer, f, ground);
            }
            "landuse" => self.area(
                layer,
                f,
                match landuse(t.kind) {
                    Some(g) => g,
                    None => return,
                },
            ),
            "park" => {
                self.area(layer, f, Ground::Reserve);
                if f.geometry == Geometry::Points {
                    self.place(layer, f, Spot::Park, t.name(language), t.rank.unwrap_or(9.0), None);
                }
            }
            "building" => self.area(layer, f, Ground::Building),
            "aeroway" => {
                self.area(layer, f, Ground::Apron);
                let road = if t.kind == "runway" { Road::Runway } else { Road::Taxiway };
                self.line(layer, f, t.way(road));
            }
            "waterway" => {
                // A stream in a pipe is no sight, and its name would stand on a street.
                if !t.tunnel {
                    self.stream(layer, f, matches!(t.kind, "river" | "canal"));
                    self.name(layer, f, LineName::Water, t.name(language), "");
                }
            }
            "water_name" => {
                self.name(layer, f, LineName::Water, t.name(language), "");
                if f.geometry == Geometry::Points {
                    self.place(
                        layer,
                        f,
                        Spot::Water,
                        t.name(language),
                        if t.kind == "ocean" { 0.0 } else { 5.0 },
                        None,
                    );
                }
            }
            "transportation" => {
                let ground = match t.kind {
                    "pier" => Ground::Pier,
                    "bridge" => Ground::Bridge,
                    _ => Ground::Plaza,
                };
                self.area(layer, f, ground);
                let kind = t.kind.strip_suffix("_link").unwrap_or(t.kind);
                let road = match kind {
                    "motorway" => Road::Motorway,
                    "trunk" => Road::Trunk,
                    "primary" => Road::Primary,
                    "secondary" => Road::Secondary,
                    "tertiary" => Road::Tertiary,
                    "minor" if t.detail == "living_street" => Road::Quiet,
                    "minor" | "busway" | "bus_guideway" => Road::Street,
                    "service" => Road::Service,
                    "track" => Road::Track,
                    "path" => path(t.detail),
                    "pier" => Road::Pier,
                    "rail" => Road::Rail,
                    "transit" => Road::Metro,
                    "ferry" => Road::Ferry,
                    "aerialway" | "gondola" | "cable_car" | "chair_lift" => Road::Lift,
                    _ => return,
                };
                self.line(layer, f, t.way(road));
            }
            "transportation_name" => {
                let road = match t.kind {
                    "motorway" => Road::Motorway,
                    "trunk" => Road::Trunk,
                    "primary" => Road::Primary,
                    "secondary" => Road::Secondary,
                    "tertiary" => Road::Tertiary,
                    "service" => Road::Service,
                    "track" => Road::Track,
                    "path" => path(t.detail),
                    "rail" | "transit" | "ferry" | "aerialway" => return,
                    _ => Road::Street,
                };
                self.name(layer, f, LineName::Road(road), t.name(language), t.number);
                self.marked(layer, f, t);
            }
            "boundary" => self.border(layer, f, t),
            "place" => {
                let rank = if t.tiny { 9.0 } else { t.rank.unwrap_or(20.0) };
                let spot = match t.kind {
                    "country" => Spot::Country,
                    "state" | "province" => Spot::State,
                    "city" => Spot::City,
                    "town" => Spot::Town,
                    "village" => Spot::Village,
                    "suburb" | "quarter" | "neighbourhood" => Spot::Suburb,
                    "hamlet" | "isolated_dwelling" => Spot::Hamlet,
                    "island" => Spot::Island,
                    _ => return,
                };
                self.place(layer, f, spot, t.name(language), rank, None);
            }
            "mountain_peak" => {
                if matches!(t.kind, "peak" | "volcano" | "saddle") {
                    self.place(layer, f, Spot::Peak, t.name(language), t.rank.unwrap_or(9.0), t.height);
                }
            }
            "poi" => {
                if let Some(spot) = poi(t.kind, t.detail) {
                    self.place(layer, f, spot, t.name(language), t.rank.unwrap_or(99.0), None);
                }
            }
            _ => {}
        }
    }

    fn stream(&mut self, layer: &mvt::Layer, f: &Feature, wide: bool) {
        if f.geometry == Geometry::Lines {
            let parts = self.keep(layer, f);
            self.streams.push((wide, parts));
        }
    }

    fn border(&mut self, layer: &mvt::Layer, f: &Feature, t: &Tags) {
        let border = match t.border as u8 {
            _ if t.sea || f.geometry != Geometry::Lines => return,
            1..=2 => Border::Country,
            3..=4 => Border::State,
            _ => return,
        };
        let parts = self.keep(layer, f);
        self.borders.push((border, parts));
    }

    fn shortbread(&mut self, layer: &mvt::Layer, f: &Feature, t: &Tags, language: &str) {
        match layer.name {
            "ocean" | "water_polygons" => self.area(layer, f, Ground::Water),
            "dam_polygons" | "bridges" => self.area(layer, f, Ground::Bridge),
            "pier_polygons" => self.area(layer, f, Ground::Pier),
            "land" | "sites" => {
                if let Some(ground) = landuse(t.kind) {
                    self.area(layer, f, ground);
                }
            }
            "street_polygons" | "streets_polygons" => {
                self.area(layer, f, if matches!(t.kind, "runway" | "taxiway") { Ground::Apron } else { Ground::Plaza });
            }
            "buildings" => self.area(layer, f, Ground::Building),
            "water_lines" => {
                if !t.tunnel {
                    self.stream(layer, f, matches!(t.kind, "river" | "canal"));
                }
            }
            "water_lines_labels" => self.name(layer, f, LineName::Water, t.name(language), ""),
            "water_polygons_labels" => self.place(layer, f, Spot::Water, t.name(language), 5.0, None),
            "pier_lines" => {
                if t.kind == "pier" {
                    self.line(layer, f, t.way(Road::Pier));
                }
            }
            "streets" => {
                if let Some(road) = street(t.kind) {
                    self.line(layer, f, t.way(road));
                }
            }
            "ferries" => self.line(layer, f, t.way(Road::Ferry)),
            "aerialways" => self.line(layer, f, t.way(Road::Lift)),
            "street_labels" => match street(t.kind.strip_suffix("_link").unwrap_or(t.kind)) {
                Some(road) if road.is_way() => self.name(layer, f, LineName::Road(road), t.name(language), t.number),
                _ => {}
            },
            "boundaries" => self.border(layer, f, t),
            "boundary_labels" => {
                let spot = if t.border <= 2.0 { Spot::Country } else { Spot::State };
                self.place(layer, f, spot, t.name(language), 1.0, None);
            }
            "place_labels" => {
                let spot = match t.kind {
                    "capital" | "state_capital" | "city" => Spot::City,
                    "town" => Spot::Town,
                    "village" => Spot::Village,
                    "suburb" | "quarter" | "neighbourhood" => Spot::Suburb,
                    "hamlet" | "isolated_dwelling" | "farm" => Spot::Hamlet,
                    "island" => Spot::Island,
                    _ => return,
                };
                self.place(layer, f, spot, t.name(language), by_size(t.size), None);
            }
            "public_transport" => {
                if matches!(t.kind, "station" | "halt" | "tram_stop") {
                    self.place(layer, f, Spot::Station, t.name(language), 10.0, None);
                }
            }
            "pois" => {
                if let Some(spot) = poi(t.kind, "") {
                    self.place(layer, f, spot, t.name(language), 30.0, None);
                }
            }
            _ => {}
        }
    }

    fn protomaps(&mut self, layer: &mvt::Layer, f: &Feature, t: &Tags, language: &str) {
        match layer.name {
            "water" => {
                self.area(layer, f, if t.kind == "swimming_pool" { Ground::Pool } else { Ground::Water });
                match f.geometry {
                    Geometry::Lines if !t.tunnel => self.stream(layer, f, matches!(t.kind, "river" | "canal")),
                    Geometry::Points => {
                        self.place(layer, f, Spot::Water, t.name(language), t.rank.unwrap_or(5.0), None)
                    }
                    _ => {}
                }
                self.name(layer, f, LineName::Water, t.name(language), "");
            }
            "earth" => self.area(layer, f, Ground::Land),
            "landcover" | "landuse" => {
                if let Some(ground) = landuse(t.kind) {
                    self.area(layer, f, ground);
                }
            }
            "buildings" => {
                if t.kind != "address" {
                    self.area(layer, f, Ground::Building);
                }
            }
            "roads" => {
                let road = match (t.kind, t.detail) {
                    (_, "motorway" | "motorway_link") => Road::Motorway,
                    (_, "trunk" | "trunk_link") => Road::Trunk,
                    (_, "primary" | "primary_link") => Road::Primary,
                    (_, "secondary" | "secondary_link") => Road::Secondary,
                    (_, "tertiary" | "tertiary_link") => Road::Tertiary,
                    ("highway", _) => Road::Motorway,
                    ("major_road", _) => Road::Secondary,
                    ("rail", "subway") => Road::Metro,
                    ("rail", _) => Road::Rail,
                    ("ferry", _) => Road::Ferry,
                    ("aerialway", _) => Road::Lift,
                    ("path", detail) => street(detail).unwrap_or(Road::Path),
                    (_, detail) => match street(detail) {
                        Some(road) => road,
                        None if t.kind == "minor_road" => Road::Street,
                        None => return,
                    },
                };
                self.line(layer, f, t.way(road));
                if road.is_way() {
                    self.name(layer, f, LineName::Road(road), t.name(language), t.number);
                }
            }
            "boundaries" => {
                let border = match t.kind {
                    "country" => Border::Country,
                    "region" => Border::State,
                    _ => return,
                };
                if f.geometry == Geometry::Lines {
                    let parts = self.keep(layer, f);
                    self.borders.push((border, parts));
                }
            }
            "places" => {
                let spot = match (t.kind, t.detail) {
                    ("country", _) => Spot::Country,
                    ("region", _) => Spot::State,
                    ("locality", "city") => Spot::City,
                    ("locality", "town") => Spot::Town,
                    ("locality", "village") => Spot::Village,
                    ("locality", _) => Spot::Hamlet,
                    ("macrohood" | "neighbourhood", _) => Spot::Suburb,
                    _ => return,
                };
                self.place(layer, f, spot, t.name(language), t.rank.unwrap_or(15.0), None);
            }
            "pois" => {
                let spot = match t.kind {
                    "park" | "nature_reserve" | "national_park" => Spot::Park,
                    "peak" => Spot::Peak,
                    kind => match poi(kind, "") {
                        Some(spot) => spot,
                        None => return,
                    },
                };
                self.place(layer, f, spot, t.name(language), t.rank.unwrap_or(30.0), t.height);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    OpenMapTiles,
    Shortbread,
    Protomaps,
}

/// Large towns first.
fn by_size(people: Option<f64>) -> f64 {
    20.0 - people.unwrap_or(0.0).max(1.0).log10() * 2.0
}

fn path(detail: &str) -> Road {
    match detail {
        "pedestrian" => Road::Pedestrian,
        "footway" | "corridor" | "platform" => Road::Footway,
        "cycleway" => Road::Cycleway,
        "steps" => Road::Steps,
        "bridleway" => Road::Bridleway,
        "track" => Road::Track,
        _ => Road::Path,
    }
}

/// By the value of the `highway` or `railway` tag.
fn street(kind: &str) -> Option<Road> {
    Some(match kind.strip_suffix("_link").unwrap_or(kind) {
        "motorway" => Road::Motorway,
        "trunk" => Road::Trunk,
        "primary" => Road::Primary,
        "secondary" => Road::Secondary,
        "tertiary" => Road::Tertiary,
        "unclassified" | "residential" | "busway" | "bus_guideway" | "road" => Road::Street,
        "living_street" => Road::Quiet,
        "service" => Road::Service,
        "track" => Road::Track,
        "pedestrian" | "footway" | "cycleway" | "steps" | "bridleway" | "path" => path(kind),
        "pier" => Road::Pier,
        "rail" | "narrow_gauge" | "light_rail" | "tram" | "funicular" | "monorail" => Road::Rail,
        "subway" => Road::Metro,
        "runway" => Road::Runway,
        "taxiway" => Road::Taxiway,
        _ => return None,
    })
}

/// By the values of the `landuse`, `leisure`, `natural` and `amenity` tags.
fn landuse(kind: &str) -> Option<Ground> {
    Some(match kind {
        "residential" | "suburb" | "quarter" | "neighbourhood" | "urban_area" => Ground::Built,
        "commercial" | "industrial" | "retail" | "garages" | "railway" | "quarry" | "bus_station" | "landfill"
        | "brownfield" | "greenfield" | "construction" | "dam" => Ground::Works,
        "school" | "university" | "college" | "kindergarten" | "hospital" | "library" => Ground::Campus,
        "military" | "danger_area" | "naval_base" | "airfield" | "prison" => Ground::Military,
        "farmland" | "farmyard" | "orchard" | "vineyard" | "farm" | "greenhouse_horticulture" => Ground::Farm,
        "nature_reserve" | "national_park" | "protected_area" => Ground::Reserve,
        "grass" | "meadow" | "grassland" => Ground::Grass,
        "scrub" | "heath" | "fell" | "tundra" | "shrubbery" => Ground::Scrub,
        "park" | "village_green" | "recreation_ground" => Ground::Park,
        "golf_course" | "miniature_golf" => Ground::Golf,
        "cemetery" | "grave_yard" => Ground::Cemetery,
        "garden" | "allotments" | "plant_nursery" | "flowerbed" => Ground::Garden,
        "wood" | "forest" => Ground::Wood,
        "wetland" | "swamp" | "bog" | "marsh" | "string_bog" | "wet_meadow" => Ground::Wetland,
        "sand" | "beach" | "barren" => Ground::Sand,
        "bare_rock" | "scree" | "shingle" | "rock" => Ground::Rock,
        "glacier" | "ice" => Ground::Ice,
        "zoo" | "theme_park" => Ground::Zoo,
        "aerodrome" | "runway" | "taxiway" | "apron" => Ground::Apron,
        "parking" | "bicycle_parking" => Ground::Parking,
        "playground" | "dog_park" => Ground::Playground,
        "pitch" | "stadium" | "sports_centre" => Ground::Pitch,
        "track" => Ground::Track,
        "pedestrian" | "footway" => Ground::Plaza,
        "pier" => Ground::Pier,
        _ => return None,
    })
}

fn poi(kind: &str, detail: &str) -> Option<Spot> {
    Some(match (kind, detail) {
        ("drinking_water" | "water_point", _) | (_, "drinking_water") => Spot::Tap,
        ("toilets", _) => Spot::Toilets,
        ("bicycle", _) => Spot::BikeShop,
        ("cafe", _) => Spot::Cafe,
        ("park", _) => Spot::Park,
        ("railway", "station" | "halt" | "subway" | "tram_stop") | ("station", _) => Spot::Station,
        ("viewpoint", _) | (_, "viewpoint") => Spot::Viewpoint,
        ("shelter", _) => Spot::Shelter,
        ("stadium", _) => Spot::Stadium,
        ("attraction" | "museum" | "castle" | "zoo" | "theme_park" | "monument", _) => Spot::Sight,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::Writer;

    fn line() -> Vec<Vec<Pt>> {
        vec![vec![(0, 0), (100, 100)], vec![(5, 5), (900, 5), (900, 80)]]
    }

    fn ring() -> Vec<Vec<Pt>> {
        vec![vec![(0, 0), (100, 0), (100, 100), (0, 100)]]
    }

    use Value::{Number, Text};

    #[test]
    fn three_layouts_say_the_same() {
        let mut a = Writer::default();
        a.add("landcover", Geometry::Polygons, &[("class", Text("wood"))], &ring());
        a.add("water", Geometry::Polygons, &[("class", Text("lake"))], &ring());
        let tags =
            [("class", Text("path")), ("subclass", Text("steps")), ("brunnel", Text("bridge")), ("foot", Text("yes"))];
        a.add("transportation", Geometry::Lines, &tags, &line());
        a.add(
            "transportation_name",
            Geometry::Lines,
            &[("class", Text("minor")), ("name", Text("Mill Lane"))],
            &line(),
        );
        a.add("poi", Geometry::Points, &[("class", Text("drinking_water"))], &[vec![(50, 60)]]);

        let mut b = Writer::default();
        b.add("land", Geometry::Polygons, &[("kind", Text("forest"))], &ring());
        b.add("water_polygons", Geometry::Polygons, &[("kind", Text("water"))], &ring());
        let tags = [("kind", Text("steps")), ("bridge", Value::Flag(true)), ("foot", Text("yes"))];
        b.add("streets", Geometry::Lines, &tags, &line());
        b.add("street_labels", Geometry::Lines, &[("kind", Text("residential")), ("name", Text("Mill Lane"))], &line());
        b.add("pois", Geometry::Points, &[("amenity", Text("drinking_water"))], &[vec![(50, 60)]]);

        let mut c = Writer::default();
        c.add("earth", Geometry::Polygons, &[("kind", Text("earth"))], &ring());
        c.add("landuse", Geometry::Polygons, &[("kind", Text("wood"))], &ring());
        c.add("water", Geometry::Polygons, &[("kind", Text("lake"))], &ring());
        let tags = [
            ("kind", Text("path")),
            ("kind_detail", Text("steps")),
            ("is_bridge", Value::Flag(true)),
            ("foot", Text("yes")),
        ];
        c.add("roads", Geometry::Lines, &tags, &line());
        c.add("roads", Geometry::Lines, &[("kind", Text("minor_road")), ("name", Text("Mill Lane"))], &line());
        c.add("pois", Geometry::Points, &[("kind", Text("drinking_water"))], &[vec![(50, 60)]]);

        for tile in [a, b, c] {
            let f = Features::read(&tile.finish(), "").unwrap();
            let grounds: Vec<Ground> = f.areas.iter().map(|a| a.ground).filter(|g| *g != Ground::Land).collect();
            assert_eq!(grounds, [Ground::Wood, Ground::Water]);
            assert_eq!((f.ways[0].road, f.ways[0].bridge, f.ways[0].foot), (Road::Steps, true, Access::Yes));
            let parts: Vec<_> = f.parts(&f.ways[0].parts).map(<[Pt]>::to_vec).collect();
            assert_eq!(parts, line());
            assert_eq!((f.names[0].line, f.names[0].text.as_str()), (LineName::Road(Road::Street), "Mill Lane"));
            assert_eq!((f.places[0].spot, f.places[0].at), (Spot::Tap, (50, 60)));
        }
    }

    #[test]
    fn marked_trails_on_a_line() {
        let mut w = Writer::default();
        let tags = [
            ("class", Text("path")),
            ("route_1_network", Text("nwn")),
            ("route_1_name", Text("Ridge Way")),
            ("route_1_ref", Text("RW")),
            ("route_2_network", Text("omt-ie-regional")),
            ("route_2_name", Text("Old Road")),
            ("route_3_network", Text("lcn")),
            ("route_3_name", Text("Round the Bay")),
            ("route_4_network", Text("lwn")),
        ];
        w.add("transportation_name", Geometry::Lines, &tags, &line());
        let f = Features::read(&w.finish(), "").unwrap();
        assert!(f.names.is_empty());
        let found: Vec<_> = f.trails.iter().map(|t| (t.name.as_str(), t.number.as_str(), t.net.bike)).collect();
        assert_eq!(found, [("Ridge Way", "RW", false), ("Round the Bay", "", true)]);
        assert_eq!(f.parts(&f.trails[1].parts).map(<[Pt]>::to_vec).collect::<Vec<_>>(), line());
    }

    #[test]
    fn tiny_countries_come_after_the_others() {
        let mut w = Writer::default();
        for (name, code) in [("Monaco", "MC"), ("Latvija", "LV")] {
            let tags =
                [("class", Text("country")), ("name", Text(name)), ("iso_a2", Text(code)), ("rank", Number(3.0))];
            w.add("place", Geometry::Points, &tags, &[vec![(1, 1)]]);
        }
        let f = Features::read(&w.finish(), "").unwrap();
        assert_eq!(f.places.iter().map(|p| p.rank).collect::<Vec<_>>(), [9, 3]);
    }

    #[test]
    fn picks_a_name() {
        let mut w = Writer::default();
        let tags = [
            ("class", Text("city")),
            ("name", Text("Αθήνα")),
            ("name:en", Text("Athens")),
            ("name:de", Text("Athen")),
            ("rank", Number(2.0)),
        ];
        w.add("place", Geometry::Points, &tags, &[vec![(1, 1)]]);
        let data = w.finish();
        for (language, name) in [("", "Αθήνα"), ("de", "Athen"), ("en", "Athens"), ("fr", "Athens"), ("el", "Αθήνα")]
        {
            assert_eq!(Features::read(&data, language).unwrap().places[0].name, name);
        }
    }

    #[test]
    fn a_road_against_its_line() {
        let mut w = Writer::default();
        for v in [Number(1.0), Number(-1.0), Number(0.0)] {
            w.add("transportation", Geometry::Lines, &[("class", Text("minor")), ("oneway", v)], &line());
        }
        let f = Features::read(&w.finish(), "").unwrap();
        assert_eq!(f.ways.iter().map(|w| w.oneway).collect::<Vec<_>>(), [1, -1, 0]);
    }
}
