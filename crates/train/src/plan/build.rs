// SPDX-License-Identifier: Apache-2.0
use super::{monday, sessions, Aim, Kind, Phase, Plan, PlanWeek, Session, Setup};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use paceborne_core::{units::duration, workout::Workout};

/// The most that one week may have more than the last full one.
const GROWTH: f64 = 0.10;
const STEP_BACK: f64 = 0.72;
/// Hard minutes are at most this share of the week, so 80 % and more stay easy (Seiler 2010).
const HARD: f64 = 0.20;
/// What one hard session may take of it.
const ONE_HARD: f64 = 0.14;

/// Minutes of the biggest week for 3 to 6 days, the longest session, and weeks of taper.
fn shape(aim: Aim) -> ([f64; 4], f64, usize) {
    match aim {
        Aim::FirstFive => ([110.0, 135.0, 150.0, 160.0], 40.0, 0),
        Aim::Five => ([130.0, 180.0, 230.0, 280.0], 75.0, 1),
        Aim::Ten => ([150.0, 210.0, 270.0, 330.0], 95.0, 1),
        Aim::Half => ([190.0, 255.0, 320.0, 400.0], 130.0, 2),
        Aim::Marathon => ([270.0, 330.0, 400.0, 480.0], 180.0, 3),
        Aim::GetBack => ([120.0, 150.0, 180.0, 210.0], 60.0, 0),
        Aim::Base => ([150.0, 200.0, 250.0, 300.0], 80.0, 0),
        Aim::RideBase => ([270.0, 340.0, 420.0, 500.0], 180.0, 0),
        Aim::RideClimb => ([270.0, 350.0, 430.0, 510.0], 180.0, 1),
        Aim::RideForty => ([210.0, 280.0, 350.0, 420.0], 120.0, 1),
        Aim::RideCentury => ([360.0, 450.0, 540.0, 630.0], 300.0, 2),
    }
}

/// What a week of taper keeps, the last one first. Less volume and the same intensity help most
/// (Bosquet et al. 2007).
const TAPER: [f64; 3] = [0.45, 0.60, 0.78];

/// Makes a plan. Values outside of the sensible are brought inside.
pub fn build(setup: &Setup) -> Plan {
    let mut setup = setup.clone();
    setup.days_per_week = setup.days_per_week.clamp(3, 6);
    if setup.aim == Aim::FirstFive {
        setup.days_per_week = setup.days_per_week.min(5);
    }
    let mut advice = Vec::new();
    let mut weeks = weeks(&mut setup, &mut advice);
    let days = training_days(&setup, &mut advice);
    let mut sessions = Vec::new();
    let begin = start_minutes(&setup) / f64::from(setup.days_per_week);
    let mut past = Past { longest: setup.level.longest.max(begin), most: f64::MAX };
    for w in &weeks {
        week_sessions(&setup, &weeks, w, &days, &mut past, &mut sessions);
    }
    if let Some(race) = setup.race_day {
        rest_before(&setup, race, &mut sessions);
    }
    tell_reasons(&setup, &mut weeks, &mut sessions);
    sessions.retain(|s: &Session| s.day >= setup.start);
    sessions.sort_by_key(|s| s.day);
    (1..).zip(&mut sessions).for_each(|(i, s)| s.id = i);
    Plan { setup, weeks, sessions, advice }
}

/// An event early in its week reaches back into the week before.
fn rest_before(setup: &Setup, race: NaiveDate, sessions: &mut Vec<Session>) {
    let ahead = |s: &Session| (race - s.day).num_days();
    sessions.retain(|s| ahead(s) != 1);
    for s in sessions.iter_mut().filter(|s| (2..=3).contains(&ahead(s)) && s.kind.is_key() && s.minutes > 40.0) {
        *s = Session { minutes: 40.0, ..s.clone() }.easier(&setup.targets);
    }
}

/// Puts the real sums into the weeks, and the reasons made from them into the sessions.
fn tell_reasons(setup: &Setup, weeks: &mut [PlanWeek], sessions: &mut [Session]) {
    for w in weeks.iter_mut() {
        let mine = sessions.iter().filter(|s| s.week == w.number && s.kind != Kind::Event);
        w.minutes = mine.map(|s| s.minutes).sum();
    }
    let place: Vec<String> = (0..sessions.len()).map(|i| place(sessions, i)).collect();
    for (s, place) in sessions.iter_mut().zip(place) {
        let why = why(setup, weeks, &weeks[s.week as usize - 1]);
        let parts = [s.reason.as_str(), &place, &why];
        s.reason = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    }
}

