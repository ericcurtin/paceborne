// SPDX-License-Identifier: Apache-2.0
use super::{
    parts::{Why, Working},
    Training,
};
use crate::{
    model::{today, use_view, App},
    ui::parts::{Head, Segments, Stat},
};
use chrono::{Datelike, Days, Months, NaiveDate};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Sport, Units};
use paceborne_store::profile::Profile;
use paceborne_train::{
    athlete::Basis,
    insight::Insight,
    zones::{IntensityMinutes, System, Zones, WEEKLY_ADVICE},
};
use paceborne_words::{rsx, say, Dated};

/// `5:30` in minutes, or a plain number of minutes, for one long unit.
pub fn parse_pace(text: &str, units: Units) -> Option<f32> {
    let text = text.trim().replace(',', ".");
    let seconds = match text.split_once(':') {
        Some((m, s)) => m.trim().parse::<f64>().ok()? * 60.0 + s.trim().parse::<f64>().ok().filter(|s| *s < 60.0)?,
        None => text.parse::<f64>().ok()? * 60.0,
    };
    let speed = units.long() / seconds;
    (1.0..=7.5).contains(&speed).then_some(speed as f32)
}

/// Lower ends count only when they rise.
pub fn rising(limits: &[u8; 5]) -> bool {
    limits[0] >= 30 && limits[4] <= 230 && limits.windows(2).all(|w| w[0] < w[1])
}

fn system_text(system: System) -> &'static str {
    match system {
        System::HeartMax => "Shares of your maximum heart rate",
        System::HeartReserve => "Between your resting and your maximum heart rate",
        System::HeartThreshold => "Shares of your threshold heart rate",
        System::Pace => "Shares of your threshold pace",
        System::Power => "Shares of your threshold power",
        System::Own => "Your own limits",
    }
}

/// The zones from hard to easy, with the time in them when it is known.
#[component]
pub fn ZoneBars(names: Vec<String>, ranges: Vec<String>, #[props(default)] seconds: Vec<f64>) -> Element {
    let all: f64 = seconds.iter().sum();
    let most = seconds.iter().copied().fold(1.0, f64::max);
    let count = names.len();
    rsx! {
        div { class: "zones",
            for i in (0..count).rev() {
                div { key: "{i}", class: "zone",
                    i { class: "zone-mark", style: "opacity:{shade(i, count):.2}" }
                    span { b { "{i + 1}. {names[i]}" } span { "{ranges[i]}" } }
                    if all > 0.0 {
                        span { class: "meter", i { style: "width:{seconds.get(i).unwrap_or(&0.0) / most * 100.0:.0}%" } }
                        span { class: "zone-time", "{duration(*seconds.get(i).unwrap_or(&0.0))}" }
                    }
                }
            }
        }
    }
}

pub fn ranges(zones: &Zones, text: impl Fn(f64) -> String, unit: &str) -> Vec<String> {
    zones
        .zones
        .iter()
        .map(|z| match z.high {
            Some(high) if z.low <= 0.0 => say!("below {} {unit}", text(high)),
            Some(high) => say!("{} to {} {unit}", text(z.low), text(high)),
            None => say!("from {} {unit}", text(z.low)),
        })
        .collect()
}

/// A week or a month with the time in each zone.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    from: NaiveDate,
    label: String,
    name: String,
    seconds: Vec<f64>,
}

impl Span {
    fn total(&self) -> f64 {
        self.seconds.iter().sum()
    }

    /// How much of the time was in the two easy zones, in per cent.
    fn easy(&self) -> f64 {
        self.seconds.iter().take(2).sum::<f64>() / self.total().max(1.0) * 100.0
    }
}

const WEEKS: u64 = 10;
const MONTHS: u32 = 12;

