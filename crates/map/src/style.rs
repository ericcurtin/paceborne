// SPDX-License-Identifier: Apache-2.0
//! Colours and widths. The map is quiet, so that a route in the accent colour is the loudest thing
//! on it. Parks, water and the ways through them stand out; large roads are pale.

use crate::features::{Ground, Road};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

/// What the map is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Street,
    /// With contour lines everywhere.
    Outdoor,
    /// Pale ground, as under snow.
    Winter,
    /// How steep the ground is.
    Steep,
    /// Which way the slopes face.
    Facing,
    /// Pictures of the ground from space, with the ways over them.
    Photo,
}

impl Kind {
    pub const ALL: [Kind; 6] =
        [Kind::Street, Kind::Outdoor, Kind::Photo, Kind::Winter, Kind::Steep, Kind::Facing];

    /// One letter for the address of a tile.
    pub fn letter(self) -> char {
        match self {
            Kind::Street => 's',
            Kind::Outdoor => 'o',
            Kind::Winter => 'w',
            Kind::Steep => 'p',
            Kind::Facing => 'f',
            Kind::Photo => 'a',
        }
    }

    pub fn from_letter(letter: char) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.letter() == letter)
    }

    /// The colour of the ground, with snow on it in winter.
    pub fn over(self, rgb: Rgb, theme: Theme) -> Rgb {
        match (self, theme) {
            (Kind::Winter, Theme::Light) => blend(rgb, 0xf7fafd, 0.72),
            (Kind::Winter, Theme::Dark) => blend(rgb, 0x2b3540, 0.55),
            _ => rgb,
        }
    }
}

/// Steepness in degrees from which on each colour counts, up to the next.
pub const STEEP: [(f32, Rgb); 6] =
    [(5.0, 0xf6df8e), (10.0, 0xf3b84c), (20.0, 0xe5803a), (30.0, 0xd0453b), (35.0, 0xa52a6b), (40.0, 0x5d2a86)];

/// Colours for north, north-east and so on round to north-west.
pub const FACING: [Rgb; 8] = [0x3f6fc4, 0x2fa3b5, 0x43b27a, 0xb9c244, 0xf0b73c, 0xe67c3c, 0xd0567c, 0x8b62c0];

/// A colour on the way from `a` to `b`.
pub fn blend(a: Rgb, b: Rgb, part: f32) -> Rgb {
    [16, 8, 0].into_iter().fold(0, |out, shift| {
        let (a, b) = ((a >> shift & 0xff) as f32, (b >> shift & 0xff) as f32);
        out | ((a + (b - a) * part).round() as Rgb) << shift
    })
}

pub type Rgb = u32;

pub fn css(color: Rgb) -> String {
    format!("#{color:06x}")
}

pub struct Palette {
    pub land: Rgb,
    pub roads: Rgb,
    pub large: Rgb,
    pub motorway: Rgb,
    pub edge: Rgb,
    pub large_edge: Rgb,
    pub path: Rgb,
    pub track: Rgb,
    pub cycle: Rgb,
    pub steps: Rgb,
    /// Around paths, so that they show on any ground.
    pub path_edge: Rgb,
    /// Pavements along streets.
    pub pavement: Rgb,
    pub rail: Rgb,
    pub stream: Rgb,
    pub building_edge: Rgb,
    pub border: Rgb,
    pub contour: Rgb,
    pub shadow: Rgb,
    pub light: Rgb,
    pub ferry: Rgb,
    pub pitch_edge: Rgb,
    // For text.
    pub ink: Rgb,
    pub soft_ink: Rgb,
    pub water_ink: Rgb,
    pub green_ink: Rgb,
    pub halo: Rgb,
}

pub const LIGHT: Palette = Palette {
    land: 0xf5f3ee,
    roads: 0xffffff,
    large: 0xfffdf8,
    motorway: 0xe9e5dd,
    edge: 0xdcd6ca,
    large_edge: 0xcfc7b8,
    path: 0x17785f,
    track: 0x86703f,
    cycle: 0x4a62b5,
    steps: 0x0e5a47,
    path_edge: 0xffffff,
    pavement: 0xb9c6b8,
    rail: 0xb9b4ab,
    stream: 0x8dc0dc,
    building_edge: 0xd2cabd,
    border: 0xa79fb0,
    contour: 0xa07f52,
    shadow: 0x3b4a55,
    light: 0xffffff,
    ferry: 0x5f9cc2,
    pitch_edge: 0xffffff,
    ink: 0x171c23,
    soft_ink: 0x5a616a,
    water_ink: 0x2374b8,
    green_ink: 0x2f6b3c,
    halo: 0xfbfaf7,
};

