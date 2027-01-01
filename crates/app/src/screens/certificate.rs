// SPDX-License-Identifier: Apache-2.0
//! A certificate of a race, for the wall.

use super::paper::{escape, Printed};
use crate::{
    model::{local, App},
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use dioxus::prelude::*;
use paceborne_core::{sport::Rate, units::clock, Activity, Units};
use paceborne_story::{director::Outcome, Kind, Mission};
use paceborne_train::insight::official;
use paceborne_words::{chosen, rsx, say, t, value, Dated};
use std::fmt::Write as _;

/// The lighthouse on its rock, with the light over the sea.
const DRAWING: &str = "<svg viewBox=\"0 0 600 230\" aria-hidden=\"true\">\
<path d=\"M296 62 0 8v92zM304 62 600 8v92z\" fill=\"#f3d9a4\" opacity=\".55\"/>\
<g stroke=\"#1d3a4a\" stroke-width=\"3\" stroke-linejoin=\"round\" stroke-linecap=\"round\">\
<path d=\"M286 82h28l9 94h-46z\" fill=\"#fff\"/><path d=\"m283.500 108 33 0 2.300 24-37.600 0z\" fill=\"#c8553d\"/>\
<path d=\"M282 82h36M289 82V52h22v30\" fill=\"#f3d9a4\"/><path d=\"M285 52h30l-15-17z\" fill=\"#c8553d\"/>\
<path d=\"M222 206c18-26 40-30 58-30h42c22 0 42 6 58 30\" fill=\"#d9d4c7\"/>\
<path d=\"M40 206q16-11 32 0t32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0\" fill=\"none\"/>\
<path d=\"M104 222q16-11 32 0t32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0 32 0\" fill=\"none\" opacity=\".45\"/></g></svg>";

const STYLE: &str = "@page{size:A4 portrait;margin:12mm}*{box-sizing:border-box}html,body{margin:0;background:#fff}\
body{font:17px/1.5 Georgia,'Noto Serif',serif;color:#171c23;text-align:center;-webkit-print-color-adjust:exact;print-color-adjust:exact}\
main{max-width:44rem;min-height:60rem;margin:0 auto;padding:2.5rem 1.5rem;border:3px solid #1d3a4a;outline:1px solid #1d3a4a;outline-offset:-10px;\
display:flex;flex-direction:column;justify-content:space-between;gap:1.25rem}\
@media print{html{font-size:19px}body{font-size:21px}main{height:236mm;min-height:0;break-inside:avoid}}@media screen{body{padding:1rem}}@media screen and (max-width:30rem){main{min-height:44rem}}\
svg{display:block;width:100%;max-width:34rem;margin:0 auto}h1{font-size:2.6rem;line-height:1.1;font-weight:400;letter-spacing:.04em;margin:1.25rem 0 0}\
h2{font-size:2rem;line-height:1.2;margin:0;overflow-wrap:anywhere}p{margin:0}.name{font-size:2.4rem;line-height:1.2;overflow-wrap:anywhere;\
border-bottom:1px solid #1d3a4a;margin:0 auto;padding:0 1.5rem .4rem;min-width:min(24rem,100%);min-height:3.4rem}\
.time{font-size:4rem;line-height:1;font-variant-numeric:tabular-nums}dl{display:flex;flex-wrap:wrap;justify-content:center;gap:.5rem 2.5rem;margin:0}\
dt{font-size:.95rem;color:#4b5560}dd{margin:0;font-size:1.3rem;font-variant-numeric:tabular-nums}.small{font-size:.95rem;color:#4b5560}";

/// The mission that was heard to its end in this activity.
fn told(app: App, a: &Activity) -> Option<Mission> {
    let outcome: Outcome = serde_json::from_value(a.extra.get("mission")?.clone()).ok()?;
    super::builder::find(app, &outcome.mission).filter(|_| outcome.finished)
}

/// There is a certificate for a race on the road, and for one of the story.
pub fn earned(app: App, a: &Activity) -> bool {
    a.summary.meters > 0.0 && (a.race || told(app, a).is_some_and(|m| m.kind == Kind::Race))
}

fn page(a: &Activity, name: &str, told: Option<&str>, units: Units) -> String {
    let (meters, seconds) = official(a).unwrap_or((a.summary.meters, a.summary.elapsed_s));
    let sport = a.sport;
    let did = match sport {
        s if s.is_run() => t("ran the race"),
        s if s.is_walk() => t("walked the race"),
        s if s.is_ride() => t("rode the race"),
        _ => t("finished the race"),
    };
    let day = local(a.start_ms, a.offset_min).said("%A, %-d %B %Y");
    let far = units.distance_named(meters);
    let mut out = format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>{title}</title><style>{STYLE}</style></head><body><main><div>{DRAWING}<h1>{head}</h1></div>\
         <p class=\"name\">{name}</p><div><p>{did}</p><h2>{title}</h2><p>{day}</p></div>\
         <div><p>{}</p><p class=\"time\">{time}</p></div><dl>",
        escape(&say!("{far} in")),
        lang = chosen().code(),
        head = t("Certificate"),
        title = escape(&a.title()),
        name = escape(name.trim()),
        time = clock(seconds),
    );
    let mut fact = |name: &str, text: String| {
        let _ = write!(out, "<div><dt>{}</dt><dd>{}</dd></div>", value(name), escape(&text));
    };
    if sport.rate() != Rate::None && seconds > 0.0 {
        let kind = if sport.rate() == Rate::Speed { "Average speed" } else { "Average pace" };
        fact(kind, format!("{} {}", units.rate(sport, Some(meters / seconds)), units.rate_name(sport)));
    }
    if let Some(up) = a.summary.ascent.filter(|u| *u >= 10.0) {
        fact("Climbed", units.height(up));
    }
    out += "</dl><p class=\"small\">";
    if let Some(told) = told {
        out += &escape(&say!("With \u{201c}{told}\u{201d} for company, and somebody from the Line at every bend."));
    }
    out + "</p></main></body></html>"
}

