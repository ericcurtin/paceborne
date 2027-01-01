// SPDX-License-Identifier: Apache-2.0
//! The lists of words. An English text stands on its own line, its translation under it behind a tab.
//! A line break inside a text is written as `\n`. Lines with `#` in front are notes.

/// The mark of a text, after Fowler, Noll and Vo (FNV-1a, 64 bits).
pub const fn mark(text: &[u8]) -> u64 {
    let (mut h, mut i) = (0xcbf2_9ce4_8422_2325_u64, 0);
    while i < text.len() {
        h = (h ^ text[i] as u64).wrapping_mul(0x0100_0000_01b3);
        i += 1;
    }
    h
}

/// The pairs of a list: English, translation.
#[allow(dead_code)]
pub fn read(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut all = Vec::new();
    let mut key: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        match (line.strip_prefix('\t'), key.take()) {
            (Some(words), Some(k)) => all.push((k, words.replace("\\n", "\n"))),
            (Some(_), None) => return Err(format!("line {} has no English", i + 1)),
            (None, Some(k)) => return Err(format!("line {i}: no translation for {k:?}")),
            (None, None) if line.is_empty() || line.starts_with("# ") => {}
            (None, None) => key = Some(line.replace("\\n", "\n")),
        }
    }
    key.map_or(Ok(all), |k| Err(format!("no translation for {k:?}")))
}

#[allow(dead_code)]
pub fn pack(pairs: &[(String, String)]) -> Vec<u8> {
    let mut all: Vec<(u64, &str, &str)> = pairs.iter().map(|(k, w)| (mark(k.as_bytes()), &k[..], &w[..])).collect();
    all.sort_unstable();
    for two in all.windows(2) {
        assert!(two[0].0 != two[1].0, "{:?} and {:?} have the same mark", two[0].1, two[1].1);
    }
    let mut out = (all.len() as u32).to_le_bytes().to_vec();
    out.extend(all.iter().flat_map(|a| a.0.to_le_bytes()));
    let mut end = 0_u32;
    for a in &all {
        end += a.2.len() as u32;
        out.extend(end.to_le_bytes());
    }
    out.extend(all.iter().flat_map(|a| a.2.bytes()));
    out
}
