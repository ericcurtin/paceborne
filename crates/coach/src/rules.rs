// SPDX-License-Identifier: Apache-2.0
//! One function for each rule. A rule returns nothing when it does not apply or when a value is missing.

use crate::advice::{Action, Advice, Known};
use chrono::{Datelike as _, Days, NaiveDate};
use paceborne_core::{units::duration, Sport};
use paceborne_drive::facts::What;
use paceborne_train::fitness::balance;
use paceborne_words::say;
use std::collections::BTreeSet;

type Rule = fn(&Known) -> Option<Advice>;

pub const ALL: &[Rule] = &[
    signs,
    low_ready,
    good_day,
    jump,
    longest,
    no_rest,
    sleep_debt,
    bed_times,
    comeback,
    strength,
    active_week,
    tense,
    low_mood,
    water,
];

fn signs(k: &Known) -> Option<Advice> {
    let t = k.together?;
    Some(Advice {
        key: "signs",
        title: "Take it easy today",
        text: "Several values of the night are away from what is usual for you. That happens with a cold on its way, after \
little sleep, alcohol, heat or hard training. Rest or only walk. If you feel ill, do not train, and ask a doctor if it gets \
worse or does not pass."
            .into(),
        because: vec![t.text.clone()],
        rule: "Two or more night values outside of your own usual range at the same time. This is no test for an illness.",
        action: Action::ChangePlan,
        weight: 5,
    })
}

fn low_ready(k: &Known) -> Option<Advice> {
    let score = k.readiness?;
    let value = score.figure.value?;
    let hard = k.hard_today?;
    (value < 45.0).then(|| Advice {
        key: "low-ready",
        title: "Move the hard one",
        text: say!("Your plan has {hard} today. An easy half hour now and the hard one in a day or two brings you more."),
        because: std::iter::once(say!("Readiness {value:.0} of 100"))
            .chain(score.parts.iter().filter(|p| p.points < p.of * 0.5).map(|p| format!("{}: {}", p.name, p.text)))
            .collect(),
        rule: "Hard days on low readiness are moved. Training led by heart-rate variability did as well as or better than a \
fixed plan in studies (Vesterinen and others 2016, Med Sci Sports Exerc 48:1347-1354).",
        action: Action::ChangePlan,
        weight: 4,
    })
}

fn good_day(k: &Known) -> Option<Advice> {
    let value = k.readiness?.figure.value?;
    let b = balance(k.loads, k.today);
    let known_weeks = k.loads.keys().next().is_some_and(|first| *first + Days::new(28) <= k.today);
    (value >= 80.0 && known_weeks && b.usual > 0.0 && b.week < b.usual && k.hard_today.is_none()).then(|| Advice {
        key: "good-day",
        title: "A good day for something faster",
        text: "You are rested, and this week was lighter than your usual one. If you feel like it, make a part of the next \
run a little faster."
            .into(),
        because: vec![
            say!("Readiness {value:.0} of 100"),
            say!("Effort of 7 days {:.0}, usual are {:.0}", b.week, b.usual),
        ],
        rule: "High readiness together with less effort than in a usual week. A habit among coaches, no law.",
        action: Action::EasyRun,
        weight: 2,
    })
}

/// Ten days or more without training that have not ended, or ended within the last two weeks.
struct Pause {
    days: i64,
    /// The last day of training before it.
    from: NaiveDate,
    ended: bool,
}

fn pause(k: &Known) -> Option<Pause> {
    const LEAST: i64 = 10;
    let days: BTreeSet<NaiveDate> = k.facts.entries.iter().map(|e| e.day).filter(|d| *d <= k.today).collect();
    let mut later = None;
    for day in days.into_iter().rev() {
        let gap = (later.unwrap_or(k.today) - day).num_days();
        if gap >= LEAST {
            return Some(Pause { days: gap, from: day, ended: later.is_some() });
        }
        if (k.today - day).num_days() >= 14 {
            return None;
        }
        later = Some(day);
    }
    None
}

/// The effort of the last seven days and of a usual week, when the first is far beyond the second. The weeks of a
/// break are no usual ones. Then those before it count, and even one of them is a lot at once.
fn beyond_usual(k: &Known) -> Option<(f64, f64)> {
    let first = *k.loads.keys().next()?;
    let b = balance(k.loads, k.today);
    let (until, usual, most) = match pause(k) {
        Some(p) if !p.ended => return None,
        Some(p) => (p.from, balance(k.loads, p.from).usual, 1.0),
        None => (k.today, b.usual, 1.5),
    };
    (first + Days::new(28) <= until && usual > 0.0 && b.week > usual * most).then_some((b.week, usual))
}

