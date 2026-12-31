// SPDX-License-Identifier: Apache-2.0
//! Photos from a file, drawn again at a sensible size. What the camera wrote into the file, such as
//! the place, is not in the new one.

use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, DynamicImage, ImageDecoder as _, ImageReader, Limits};
use std::io::Cursor;

/// The camera writes the time and the place into the first part of a file.
pub const HEAD: usize = 262_144;
/// The longest side, for the page of the activity and for lists.
const LARGE: u32 = 1920;
const SMALL: u32 = 480;
/// More memory than this is damage or an attack.
const MOST: u64 = 512 << 20;

pub struct Drawn {
    pub large: Vec<u8>,
    pub small: Vec<u8>,
}

/// `None` when it is no picture or a damaged one.
pub fn draw(file: &[u8]) -> Option<Drawn> {
    let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(turned);
    let large = within(img, LARGE);
    let small = jpeg(&within(large.clone(), SMALL))?;
    Some(Drawn { large: jpeg(&large)?, small })
}

fn within(img: DynamicImage, most: u32) -> DynamicImage {
    if img.width().max(img.height()) <= most {
        return img;
    }
    img.resize(most, most, FilterType::Triangle)
}

fn jpeg(img: &DynamicImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    // JPEG has nothing see-through, so that lies on white.
    let mut flat = image::RgbImage::from_pixel(img.width(), img.height(), image::Rgb([255; 3]));
    for (to, from) in flat.pixels_mut().zip(img.to_rgba8().pixels()) {
        let part = u32::from(from[3]);
        for i in 0..3 {
            to[i] = ((u32::from(from[i]) * part + 255 * (255 - part)) / 255) as u8;
        }
    }
    JpegEncoder::new_with_quality(&mut out, 85).encode_image(&flat).ok()?;
    Some(out)
}
