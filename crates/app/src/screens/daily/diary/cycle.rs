// SPDX-License-Identifier: Apache-2.0
//! The cycle: what was noted, a calendar and what probably comes next.

use super::moment;
use crate::{
    lock,
    model::{today, week_of, App},
    screens::daily::{
        data::{number, Daily},
        parts::{Choice, DayPick, Field, Why},
    },
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Sheet, Stat, Switch},
    },
};
use chrono::{Datelike as _, Days, Months, NaiveDate};
use dioxus::prelude::*;
use paceborne_diary::{
    cycle::{self, Flow, Mode, Mucus, Outlook, Signs, NO_CONTRACEPTION, SYMPTOMS},
    record::Vital,
    Entry, Item,
};
use paceborne_health::Kind;
use paceborne_words::{rsx, say, Dated};

const MUCUS: [Mucus; 5] = [Mucus::Dry, Mucus::Sticky, Mucus::Creamy, Mucus::Watery, Mucus::EggWhite];

pub fn mucus_name(m: Mucus) -> &'static str {
    match m {
        Mucus::Dry => "Dry",
        Mucus::Sticky => "Sticky",
        Mucus::Creamy => "Creamy",
        Mucus::Watery => "Watery",
        Mucus::EggWhite => "Clear and stretchy",
    }
}

fn long(d: NaiveDate) -> String {
    d.said("%-d %B")
}

const HORMONAL: &str = "Counted from your past bleedings alone. With hormones it follows the pack, ring or coil, \
    and it says nothing about how well your birth control works.";