fn jump(k: &Known) -> Option<Advice> {
    beyond_usual(k).map(|(week, usual)| Advice {
        key: "jump",
        title: "A lot at once",
        text: "Your last seven days were much harder than your usual week. Give your body two or three easy days to catch up."
            .into(),
        because: vec![say!("Effort of 7 days {week:.0}, usual are {usual:.0}")],
        rule: "More than one and a half times the mean week of the last four, or after a break more than the mean week \
before it. How well this foretells injuries is disputed \
(Impellizzeri and others 2020, Int J Sports Physiol Perform 15:907-913), so take it as a hint.",
        action: Action::ChangePlan,
        weight: 4,
    })
}

fn longest(k: &Known) -> Option<Advice> {
    let from = k.today.checked_sub_days(Days::new(2))?;
    let runs = || k.facts.entries.iter().filter(|e| e.sport.is_run());
    let last = runs().filter(|e| e.day >= from && e.day <= k.today).max_by(|a, b| a.meters.total_cmp(&b.meters))?;
    let month = last.day.checked_sub_days(Days::new(30))?;
    let before: Vec<f64> = runs().filter(|e| e.day >= month && e.day < last.day).map(|e| e.meters).collect();
    let most = before.iter().copied().fold(0.0, f64::max);
    (before.len() >= 4 && last.meters > most * 1.1).then(|| Advice {
        key: "longest",
        title: "That was a long one",
        text: "It was more than a tenth longer than anything in the month before. Well done, and now let the next runs be \
shorter. Bones and tendons need longer to adapt than heart and lungs."
            .into(),
        because: vec![say!("{:.1} km, the longest before was {:.1} km", last.meters / 1000.0, most / 1000.0)],
        rule: "A run more than 10 percent longer than the longest of the 30 days before went along with more injuries in a \
large group of runners (Schuster Brandt Frandsen and others 2025, Br J Sports Med 59:1203-1210).",
        action: Action::ChangePlan,
        weight: 3,
    })
}

fn no_rest(k: &Known) -> Option<Advice> {
    let trained = |day| k.facts.entries.iter().any(|e| e.day == day && !e.sport.is_walk() && e.moving_s >= 1200.0);
    let days = (1..=60).take_while(|n| trained(k.today - Days::new(*n))).count();
    (days >= 7).then(|| Advice {
        key: "no-rest",
        title: "When was your last day off?",
        text: "Training makes you tired, and the rest after it makes you strong. Take today or tomorrow off, or just walk."
            .into(),
        because: vec![say!("{days} days with training in a row")],
        rule: "Seven or more days in a row with 20 minutes or more of sport. A habit among coaches.",
        action: Action::ChangePlan,
        weight: 3,
    })
}

fn sleep_debt(k: &Known) -> Option<Advice> {
    let open = k.sleep_debt.filter(|d| *d >= 180.0)?;
    Some(Advice {
        key: "sleep-debt",
        title: "Go to bed a little earlier",
        text:
            "You slept less than you need for a while. Half an hour earlier for a few nights helps more than one long \
morning at the weekend."
                .into(),
        because: vec![say!("About {} of sleep are open after 14 nights", duration(open * 60.0))],
        rule: "Three hours or more below your sleep need. Adults need 7 hours or more (Watson and others 2015, Sleep \
38:843-844).",
        action: Action::Bedtime,
        weight: 3,
    })
}

fn bed_times(k: &Known) -> Option<Advice> {
    let spread = k.bed_spread.filter(|s| *s >= 75.0)?;
    Some(Advice {
        key: "bed-times",
        title: "The same time to bed",
        text: "Your nights begin at very different times. Pick a time that works on most days, and keep the time to get up \
at the weekend too."
            .into(),
        because: vec![say!("Your bedtimes differ by about {spread:.0} minutes")],
        rule: "Regular times went along with better health in a large review (Chaput and others 2020, Appl Physiol Nutr Metab \
45:S232-S247).",
        action: Action::Bedtime,
        weight: 2,
    })
}