/// The last weeks or months, the oldest first. Only activities whose zones were worked out by the
/// same method can be added up.
fn spans<'a>(all: impl Iterator<Item = &'a Insight>, zones: usize, months: bool, now: NaiveDate) -> Vec<Span> {
    let none = vec![0.0; zones];
    let mut list: Vec<Span> = if months {
        let first = now.with_day(1).unwrap_or(now);
        (0..MONTHS)
            .rev()
            .map(|back| first - Months::new(back))
            .map(|from| Span {
                from,
                label: from.said("%b").chars().take(1).collect(),
                name: from.said("%B %Y"),
                seconds: none.clone(),
            })
            .collect()
    } else {
        let monday = crate::model::week_of(now);
        (0..WEEKS)
            .rev()
            .map(|back| monday - Days::new(7 * back))
            .map(|from| Span {
                from,
                label: from.format("%-d").to_string(),
                name: say!("Week of {}", from.said("%-d %B")),
                seconds: none.clone(),
            })
            .collect()
    };
    for i in all.filter(|i| i.heart_zones.len() == zones && i.entry.day <= now) {
        if let Some(span) = list.iter_mut().rev().find(|s| s.from <= i.entry.day) {
            span.seconds.iter_mut().zip(&i.heart_zones).for_each(|(sum, s)| *sum += s);
        }
    }
    list
}

/// Time in the heart zones by week or month, one bar on top of the other.
#[component]
fn ZoneHistory(rides: bool, zones: usize) -> Element {
    let training = use_context::<Training>();
    let mut months = use_view("months", || true);
    let mut picked = use_view("picked", || None::<NaiveDate>);
    let all = training.all.read();
    let list = spans(all.iter().filter(|i| i.entry.sport.is_ride() == rides), zones, *months.read(), today());
    let most = list.iter().map(Span::total).fold(0.0, f64::max);
    let last = list.iter().rposition(|s| s.total() > 0.0);
    let at = picked.read().and_then(|day| list.iter().position(|s| s.from == day)).or(last);
    rsx! {
        section { class: "card",
            h2 { "Time in zones" }
            Segments { label: "Time in zones by", options: vec!["Weeks".into(), "Months".into()], chosen: usize::from(*months.read()),
                onchange: move |i| { months.set(i == 1); picked.set(None); } }
            if let Some(span) = at.map(|at| &list[at]) {
                p { class: "zone-span", b { "{span.name}" } span { "{duration(span.total())}, {span.easy():.0}\u{a0}% in zones 1 and 2" } }
                div { class: "zone-stacks",
                    for (i, s) in list.iter().enumerate() {
                        button { key: "{s.from}", class: if Some(i) == at { "zone-stack on" } else { "zone-stack" },
                            "aria-pressed": Some(i) == at, "aria-label": "{s.name}, {duration(s.total())}",
                            onclick: { let from = s.from; move |_| picked.set(Some(from)) },
                            span { class: "zone-column",
                                for z in (0..zones).rev() {
                                    if s.seconds[z] > 0.0 {
                                        i { key: "{z}", style: "height:{s.seconds[z] / most * 100.0:.1}%;opacity:{shade(z, zones):.2}" }
                                    }
                                }
                            }
                            span { "{s.label}" }
                        }
                    }
                }
                ul { class: "zone-key",
                    for z in 0..zones {
                        li { key: "{z}", i { style: "opacity:{shade(z, zones):.2}" } "{z + 1}" b { "{duration(span.seconds[z])}" } }
                    }
                }
            } else {
                p { class: "muted", "Nothing with a heart rate in this time." }
            }
        }
    }
}

/// Harder zones are darker.
fn shade(zone: usize, zones: usize) -> f64 {
    0.25 + 0.75 * (zone + 1) as f64 / zones as f64
}

