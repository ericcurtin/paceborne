// SPDX-License-Identifier: Apache-2.0
//! Where tiles come from, what their providers ask for, and the words that have to be on the map.
//! The terms were read in December 2026; docs/MAPS.md has the links.

use crate::relief::Encoding;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Sent with each request, so that a provider can see who asks and can write to us.
pub const USER_AGENT: &str =
    concat!("Paceborne/", env!("CARGO_PKG_VERSION"), " (+https://github.com/ericcurtin/paceborne)");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// An address with `{z}`, `{x}` and `{y}`.
    Tiles(String),
    /// The address of a TileJSON file, which says where the tiles are.
    Described(String),
    /// A `.pmtiles` or `.mbtiles` file on this device.
    File(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Content {
    Vector,
    Heights(Encoding),
    /// Pictures that are shown as they come.
    Photo,
}

/// Text that is shown on the map, with its link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credit {
    pub text: String,
    pub link: String,
}

/// What one download for later use may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub tiles: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// Names the tiles in the cache.
    pub id: String,
    pub name: String,
    pub origin: Origin,
    pub content: Content,
    /// The last zoom that has tiles.
    pub deepest: u8,
    pub credits: Vec<Credit>,
    /// Nothing when the provider does not allow to fetch areas in advance.
    pub offline: Option<Limits>,
    /// Days until a tile is asked for again.
    pub keep_days: u32,
    pub terms: String,
}

fn credit(text: &str, link: &str) -> Credit {
    Credit { text: text.into(), link: link.into() }
}

fn osm() -> Credit {
    credit("© OpenStreetMap contributors", "https://www.openstreetmap.org/copyright")
}

/// Requests at the same time to one provider.
pub const PARALLEL: usize = 4;

impl Source {
    /// The default. Free for any app without a key, and areas may be saved for later use.
    pub fn open_free_map() -> Source {
        Source {
            id: "openfreemap".into(),
            name: "OpenFreeMap".into(),
            origin: Origin::Described("https://tiles.openfreemap.org/planet".into()),
            content: Content::Vector,
            deepest: 14,
            credits: vec![
                credit("OpenFreeMap", "https://openfreemap.org"),
                credit("© OpenMapTiles", "https://www.openmaptiles.org/"),
                credit("Data from OpenStreetMap", "https://www.openstreetmap.org/copyright"),
            ],
            offline: Some(Limits { tiles: 3000, bytes: 50_000_000 }),
            keep_days: 60,
            terms: "https://openfreemap.org/tos/".into(),
        }
    }

    /// Free as well; large areas may not be fetched in advance.
    pub fn versatiles() -> Source {
        Source {
            id: "versatiles".into(),
            name: "VersaTiles".into(),
            origin: Origin::Tiles("https://tiles.versatiles.org/tiles/osm/{z}/{x}/{y}".into()),
            content: Content::Vector,
            deepest: 14,
            credits: vec![osm(), credit("VersaTiles", "https://versatiles.org")],
            offline: None,
            keep_days: 60,
            terms: "https://versatiles.org/terms/".into(),
        }
    }

    /// The freshest data. For looking at only: fetching in advance is forbidden.
    pub fn openstreetmap() -> Source {
        Source {
            id: "openstreetmap".into(),
            name: "OpenStreetMap".into(),
            origin: Origin::Tiles("https://vector.openstreetmap.org/shortbread_v1/{z}/{x}/{y}.mvt".into()),
            content: Content::Vector,
            deepest: 14,
            credits: vec![osm()],
            offline: None,
            keep_days: 14,
            terms: "https://operations.osmfoundation.org/policies/vector/".into(),
        }
    }