pub const DARK: Palette = Palette {
    land: 0x10151b,
    roads: 0x35414d,
    large: 0x485563,
    motorway: 0x333f4b,
    edge: 0x0b0f14,
    large_edge: 0x0a0e12,
    path: 0x47a68b,
    track: 0xb79a63,
    cycle: 0x8ba0ea,
    steps: 0x8fe0c6,
    path_edge: 0x0c1511,
    pavement: 0x35463f,
    rail: 0x434d58,
    stream: 0x1f4d6b,
    building_edge: 0x28323c,
    border: 0x6d6780,
    contour: 0x9a8258,
    shadow: 0x000000,
    light: 0x9fb4c4,
    ferry: 0x3b7094,
    pitch_edge: 0x3d6a4f,
    ink: 0xe9edf1,
    soft_ink: 0x9aa5b1,
    water_ink: 0x7dbbe8,
    green_ink: 0x8ecb9a,
    halo: 0x0e1217,
};

impl Theme {
    pub fn palette(self) -> &'static Palette {
        match self {
            Theme::Light => &LIGHT,
            Theme::Dark => &DARK,
        }
    }

    /// Nothing where the ground is not shown.
    pub fn ground(self, ground: Ground) -> Option<Rgb> {
        let (light, dark) = match ground {
            Ground::Land => (0xf5f3ee, 0x10151b),
            Ground::Built => (0xf1eee7, 0x131920),
            Ground::Works => (0xedeae5, 0x151b22),
            Ground::Campus => (0xf1ebde, 0x191d22),
            Ground::Military => (0xeee8e3, 0x1b1c21),
            Ground::Farm => (0xf2f0dd, 0x141a1b),
            Ground::Reserve => (0xe6edda, 0x12201a),
            Ground::Grass => (0xdcebc8, 0x15261d),
            Ground::Scrub => (0xd2e2bd, 0x15281d),
            Ground::Park => (0xcfe6ba, 0x162b20),
            Ground::Golf => (0xd2e8c0, 0x162b20),
            Ground::Cemetery => (0xd6e2c9, 0x17261f),
            Ground::Garden => (0xd8e9c6, 0x16281e),
            Ground::Wood => (0xb4d5a1, 0x173524),
            Ground::Wetland => (0xcbe0d3, 0x142a2a),
            Ground::Sand => (0xf4e8c4, 0x2a281d),
            Ground::Rock => (0xe3dfd8, 0x1e242a),
            Ground::Ice => (0xeef6fa, 0x26323c),
            Ground::Zoo => (0xe3ecd0, 0x17271d),
            Ground::Water => (0xa9d3e9, 0x13324a),
            Ground::Pool => (0x93cbe8, 0x1a4767),
            Ground::Apron => (0xe7e5e2, 0x1b2229),
            Ground::Parking => (0xedebe7, 0x181e25),
            Ground::Playground => (0xe7ebc6, 0x22301f),
            Ground::Pitch => (0xb5ddab, 0x1c3f2b),
            Ground::Track => (0xe2ab8f, 0x5b3a2d),
            Ground::Plaza => (0xf7f4ee, 0x232c35),
            Ground::Pier => (0xf1eee8, 0x232b33),
            Ground::Bridge => (0xebe8e2, 0x1f272f),
            Ground::Building => (0xe5dfd4, 0x1d252d),
        };
        Some(if self == Theme::Light { light } else { dark })
    }
}

/// The zooms of the widths below, for tiles of 256 pixels.
const ZOOMS: [f32; 9] = [9.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 17.0, 19.0];

