// SPDX-License-Identifier: Apache-2.0
//! Whether the app of a tracker still passes its values on. It can stop without a word, for
//! example when a page of its set-up was left open, and the phone's own steps hide that.

use crate::{merge::is_phone, Kind};

/// So long can a tracker lie on its charger or wait for its app.
const SILENT_MS: i64 = 48 * 3_600_000;

/// What a tracker measures every day that it is worn. `sleep` is the key of the nights.
const DAILY: [(&str, &str); 3] = [("heart", "Heart rate"), ("steps", "Steps"), ("sleep", "Sleep")];

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub name: &'static str,
    /// The end of the newest value.
    pub newest_ms: i64,
    pub silent: bool,
}

/// One app and what it passed on.
#[derive(Clone, Debug, PartialEq)]
pub struct Sharing {
    pub origin: String,
    pub newest_ms: i64,
    pub lines: Vec<Line>,
}

impl Sharing {
    /// Nothing at all comes any more.
    pub fn stopped(&self, now_ms: i64) -> bool {
        now_ms - self.newest_ms > SILENT_MS
    }

    /// The kinds that no longer come.
    pub fn silent(&self) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(|l| l.silent)
    }
}

/// `deliveries` holds the kind, the app and the end of its newest value. Only apps that sent
/// something a tracker measures every day are listed, the newest first.
pub fn sharing(deliveries: &[(String, String, i64)], now_ms: i64) -> Vec<Sharing> {
    let mut out: Vec<Sharing> = Vec::new();
    for (kind, origin, ms) in deliveries {
        if is_phone(origin) || !origin.contains('.') || (Kind::from_key(kind).is_none() && kind != "sleep") {
            continue;
        }
        let at = out.iter().position(|s| s.origin == *origin).unwrap_or_else(|| {
            out.push(Sharing { origin: origin.clone(), newest_ms: *ms, lines: Vec::new() });
            out.len() - 1
        });
        out[at].newest_ms = out[at].newest_ms.max(*ms);
        if let Some((_, name)) = DAILY.iter().find(|d| d.0 == kind) {
            out[at].lines.push(Line { name, newest_ms: *ms, silent: now_ms - ms > SILENT_MS });
        }
    }
    out.retain(|s| !s.lines.is_empty());
    for s in &mut out {
        s.lines.sort_by_key(|l| DAILY.iter().position(|d| d.1 == l.name));
    }
    out.sort_by_key(|s| -s.newest_ms);
    out
}

/// Steps come from the phone and from no tracker since two days.
pub fn only_the_phone(deliveries: &[(String, String, i64)], now_ms: i64) -> bool {
    let fresh = |own: bool| {
        deliveries
            .iter()
            .any(|(kind, origin, ms)| kind == "steps" && is_phone(origin) == own && now_ms - ms <= SILENT_MS)
    };
    fresh(true) && !fresh(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;
    const NOW: i64 = 10_000 * HOUR;

    fn sent(kind: &str, origin: &str, hours_ago: i64) -> (String, String, i64) {
        (kind.into(), origin.into(), NOW - hours_ago * HOUR)
    }

    #[test]
    fn a_tracker_that_went_silent_is_not_hidden_by_the_phone() {
        let all = [sent("steps", "android", 0), sent("steps", "com.maker", 5000), sent("heart", "com.maker", 5300)];
        let list = sharing(&all, NOW);
        assert_eq!(list.len(), 1, "the phone is no tracker");
        assert!(list[0].stopped(NOW));
        let lines: Vec<_> = list[0].silent().map(|l| (l.name, l.newest_ms)).collect();
        assert_eq!(lines, [("Heart rate", NOW - 5300 * HOUR), ("Steps", NOW - 5000 * HOUR)]);
        assert!(only_the_phone(&all, NOW));
    }

    #[test]
    fn a_tracker_that_goes_on_is_well() {
        let all = [
            sent("steps", "android", 0),
            sent("steps", "com.maker", 1),
            sent("heart", "com.maker", 1),
            sent("sleep", "com.maker", 80),
            sent("weight", "com.scale", 900),
        ];
        let list = sharing(&all, NOW);
        assert_eq!(list.len(), 1, "a scale is used when somebody wants to");
        assert!(!list[0].stopped(NOW));
        assert_eq!(list[0].silent().map(|l| l.name).collect::<Vec<_>>(), ["Sleep"]);
        assert!(!only_the_phone(&all, NOW));
        assert!(!only_the_phone(&[], NOW));
    }
}
