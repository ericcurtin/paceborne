// SPDX-License-Identifier: Apache-2.0
//! Plain 16-bit WAV files, as the speech engine of a phone writes them.

use crate::RATE;

/// One channel at `RATE`, or nothing when it is something else or damaged.
pub fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let short = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut form) = (12, None);
    loop {
        let (name, size) = (bytes.get(at..at + 4)?, long(at + 4)? as usize);
        let body = at + 8;
        match name {
            b"fmt " => form = Some((short(body)?, short(body + 2)?, long(body + 4)?, short(body + 14)?)),
            b"data" => {
                let (1, channels @ 1..=2, rate @ 8000..=48_000, 16) = form? else { return None };
                // A file that is written without knowing its length may claim too much.
                let data = &bytes[body..bytes.len().min(body.saturating_add(size))];
                let mono: Vec<f32> = data
                    .chunks_exact(2 * usize::from(channels))
                    .map(|c| f32::from(i16::from_le_bytes([c[0], c[1]])) / 32_768.0)
                    .collect();
                return Some(stretch(&mono, rate));
            }
            _ => {}
        }
        at = body.checked_add(size)?.checked_add(size % 2)?;
    }
}

/// One channel as a file.
pub fn encode(rate: u32, samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend(b"RIFF");
    out.extend((size + 36).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

fn stretch(sound: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE {
        return sound.to_vec();
    }
    let step = f64::from(rate) / f64::from(RATE);
    (0..(sound.len() as f64 / step) as usize)
        .map(|i| {
            let x = i as f64 * step;
            let (a, part) = (x as usize, x.fract() as f32);
            let next = sound.get(a + 1).copied().unwrap_or(0.0);
            sound[a] + (next - sound[a]) * part
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_stretches() {
        let sound = decode(&encode(24_000, &[0, 16_384, 0])).unwrap();
        assert_eq!(sound, [0.0, 0.25, 0.5, 0.25, 0.0, 0.0]);
        assert_eq!(decode(&encode(48_000, &[-32_768])).unwrap(), [-1.0]);
    }

    #[test]
    fn a_damaged_file_never_breaks_the_run() {
        let whole = encode(22_050, &[5; 40]);
        for cut in 0..whole.len() {
            let _ = decode(&whole[..cut]);
        }
        assert!(decode(b"RIFF....WAVE").is_none());
    }
}