/// What a session has to do with those around it.
fn place(sessions: &[Session], i: usize) -> String {
    let s = &sessions[i];
    let week = |o: &&Session| o.week == s.week;
    if s.kind.is_long() {
        let before =
            sessions.iter().filter(|o| o.day < s.day && o.kind.is_long()).map(|o| o.minutes).fold(0.0, f64::max);
        return match s.minutes - before {
            _ if before == 0.0 => String::new(),
            more if more >= 1.0 => format!("Your longest so far, by {more} min."),
            _ => "Shorter than your longest, so that you stay fresh.".into(),
        };
    }
    if matches!(s.kind, Kind::Easy | Kind::Strides) {
        let next =
            sessions.iter().filter(week).filter(|o| o.day > s.day && !matches!(o.kind, Kind::Easy | Kind::Strides));
        if let Some(n) = next.min_by_key(|o| o.day) {
            return format!(
                "Easy, so that you are fresh on {} ({}).",
                n.day.format("%A"),
                n.kind.name().to_lowercase()
            );
        }
    }
    String::new()
}

fn start_minutes(setup: &Setup) -> f64 {
    let days = f64::from(setup.days_per_week);
    let least = if setup.aim.sport().is_ride() { 40.0 } else { 25.0 } * days;
    match setup.aim {
        // Half of what was usual before the break, by the entered level.
        Aim::GetBack => (setup.level.weekly * 0.6).clamp(20.0 * days, 200.0),
        _ => setup.level.weekly.max(least),
    }
}

fn weeks(setup: &mut Setup, advice: &mut Vec<String>) -> Vec<PlanWeek> {
    let aim = setup.aim;
    let first = monday(setup.start);
    let (least, usual, most) = aim.weeks();
    let race = setup.race_day.filter(|d| *d > setup.start && aim.event().is_some());
    let count = match race {
        Some(day) => ((monday(day) - first).num_days() / 7 + 1) as u32,
        None => usual,
    };
    if count < least {
        advice.push(format!(
            "There are only {count} weeks until the event, and {least} or more are better. Take it as a day to enjoy \
             and not as a day for a record."
        ));
    }
    let count = if count > most {
        // Too early for this plan: it starts later.
        let wait = count - most;
        setup.start = first + Days::new(u64::from(wait) * 7);
        advice.push(format!("The plan starts on {}, {most} weeks before the event.", setup.start.format("%-d %B")));
        most
    } else {
        count.max(1)
    };
    let first = monday(setup.start);
    if race.is_none() && aim.event().is_some() {
        // Without a day the event is on the long day of the last week.
        let last = first + Days::new(u64::from(count - 1) * 7);
        setup.race_day = Some(last + Days::new(u64::from(setup.long_day.num_days_from_monday())));
    } else {
        setup.race_day = race;
    }
    let mut minutes = volumes(setup, count as usize);
    advice.extend(too_early(setup, &minutes, count < most));
    // With an event before Thursday, the days before it lie in the week before.
    let early = setup.race_day.is_some_and(|d| d.weekday().num_days_from_monday() < 3);
    if let (true, [.., load, before, _]) = (early && aim != Aim::FirstFive, &mut minutes[..]) {
        *before = (Phase::Taper, before.1.min(load.1 * TAPER[1]));
    }
    (0..count)
        .zip(minutes)
        .map(|(i, (phase, minutes))| PlanWeek {
            number: i + 1,
            start: first + Days::new(u64::from(i) * 7),
            phase,
            minutes: minutes.round(),
        })
        .collect()
}