#[component]
pub fn CyclePage() -> Element {
    let daily = use_context::<Daily>();
    let app = use_context::<App>();
    let mut setting = use_signal(|| false);
    // Asked for each time the page opens, and again when the app was left.
    let mut open = use_signal(|| false);
    use_effect(move || {
        if !*app.awake.read() {
            open.set(false);
        }
    });
    let closed = !*open.read() && lock::hides_cycle(app, &daily.diary.read().entries);
    let (mode, fertile) = {
        let s = daily.settings.read();
        (s.cycle, s.fertile)
    };
    let diary = daily.diary.read();
    let known = daily.known.read();
    let warmth = known.as_ref().map(|k| k.numbers(Kind::BodyTemperature)).unwrap_or_default();
    let ahead = cycle::outlook(&diary.entries, &warmth, mode, fertile, today());
    let remarks = cycle::remarks(&diary.entries, mode, today());
    let flows = cycle::flows(&diary.entries);
    let periods = cycle::periods(&flows);
    let lengths = cycle::lengths(&periods);
    if closed {
        return rsx! {
            Head { title: "Cycle" }
            lock::CycleClosed { onopen: move |()| open.set(true) }
        };
    }
    if mode == Mode::Off {
        return rsx! {
            Head { title: "Cycle" }
            section { class: "card",
                h2 { "A calendar for your period" }
                p { "Note bleeding and how you feel. From three periods on, the app says when the next one is likely." }
                if !flows.is_empty() {
                    p { if flows.len() == 1 { "One day is here already." } else { "{flows.len()} days are here already." } " Choose what fits you to see them." }
                }
                p { class: "muted", "It stays on this device. Nobody else sees it." }
                ModePick { mode }
            }
        };
    }
    rsx! {
        Head { title: "Cycle",
            button { class: "icon-button", "aria-label": "Settings of the cycle", onclick: move |_| setting.set(true), Glyph { icon: Icon::Settings } }
        }
        DayPick { day: daily.day }
        div { class: "columns",
            div {
                if let Mode::Pregnant { since } = mode { Pregnancy { since } } else {
                    section { class: "card",
                        match &ahead {
                            Ok(o) => rsx! {
                                p { class: "over", "Day {o.cycle_day} of your cycle" }
                                h2 { if mode == Mode::Hormonal { "Next bleeding" } else { "Next period" } }
                                p { "{o.text}" }
                                dl { class: "stats",
                                    Stat { name: "Usual cycle", value: "{o.usual_length:.0}", unit: "days" }
                                    Stat { name: "Usual period", value: "{o.usual_period:.0}", unit: "days" }
                                    Stat { name: "Worked out from", value: "{o.cycles}", unit: if o.cycles == 1 { "cycle" } else { "cycles" } }
                                }
                                if let Some(f) = &o.fertile {
                                    h3 { "Fertile days" }
                                    p { "{long(f.from)} to {long(f.to)}, ovulation around {long(f.ovulation)}. " if f.seen { "Your temperature or a test speaks for it." } else { "This comes from the calendar alone." } }
                                }
                            },
                            Err(m) => rsx! { h2 { "No forecast yet" } p { class: "muted", "{m.text()}" } },
                        }
                        p { class: "fine", if mode == Mode::Hormonal { "{HORMONAL}" } else { "{NO_CONTRACEPTION}" } }
                        Why { topic: "cycle" }
                    }
                }
                for r in remarks { p { key: "{r}", class: "note", "{r}" } }
                Calendar { flows: flows.clone(), ahead: ahead.ok() }
            }
            div {
                // A key only counts at the root of a template.
                {rsx! { SignsForm { key: "{daily.day}", mode } }}
                if mode == Mode::Natural && !lengths.is_empty() {
                    crate::screens::daily::pairs::OverCycle { days: cycle::progress(&periods) }
                }
                if lengths.len() > 1 {
                    section { class: "card",
                        h2 { "Past cycles" }
                        table { class: "plain",
                            thead { tr { th { scope: "col", "First day" } th { scope: "col", "Period" } th { scope: "col", "Cycle" } } }
                            tbody {
                                for (i, p) in periods.iter().enumerate().rev().take(12) {
                                    tr { key: "{p.start}",
                                        td { "{p.start.said(\"%-d %b %Y\")}" }
                                        td { "{crate::ui::counted(p.days() as usize, \"day\", \"days\")}" }
                                        td { if let Some(next) = periods.get(i + 1) { "{(next.start - p.start).num_days()} days" } else { "now" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if *setting.read() {
            Sheet { title: "Your cycle", onclose: move |()| setting.set(false),
                ModePick { mode }
                if mode == Mode::Natural {
                    div { class: "rows", Switch { title: "Show fertile days", text: "An estimate. It is no birth control.", on: fertile, onchange: move |on| daily.set(|s| s.fertile = on) } }
                }
                // Whoever sets a lock is already in.
                div { class: "rows", lock::CycleSetting { onset: move |()| open.set(true) } }
                button { class: "button lamp full", onclick: move |_| setting.set(false), "Done" }
            }
        }
    }
}

#[component]
fn ModePick(mode: Mode) -> Element {
    let daily = use_context::<Daily>();
    let chosen = match mode {
        Mode::Off => 0,
        Mode::Natural => 1,
        Mode::Hormonal => 2,
        Mode::Pregnant { .. } => 3,
    };
    let pick = move |i: usize| {
        let periods = cycle::periods(&cycle::flows(&daily.diary.peek().entries));
        let since = periods.last().map_or(today() - Days::new(42), |p| p.start);
        daily.set(|s| s.cycle = [Mode::Off, Mode::Natural, Mode::Hormonal, Mode::Pregnant { since }][i]);
    };
    rsx! {
        div { class: "form",
            Choice { label: "What fits you", options: ["Off", "Natural cycle", "Hormonal birth control", "Pregnant"].map(String::from).to_vec(), chosen: Some(chosen), onchange: pick }
            if let Mode::Pregnant { since } = mode {
                label { class: "field", span { "First day of the last period" }
                    input { r#type: "date", initial_value: "{since}", onchange: move |e| if let Ok(d) = e.value().parse::<NaiveDate>() { if d <= today() { daily.set(|s| s.cycle = Mode::Pregnant { since: d }) } } }
                }
            }
            if mode == Mode::Hormonal { p { class: "muted", "With the pill or a hormonal coil, bleeding does not follow ovulation. No fertile days are shown." } }
        }
    }
}

#[component]
fn Pregnancy(since: NaiveDate) -> Element {
    match cycle::pregnancy(since, today()) {
        Some((weeks, days, birth)) => rsx! {
            section { class: "card",
                p { class: "over", "Pregnancy" }
                p { class: "big mid", "{weeks} " small { "weeks" } if days > 0 { " {days} " small { if days == 1 { "day" } else { "days" } } } }
                div { class: "meter", "aria-hidden": "true", i { style: "width:{(weeks * 7 + days) as f64 / 2.8:.0}%" } }
                p { "The calculated date of birth is {birth.said(\"%-d %B %Y\")}. Few children are born on that day; two weeks before or after are usual." }
                p { class: "fine", "Counted from the first day of the last period. Your midwife or doctor may move the date after an ultrasound." }
                p { class: "note", "Call your midwife, doctor or hospital at once with bleeding, strong pain, a bad headache with trouble seeing, or when the child moves less than usual." }
            }
        },
        None => rsx! {
            section { class: "card", h2 { "Pregnancy" } p { "The first day of the last period is more than 44 weeks ago. Change it in the settings of this page, or go back to the calendar." } }
        },
    }
}

/// Every press is kept at once. A day has one entry.
#[component]
fn SignsForm(mode: Mode) -> Element {
    let daily = use_context::<Daily>();
    let day = *daily.day.read();
    let diary = daily.diary.read();
    let entry = diary.entries.iter().rev().find(|e| e.day() == day && matches!(e.item, Item::Cycle(_))).cloned();
    let signs = match entry.as_ref().map(|e| &e.item) {
        Some(Item::Cycle(s)) => s.clone(),
        _ => Signs::default(),
    };
    let noted = entry.is_some();
    let warm = use_signal(String::new);
    let scales = use_context::<App>().profile.read().scales(false);
    let change = {
        let signs = signs.clone();
        move |f: &dyn Fn(&mut Signs)| {
            let mut new = signs.clone();
            f(&mut new);
            match &entry {
                Some(old) => daily.save(Entry { item: Item::Cycle(new), ..old.clone() }),
                None => daily.add(Item::Cycle(new), daily.moment(), ""),
            };
        }
    };
    let change = use_callback(move |f: std::rc::Rc<dyn Fn(&mut Signs)>| change(&*f));
    let set = move |f: Box<dyn Fn(&mut Signs)>| change.call(std::rc::Rc::from(f));
    rsx! {
        section { class: "card form",
            h2 { "How it was" }
            h3 { "Bleeding" }
            Choice { label: "Bleeding", options: Flow::ALL.iter().map(|f| f.name().to_string()).collect::<Vec<_>>(), chosen: noted.then(|| Flow::ALL.iter().position(|f| *f == signs.flow)).flatten(),
                onchange: move |i: usize| set(Box::new(move |s| s.flow = Flow::ALL[i])) }
            h3 { "Symptoms" }
            div { class: "words", role: "group", "aria-label": "Symptoms",
                for name in SYMPTOMS {
                    button { key: "{name}", class: "chip", "aria-pressed": "{signs.symptoms.iter().any(|s| s == name)}",
                        onclick: move |_| set(Box::new(move |s| match s.symptoms.iter().position(|x| x == name) {
                            Some(i) => { s.symptoms.remove(i); }
                            None => s.symptoms.push(name.into()),
                        })),
                        "{name}"
                    }
                }
            }
            if mode == Mode::Natural {
                details { class: "more",
                    summary { "Signs of ovulation" }
                    div { class: "form",
                        h3 { "Mucus" }
                        Choice { label: "Mucus", options: MUCUS.iter().map(|m| mucus_name(*m).to_string()).collect::<Vec<_>>(), chosen: signs.mucus.and_then(|m| MUCUS.iter().position(|x| *x == m)),
                            onchange: move |i: usize| set(Box::new(move |s| s.mucus = if s.mucus == Some(MUCUS[i]) { None } else { Some(MUCUS[i]) })) }
                        h3 { "Ovulation test" }
                        Choice { label: "Ovulation test", options: vec!["Negative".into(), "Positive".into()], chosen: signs.ovulation_test.map(usize::from),
                            onchange: move |i: usize| set(Box::new(move |s| s.ovulation_test = if s.ovulation_test == Some(i == 1) { None } else { Some(i == 1) })) }
                        Field { label: "Temperature on waking", unit: scales.warmth_unit(), number: true, value: warm, hint: "Measured before getting up, with two digits after the point" }
                        button { class: "button small second", disabled: warm.read().trim().is_empty(),
                            onclick: move |_| if let Some(value) = number(&warm.peek()) {
                                let mut warm = warm;
                                let vital = Vital { vital: Kind::BodyTemperature, value: scales.celsius(value) };
                                if daily.add(Item::Vital(vital), moment(daily, "06:30"), "") { warm.set(String::new()); }
                            },
                            "Save the temperature"
                        }
                    }
                }
            }
        }
    }
}

/// One month. A press on a day opens it.
#[component]
fn Calendar(flows: std::collections::BTreeMap<NaiveDate, Flow>, ahead: Option<Outlook>) -> Element {
    let daily = use_context::<Daily>();
    let chosen = *daily.day.read();
    let month = |d: NaiveDate| d.with_day(1).unwrap_or(d);
    let mut shown = use_signal(|| month(*daily.day.peek()));
    use_effect(move || shown.set(month(*daily.day.read())));
    let first = *shown.read();
    let this = month(today());
    let start = week_of(first);
    let days: Vec<NaiveDate> = (0..42).map(|i| start + Days::new(i)).collect();
    let weeks = if days[35].month() == first.month() { 6 } else { 5 };
    let class = |d: NaiveDate| {
        let flow = flows.get(&d).copied().unwrap_or_default();
        let mut c = String::from("day");
        if d.month() != first.month() {
            c.push_str(" other");
        }
        match flow {
            Flow::None => {}
            Flow::Spotting => c.push_str(" spot"),
            _ => c.push_str(" flow"),
        }
        if let Some(a) = &ahead {
            if flow == Flow::None && d >= today() && (a.next.from..=a.next.to).contains(&d) {
                c.push_str(" next");
            }
            if a.fertile.as_ref().is_some_and(|f| (f.from..=f.to).contains(&d)) {
                c.push_str(" fertile");
            }
        }
        if d == today() {
            c.push_str(" today");
        }
        c
    };
    let says = |d: NaiveDate| {
        let mut text = d.said("%A %-d %B");
        if let Some(f) = flows.get(&d) {
            text = say!("{text}, {}", f.name());
        } else if class(d).contains(" next") {
            text.push_str(&say!(", period likely"));
        }
        text
    };
    let fertile = ahead.as_ref().is_some_and(|a| a.fertile.is_some());
    rsx! {
        section { class: "card",
            div { class: "month-head",
                h2 { "{first.said(\"%B %Y\")}" }
                div {
                    button { class: "icon-button", "aria-label": "Month before", disabled: first <= this - Months::new(60), onclick: move |_| shown.set(first - Months::new(1)), Glyph { icon: Icon::Back, size: 20 } }
                    button { class: "icon-button", "aria-label": "Month after", disabled: first >= this + Months::new(3), onclick: move |_| shown.set(first + Months::new(1)), Glyph { icon: Icon::Next, size: 20 } }
                }
            }
            div { class: "month",
                for name in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] { span { key: "{name}", "aria-hidden": "true", "{name}" } }
                for d in days[..weeks * 7].iter().copied() {
                    button { key: "{d}", class: class(d), "aria-pressed": "{d == chosen}", "aria-label": says(d), disabled: d > today(), onclick: move |_| { let mut day = daily.day; day.set(d); }, "{d.day()}" }
                }
            }
            div { class: "trend-legend",
                span { i { class: "is-flow" } "Bleeding" }
                if ahead.is_some() { span { i { class: "is-next" } "Period likely" } }
                if fertile { span { i { class: "is-fertile" } "Fertile, an estimate" } }
            }
        }
    }
}
