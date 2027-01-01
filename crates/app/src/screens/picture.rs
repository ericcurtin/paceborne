// SPDX-License-Identifier: Apache-2.0
//! A picture of an activity to send to others.

use super::private;
use crate::{
    model::{local, App},
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Segments, Switch},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;
use paceborne_core::{geo::Pos, sport::Rate, units::clock, Activity, Point};
use paceborne_report::card::{Card, Ground, Shape, Value};

/// Lays the drawing over the photo, if there is one, and hands the picture over in base64.
const PAINT: &str = "
const load = async src => { const i = new Image(); i.src = src; await i.decode(); return i; };
try {
    const c = document.createElement('canvas');
    c.width = WIDE; c.height = HIGH;
    const d = c.getContext('2d');
    if (PHOTO) {
        const p = await load(PHOTO), by = Math.max(WIDE / p.naturalWidth, HIGH / p.naturalHeight);
        const w = p.naturalWidth * by, h = p.naturalHeight * by;
        d.drawImage(p, (WIDE - w) / 2, (HIGH - h) / 2, w, h);
    }
    d.drawImage(await load(DRAWING), 0, 0, WIDE, HIGH);
    dioxus.send(c.toDataURL(PHOTO ? 'image/jpeg' : 'image/png', 0.92).split(',')[1]);
} catch (_) { dioxus.send(null); }
";

pub const SHAPES: [(Shape, &str); 3] = [(Shape::Post, "Post"), (Shape::Tall, "Full height"), (Shape::Wide, "Wide")];

pub fn frame(shape: Shape) -> &'static str {
    match shape {
        Shape::Post => "card-picture",
        Shape::Tall => "card-picture tall",
        Shape::Wide => "card-picture broad",
    }
}

/// What can be on it, with what is on it at first. The heart is a matter for each to decide.
fn values(app: App, a: &Activity) -> Vec<(Value, bool)> {
    let units = app.profile.read().units;
    let s = &a.summary;
    let mut out = Vec::new();
    let mut add = |name: &str, text: String, unit: &str, on: bool| {
        out.push((Value { name: name.into(), text, unit: unit.into() }, on));
    };
    let far = s.meters > 10.0;
    if far {
        add("Distance", units.distance(s.meters), units.long_name(), true);
    }
    add("Time", clock(s.moving_s), "", true);
    if far && a.sport.rate() != Rate::None && s.avg_speed.is_some() {
        add(
            if a.sport.rate() == Rate::Speed { "Speed" } else { "Pace" },
            units.rate(a.sport, s.avg_speed),
            units.rate_name(a.sport),
            true,
        );
    }
    if let Some(up) = s.ascent.filter(|u| *u >= 10.0) {
        let text = units.height(up);
        let (number, unit) = text.rsplit_once(' ').unwrap_or((&text, ""));
        add("Climbed", number.into(), unit, true);
    }
    if let Some(h) = s.avg_heart {
        add("Heart rate", format!("{h:.0}"), "bpm", false);
    }
    if let Some(k) = s.kcal {
        add("Energy", format!("{k:.0}"), "kcal", false);
    }
    out
}

/// The way in pieces, with a gap where something was left out.
pub fn pieces(points: &[Point]) -> Vec<Vec<Pos>> {
    let mut out: Vec<Vec<Pos>> = vec![Vec::new()];
    for p in points {
        match (p.pos, out.last_mut()) {
            (Some(pos), Some(last)) if last.last().is_none_or(|l| l.distance(pos) < 500.0) => last.push(pos),
            (Some(pos), _) => out.push(vec![pos]),
            _ => {}
        }
    }
    out
}