/// What to say when the weeks cannot grow to the size that a long event asks for.
fn too_early(setup: &Setup, minutes: &[(Phase, f64)], can_wait: bool) -> Option<String> {
    let (before, goal) = match setup.aim {
        Aim::Half => ("10 km", "a half marathon"),
        Aim::Marathon => ("half marathon", "a marathon"),
        Aim::RideCentury => ("40 km", "100 miles"),
        _ => return None,
    };
    let usual = shape(setup.aim).0[usize::from(setup.days_per_week) - 3];
    let top = minutes.iter().map(|(_, m)| *m).fold(0.0, f64::max);
    (top < usual * 0.85).then(|| {
        let round = |m: f64| duration((m / 10.0).round() * 600.0).replace(' ', "\u{a0}");
        let kinder = if can_wait {
            format!("More weeks, or the {before} plan first, would be kinder to your body.")
        } else {
            format!("The {before} plan first would be kinder to your body.")
        };
        let (top, usual) = (round(top), round(usual));
        format!("From what you do now, the biggest week only grows to about {top}. Before {goal} about {usual} are usual. {kinder}")
    })
}

/// Phase and minutes of every week.
fn volumes(setup: &Setup, count: usize) -> Vec<(Phase, f64)> {
    let (peaks, _, taper) = shape(setup.aim);
    let start = start_minutes(setup);
    let peak = peaks[usize::from(setup.days_per_week) - 3].max(start * 1.1);
    let taper = taper.min(count.saturating_sub(1) / 3);
    let build = count - taper;
    let is_back = |i: usize| build > 4 && i % 4 == 3 && i + 1 < build && setup.aim != Aim::FirstFive;
    let loads = (0..build).filter(|i| !is_back(*i)).count();
    let growth = if loads > 1 { ((peak / start).powf(1.0 / (loads - 1) as f64) - 1.0).clamp(0.0, GROWTH) } else { 0.0 };
    let mut out = Vec::new();
    let mut done = 0;
    let mut load = start;
    for i in 0..build {
        if is_back(i) {
            out.push((Phase::StepBack, load * STEP_BACK));
            continue;
        }
        load = start * (1.0 + growth).powi(done);
        done += 1;
        let part = i as f64 / build as f64;
        let calm = matches!(setup.aim, Aim::GetBack | Aim::Base | Aim::RideBase | Aim::FirstFive);
        let phase = match () {
            () if calm || part < 0.34 => Phase::Base,
            () if part < 0.7 => Phase::Build,
            () => Phase::Peak,
        };
        out.push((phase, load));
    }
    for i in (0..taper).rev() {
        out.push((if i == 0 { Phase::Event } else { Phase::Taper }, load * TAPER[i]));
    }
    if taper == 0 && setup.aim.event().is_some() {
        out[count - 1].0 = Phase::Event;
    }
    out
}

/// Days of the week for training, counted from Monday.
struct TrainingDays {
    long: u32,
    hard: Vec<u32>,
    easy: Vec<u32>,
}

fn gap(a: u32, b: u32) -> u32 {
    let d = a.abs_diff(b);
    d.min(7 - d)
}

fn training_days(setup: &Setup, advice: &mut Vec<String>) -> TrainingDays {
    let want = usize::from(setup.days_per_week);
    let long = setup.long_day.num_days_from_monday();
    let mut free: Vec<u32> = setup.free_days.iter().map(Weekday::num_days_from_monday).collect();
    free.sort_unstable();
    free.dedup();
    if free.is_empty() {
        // Days after the long one: a day of rest, then hard and easy in turn.
        let after: &[u32] = [&[3, 5][..], &[2, 3, 5], &[2, 3, 5, 6], &[2, 3, 4, 5, 6]][want - 3];
        free = after.iter().map(|d| (long + d) % 7).collect();
    }
    free.retain(|d| *d != long);
    if free.len() + 1 < want {
        advice.push(format!("{} days a week are free, so the plan uses these.", free.len() + 1));
    }
    // From a long list, the days that lie furthest apart stay.
    while free.len() + 1 > want {
        let crowd = |d: u32| {
            free.iter().chain([&long]).filter(|o| **o != d).map(|o| 1.0 / f64::from(gap(d, *o).pow(2))).sum::<f64>()
        };
        let worst = (0..free.len()).max_by(|a, b| crowd(free[*a]).total_cmp(&crowd(free[*b]))).unwrap_or(0);
        free.remove(worst);
    }
    // Hard days stay away from the long day and from each other.
    let mut hard = Vec::new();
    for _ in 0..2 {
        let space = |d: u32| hard.iter().chain([&long]).map(|o| gap(d, *o)).min().unwrap_or(7);
        // Of two equal days the one after the long day's rest is better.
        let best = free.iter().copied().filter(|d| !hard.contains(d) && space(*d) >= 2);
        if let Some(d) = best.max_by_key(|d| (space(*d), std::cmp::Reverse((d + 7 - long) % 7))) {
            hard.push(d);
        }
    }
    let easy = free.iter().copied().filter(|d| !hard.contains(d)).collect();
    TrainingDays { long, hard, easy }
}

