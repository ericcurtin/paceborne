// SPDX-License-Identifier: Apache-2.0
//! Reminders. They are planned for a whole day, so that the system can wake the app at the right
//! minutes. All are off until switched on. Quiet hours hold for all of them but medicines and the
//! time for bed, which often lies in them.

use chrono::{Datelike, NaiveDate, Weekday};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Medicine,
    Cycle,
    Range,
    Pulse,
    Bed,
    Train,
    Streak,
    Move,
    Water,
    Weigh,
    Journal,
    Calm,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Medicine,
        Kind::Bed,
        Kind::Train,
        Kind::Streak,
        Kind::Move,
        Kind::Water,
        Kind::Weigh,
        Kind::Journal,
        Kind::Calm,
        Kind::Range,
        Kind::Pulse,
        Kind::Cycle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Medicine => "Medicines",
            Kind::Bed => "Time for bed",
            Kind::Train => "Your usual training time",
            Kind::Streak => "A streak that ends today",
            Kind::Move => "A few steps each hour",
            Kind::Water => "Drink something",
            Kind::Weigh => "Step on the scale",
            Kind::Journal => "Mood and notes",
            Kind::Calm => "A quiet minute",
            Kind::Cycle => "Before a period",
            Kind::Range => "Values outside your range",
            Kind::Pulse => "Heart rate beyond your limits",
        }
    }

    /// What stands above the notice. Other people may see it on a locked phone.
    pub fn title(self, neutral: bool) -> &'static str {
        match self {
            Kind::Medicine if neutral => "Your list",
            Kind::Cycle => "Your diary",
            Kind::Range | Kind::Pulse => "Your values",
            kind => kind.name(),
        }
    }
}

/// Minutes from midnight. The end may lie after midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quiet {
    pub from: u32,
    pub to: u32,
}

impl Quiet {
    pub fn holds(&self, minute: u32) -> bool {
        if self.from <= self.to {
            (self.from..self.to).contains(&minute)
        } else {
            minute >= self.from || minute < self.to
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: Vec<Kind>,
    pub quiet: Quiet,
    /// At most so many in a day, medicines not counted.
    pub most: usize,
    /// Minutes from midnight for the ones with a fixed time.
    pub weigh: u32,
    pub weigh_on: Vec<Weekday>,
    pub journal: u32,
    pub calm: u32,
    /// Names of medicines and of goals stay out of the notices.
    pub neutral: bool,
    /// Minutes between two drinks.
    pub water_every: u32,
    /// Beats a minute at rest, below and above which there is a notice.
    pub low: u32,
    pub high: u32,
    /// The last such time that was planned, and when it is told.
    pub pulse_told: Option<(i64, i64)>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            on: Vec::new(),
            quiet: Quiet { from: 22 * 60, to: 7 * 60 },
            most: 6,
            weigh: 7 * 60 + 30,
            weigh_on: vec![Weekday::Mon],
            journal: 20 * 60 + 30,
            calm: 12 * 60 + 30,
            neutral: false,
            water_every: 150,
            low: 40,
            high: 120,
            pulse_told: None,
        }
    }
}

/// What is known about the day.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    /// Times and names of medicines that are not taken yet.
    pub medicines: Vec<(u32, String)>,
    /// When to go to bed, in minutes. More than 1440 is after midnight.
    pub bed: Option<u32>,
    /// The minute of the usual training on this weekday, and whether there was one already.
    pub train: Option<u32>,
    pub trained: bool,
    /// The name of the goal and the days in a row that end today without it.
    pub streak: Option<(String, u32)>,
    /// Hours that have too few steps, from the hour that is looked at.
    pub sat: Vec<u32>,
    /// The goal for water is reached.
    pub drunk: bool,
    pub journal_done: bool,
    pub calm_done: bool,
    pub weighed: bool,
    /// The first day on which the next period is likely.
    pub period: Option<NaiveDate>,
    /// Values of the night that left the own range today and yesterday.
    pub outside: Vec<String>,
    /// When a heart rate beyond the limits is told, whether it was high, and for how many minutes.
    pub pulse: Option<(u32, bool, i64)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reminder {
    pub minute: u32,
    pub kind: Kind,
    pub text: String,
}

const NEUTRAL: &str = "Something on your list is due.";
/// Days before the first day on which a period is likely.
const AHEAD: i64 = 2;
/// Late enough for the values of the night to be there.
const RANGE_AT: u32 = 10 * 60;