#[component]
pub fn ZonesPage() -> Element {
    let app = use_context::<App>();
    let training = use_context::<Training>();
    let mut chosen = use_view("chosen", || 0usize);
    let mut on_bike = use_view("on_bike", || false);
    let who = *training.who.read();
    let units = app.profile.read().units;
    let from = today() - Days::new(27);
    let all = training.all.read();
    let recent = all.iter().filter(|i| i.entry.day >= from);
    let kind = *chosen.read();
    let rides = *on_bike.read();
    let has_rides = all.iter().any(|i| i.entry.sport.is_ride()) || who.in_sport(Sport::Ride) != who;
    let zones = match kind {
        0 => Zones::heart(&who, if rides { Sport::Ride } else { Sport::Run }),
        1 => who.threshold_speed.map(Zones::pace),
        _ => who.threshold_power.map(Zones::power),
    };
    let mut seconds = Vec::new();
    if let (0, Some(z)) = (kind, &zones) {
        seconds = vec![0.0; z.zones.len()];
        for i in recent.filter(|i| i.heart_zones.len() == z.zones.len() && i.entry.sport.is_ride() == rides) {
            seconds.iter_mut().zip(&i.heart_zones).for_each(|(sum, s)| *sum += s);
        }
    }
    let monday = crate::model::week_of(today());
    let mut minutes = IntensityMinutes::default();
    for i in all.iter().filter(|i| i.entry.day >= monday) {
        minutes.add(i.intensity);
    }
    let missing = match kind {
        0 => "Your maximum heart rate is needed. Enter it below, or your year of birth in the settings.",
        1 => "This needs a quick run from the last three months, or your threshold pace, which you can enter below.",
        _ => "This needs rides with a power meter, or your threshold power, which you can enter below.",
    };
    rsx! {
        Head { title: "Zones" }
        Working {}
        Segments { label: "Kind of zones", options: vec!["Heart rate".into(), "Pace".into(), "Power".into()], chosen: kind, onchange: move |i| chosen.set(i) }
        if kind == 0 && has_rides {
            Segments { label: "Sport", options: vec!["Runs and others".into(), "Rides".into()], chosen: usize::from(rides), onchange: move |i| on_bike.set(i == 1) }
        }
        section { class: "card",
            if let Some(z) = &zones {
                p { class: "muted", "{system_text(z.system)}" }
                ZoneBars {
                    names: z.zones.iter().map(|z| z.name.clone()).collect::<Vec<_>>(),
                    ranges: match kind {
                        0 => ranges(z, |v| format!("{v:.0}"), "bpm"),
                        1 => ranges(z, |v| units.rate(Sport::Run, Some(v)), units.rate_name(Sport::Run)),
                        _ => ranges(z, |v| format!("{v:.0}"), "W"),
                    },
                    seconds,
                }
                if kind == 0 { p { class: "fine", "Time in the zones: the last four weeks." } }
            } else {
                p { "{missing}" }
            }
            Why { topic: ["heart-zones", "pace-zones", "power-zones"][kind.min(2)] }
        }
        if let (0, Some(z)) = (kind, &zones) { ZoneHistory { key: "{rides}", rides, zones: z.zones.len() } }
        section { class: "card",
            h2 { "What they rest on" }
            match kind {
                0 => rsx! { HeartFields { key: "{rides}", rides } },
                1 => rsx! { PaceField {} },
                _ => rsx! { PowerField {} },
            }
        }
        section { class: "card",
            h2 { "Intensity minutes this week" }
            p { class: "big", "{minutes.total():.0}" small { " of {WEEKLY_ADVICE:.0}" } }
            span { class: "meter", i { style: "width:{(minutes.total() / WEEKLY_ADVICE * 100.0).min(100.0):.0}%" } }
            dl { class: "stats",
                Stat { name: "Moderate", value: "{minutes.moderate:.0}", unit: "min" }
                Stat { name: "Vigorous, count twice", value: "{minutes.vigorous:.0}", unit: "min" }
            }
            if minutes.without_heart { p { class: "fine", "Some of them were judged by speed or sport, because no heart rate was recorded." } }
            Why { topic: "intensity-minutes" }
        }
    }
}

