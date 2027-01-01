// SPDX-License-Identifier: Apache-2.0
//! An event as a sheet: a picture to send round, and a page for the wall.

use super::{use_ask, view};
use crate::{
    atlas::Atlas,
    model::{local, App},
    screens::{
        paper::{escape, Printed},
        picture::{frame, map, paint, SHAPES},
    },
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Segments},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;
use paceborne_core::{units::duration, Units};
use paceborne_report::card::{Card, Ground, Shape, Value};
use paceborne_social::{Event, Events, Seen};
use paceborne_words::{chosen, meant, rsx, say, t, value, Dated};
use std::fmt::Write as _;

const STYLE: &str = "@page{margin:14mm}body{margin:0 auto;max-width:45rem;padding:1rem;font:17px/1.5 system-ui,sans-serif;color:#171c23;background:#fff}\
@media print{body{padding:0}}h1{font-size:2.6rem;line-height:1.1;margin:0 0 .5rem;overflow-wrap:anywhere}p{margin:0 0 1rem;white-space:pre-line;overflow-wrap:anywhere}\
.when{font-size:1.5rem;font-weight:600;margin-bottom:.25rem}.map svg{display:block;width:100%;height:auto;border-radius:8px}ul{margin:0 0 1rem;padding-left:1.2rem}\
h2{font-size:1.1rem;margin:1.25rem 0 .25rem}.small{font-size:.9rem;color:#4b5560;margin-top:1.5rem}\
@media print{body{max-width:none;font-size:15pt}h1{font-size:40pt}.when{font-size:24pt}.map{margin:8mm 0}.map svg{max-height:14cm}}";

/// How often it comes again, in words, or nothing.
fn again(e: &Event) -> Option<String> {
    Some(match e.every_days? {
        1 => "Every day".into(),
        7 => "Every week".into(),
        d => say!("Every {d} days"),
    })
}

fn card(e: &Event, units: Units, ground: Ground, shape: Shape) -> Card {
    let at = local(e.at_ms, e.offset_min);
    let mut values = vec![
        Value { name: at.said("%A"), text: at.said("%-d %b"), ..Value::default() },
        Value { name: "Begins at".into(), text: at.format("%H:%M").to_string(), ..Value::default() },
    ];
    if let Some(m) = e.meters {
        values.push(Value { name: "Distance".into(), text: units.distance(m), unit: units.long_name().into() });
    }
    values.push(Value { name: "Takes about".into(), text: duration(f64::from(e.minutes) * 60.0), ..Value::default() });
    let way = if e.way.len() > 1 { vec![e.way.clone()] } else { Vec::new() };
    Card { title: e.title.clone(), sub: e.place.clone(), values, way, ground, shape, ..Card::default() }
}

/// The page for a wall. `map` is SVG that was made here.
fn page(e: &Event, map: Option<&str>, link: Option<&str>, units: Units) -> String {
    let title = escape(&e.title);
    let mut out = format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>{title}</title><style>{STYLE}</style></head><body><h1>{title}</h1><p class=\"when\">{}</p><p>",
        chosen().code(),
        local(e.at_ms, e.offset_min).said("%A, %-d %B %Y, %H:%M")
    );
    let mut facts: Vec<String> = vec![value(e.sport.name()).into()];
    facts.extend(e.meters.map(|m| units.distance_named(m)));
    facts.push(say!("about {}", duration(f64::from(e.minutes) * 60.0)));
    facts.extend(again(e).map(|a| value(&a).to_lowercase()));
    if !e.place.is_empty() {
        let _ = writeln!(out, "<b>{}</b>", escape(&e.place));
    }
    let _ = write!(out, "{}</p>", escape(&facts.join(", ")));
    if let Some(map) = map {
        let _ = write!(out, "<div class=\"map\">{map}</div>");
    }
    if e.groups.len() > 1 {
        let _ = write!(out, "<h2>{}</h2><ul>", t("Groups"));
        for group in &e.groups {
            let _ = write!(out, "<li>{}</li>", escape(group));
        }
        out += "</ul>";
    }
    if !e.text.is_empty() {
        let _ = write!(out, "<h2>{}</h2><p>{}</p>", t("More about it"), escape(&e.text));
    }
    let _ = write!(out, "<p class=\"small\">{}", escape(&say!("From {}", e.by.shown)));
    if let Some(link) = link {
        let _ = write!(out, "\n{}", escape(&say!("Say that you come, or put it in your calendar: {link}")));
    }
    out + "</p></body></html>"
}