#[component]
pub fn CertificatePage(id: String) -> Element {
    let app = use_context::<App>();
    let units = app.profile.read().units;
    let mut name = use_signal(|| app.profile.peek().name.clone());
    let Some(a) = app.activity(&id).filter(|a| earned(app, a)) else {
        return rsx! {
            Head { title: "Certificate" }
            Empty { icon: Icon::Info, title: "No race here", text: "It was deleted, or it is not marked as a race." }
        };
    };
    let told = told(app, &a).map(|m| m.title);
    let text = page(&a, &name.read(), told.as_deref(), units);
    rsx! {
        Head { title: "Certificate", sub: a.title() }
        label { class: "field", span { "Name on it" }
            input { value: "{name}", maxlength: 60, autocomplete: "name", oninput: move |e| name.set(e.value()) }
        }
        if official(&a).is_none() {
            p { class: "muted", "Distance and time are those of your own recording. The official ones can be set where the activity is edited." }
        }
        Printed { name: "certificate", text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{Sport, Summary};
    use paceborne_train::insight::OFFICIAL;

    #[test]
    fn the_official_time_goes_before_the_own_one() {
        let summary = Summary { meters: 10_120.0, elapsed_s: 3010.0, ..Summary::default() };
        let mut a =
            Activity { name: "Quay & <b>".into(), sport: Sport::Run, race: true, summary, ..Activity::default() };
        let own = page(&a, "Ada", None, Units::Metric);
        assert!(own.contains("Quay &amp; &lt;b&gt;") && own.contains(">50:10<") && own.contains(">Ada<"), "{own}");
        a.extra.insert(OFFICIAL.into(), serde_json::json!([10_000.0, 2990.0]));
        let text = page(&a, "Ada", Some("The Long Letter"), Units::Metric);
        assert!(text.contains(">49:50<") && text.contains("The Long Letter") && !text.contains("50:10"), "{text}");
    }
}