    /// Heights from open data all over the world, about 10 to 30 m fine.
    pub fn terrain_tiles() -> Source {
        Source {
            id: "terrain-tiles".into(),
            name: "Terrain Tiles".into(),
            origin: Origin::Tiles("https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png".into()),
            content: Content::Heights(Encoding::Terrarium),
            // The tiles go to 15, but most of the world is not known any finer.
            deepest: 13,
            credits: vec![credit("Heights: Terrain Tiles", TERRAIN_CREDITS_LINK)],
            offline: Some(Limits { tiles: 3000, bytes: 200_000_000 }),
            keep_days: 720,
            terms: "https://registry.opendata.aws/terrain-tiles/".into(),
        }
    }

    /// Finer heights in many countries. Nothing is said about fetching in advance, so it is not done.
    pub fn mapterhorn() -> Source {
        Source {
            id: "mapterhorn".into(),
            name: "Mapterhorn".into(),
            origin: Origin::Tiles("https://tiles.mapterhorn.com/{z}/{x}/{y}.webp".into()),
            content: Content::Heights(Encoding::Terrarium),
            deepest: 12,
            credits: vec![credit("© Mapterhorn", "https://mapterhorn.com/attribution")],
            offline: None,
            keep_days: 180,
            terms: "https://mapterhorn.com/data-access/".into(),
        }
    }

    /// The whole world from space without clouds, 10 m for each point. Later years are not free for
    /// all uses. Nothing is said about fetching in advance, so it is not done.
    pub fn sentinel() -> Source {
        Source {
            id: "s2cloudless-2017".into(),
            name: "EOxCloudless".into(),
            origin: Origin::Tiles(
                "https://tiles.maps.eox.at/wmts/1.0.0/s2cloudless-2017_3857/default/g/{z}/{y}/{x}.jpg".into(),
            ),
            content: Content::Photo,
            // The server has more, but only the same made larger.
            deepest: 14,
            credits: vec![credit(
                "EOxCloudless by EOX IT Services GmbH (Contains modified Copernicus Sentinel data 2017)",
                "https://cloudless.eox.at",
            )],
            offline: None,
            keep_days: 720,
            terms: "https://creativecommons.org/licenses/by/4.0/".into(),
        }
    }

    pub fn maps() -> Vec<Source> {
        vec![Source::open_free_map(), Source::versatiles(), Source::openstreetmap()]
    }

    pub fn heights() -> Vec<Source> {
        vec![Source::terrain_tiles(), Source::mapterhorn()]
    }

    /// An address or a file that the user has entered. The rules of a known provider stay valid.
    /// `credit` is what the owner of the tiles wants to be named as.
    pub fn own(place: &str, content: Content, credit_text: &str) -> Result<Source, &'static str> {
        let place = place.trim();
        let mut source = Source {
            id: format!("own-{:016x}", hash(place)),
            name: "Own map".into(),
            origin: Origin::Tiles(place.into()),
            content,
            deepest: 14,
            credits: vec![osm()],
            offline: Some(Limits { tiles: 20_000, bytes: 1_000_000_000 }),
            keep_days: 60,
            terms: String::new(),
        };
        if !credit_text.trim().is_empty() {
            source.credits = vec![credit(credit_text.trim(), "")];
        } else if content != Content::Vector {
            source.credits.clear();
        }
        let lower = place.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://")) {
            if !(lower.ends_with(".pmtiles") || lower.ends_with(".mbtiles")) {
                return Err("Enter an address that starts with https://, or choose a .pmtiles or .mbtiles file.");
            }
            source.origin = Origin::File(place.into());
            source.name = Path::new(place).file_stem().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            source.offline = None;
            return Ok(source);
        }
        if lower.ends_with(".pmtiles") || lower.ends_with(".mbtiles") {
            return Err("Download the file first and choose it on this device.");
        }
        if !(place.contains("{z}") && place.contains("{x}") && place.contains("{y}")) {
            if place.contains('{') {
                return Err("The address needs {z}, {x} and {y}.");
            }
            source.origin = Origin::Described(place.into());
        }
        // Somebody may enter the address of a provider whose rules we know.
        let host = host(place);
        let known = Source::maps().into_iter().chain(Source::heights()).find(|s| s.host() == Some(host));
        match known {
            Some(known) => {
                (source.offline, source.keep_days) = (known.offline, source.keep_days.min(known.keep_days));
                (source.credits, source.terms) = (known.credits, known.terms);
            }
            // No other server of this project may be used without a reason, so no areas from there.
            None if host.ends_with("openstreetmap.org") => source.offline = None,
            None => {}
        }
        Ok(source)
    }

    /// The server that sees the requests.
    pub fn host(&self) -> Option<&str> {
        match &self.origin {
            Origin::Tiles(url) | Origin::Described(url) => Some(host(url)),
            Origin::File(_) => None,
        }
    }
}

