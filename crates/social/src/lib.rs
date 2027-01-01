// SPDX-License-Identifier: Apache-2.0
//! What the app and a self-hosted server say to each other. Both sides use these types, so neither
//! can misunderstand the other. Nothing here sends anything by itself.

mod address;
mod calls;
pub mod outgoing;
mod types;

pub use address::address;
pub use calls::*;
pub use types::*;

/// Both sides must have the same number here. It grows when old apps would misread an answer.
pub const VERSION: u32 = 1;

/// The longest texts, in characters.
pub const LONG: usize = 2000;
pub const SHORT: usize = 100;

/// Points of one shared track at most.
pub const MOST_POINTS: usize = 20_000;

/// Fewer people than this in a cell of the shared heatmap are not shown.
pub const CROWD: u32 = 3;

/// The groups by weight in leaderboards, each from this many kilograms up to the next.
pub const CLASSES: [u8; 6] = [0, 55, 65, 75, 85, 95];

/// A name to sign in with: 2 to 30 small letters, digits, dots, hyphens and underscores.
pub fn is_name(name: &str) -> bool {
    (2..=30).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        && name.as_bytes()[0].is_ascii_alphanumeric()
}

/// The names that a text calls with an at sign.
pub fn called(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (at, _) in text.match_indices('@') {
        // An address for mail is not a call.
        if text[..at].chars().next_back().is_some_and(char::is_alphanumeric) {
            continue;
        }
        let name: String =
            text[at + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect();
        let name = name.trim_end_matches(['.', '-']).to_ascii_lowercase();
        if is_name(&name) && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_plain() {
        assert!(is_name("robin") && is_name("r.2-d_x"));
        assert!(
            !is_name("r") && !is_name("Robin") && !is_name(".robin") && !is_name("ro bin") && !is_name(&"a".repeat(31))
        );
    }

    #[test]
    fn what_another_version_sent_is_left_out() {
        let sent = r#"[{"id":"a","aim":"longest","missions":["x"]},{"id":"b","aim":"season"},{"id":"c"}]"#;
        let Known(all) = serde_json::from_str::<Known<Challenge>>(sent).unwrap();
        assert_eq!(all.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!(serde_json::to_string(&Known(vec![1, 2])).unwrap(), "[1,2]");
    }

    #[test]
    fn finds_who_is_called() {
        assert_eq!(called("Well done @robin, and @Kim. Not me@example.org, not @ and @robin again"), ["robin", "kim"]);
    }
}
