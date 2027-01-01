// SPDX-License-Identifier: Apache-2.0
//! The planned sessions as a file for a calendar (iCalendar, RFC 5545).

use super::Plan;
use chrono::{DateTime, Days, NaiveDate, Utc};
use paceborne_core::units::duration;

/// Every session from `today` on that is still open, as an event of the whole day.
/// `steps` says what is to be done, one step in a line.
pub fn calendar(
    plan: &Plan,
    today: NaiveDate,
    now: DateTime<Utc>,
    steps: impl Fn(&super::Session) -> Vec<String>,
) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//Paceborne//Plan//EN".into(),
        format!("X-WR-CALNAME:{}", escaped(plan.setup.aim.name())),
    ];
    let day = |d: NaiveDate| d.format("%Y%m%d").to_string();
    for s in plan.sessions.iter().filter(|s| s.is_open() && s.day >= today) {
        let mut text = vec![s.purpose.clone()];
        text.extend(steps(s));
        text.extend(s.changed.clone());
        text.retain(|t| !t.is_empty());
        let length = duration(s.minutes * 60.0);
        let name = &s.workout.name;
        let title = if name.contains(&length) { name.clone() } else { format!("{name}, {length}") };
        lines.extend([
            "BEGIN:VEVENT".into(),
            // The same session keeps its name, so a later file moves it instead of adding it again.
            format!("UID:plan-{}-{}@paceborne", day(plan.setup.start), s.id),
            format!("SEQUENCE:{}", now.timestamp() / 60),
            format!("DTSTAMP:{}", now.format("%Y%m%dT%H%M%SZ")),
            format!("DTSTART;VALUE=DATE:{}", day(s.day)),
            format!("DTEND;VALUE=DATE:{}", day(s.day + Days::new(1))),
            format!("SUMMARY:{}", escaped(&title)),
            format!("DESCRIPTION:{}", escaped(&text.join("\n"))),
            "TRANSP:TRANSPARENT".into(),
            "END:VEVENT".into(),
        ]);
    }
    lines.push("END:VCALENDAR".into());
    lines.iter().map(|l| folded(l) + "\r\n").collect()
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\r', "").replace('\n', "\\n")
}

/// A line has at most 75 bytes; a longer one goes on after a space.
fn folded(line: &str) -> String {
    let mut out = String::new();
    let mut size = 0;
    for c in line.chars() {
        if size + c.len_utf8() > 73 {
            out.push_str("\r\n ");
            size = 1;
        }
        out.push(c);
        size += c.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{build, build::tests::setup, Aim, State};

    #[test]
    fn open_sessions_from_today_on() {
        let mut plan = build(&setup(Aim::Ten));
        plan.sessions[1].state = State::Done;
        plan.sessions[2].purpose = "Läuft; gut, und ".repeat(12);
        let now = DateTime::from_timestamp(1_772_000_000, 0).unwrap();
        let file = calendar(&plan, plan.sessions[1].day, now, |_| vec!["Warm-up, 10 min".into()]);
        assert_eq!(file.matches("BEGIN:VEVENT").count(), plan.sessions.len() - 2);
        assert!(file.lines().all(|l| l.len() <= 75));
        assert!(file.ends_with("END:VCALENDAR\r\n") && !file.replace("\r\n", "").contains('\n'));
        let whole = file.replace("\r\n ", "");
        assert!(whole.contains("Läuft\\; gut\\, und") && whole.contains("\\nWarm-up\\, 10 min"));
        let first = &plan.sessions[2];
        assert!(whole.contains(&format!("DTSTART;VALUE=DATE:{}", first.day.format("%Y%m%d"))));
        assert!(whole.contains(&format!("UID:plan-20260302-{}@paceborne", first.id)));
    }
}