#[component]
pub fn EventSheet(id: String) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<super::Friends>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let mut ground = use_signal(|| 1usize);
    let mut shape = use_signal(Shape::default);
    let busy = use_signal(|| false);
    let got = use_ask(|| Events { near: None });
    let of = id.clone();
    let event = use_memo(move || got.read().as_ref()?.as_ref().ok()?.iter().find(|e| e.id == of).cloned());
    let plain = use_memo(move || {
        let ground = if ground() == 0 { Ground::Dark } else { Ground::Light };
        Some(card(event.read().as_ref()?, units, ground, shape()))
    });
    let made = use_resource(move || {
        let (card, pos, shelf) = (plain(), event.read().as_ref().and_then(|e| e.pos), atlas.shelf());
        async move {
            let card = card?;
            tokio::task::spawn_blocking(move || {
                let map = map(&card, pos, &shelf.maps(), units);
                (card, map)
            })
            .await
            .ok()
        }
    });
    if let Err(wait) = view(got) {
        return rsx! { Head { title: "Event sheet" } {wait} };
    }
    let (Some(e), Some(mut card)) = (event(), plain()) else {
        return rsx! {
            Head { title: "Event sheet" }
            Empty { icon: Icon::Clock, title: "Nothing to show", text: "This event is over, or not for you." }
        };
    };
    let mut wait = true;
    let mut gaps = false;
    if let Some(Some((of, map))) = made.read().as_ref() {
        if *of == card {
            wait = false;
            card.map = map.as_ref().map(|m| m.0.clone());
            gaps = map.as_ref().is_some_and(|m| m.1);
        }
    }
    let link = (e.seen == Seen::All).then(|| format!("{}/event/{}", friends.kept.read().address, e.id));
    let drawing = format!("data:image/svg+xml;base64,{}", STANDARD.encode(card.svg()));
    let send = {
        let (drawing, size) = (drawing.clone(), card.shape.size());
        move |_| paint(app, drawing.clone(), None, size, "paceborne-event".into(), busy)
    };
    rsx! {
        Head { title: "Event sheet", sub: e.title.clone() }
        div { class: "columns",
            div {
                div { class: "{frame(shape())}",
                    if wait { p { class: "drawing", role: "status", "Drawing the map\u{2026}" } }
                    img { src: "{drawing}", alt: "{card.title}, {card.sub}" }
                }
                Segments { label: "Background", options: vec!["Dark".into(), meant("Light (colours)").into()], chosen: ground(), onchange: move |i| ground.set(i) }
                Segments { label: "Size", options: SHAPES.map(|s| s.1.into()).to_vec(), chosen: SHAPES.iter().position(|s| s.0 == shape()).unwrap_or(0), onchange: move |i: usize| shape.set(SHAPES[i].0) }
                if gaps { p { class: "muted", "Parts of the map are not on this device, so they are empty here." } }
                button { class: "button full", disabled: busy() || wait, onclick: send, if busy() { "One moment\u{2026}" } else if system::IS_PHONE { "Send the picture" } else { "Save the picture" } }
            }
            div {
                div { class: "section-head", h2 { "For a wall" } }
                if !wait { Printed { name: "event", text: page(&e, card.map.as_deref(), link.as_deref(), units) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_says_when_and_where_and_has_no_foreign_code() {
        let e = Event {
            title: "Long <run>".into(),
            place: "Gate & bridge".into(),
            at_ms: 1_788_892_200_000,
            minutes: 90,
            meters: Some(15_000.0),
            every_days: Some(7),
            groups: vec!["Easy".into(), "Fast <b>".into()],
            ..Event::default()
        };
        let text = page(&e, Some("<svg></svg>"), Some("https://example.org/event/1"), Units::Metric);
        assert!(text.contains("<h1>Long &lt;run&gt;</h1>") && text.contains("<b>Gate &amp; bridge</b>"), "{text}");
        assert!(text.contains("Fast &lt;b&gt;") && text.contains("every week") && text.contains("event/1"), "{text}");
        let card = card(&e, Units::Metric, Ground::Light, Shape::Post);
        assert_eq!((card.values.len(), card.values[2].text.as_str()), (4, Units::Metric.distance(15_000.0).as_str()));
    }
}
