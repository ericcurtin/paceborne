// SPDX-License-Identifier: Apache-2.0
//! When a video was filmed and how long it is, from the boxes of an MP4 or MOV file
//! (ISO/IEC 14496-12, "movie header box").

use std::io::{Read, Seek, SeekFrom};

/// From the first day of 1904, where these files begin to count, to 1970.
const TO_1970: i64 = 2_082_844_800;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    /// As the camera wrote it. Phones write the end of the video or its start.
    pub at_ms: Option<i64>,
    pub seconds: f64,
}

/// Goes to the box of this name before `end` and gives the place where it ends.
fn find(file: &mut (impl Read + Seek), name: &[u8; 4], end: u64) -> Option<u64> {
    loop {
        let start = file.stream_position().ok().filter(|s| *s < end)?;
        let mut head = [0u8; 8];
        file.read_exact(&mut head).ok()?;
        let mut size = u64::from(u32::from_be_bytes(head[..4].try_into().ok()?));
        let mut least = 8;
        if size == 1 {
            let mut long = [0u8; 8];
            file.read_exact(&mut long).ok()?;
            (size, least) = (u64::from_be_bytes(long), 16);
        } else if size == 0 {
            size = end - start;
        }
        let stop = start.checked_add(size).filter(|s| size >= least && *s <= end)?;
        if &head[4..] == name {
            return Some(stop);
        }
        file.seek(SeekFrom::Start(stop)).ok()?;
    }
}

/// `None` when it is another kind of file.
pub fn read(file: &mut (impl Read + Seek)) -> Option<Film> {
    let end = file.seek(SeekFrom::End(0)).ok()?;
    file.seek(SeekFrom::Start(0)).ok()?;
    let end = find(file, b"moov", end)?;
    find(file, b"mvhd", end)?;
    let mut version = [0u8; 4];
    file.read_exact(&mut version).ok()?;
    let (made, scale, length) = if version[0] == 1 {
        let mut b = [0u8; 28];
        file.read_exact(&mut b).ok()?;
        (
            u64::from_be_bytes(b[..8].try_into().ok()?),
            u32::from_be_bytes(b[16..20].try_into().ok()?),
            u64::from_be_bytes(b[20..].try_into().ok()?),
        )
    } else {
        let mut b = [0u8; 16];
        file.read_exact(&mut b).ok()?;
        let four = |i: usize| b[i..i + 4].try_into().ok().map(u32::from_be_bytes);
        (u64::from(four(0)?), four(8)?, u64::from(four(12)?))
    };
    let at = i64::try_from(made).ok().and_then(|m| m.checked_sub(TO_1970)).filter(|s| *s > 0);
    let seconds = if scale == 0 { 0.0 } else { length as f64 / f64::from(scale) };
    Some(Film { at_ms: at.and_then(|s| s.checked_mul(1000)), seconds })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], name, body].concat()
    }

    fn header(made: u32) -> Vec<u8> {
        let numbers = [0, made, made, 1000, 12_500];
        boxed(b"mvhd", &numbers.iter().flat_map(|n: &u32| n.to_be_bytes()).collect::<Vec<_>>())
    }

    #[test]
    fn the_time_and_the_length_are_found() {
        let made = (TO_1970 + 1_790_000_000) as u32;
        let inner = [boxed(b"free", &[0; 9]), header(made)].concat();
        let file = [boxed(b"ftyp", b"isom"), boxed(b"mdat", &[7; 100]), boxed(b"moov", &inner)].concat();
        let film = read(&mut Cursor::new(&file));
        assert_eq!(film, Some(Film { at_ms: Some(1_790_000_000_000), seconds: 12.5 }));
        for n in 0..file.len() {
            assert_eq!(read(&mut Cursor::new(&file[..n])), None);
        }
        let without = [boxed(b"ftyp", b"isom"), boxed(b"moov", &header(0))].concat();
        assert_eq!(read(&mut Cursor::new(without)), Some(Film { at_ms: None, seconds: 12.5 }));
    }

    #[test]
    fn long_boxes_and_other_files() {
        let long = [&1u32.to_be_bytes()[..], b"mdat", &20u64.to_be_bytes(), &[0; 4]].concat();
        let file = [long, boxed(b"moov", &header(0))].concat();
        assert!(read(&mut Cursor::new(file)).is_some());
        for other in [&b""[..], b"GIF89a", &[0; 64], &[255; 64]] {
            assert_eq!(read(&mut Cursor::new(other)), None);
        }
    }
}