/// A whole number that may be left empty.
#[component]
fn Number(
    label: String,
    value: Option<u16>,
    hint: String,
    low: u16,
    high: u16,
    onset: EventHandler<Option<u16>>,
) -> Element {
    let app = use_context::<App>();
    rsx! {
        label { class: "field", span { "{label}" }
            input { r#type: "text", inputmode: "numeric", placeholder: "{hint}", value: value.map_or(String::new(), |v| v.to_string()),
                onchange: move |e| {
                    let text = e.value();
                    match text.trim().parse::<u16>() {
                        _ if text.trim().is_empty() => onset.call(None),
                        Ok(v) if (low..=high).contains(&v) => onset.call(Some(v)),
                        _ => app.warn(say!("{label}: a number from {low} to {high} is needed.")),
                    }
                }
            }
        }
    }
}

fn hint(value: Option<f64>) -> String {
    value.map_or_else(String::new, |v| say!("{v:.0}, estimate"))
}

#[component]
fn HeartFields(rides: bool) -> Element {
    let app = use_context::<App>();
    let who = *use_context::<Training>().who.read();
    let p = app.profile.read();
    let general = who.max_heart().map(|m| m.value);
    let max = who.max_heart().filter(|m| m.basis != Basis::Known).map(|m| m.value);
    let rest = who.rest_heart.map_or_else(String::new, |v| say!("{v:.0}, measured"));
    let own = if rides { p.ride_own_heart } else { p.own_heart };
    let set_own = move |limits| app.set(|p| if rides { p.ride_own_heart = limits } else { p.own_heart = limits });
    let sport = if rides { Sport::Ride } else { Sport::Run };
    let lows = own.unwrap_or_else(|| {
        let zones = Zones::heart(&who, sport).filter(|z| z.zones.len() == 5);
        zones.map_or([95, 114, 133, 152, 171], |z| std::array::from_fn(|i| z.zones[i].low as u8))
    });
    rsx! {
        if rides {
            div { class: "pair",
                Number { label: "Ride maximum", value: p.ride_max_heart.map(u16::from), hint: general.map_or_else(String::new, |v| format!("{v:.0}")), low: 100, high: 230, onset: move |v: Option<u16>| app.set(|p| p.ride_max_heart = v.map(|v| v as u8)) }
                Number { label: "Ride threshold", value: p.ride_threshold_heart.map(u16::from), hint: "If you know it", low: 80, high: 220, onset: move |v: Option<u16>| app.set(|p| p.ride_threshold_heart = v.map(|v| v as u8)) }
            }
            p { class: "fine", "Many hearts beat 5 to 10 times a minute less on a bike than on foot. Left empty, rides use the same zones as runs. Effort is always judged by your general maximum." }
        } else {
        div { class: "pair",
            Number { label: "Resting heart rate", value: p.rest_heart.map(u16::from), hint: rest, low: 30, high: 110, onset: move |v: Option<u16>| app.set(|p| p.rest_heart = v.map(|v| v as u8)) }
            Number { label: "Maximum", value: p.max_heart.map(u16::from), hint: hint(max), low: 100, high: 230, onset: move |v: Option<u16>| app.set(|p| p.max_heart = v.map(|v| v as u8)) }
            Number { label: "Threshold", value: p.threshold_heart.map(u16::from), hint: "If you know it", low: 80, high: 220, onset: move |v: Option<u16>| app.set(|p| p.threshold_heart = v.map(|v| v as u8)) }
        }
        }
        p { class: "fine", "Old activities are looked at again after a change." }
        Segments { label: "Limits", options: vec!["Worked out".into(), "My own limits".into()], chosen: usize::from(own.is_some()),
            onchange: move |i| set_own((i == 1).then_some(lows)) }
        if own.is_some() {
            div { class: "pair",
                for i in 0..5usize {
                    Number { key: "{i}", label: "Zone {i + 1} from", value: Some(u16::from(lows[i])), hint: "", low: 30, high: 230,
                        onset: move |v: Option<u16>| {
                            let mut new = lows;
                            new[i] = v.map_or(lows[i], |v| v as u8);
                            if rising(&new) { set_own(Some(new)) } else { app.warn("Every zone has to begin above the one before it.") }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn PaceField() -> Element {
    let app = use_context::<App>();
    let who = *use_context::<Training>().who.read();
    let p = app.profile.read();
    let units = p.units;
    let text = |v: Option<f64>| v.map_or_else(String::new, |v| units.rate(Sport::Run, Some(v)));
    let hint = who.threshold_speed.map_or_else(|| "5:30".into(), |v| say!("{}, estimate", text(Some(v))));
    rsx! {
        label { class: "field", span { "Threshold pace, {units.rate_name(Sport::Run)}" }
            input { r#type: "text", inputmode: "text", placeholder: "{hint}", value: text(p.threshold_speed.map(f64::from)),
                onchange: move |e| {
                    let entered = e.value();
                    let speed = parse_pace(&entered, units);
                    if speed.is_none() && !entered.trim().is_empty() {
                        app.warn("A pace such as 5:30 is needed.");
                    } else {
                        app.set(|p: &mut Profile| p.threshold_speed = speed);
                    }
                }
            }
        }
        p { class: "fine", "The pace that you could just hold for an hour. Left empty, it is estimated from your best effort of the last three months." }
    }
}

#[component]
fn PowerField() -> Element {
    let app = use_context::<App>();
    let who = *use_context::<Training>().who.read();
    let p = app.profile.read();
    rsx! {
        Number { label: "Threshold power in watts", value: p.threshold_power, hint: hint(who.threshold_power), low: 50, high: 600, onset: move |v| app.set(|p| p.threshold_power = v) }
        p { class: "fine", "The power that you could just hold for an hour. Left empty, it is estimated from your best 20 minutes of the last three months." }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pace_is_read_the_way_people_write_it() {
        assert_eq!(parse_pace("5:00", Units::Metric).map(|v| (v * 100.0).round()), Some(333.0));
        assert_eq!(parse_pace(" 5,5 ", Units::Metric).map(|v| (v * 100.0).round()), Some(303.0));
        assert_eq!(parse_pace("8:00", Units::Imperial).map(|v| (v * 100.0).round()), Some(335.0));
        for bad in ["", "5:75", "abc", "0", "1:00", "90:00"] {
            assert_eq!(parse_pace(bad, Units::Metric), None, "{bad}");
        }
    }

    #[test]
    fn time_in_zones_is_put_in_its_week_and_month() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let on = |text, easy, hard| {
            let mut i = Insight { heart_zones: vec![easy, 0.0, 0.0, 0.0, hard], ..Insight::default() };
            i.entry.day = day(text);
            i
        };
        let mut all = vec![on("2026-10-31", 60.0, 0.0), on("2026-11-01", 90.0, 30.0), on("2026-11-30", 10.0, 0.0)];
        all.push(on("2024-01-01", 999.0, 0.0));
        all.push(Insight { heart_zones: vec![5.0; 7], ..on("2026-11-02", 0.0, 0.0) });
        let months = spans(all.iter(), 5, true, day("2026-12-31"));
        assert_eq!((months.len(), months[11].name.as_str(), months[11].total()), (12, "December 2026", 0.0));
        assert_eq!((months[9].total(), months[10].total(), months[10].seconds[4]), (60.0, 130.0, 30.0));
        assert_eq!(months[0].total(), 0.0);
        assert_eq!(months[10].easy().round(), 77.0);
        let weeks = spans(all.iter(), 5, false, day("2026-12-31"));
        assert_eq!((weeks.len(), weeks[9].name.as_str()), (10, "Week of 28 December"));
        assert_eq!((weeks[1].total(), weeks[5].total()), (0.0, 10.0));
    }

    #[test]
    fn own_limits_have_to_rise() {
        assert!(rising(&[95, 114, 133, 152, 171]));
        assert!(!rising(&[95, 114, 114, 152, 171]));
        assert!(!rising(&[10, 114, 133, 152, 171]));
    }

    #[test]
    fn ranges_say_where_a_zone_ends() {
        let zones = Zones::power(200.0);
        let texts = ranges(&zones, |v| format!("{v:.0}"), "W");
        assert!(texts[0].starts_with("below "), "{texts:?}");
        assert!(texts.last().unwrap().starts_with("from "), "{texts:?}");
    }
}