fn comeback(k: &Known) -> Option<Advice> {
    let Pause { days, ended, .. } = pause(k)?;
    (k.facts.entries.len() >= 5 && days <= 365 && beyond_usual(k).is_none()).then(|| Advice {
        key: "comeback",
        title: "Welcome back",
        text: "Begin with half of what was normal before the break, at a pace at which you can talk. After two weeks you will \
feel the old legs again."
            .into(),
        because: vec![if ended {
            say!("There were {days} days without training before")
        } else {
            say!("The last training was {days} days ago")
        }],
        rule: "Ten days or more without training. Endurance falls within two to four weeks without it (Mujika and Padilla \
2000, Sports Med 30:79-87).",
        action: Action::EasyRun,
        weight: 3,
    })
}

fn strength(k: &Known) -> Option<Advice> {
    let from = k.today - Days::new(13);
    let runs = k.facts.entries.iter().filter(|e| e.day >= from && e.day <= k.today && e.sport.is_run()).count();
    let sets = k.facts.sum(What::Sets, from, k.today);
    let lifted = k.facts.entries.iter().any(|e| e.day >= from && e.sport == Sport::Strength);
    (runs >= 4 && sets < 1.0 && !lifted).then(|| Advice {
        key: "strength",
        title: "Something for your muscles",
        text:
            "You run often, but without any strength training. Ten minutes for legs and core, twice a week, are enough to begin with."
                .into(),
        because: vec![say!("{runs} runs and no strength in 14 days")],
        rule: "The World Health Organization advises exercises for all big muscles on two or more days a week (2020 \
guidelines on physical activity).",
        action: Action::Strength,
        weight: 1,
    })
}

fn active_week(k: &Known) -> Option<Advice> {
    let from = k.today - Days::new(6);
    let known = k.facts.numbers(What::Active).range(from..=k.today).count();
    let sum = k.facts.sum(What::Active, from, k.today);
    (known >= 5 && sum < 150.0).then(|| {
        let more = ((150.0 - sum) / 7.0 / 5.0).ceil() * 5.0;
        Advice {
            key: "active-week",
            title: "A brisk walk counts",
            text: say!("{more:.0} more minutes a day bring you to what is advised. A walk at which you breathe faster is enough."),
            because: vec![say!("{sum:.0} active minutes in 7 days, 150 are advised")],
            rule: "The World Health Organization advises 150 to 300 minutes of moderate movement a week, vigorous minutes \
count twice (2020 guidelines on physical activity).",
            action: Action::Walk,
            weight: 2,
        }
    })
}

fn tense(k: &Known) -> Option<Advice> {
    let t = k.tension?;
    let high = t.minutes[3];
    (high >= 120.0).then(|| Advice {
        key: "tense",
        title: "Five quiet minutes",
        text: "Your heart was fast for a long time today without sport. Coffee, heat, a full stomach or worries can do that. \
Slow breathing helps many people."
            .into(),
        because: vec![say!("{} with a high heart rate at rest", duration(high * 60.0))],
        rule: "Two hours or more in the highest of four levels, from heart rate at rest. An estimate, and it cannot tell \
excitement from worry.",
        action: Action::Breathe,
        weight: 2,
    })
}

fn low_mood(k: &Known) -> Option<Advice> {
    k.low_mood.then(|| Advice {
        key: "low-mood",
        title: "You had hard days",
        text: "You wrote down a low mood for two weeks. Going outside and talking to somebody you trust often helps a little. \
If it stays like this, please talk to a doctor. If you think of hurting yourself, call the emergency number or a crisis line \
now."
            .into(),
        because: vec!["Your own notes about your mood".into()],
        rule: "A low mood on most days for two weeks is a reason to ask for help (World Health Organization, fact sheet on \
depression). This is no diagnosis.",
        action: Action::None,
        weight: 5,
    })
}

fn water(k: &Known) -> Option<Advice> {
    let goal = k.water_goal?;
    let drunk = k.facts.on(What::Water, k.today);
    // The day runs from eight to ten in the evening.
    let share = (f64::from(k.minute) - 480.0) / 840.0;
    (k.minute >= 14 * 60 && k.minute < 21 * 60 && drunk > 0.0 && drunk < goal * share * 0.6).then(|| Advice {
        key: "water",
        title: "Have a glass of water",
        text: "By your own notes you drank less than usual for this time of the day.".into(),
        because: vec![say!("{:.0} percent of your goal for the day, on {}", drunk / goal * 100.0, k.today.weekday())],
        rule: "Less than 60 percent of your goal for this hour. Thirst is a good guide too.",
        action: Action::Drink,
        weight: 1,
    })
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
