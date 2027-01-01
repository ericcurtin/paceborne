// SPDX-License-Identifier: Apache-2.0
use crate::{chosen, find, Lang};
use chrono::{format::DelayedFormat, format::StrftimeItems, DateTime, NaiveDate, NaiveDateTime, TimeZone};
use std::fmt::Display;

/// A day or a moment, written the way the chosen language does.
pub trait Dated {
    fn plain<'a>(&self, pattern: &'a str) -> DelayedFormat<StrftimeItems<'a>>;

    /// Like `format`, with the names of days and months, and their order, in the chosen language. Names
    /// begin with a capital at the start of the text.
    fn said(&self, pattern: &'static str) -> String {
        let lang = chosen();
        if lang == Lang::English {
            return self.plain(pattern).to_string();
        }
        let mut out = String::new();
        let mut rest = find(lang, pattern).unwrap_or(pattern);
        while let Some(i) = rest.find('%') {
            out.push_str(&rest[..i]);
            let end = i + if rest[i + 1..].starts_with('-') { 3 } else { 2 };
            let field = &rest[i..end];
            rest = &rest[end..];
            let text = self.plain(field).to_string();
            let name =
                matches!(field, "%A" | "%a" | "%B" | "%b").then(|| find(lang, &format!("{field} {text}"))).flatten();
            let name = name.unwrap_or(&text);
            if out.is_empty() {
                let mut letters = name.chars();
                out.extend(letters.next().into_iter().flat_map(char::to_uppercase));
                out.push_str(letters.as_str());
            } else {
                out.push_str(name);
            }
        }
        out + rest
    }
}

impl Dated for NaiveDate {
    fn plain<'a>(&self, pattern: &'a str) -> DelayedFormat<StrftimeItems<'a>> {
        self.format(pattern)
    }
}

impl Dated for NaiveDateTime {
    fn plain<'a>(&self, pattern: &'a str) -> DelayedFormat<StrftimeItems<'a>> {
        self.format(pattern)
    }
}

impl<Z: TimeZone<Offset: Display>> Dated for DateTime<Z> {
    fn plain<'a>(&self, pattern: &'a str) -> DelayedFormat<StrftimeItems<'a>> {
        self.format(pattern)
    }
}
