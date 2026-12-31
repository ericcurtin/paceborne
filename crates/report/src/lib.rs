// SPDX-License-Identifier: Apache-2.0
//! A report as one HTML page without scripts and without anything from the network. The system's own
//! print window makes paper or a PDF of it.

pub mod card;
mod chart;
mod diary;
mod sections;
mod style;
pub mod web;

use chrono::NaiveDate;
use paceborne_diary::{medicine::Medicine, record::Record, Entry};
use paceborne_health::{sleep::Night, History};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Section {
    Values,
    Sleep,
    Pressure,
    Glucose,
    Symptoms,
    Cycle,
    Medicines,
    Records,
}

impl Section {
    pub const ALL: [Section; 8] = [
        Section::Values,
        Section::Sleep,
        Section::Pressure,
        Section::Glucose,
        Section::Symptoms,
        Section::Cycle,
        Section::Medicines,
        Section::Records,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Values => "Daily values",
            Section::Sleep => "Sleep",
            Section::Pressure => "Blood pressure",
            Section::Glucose => "Blood glucose",
            Section::Symptoms => "Symptoms and mood",
            Section::Cycle => "Menstrual cycle",
            Section::Medicines => "Medicines",
            Section::Records => "Health records",
        }
    }
}

pub struct Input<'a> {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub made: NaiveDate,
    /// What stands at the top, such as a name and a date of birth. It may be empty.
    pub person: &'a str,
    pub histories: &'a [History],
    pub nights: &'a [Night],
    pub entries: &'a [Entry],
    pub medicines: &'a [Medicine],
    pub records: &'a [Record],
    /// A made-up person: every page says so.
    pub sample: bool,
}

/// Text that cannot turn into a part of the page.
pub(crate) fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Up to the body. `title` is safe already.
pub(crate) fn html_head(title: &str, css: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
<meta name=\"viewport\" content=\"width=device-width\">\n<title>{title}</title>\n<style>{css}</style>\n</head>\n"
    )
}

/// Sections without any data are left out, and the end of the page names them.
pub fn html(input: &Input, sections: &BTreeSet<Section>) -> String {
    let mut body = String::new();
    let mut empty = Vec::new();
    for section in sections {
        match sections::write(*section, input) {
            Some(text) => body.push_str(&format!("<section>\n<h2>{}</h2>\n{text}</section>\n", section.name())),
            None => empty.push(section.name()),
        }
    }
    if !empty.is_empty() {
        body.push_str(&format!("<p class=\"small\">No data in this time for: {}.</p>\n", empty.join(", ")));
    }
    let sample = if input.sample { "<p class=\"sample\">Sample. This person is made up.</p>\n" } else { "" };
    let person =
        if input.person.trim().is_empty() { String::new() } else { format!("<p>{}</p>\n", safe(input.person)) };
    format!(
        "{head}<body>\n<header>\n<h1>Health report</h1>\n{person}<p>{from} to {to}. Made on {made} with \
Paceborne.</p>\n{sample}</header>\n{body}<footer>\n<p>The values come from the person, from a phone and from consumer \
devices. They were not checked by anybody, and this page contains no diagnosis. \"Usual\" is the person's own range from the \
days shown here and not a range for healthy people. Values marked as estimates were worked out and not measured.</p>\n\
</footer>\n</body>\n</html>\n",
        from = input.from.format("%-d %B %Y"),
        to = input.to.format("%-d %B %Y"),
        made = input.made.format("%-d %B %Y"),
        head = html_head(
            &format!("Health report {} to {}", input.from.format("%-d %B %Y"), input.to.format("%-d %B %Y")),
            style::CSS
        ),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