/// The kinds of hard sessions in turn.
fn turn(aim: Aim, phase: Phase, n: usize) -> Kind {
    let list: &[Kind] = match (aim, phase) {
        (Aim::GetBack, _) => &[Kind::Hills],
        (_, Phase::StepBack) => &[Kind::Tempo],
        (Aim::Base, _) => &[Kind::Hills, Kind::Tempo],
        (Aim::RideBase, _) => &[Kind::Tempo],
        (Aim::RideClimb, Phase::Base) => &[Kind::Hills, Kind::Tempo],
        (Aim::RideClimb, _) => &[Kind::Hills, Kind::Tempo, Kind::Intervals],
        (Aim::RideCentury, Phase::Base) => &[Kind::Tempo],
        (Aim::RideCentury, _) => &[Kind::Tempo, Kind::EventPace],
        (Aim::RideForty, Phase::Peak | Phase::Taper | Phase::Event) => &[Kind::EventPace, Kind::Intervals],
        (_, Phase::Base) => &[Kind::Hills, Kind::Tempo],
        (Aim::Half | Aim::Marathon, Phase::Build) => &[Kind::Tempo, Kind::Intervals],
        (_, Phase::Build) => &[Kind::Intervals, Kind::Tempo],
        (Aim::Half | Aim::Marathon, _) => &[Kind::EventPace, Kind::Tempo],
        _ => &[Kind::EventPace, Kind::Intervals],
    };
    list[n % list.len()]
}

/// How many hard sessions a week carries.
fn hard_count(setup: &Setup, w: &PlanWeek, days: &TrainingDays) -> usize {
    let most = days.hard.len();
    let want = match (setup.aim, w.phase) {
        (Aim::FirstFive, _) => 0,
        (Aim::GetBack, p) => usize::from(w.number > 3 && p != Phase::StepBack),
        // With many short days even one hard session would make a lighter week too full.
        (_, Phase::StepBack) => usize::from(w.minutes >= 30.0 * f64::from(setup.days_per_week)),
        (_, Phase::Taper | Phase::Event) => 1,
        // Somebody new to it gets used to the days first.
        _ if setup.level.weekly < 60.0 && w.number <= 2 => 0,
        (Aim::Base | Aim::RideBase, _) => 1,
        _ if w.minutes >= 200.0 && setup.days_per_week >= 4 => 2,
        _ => 1,
    };
    want.min(most)
}

fn why(setup: &Setup, weeks: &[PlanWeek], w: &PlanWeek) -> String {
    let all = weeks.len();
    let now = duration(w.minutes * 60.0);
    let last = w.number.checked_sub(2).map(|i| &weeks[i as usize]);
    match (w.phase, last) {
        (Phase::StepBack, _) => {
            format!(
                "Week {} of {all} is lighter, {now} in all, so that your body can use the training of the last weeks.",
                w.number
            )
        }
        (Phase::Taper, _) => format!("Week {} of {all} has less, {now} in all, so that you start rested.", w.number),
        (Phase::Event, _) => "Event week: enough to stay loose, not enough to get tired.".into(),
        (_, None) if setup.aim == Aim::GetBack => {
            format!("Week 1 brings back a part of what was usual before the break, {now} in all.")
        }
        (_, None) if setup.level.weekly > 30.0 => {
            format!("Week 1 starts from the {} a week that you have done lately.", duration(setup.level.weekly * 60.0))
        }
        (_, None) => format!("Week 1 starts gently with {now} in all."),
        (_, Some(l)) if l.phase == Phase::StepBack => {
            format!("Week {} of {all} goes on after the lighter week, with {now} in all.", w.number)
        }
        (_, Some(l)) if w.minutes > l.minutes + 3.0 => format!(
            "Week {} of {all} adds {} to last week and comes to {now}.",
            w.number,
            duration((w.minutes - l.minutes) * 60.0)
        ),
        _ => format!("Week {} of {all} stays at about {now}.", w.number),
    }
}

/// The longest session and the biggest week up to now.
struct Past {
    longest: f64,
    most: f64,
}

