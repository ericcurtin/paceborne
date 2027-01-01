// SPDX-License-Identifier: Apache-2.0
//! A report on paper or as a PDF, to keep or to take to a doctor.

use super::{
    data::Daily,
    parts::{Choice, Field, Wait},
};
use crate::{
    model::{today, App},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Switch},
    },
};
use chrono::Days;
use dioxus::prelude::*;
use paceborne_report::{html, Input, Section};
use paceborne_words::{rsx, say};
use serde_json::json;
use std::collections::BTreeSet;

const TIMES: [(&str, u64); 4] = [("2 weeks", 14), ("4 weeks", 28), ("8 weeks", 56), ("3 months", 90)];
/// What a doctor asks for most often. The rest is ticked by hand.
const FIRST: [Section; 3] = [Section::Values, Section::Sleep, Section::Pressure];

#[component]
pub fn ReportPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut time = use_signal(|| 1usize);
    let mut parts = use_signal(|| FIRST.into_iter().collect::<BTreeSet<Section>>());
    let person = use_signal(|| {
        let p = app.profile.peek();
        match p.birth_year {
            Some(y) if !p.name.is_empty() => say!("{}, born {y}", p.name),
            _ => p.name.clone(),
        }
    });
    let page = use_memo(move || {
        let known = daily.known.read();
        let k = known.as_ref()?;
        let diary = daily.diary.read();
        let histories: Vec<_> = k.histories.values().cloned().collect();
        let from = k.today - Days::new(TIMES[*time.read()].1 - 1);
        let input = Input {
            from,
            to: k.today,
            made: today(),
            person: &person.read(),
            histories: &histories,
            nights: &k.nights,
            entries: &diary.entries,
            medicines: &diary.medicines,
            records: &diary.records,
            sample: *app.sample.read(),
        };
        Some(html(&input, &parts.read()))
    });
    let name = move || format!("paceborne-report-{}.html", today());
    let write = move || {
        let text = page.peek().clone().unwrap_or_default();
        let good = std::fs::write(system::share_dir().join(name()), text).is_ok();
        if !good {
            app.warn("The file could not be written. Is the storage full?");
        }
        good
    };
    let print = move |_| {
        if !system::IS_PHONE {
            document::eval("const page = document.querySelector('.paper').contentWindow; page.focus(); page.print();");
        } else if write() {
            system::ask(json!({ "do": "print", "name": name() }));
        }
    };
    let save = move |_| {
        if !write() {
            return;
        }
        if system::IS_PHONE {
            system::ask(json!({ "do": "share", "name": name(), "type": "text/html" }));
        } else {
            app.say(say!("Saved as {}", system::share_dir().join(name()).display()));
        }
    };
    let Some(text) = page.read().clone() else {
        return rsx! { Head { title: "Report" } Wait {} };
    };
    let empty = parts.read().is_empty();
    let hides = crate::lock::hides_cycle(app, &daily.diary.read().entries);
    rsx! {
        Head { title: "Report" }
        p { class: "muted", "On paper or as a PDF, for you or for a doctor. It is made on this device and goes only where you send it." }
        div { class: "columns report",
            div {
                section { class: "card form",
                    Field { label: "At the top", value: person, hint: "Such as your name and date of birth. It may stay empty." }
                    div { class: "field", span { "Time" }
                        Choice { label: "Time", options: TIMES.map(|t| t.0.to_string()).to_vec(), chosen: Some(*time.read()), onchange: move |i| time.set(i) } }
                }
                div { class: "rows",
                    for s in Section::ALL.into_iter().filter(|s| !hides || *s != Section::Cycle) {
                        Switch { key: "{s:?}", title: s.name(), on: parts.read().contains(&s), onchange: move |yes| { if yes { parts.write().insert(s); } else { parts.write().remove(&s); } } }
                    }
                }
                if hides { p { class: "fine", "Your cycle stays out while that page is locked." } }
                div { class: "actions",
                    button { class: "button second", disabled: empty, onclick: save, Glyph { icon: Icon::Share, size: 20 } if system::IS_PHONE { "Share" } else { "Save" } }
                    button { class: "button lamp", disabled: empty, onclick: print, "Print" }
                }
            }
            section {
                div { class: "section-head sub", h2 { "How it looks" } }
                iframe { class: "paper", title: "The report", srcdoc: "{text}", "sandbox": "allow-same-origin allow-modals" }
            }
        }
    }
}