/// The reminders of a day by time. Ask again whenever something changed: what is done falls away.
pub fn plan(settings: &Settings, day: &Day, date: NaiveDate) -> Vec<Reminder> {
    let mut out: Vec<Reminder> = Vec::new();
    let mut add = |minute: u32, kind: Kind, text: String| {
        let quiet = settings.quiet.holds(minute % 1440) && !matches!(kind, Kind::Medicine | Kind::Bed);
        if settings.on.contains(&kind) && !quiet {
            out.push(Reminder { minute, kind, text });
        }
    };
    for (minute, name) in &day.medicines {
        add(*minute, Kind::Medicine, if settings.neutral { NEUTRAL.into() } else { say!("Time for {name}.") });
    }
    if let Some(bed) = day.bed {
        // Half an hour to wind down.
        add(bed.saturating_sub(30), Kind::Bed, "In half an hour it is time for bed. Dim the light.".into());
    }
    if let (Some(at), false) = (day.train, day.trained) {
        add(at.saturating_sub(30), Kind::Train, "You often train at this time. Do you want to go?".into());
    }
    if let Some((goal, days)) = &day.streak {
        let goal = if settings.neutral { "A goal" } else { goal };
        let text = say!("{goal}: {days} days in a row. There is still time today, and a day off is fine too.");
        add(18 * 60 + 30, Kind::Streak, text);
    }
    for hour in &day.sat {
        add(hour * 60 + 50, Kind::Move, "Ten minutes are left of this hour for a few steps.".into());
    }
    if !day.drunk {
        let mut at = settings.quiet.to + settings.water_every.max(60);
        let end = if settings.quiet.from > settings.quiet.to { settings.quiet.from } else { 1440 };
        while at + 60 < end {
            add(at, Kind::Water, "Time for a glass of water.".into());
            at += settings.water_every.max(60);
        }
    }
    if !day.weighed && settings.weigh_on.contains(&date.weekday()) {
        add(settings.weigh, Kind::Weigh, "A good moment for the scale: in the morning, before breakfast.".into());
    }
    if !day.journal_done {
        add(settings.journal, Kind::Journal, "How was your day?".into());
    }
    if !day.calm_done {
        add(settings.calm, Kind::Calm, "One minute of slow breathing?".into());
    }
    if day.period.is_some_and(|d| (d - date).num_days() == AHEAD) {
        // On purpose it does not say what it is about.
        add(settings.journal, Kind::Cycle, "Something in your diary may come in the next days.".into());
    }
    if !day.outside.is_empty() {
        let what = if settings.neutral { "A value".into() } else { day.outside.join(", ") };
        let text = say!("{what}: outside your usual range for two days or more. Often that means little.");
        add(RANGE_AT, Kind::Range, text);
    }
    if let Some((at, high, minutes)) = day.pulse {
        let (side, limit) = if high { ("above", settings.high) } else { ("below", settings.low) };
        let text = if settings.neutral {
            "A value went over a limit that you set.".into()
        } else {
            say!("At rest your heart rate was {side} {limit} for {minutes} minutes. If you feel unwell, get medical help.")
        };
        add(at, Kind::Pulse, text);
    }
    keep(&mut out, settings.most);
    out
}

/// Sorts by time and lets go of the least important ones above the limit. Every kind gets its first
/// one before any gets a second, so that glasses of water do not take the place of all others.
fn keep(all: &mut Vec<Reminder>, most: usize) {
    all.sort_by_key(|r| (r.kind, r.minute));
    let mut rank: Vec<(usize, Kind, u32)> = Vec::new();
    for r in all.iter().filter(|r| r.kind != Kind::Medicine) {
        let before = rank.iter().filter(|o| o.1 == r.kind).count();
        rank.push((before, r.kind, r.minute));
    }
    rank.sort();
    let over = rank.split_off(most.min(rank.len()));
    all.retain(|r| !over.iter().any(|o| (o.1, o.2) == (r.kind, r.minute)));
    all.sort_by_key(|r| (r.minute, r.kind));
}