struct Week<'a> {
    setup: &'a Setup,
    w: &'a PlanWeek,
    out: Vec<Session>,
}

impl Week<'_> {
    fn put(&mut self, day: u32, kind: Kind, (workout, purpose): (Workout, String), extra: &str) {
        let minutes = match kind {
            Kind::Event => sessions::event_minutes(self.setup.aim, &self.setup.targets),
            _ => sessions::minutes_of(&workout, |_| true).round(),
        };
        self.out.push(Session {
            id: 0,
            week: self.w.number,
            day: self.w.start + Days::new(u64::from(day)),
            kind,
            sport: self.setup.aim.sport(),
            minutes,
            workout,
            purpose,
            reason: extra.into(),
            state: Default::default(),
            changed: None,
            causes: vec![],
            activity: None,
            by_hand: false,
        });
    }

    fn used(&self) -> f64 {
        self.out.iter().map(|s| s.minutes).sum()
    }
}

fn week_sessions(
    setup: &Setup,
    weeks: &[PlanWeek],
    w: &PlanWeek,
    days: &TrainingDays,
    past: &mut Past,
    out: &mut Vec<Session>,
) {
    let aim = setup.aim;
    let mut week = Week { setup, w, out: Vec::new() };
    let race = setup.race_day.filter(|d| w.phase == Phase::Event && *d >= w.start);
    if aim == Aim::FirstFive {
        first_five(&mut week, weeks.len(), days, race);
    } else if let Some(race) = race {
        event_week(&mut week, days, race);
    } else {
        usual_week(&mut week, weeks, days, past);
        past.most = if past.most == f64::MAX { week.used() } else { past.most.max(week.used()) };
    }
    out.append(&mut week.out);
}

fn usual_week(week: &mut Week, weeks: &[PlanWeek], days: &TrainingDays, past: &mut Past) {
    // The sessions of earlier weeks may have stayed below their plan. Growth starts from them.
    let most = match week.w.phase {
        Phase::StepBack => past.most * STEP_BACK,
        Phase::Taper => past.most * TAPER[2],
        _ => past.most * (1.0 + GROWTH) + 3.0,
    };
    let w = &PlanWeek { minutes: week.w.minutes.min(most), ..*week.w };
    let setup = week.setup;
    let (aim, t) = (setup.aim, &setup.targets);
    let ride = aim.sport().is_ride();
    let (_, cap, _) = shape(aim);
    let far = if matches!(aim, Aim::Marathon | Aim::Half | Aim::RideCentury) { 0.04 } else { 0.0 };
    let share = far + [0.44, 0.38, 0.34, 0.30][(days.hard.len() + days.easy.len()).clamp(2, 5) - 2];
    let mut long = (w.minutes * share).min(cap).max(20.0);
    if !matches!(w.phase, Phase::StepBack | Phase::Taper) {
        // The longest session also grows slowly, by a tenth or ten minutes.
        long = long.min((past.longest * 1.10).max(past.longest + if ride { 20.0 } else { 10.0 }));
        past.longest = past.longest.max(long);
    }
    let count = hard_count(setup, w, days);
    let most = match w.phase {
        Phase::Base => 24.0,
        Phase::Build => 30.0,
        Phase::Peak => 34.0,
        _ => 18.0,
    };
    let work = (w.minutes * (HARD / count.max(1) as f64).min(ONE_HARD)).min(if ride { most * 1.3 } else { most });
    let event_blocks = matches!(aim, Aim::Marathon | Aim::Half | Aim::RideCentury)
        && w.phase == Phase::Peak
        && weeks.iter().filter(|o| o.phase == Phase::Peak && o.number > w.number).count() % 2 == 1
        && long >= 80.0;
    // Blocks inside of the long session take the place of most other hard work.
    let (count, work) = if event_blocks { (count.min(1), w.minutes * 0.08) } else { (count, work) };
    if event_blocks {
        let name = "The long session holds the hard work of the week.";
        week.put(
            days.long,
            Kind::LongPace,
            sessions::long_with_pace(aim, long, (w.minutes * 0.12).min(long * 0.4), t),
            name,
        );
    } else {
        week.put(days.long, Kind::Long, sessions::steady(Kind::Long, aim.sport(), long, t), "");
    }
    let mut easy = days.easy.clone();
    for (i, &day) in days.hard.iter().enumerate() {
        // Weeks take turns, so that two kinds do not always meet in the same week.
        let n = w.number as usize + i;
        if i < count && work >= 5.0 {
            let kind = turn(aim, w.phase, n);
            // Warm-up and rests count too: in a small week the hard session gives way and not the long one.
            let room = (w.minutes * 0.30).clamp(32.0, long.max(32.0));
            let (mut work, mut hard) = (work, sessions::hard(aim, kind, work, t));
            while !ride && work > 6.0 && sessions::minutes_of(&hard.0, |_| true) > room {
                work *= 0.85;
                hard = sessions::hard(aim, kind, work, t);
            }
            week.put(day, kind, hard, "Hard work stays under a fifth of the week.");
        } else {
            easy.push(day);
        }
    }
    easy.sort_unstable();
    let left = (w.minutes - week.used()) / easy.len().max(1) as f64;
    let (least, most) = match w.phase {
        _ if ride => (30.0, 120.0),
        Phase::StepBack => (15.0, 75.0),
        _ => (20.0, 75.0),
    };
    let each = left.clamp(least, most).min(long.max(least));
    let quick = !ride && !matches!(aim, Aim::GetBack) && each >= 25.0 && w.number > 2;
    for (i, day) in easy.into_iter().enumerate() {
        if quick && i == 0 && (count == 0 || weeks.len() > 4) {
            week.put(day, Kind::Strides, sessions::strides(aim.sport(), each, t), "");
        } else {
            week.put(day, Kind::Easy, sessions::steady(Kind::Easy, aim.sport(), each, t), "");
        }
    }
    // Warm-ups and the shortest easy runs can add up to too much. Then the long one gives way.
    let over = week.used() - w.minutes;
    if let Some(s) = week.out.iter_mut().find(|s| s.kind == Kind::Long && over > 2.0) {
        let less = (s.minutes - over).max(25.0).min(s.minutes);
        (s.workout, s.purpose) = sessions::steady(Kind::Long, aim.sport(), less, t);
        s.minutes = less.round();
    }
}

