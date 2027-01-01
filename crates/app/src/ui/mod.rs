// SPDX-License-Identifier: Apache-2.0
pub mod body;
pub mod charts;
pub mod icons;
pub mod map;
pub mod parts;
pub mod pictures;

pub const CSS: &str = concat!(
    include_str!("../../assets/app.css"),
    include_str!("../../assets/training.css"),
    include_str!("../../assets/map.css"),
    include_str!("../../assets/daily.css"),
    include_str!("../../assets/data.css"),
    include_str!("../../assets/friends.css")
);

/// A number with its word: "1 day", "3 days".
pub fn counted(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// A formula with the signs of mathematics instead of those of a keyboard.
pub fn formula(text: &str) -> String {
    let signs = [
        (" x ", " × "),
        (" * ", " × "),
        (" - ", " − "),
        ("= -", "= −"),
        ("; -", "; −"),
        ("^2 ", "² "),
        ("^2)", "²)"),
        ("^2,", "²,"),
        ("VO2", "VO₂"),
    ];
    signs.iter().fold(text.to_string(), |text, (from, to)| text.replace(from, to))
}

/// Writes into a text input. Its own value belongs to the person who types: drawing it again after
/// every letter loses some of them on a busy device.
pub fn put(id: &str, text: &str) {
    let (id, text) = (serde_json::json!(id), serde_json::json!(text));
    dioxus::prelude::document::eval(&format!("const e = document.getElementById({id}); if (e) e.value = {text};"));
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    #[test]
    fn a_formula_has_the_signs_of_mathematics() {
        assert_eq!(super::formula("VO2 = -4.60 + 0.1 v^2, kg * 2 - 1"), "VO₂ = −4.60 + 0.1 v², kg × 2 − 1");
    }

    /// All style sheets are one, so a name used twice changes a page that somebody else drew.
    #[test]
    fn no_sheet_changes_a_class_of_another() {
        let mut seen: HashMap<(String, String), usize> = HashMap::new();
        let sheets = [
            include_str!("../../assets/app.css"),
            include_str!("../../assets/training.css"),
            include_str!("../../assets/map.css"),
            include_str!("../../assets/daily.css"),
            include_str!("../../assets/data.css"),
            include_str!("../../assets/friends.css"),
        ];
        for (sheet, css) in sheets.into_iter().enumerate() {
            let mut plain = String::new();
            for part in css.split("/*") {
                plain.push_str(part.split_once("*/").map_or(part, |(_, rest)| rest));
            }
            let mut depth = 0;
            let mut said = String::new();
            let mut classes: Vec<String> = Vec::new();
            for c in plain.chars() {
                match c {
                    '{' => {
                        depth += 1;
                        if depth == 1 {
                            let name = |s: &str| {
                                let name = s.trim().strip_prefix('.')?;
                                name.chars().all(|c| c.is_alphanumeric() || c == '-').then(|| name.to_string())
                            };
                            classes = said.split(',').filter_map(name).collect();
                        }
                        said.clear();
                    }
                    '}' => {
                        for rule in said.split(';').filter(|_| depth == 1) {
                            let Some((property, _)) = rule.split_once(':') else { continue };
                            for class in &classes {
                                let first = *seen.entry((class.clone(), property.trim().into())).or_insert(sheet);
                                assert_eq!(first, sheet, ".{class} has {property} in two style sheets");
                            }
                        }
                        depth -= 1;
                        said.clear();
                    }
                    _ => said.push(c),
                }
            }
        }
    }
}