/// The usual minute of training on a weekday: the middle of the starts of the last weeks, when at
/// least three were within an hour and a half of it. `starts` are days and minutes.
pub fn usual_training(starts: &[(NaiveDate, u32)], on: Weekday, today: NaiveDate) -> Option<u32> {
    let recent = starts.iter().filter(|s| (1..=56).contains(&(today - s.0).num_days()) && s.0.weekday() == on);
    let minutes: Vec<f64> = recent.map(|s| f64::from(s.1)).collect();
    let middle = paceborne_health::stats::median(&minutes)?;
    let near = minutes.iter().filter(|m| (*m - middle).abs() <= 90.0).count();
    (near >= 3 && near * 2 > minutes.len()).then_some((middle / 5.0).round() as u32 * 5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::facts::tests::date;

    fn all_on() -> Settings {
        Settings { on: Kind::ALL.to_vec(), ..Settings::default() }
    }

    #[test]
    fn off_until_switched_on() {
        let day = Day { medicines: vec![(480, "Examplin".into())], bed: Some(1380), ..Day::default() };
        assert!(plan(&Settings::default(), &day, date("2026-03-02")).is_empty());
    }

    #[test]
    fn quiet_hours_and_the_limit_hold() {
        let day = Day {
            medicines: vec![(6 * 60, "Examplin".into()), (23 * 60, "Examplin".into())],
            bed: Some(23 * 60 + 15),
            train: Some(18 * 60),
            streak: Some(("Steps".into(), 12)),
            sat: vec![9, 10, 14, 22],
            ..Day::default()
        };
        let list = plan(&all_on(), &day, date("2026-03-02"));
        assert_eq!(list.iter().filter(|r| r.kind != Kind::Medicine).count(), 6);
        assert_eq!((list[0].kind, list[0].minute, list.last().unwrap().minute), (Kind::Medicine, 360, 1380));
        assert!(list.iter().any(|r| (r.kind, r.minute) == (Kind::Bed, 22 * 60 + 45)));
        for kind in [Kind::Bed, Kind::Train, Kind::Streak] {
            assert!(list.iter().any(|r| r.kind == kind), "{kind:?}");
        }
        assert!(list.iter().all(|r| r.minute != 22 * 60 + 50) && list.windows(2).all(|w| w[0].minute <= w[1].minute));
    }

    #[test]
    fn water_leaves_room_for_the_others() {
        let day = Day { bed: Some(23 * 60), ..Day::default() };
        let list = plan(&all_on(), &day, date("2026-03-02"));
        let count = |kind| list.iter().filter(|r| r.kind == kind).count();
        assert_eq!((list.len(), count(Kind::Bed), count(Kind::Journal), count(Kind::Calm)), (6, 1, 1, 1));
        assert!(count(Kind::Water) >= 2);
    }

    #[test]
    fn a_locked_phone_tells_nothing() {
        let day = Day {
            medicines: vec![(8 * 60, "Examplin".into())],
            streak: Some(("20 calm minutes".into(), 4)),
            period: Some(date("2026-03-04")),
            outside: vec!["Resting heart rate".into()],
            pulse: Some((900, true, 15)),
            ..Day::default()
        };
        let settings = Settings { neutral: true, ..all_on() };
        let list = plan(&settings, &day, date("2026-03-02"));
        let text: String = list.iter().map(|r| format!("{} {} ", r.kind.title(true), r.text)).collect();
        for kind in [Kind::Cycle, Kind::Medicine, Kind::Range, Kind::Pulse] {
            assert!(list.iter().any(|r| r.kind == kind), "{kind:?}");
        }
        assert!(
            !["Examplin", "eriod", "ycle", "calm minutes", "heart", "edicine"].iter().any(|w| text.contains(w)),
            "{text}"
        );
        assert!(!plan(&settings, &day, date("2026-03-03")).iter().any(|r| r.kind == Kind::Cycle));
    }

    #[test]
    fn what_is_done_is_not_asked_for() {
        let done = Day {
            train: Some(1000),
            trained: true,
            drunk: true,
            journal_done: true,
            calm_done: true,
            weighed: true,
            ..Day::default()
        };
        assert!(plan(&all_on(), &done, date("2026-03-02")).is_empty());
        let q = Quiet { from: 60, to: 120 };
        assert!(q.holds(60) && !q.holds(120) && !q.holds(0));
    }

    #[test]
    fn learns_the_usual_time() {
        let mondays = ["2026-02-02", "2026-02-09", "2026-02-16", "2026-02-23"].map(date);
        let starts: Vec<_> = mondays.iter().zip([1080, 1095, 480, 1070]).map(|(d, m)| (*d, m)).collect();
        assert_eq!(usual_training(&starts, Weekday::Mon, date("2026-03-02")), Some(1075));
        assert_eq!(usual_training(&starts, Weekday::Tue, date("2026-03-02")), None);
        assert_eq!(usual_training(&starts[..2], Weekday::Mon, date("2026-03-02")), None);
    }
}