/// The full list for the heights, for the page with all credits.
pub const TERRAIN_CREDITS_LINK: &str = "https://github.com/tilezen/joerd/blob/master/docs/attribution.md";
pub const TERRAIN_CREDITS: &[&str] = &[
    "ArcticDEM terrain data: DEM(s) were created from DigitalGlobe, Inc., imagery and funded under National Science Foundation awards 1043681, 1559691, and 1542736",
    "Australia terrain data © Commonwealth of Australia (Geoscience Australia) 2017",
    "Austria terrain data © offene Daten Österreichs – Digitales Geländemodell (DGM) Österreich",
    "Canada terrain data contains information licensed under the Open Government Licence – Canada",
    "Europe terrain data produced using Copernicus data and information funded by the European Union - EU-DEM layers",
    "Global ETOPO1 terrain data: U.S. National Oceanic and Atmospheric Administration",
    "Mexico terrain data source: INEGI, Continental relief, 2016",
    "New Zealand terrain data Copyright 2011 Crown copyright (c) Land Information New Zealand and the New Zealand Government (All rights reserved)",
    "Norway terrain data © Kartverket",
    "United Kingdom terrain data © Environment Agency copyright and/or database right 2015. All rights reserved",
    "United States 3DEP (formerly NED) and global GMTED2010 and SRTM terrain data courtesy of the U.S. Geological Survey",
];

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |r| r.1);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next().unwrap_or("");
    host.split(':').next().unwrap_or(host)
}

/// FNV-1a, which stays the same over versions.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sources_name_their_makers() {
        for s in Source::maps() {
            assert!(s.credits.iter().any(|c| c.text.contains("OpenStreetMap")), "{}", s.id);
            assert!(s.terms.starts_with("https://") && s.host().is_some());
        }
        assert!(USER_AGENT.starts_with("Paceborne/0.") && USER_AGENT.contains("https://"));
    }

    #[test]
    fn own_sources() {
        let own = |p: &str| Source::own(p, Content::Vector, "");
        let s = own(" https://maps.example.org/{z}/{x}/{y}.pbf ").unwrap();
        assert_eq!((s.host(), s.offline.is_some()), (Some("maps.example.org"), true));
        assert_ne!(s.id, own("https://maps.example.org/b/{z}/{x}/{y}.pbf").unwrap().id);
        assert!(matches!(own("http://10.0.0.2:8080/planet").unwrap().origin, Origin::Described(_)));
        assert_eq!(own("http://10.0.0.2:8080/planet").unwrap().host(), Some("10.0.0.2"));
        // The rules of a provider do not go away by typing its address.
        assert_eq!(own("https://vector.openstreetmap.org/shortbread_v1/{z}/{x}/{y}.mvt").unwrap().offline, None);
        assert_eq!(own("https://a.tile.openstreetmap.org/{z}/{x}/{y}.png").unwrap().offline, None);
        assert_eq!(own("https://tiles.openfreemap.org/planet").unwrap().offline.unwrap().tiles, 3000);
        let f = own("/maps/town.pmtiles").unwrap();
        assert_eq!((f.name.as_str(), f.host()), ("town", None));
        assert!(own("town.zip").is_err() && own("https://x.org/{z}/{x}.pbf").is_err());
        assert!(own("https://x.org/planet.pmtiles").is_err());
        assert_eq!(Source::own("https://x.org/t", Content::Vector, "© Me").unwrap().credits[0].text, "© Me");
    }
}