fn event_week(week: &mut Week, days: &TrainingDays, race: NaiveDate) {
    let (aim, t) = (week.setup.aim, &week.setup.targets);
    let sport = aim.sport();
    let last = race.weekday().num_days_from_monday();
    // The day before is for rest.
    let mut before: Vec<u32> =
        days.hard.iter().chain(&days.easy).chain([&days.long]).copied().filter(|d| d + 1 < last).collect();
    before.sort_unstable();
    let each = (week.w.minutes / before.len().max(1) as f64).clamp(20.0, if sport.is_ride() { 60.0 } else { 40.0 });
    for (i, &day) in before.iter().enumerate() {
        if i == 0 && last - day >= 3 && before.len() > 1 {
            let kind = turn(aim, Phase::Event, 0);
            week.put(day, kind, sessions::hard(aim, kind, 9.0, t), "Short and quick keeps you sharp.");
        } else {
            week.put(day, Kind::Easy, sessions::steady(Kind::Easy, sport, each, t), "");
        }
    }
    week.put(last, Kind::Event, sessions::event(aim, t), "");
}

fn first_five(week: &mut Week, all: usize, days: &TrainingDays, race: Option<NaiveDate>) {
    let last = race.map(|d| d.weekday().num_days_from_monday());
    let mut jogs: Vec<u32> = days.hard.iter().take(2).chain([&days.long]).copied().collect();
    let mut walks = days.easy.clone();
    while jogs.len() < 3 && !walks.is_empty() {
        jogs.push(walks.remove(0));
    }
    jogs.sort_unstable();
    // In a plan that is too short the last weeks are left out and not squeezed.
    let steps = (all.max(7) - 1) as f64;
    let begin = f64::from(week.w.number - 1) / steps;
    for (i, &day) in jogs.iter().enumerate() {
        if last.is_some_and(|l| day + 1 >= l) {
            continue;
        }
        // The second time of a week is a little easier than the first and the third.
        let part = begin + [0.0, -0.05, 0.05][i.min(2)];
        let part = if last.is_some() { 0.7 } else { part.min(1.0) };
        week.put(day, Kind::WalkRun, sessions::walk_run(part), "");
    }
    for &day in &walks {
        if last.is_none_or(|l| day + 1 < l) {
            let t = &week.setup.targets;
            week.put(day, Kind::Walk, sessions::steady(Kind::Walk, Aim::FirstFive.sport(), 30.0, t), "");
        }
    }
    if let Some(l) = last {
        week.put(l, Kind::Event, sessions::event(Aim::FirstFive, &week.setup.targets), "");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        plan::{Level, Targets},
        tests::day,
    };

    pub fn setup(aim: Aim) -> Setup {
        Setup {
            aim,
            start: day("2026-03-02"),
            race_day: None,
            days_per_week: 4,
            long_day: Weekday::Sun,
            free_days: vec![],
            level: Level { weekly: 120.0, longest: 45.0 },
            targets: Targets { index: Some(42.0), ..Targets::default() },
        }
    }

    /// Every aim, number of days, long day, level and distance to the event.
    fn all() -> Vec<Setup> {
        let mut out = Vec::new();
        for aim in Aim::ALL {
            for days_per_week in 3..=6 {
                for long_day in [Weekday::Sun, Weekday::Sat, Weekday::Wed] {
                    for (weekly, longest) in [(0.0, 0.0), (90.0, 40.0), (250.0, 80.0), (500.0, 150.0)] {
                        for ahead in [None, Some(20), Some(75), Some(118), Some(400)] {
                            let start = day("2026-03-04");
                            out.push(Setup {
                                start,
                                race_day: ahead.map(|d| start + Days::new(d)),
                                days_per_week,
                                long_day,
                                level: Level { weekly, longest },
                                ..setup(aim)
                            });
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_plan_keeps_the_rules() {
        for s in all() {
            let p = build(&s);
            let what = format!("{:?} {} {:?} {:?} {:?}", s.aim, s.days_per_week, s.long_day, s.level, s.race_day);
            assert!(p.sessions.len() >= 4, "{what}");
            assert!(p.sessions.windows(2).all(|w| w[0].day < w[1].day), "two on one day: {what}");
            for x in &p.sessions {
                assert!(x.minutes >= 10.0 && x.minutes <= 700.0, "{what} {x:?}");
                assert!(!x.purpose.is_empty() && !x.reason.is_empty() && !x.workout.parts.is_empty());
                assert!(x.day >= s.start);
            }
            for w in p.sessions.windows(2) {
                let near = (w[1].day - w[0].day).num_days() == 1;
                assert!(!(near && w[0].kind.is_key() && w[1].kind.is_key()), "hard after hard: {what} {:?}", w[0].day);
            }
            if s.aim.event().is_some() {
                let last = p.sessions.last().unwrap();
                assert_eq!((last.kind, Some(last.day)), (Kind::Event, p.setup.race_day), "{what}");
                assert!(p.sessions.iter().filter(|x| (last.day - x.day).num_days() == 1).count() == 0, "{what}");
            }
        }
    }

    #[test]
    fn weeks_grow_slowly_and_stay_mostly_easy() {
        for s in all() {
            let p = build(&s);
            let what = format!("{:?} {} {:?} {:?}", s.aim, s.days_per_week, s.level, s.race_day);
            let mut most = f64::MAX;
            for w in &p.weeks {
                let leeway = if s.aim == Aim::FirstFive { 1.3 } else { 1.12 };
                assert!(w.minutes <= most * leeway + 6.0, "{what} week {}: {} after {most}", w.number, w.minutes);
                if w.phase == Phase::StepBack {
                    assert!(
                        w.minutes <= most * 0.87,
                        "{what} week {} is not lighter: {} after {most}",
                        w.number,
                        w.minutes
                    );
                }
                most = if most == f64::MAX { w.minutes } else { most.max(w.minutes) };
                let mine: Vec<_> = p.sessions.iter().filter(|x| x.week == w.number && x.kind != Kind::Event).collect();
                let all: f64 = mine.iter().map(|x| x.minutes).sum();
                let hard: f64 = mine.iter().map(|x| x.hard_minutes()).sum();
                if mine.len() >= 3 && s.aim != Aim::FirstFive {
                    assert!(hard <= all * 0.26, "{what} week {}: {hard} of {all}", w.number);
                }
            }
        }
    }

    #[test]
    fn the_long_one_is_the_longest() {
        for s in all().into_iter().filter(|s| matches!(s.aim, Aim::Ten | Aim::Half | Aim::Marathon)) {
            if s.level.weekly < 90.0 || (s.level.weekly < 200.0 && s.days_per_week > 4) {
                continue;
            }
            let p = build(&s);
            for w in p.weeks.iter().filter(|w| matches!(w.phase, Phase::Base | Phase::Build | Phase::Peak)) {
                let of = |long: bool| {
                    let mine = p.sessions.iter().filter(|x| x.week == w.number && x.kind.is_long() == long);
                    mine.map(|x| x.minutes).fold(0.0, f64::max)
                };
                if of(true) > 0.0 {
                    let what = format!("{:?} {} {:?} week {}", s.aim, s.days_per_week, s.level, w.number);
                    assert!(of(true) + 1.0 >= of(false), "{what}: {} and {}", of(true), of(false));
                }
            }
        }
    }

    #[test]
    fn uses_the_days_that_are_given() {
        let free = vec![Weekday::Mon, Weekday::Tue, Weekday::Thu, Weekday::Sat];
        let p = build(&Setup { free_days: free.clone(), long_day: Weekday::Sat, ..setup(Aim::Ten) });
        assert!(p.sessions.iter().all(|s| free.contains(&s.day.weekday())));
        assert!(p.sessions.iter().filter(|s| s.kind.is_long()).all(|s| s.day.weekday() == Weekday::Sat));
        assert_eq!(p.sessions.iter().filter(|s| s.week == 2).count(), 4);
        let few = build(&Setup { free_days: vec![Weekday::Sat, Weekday::Tue], ..setup(Aim::Ten) });
        assert!(few.advice.iter().any(|a| a.contains("3 days")), "{:?}", few.advice);
    }

    #[test]
    fn a_marathon_has_long_runs_and_a_taper() {
        let level = Level { weekly: 200.0, longest: 80.0 };
        let p = build(&Setup { days_per_week: 5, level, ..setup(Aim::Marathon) });
        assert_eq!(p.weeks.len(), 16);
        let longest = p.sessions.iter().filter(|s| s.kind.is_long()).map(|s| s.minutes).fold(0.0, f64::max);
        assert!((140.0..=185.0).contains(&longest), "{longest}");
        let peak = p.weeks.iter().map(|w| w.minutes).fold(0.0, f64::max);
        assert!(p.weeks[15].minutes < peak * 0.5 && p.weeks[14].minutes < peak * 0.65);
        assert!(p.weeks.iter().any(|w| w.phase == Phase::StepBack));
        assert!(p.sessions.iter().any(|s| s.kind == Kind::LongPace));
    }

    #[test]
    fn beginners_walk_first() {
        let p = build(&Setup { level: Level::default(), days_per_week: 3, ..setup(Aim::FirstFive) });
        assert_eq!(p.sessions[0].workout.name, "8 × 1 min jog");
        assert_eq!(p.sessions.iter().filter(|s| s.week == 1).count(), 3);
        assert!(p.sessions.iter().all(|s| !s.kind.is_hard()));
        assert_eq!(p.sessions.last().unwrap().kind, Kind::Event);
    }

    #[test]
    fn says_when_the_time_is_short_or_long() {
        let on = |d: &str| build(&Setup { race_day: Some(day(d)), ..setup(Aim::Marathon) });
        assert!(on("2026-04-05").advice[0].contains("only 5 weeks"));
        let late = on("2027-03-07");
        assert_eq!((late.weeks.len(), late.advice.len()), (24, 1));
        assert!(late.sessions[0].day > day("2026-09-01"));
    }

    #[test]
    fn says_when_the_body_is_not_ready_for_it() {
        let from = |aim, weekly| build(&Setup { level: Level { weekly, longest: weekly / 3.0 }, ..setup(aim) }).advice;
        let text = from(Aim::Marathon, 30.0);
        assert!(
            text.len() == 1 && text[0].contains("grows to about 4\u{a0}h") && text[0].contains("half marathon plan"),
            "{text:?}"
        );
        assert!(from(Aim::Marathon, 200.0).is_empty() && from(Aim::Half, 120.0).is_empty());
        assert!(from(Aim::Ten, 0.0).is_empty());
    }

    #[test]
    fn a_plan_can_be_stored() {
        let p = build(&setup(Aim::Half));
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Plan>(&text).unwrap(), p);
    }
}