#[component]
pub fn Picture(id: String) -> Element {
    let app = use_context::<App>();
    let mut ground = use_signal(|| 0usize);
    let mut shape = use_signal(Shape::default);
    let mut way = use_signal(|| true);
    let mut busy = use_signal(|| false);
    let mut flipped = use_signal(Vec::<String>::new);
    let photos = use_hook(|| app.store().borrow().photos(&id).unwrap_or_default());
    let mut photo = use_signal(|| 0usize);
    let key = id.clone();
    let shown = use_memo(move || {
        let activity = app.activity(&key)?;
        let points = app.store().borrow().points(&key).unwrap_or_default();
        private::shown(&activity, &points, &private::zones(app)?)
    });
    let shown = shown.read();
    let Some((a, points)) = shown.as_ref() else {
        return rsx! {
            Head { title: "Picture" }
            Empty { icon: Icon::Info, title: "Nothing to show", text: "This activity is gone, or all of it lies in your private places." }
        };
    };
    let all = values(app, a);
    let on = |v: &(Value, bool)| v.1 != flipped.read().contains(&v.0.name);
    let grounds = [Ground::Dark, Ground::Light, Ground::Clear, Ground::Photo];
    let mut names = vec!["Dark".to_string(), "Light".into(), "Clear".into()];
    if !photos.is_empty() {
        names.push("Photo".into());
    }
    let lines = if way() { pieces(points) } else { Vec::new() };
    let has_way = points.iter().filter(|p| p.pos.is_some()).nth(1).is_some();
    let card = Card {
        title: a.title(),
        sub: local(a.start_ms, a.offset_min).format("%-d %B %Y").to_string(),
        values: all.iter().filter(|v| on(v)).map(|v| v.0.clone()).collect(),
        way: lines,
        ground: grounds[ground()],
        shape: shape(),
        ..Card::default()
    };
    let drawing = format!("data:image/svg+xml;base64,{}", STANDARD.encode(card.svg()));
    let below = photos
        .get(photo())
        .filter(|_| card.ground == Ground::Photo)
        .and_then(|p| app.store().borrow().photo(&p.id).ok().flatten());
    let below = below.map(|data| format!("data:image/jpeg;base64,{}", STANDARD.encode(data)));
    let (wide, high) = card.shape.size();
    let paint = {
        let (drawing, below, id) = (drawing.clone(), below.clone(), a.id.clone());
        move |_| {
            let script = PAINT
                .replace("WIDE", &wide.to_string())
                .replace("HIGH", &high.to_string())
                .replace("DRAWING", &serde_json::json!(drawing).to_string())
                .replace("PHOTO", &serde_json::json!(below).to_string());
            let (kind, media) = if below.is_some() { ("jpg", "image/jpeg") } else { ("png", "image/png") };
            let name = format!(
                "paceborne-{}.{kind}",
                id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect::<String>()
            );
            busy.set(true);
            spawn(async move {
                let made = document::eval(&script).recv::<Option<String>>().await.ok().flatten();
                busy.set(false);
                let data = made.and_then(|m| STANDARD.decode(m).ok());
                if !data.is_some_and(|d| std::fs::write(system::share_dir().join(&name), d).is_ok()) {
                    return app.warn("The picture could not be made.");
                }
                let what = if system::IS_PHONE { "share" } else { "save" };
                system::ask(serde_json::json!({ "do": what, "name": name, "type": media }));
            });
        }
    };
    rsx! {
        Head { title: "Picture", sub: "To send to others or to keep" }
        div { class: "columns",
            div { class: "{frame(shape())}",
                if let Some(photo) = below { img { class: "below", src: "{photo}", alt: "" } }
                img { src: "{drawing}", alt: "{card.title}, {card.sub}" }
            }
            div {
                section { class: "card form",
                    div { class: "field", span { "Background" }
                        Segments { label: "Background", options: names, chosen: ground(), onchange: move |i: usize| ground.set(i) }
                    }
                    if card.ground == Ground::Photo && photos.len() > 1 {
                        div { class: "photos",
                            for (i, p) in photos.iter().enumerate() {
                                button { key: "{p.id}", "aria-label": "Photo {i + 1}", "aria-pressed": "{photo() == i}", onclick: move |_| photo.set(i),
                                    img { src: "data:image/jpeg;base64,{STANDARD.encode(&p.small)}", alt: "" }
                                    span { "{i + 1}" }
                                }
                            }
                        }
                    }
                    div { class: "field", span { "Size" }
                        Segments { label: "Size", options: SHAPES.map(|s| s.1.into()).to_vec(), chosen: SHAPES.iter().position(|s| s.0 == shape()).unwrap_or(0), onchange: move |i: usize| shape.set(SHAPES[i].0) }
                    }
                }
                div { class: "rows",
                    if has_way { Switch { title: "Shape of the way", text: "Without a map, and without your private places", on: way(), onchange: move |on| way.set(on) } }
                    for v in &all {
                        Switch { key: "{v.0.name}", title: v.0.name.clone(), text: format!("{} {}", v.0.text, v.0.unit), on: on(v), onchange: {
                            let name = v.0.name.clone();
                            move |_| flipped.with_mut(|f| if f.contains(&name) { f.retain(|n| *n != name) } else { f.push(name.clone()) })
                        } }
                    }
                }
            }
        }
        div { class: "dock",
            button { class: "button full", disabled: busy(), onclick: paint, if busy() { "One moment\u{2026}" } else if system::IS_PHONE { "Send the picture" } else { "Save the picture" } }
        }
    }
}