/// CSS pixels, or 0 where a way is not drawn yet.
pub fn width(road: Road, zoom: f32) -> f32 {
    // On a map of a whole country the ferries would hide the sea.
    if road == Road::Ferry && zoom < 9.0 {
        return if zoom < 7.5 { 0.0 } else { 0.5 };
    }
    let w: [f32; 9] = match road {
        Road::Motorway => [0.9, 1.3, 1.7, 2.2, 3.0, 4.2, 6.4, 10.0, 24.0],
        Road::Trunk => [0.7, 1.2, 1.7, 2.2, 3.0, 4.4, 6.8, 10.5, 25.0],
        Road::Primary => [0.5, 1.0, 1.6, 2.2, 3.1, 4.8, 7.4, 11.5, 27.0],
        Road::Secondary => [0.0, 0.8, 1.3, 1.9, 2.8, 4.4, 7.0, 11.0, 26.0],
        Road::Tertiary => [0.0, 0.5, 1.0, 1.6, 2.5, 4.0, 6.4, 10.0, 24.0],
        Road::Street | Road::Quiet => [0.0, 0.0, 0.5, 1.0, 1.7, 3.0, 5.2, 8.6, 22.0],
        Road::Service => [0.0, 0.0, 0.0, 0.5, 0.9, 1.6, 2.8, 4.6, 12.0],
        Road::Pedestrian => [0.0, 0.0, 0.4, 0.9, 1.5, 2.8, 4.8, 8.0, 20.0],
        Road::Track => [0.0, 0.0, 0.6, 0.9, 1.1, 1.4, 1.8, 2.3, 4.0],
        Road::Path | Road::Bridleway => [0.0, 0.0, 0.5, 0.75, 0.95, 1.2, 1.6, 2.15, 4.0],
        Road::Cycleway => [0.0, 0.0, 0.6, 0.9, 1.1, 1.4, 1.8, 2.4, 4.4],
        Road::Footway => [0.0, 0.0, 0.4, 0.6, 0.8, 1.05, 1.45, 2.0, 3.8],
        Road::Steps => [0.0, 0.0, 0.0, 0.0, 1.0, 1.7, 2.8, 4.0, 8.0],
        Road::Pier => [0.0, 0.0, 0.5, 1.0, 1.4, 2.2, 3.4, 5.0, 10.0],
        Road::Rail => [0.4, 0.6, 0.8, 0.9, 1.0, 1.2, 1.5, 2.0, 3.0],
        Road::Metro => [0.0, 0.0, 0.0, 0.0, 0.6, 0.8, 1.0, 1.2, 1.6],
        Road::Ferry => [0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.6],
        Road::Lift => [0.0, 0.0, 0.7, 0.8, 0.9, 1.0, 1.2, 1.4, 2.0],
        Road::Runway => [1.0, 2.0, 4.0, 7.0, 12.0, 22.0, 40.0, 75.0, 200.0],
        Road::Taxiway => [0.0, 0.0, 1.0, 2.0, 3.0, 6.0, 11.0, 20.0, 60.0],
    };
    let i = ZOOMS.partition_point(|z| *z <= zoom).clamp(1, ZOOMS.len() - 1);
    let part = ((zoom - ZOOMS[i - 1]) / (ZOOMS[i] - ZOOMS[i - 1])).clamp(0.0, 1.0);
    if w[i - 1] == 0.0 && part < 0.99 {
        return 0.0;
    }
    w[i - 1] + (w[i] - w[i - 1]) * part
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roads_grow_with_the_zoom() {
        for road in [Road::Motorway, Road::Street, Road::Path, Road::Steps, Road::Runway] {
            let all: Vec<f32> = (8..=20).map(|z| width(road, z as f32)).collect();
            assert!(all.windows(2).all(|w| w[0] <= w[1]), "{road:?} {all:?}");
            assert!(all[12] > 1.0);
        }
        assert_eq!(width(Road::Footway, 11.0), 0.0);
        assert_eq!(width(Road::Ferry, 6.0), 0.0);
        assert!(width(Road::Ferry, 8.0) < width(Road::Ferry, 9.0));
        assert_eq!(css(LIGHT.water_ink), "#2374b8");
    }

    /// The contrast of two colours by WCAG 2.
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let light = |c: Rgb| {
            let part = |shift: u32| {
                let v = f64::from(c >> shift & 0xff) / 255.0;
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn snow_is_pale_and_ways_show_on_it() {
        for theme in [Theme::Light, Theme::Dark] {
            for ground in [Ground::Land, Ground::Wood, Ground::Park] {
                let snow = Kind::Winter.over(theme.ground(ground).unwrap(), theme);
                assert!(contrast(theme.palette().path, snow) >= 3.0, "{theme:?} {ground:?} {}", css(snow));
            }
        }
        assert_eq!((blend(0, 0xffffff, 1.0), blend(0x102030, 0, 0.0)), (0xffffff, 0x102030));
        assert!(Kind::ALL.into_iter().all(|k| Kind::from_letter(k.letter()) == Some(k)));
    }

    #[test]
    fn text_can_be_read() {
        for theme in [Theme::Light, Theme::Dark] {
            let p = theme.palette();
            for ink in [p.ink, p.soft_ink, p.water_ink, p.green_ink] {
                assert!(contrast(ink, p.halo) >= 4.5, "{theme:?} {} on its halo", css(ink));
            }
            for (way, ground) in [(p.path, Ground::Park), (p.path, Ground::Wood), (p.cycle, Ground::Land)] {
                let c = contrast(way, theme.ground(ground).unwrap());
                assert!(c >= 3.0, "{theme:?} {} on {ground:?}: {c:.2}", css(way));
            }
        }
    }
}
