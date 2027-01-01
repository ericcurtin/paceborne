// SPDX-License-Identifier: Apache-2.0
//! A picture of an activity to send to others.

use super::private;
use crate::{
    atlas::Atlas,
    model::{local, App},
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head, Segments, Switch},
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;
use paceborne_core::{
    geo::{Bounds, Pos},
    sport::Rate,
    units::{clock, count},
    Activity, Point, Units,
};
use paceborne_map::{
    draw::Look,
    style::Theme,
    view::{Camera, Margin},
    Maps, Overlay, Tone, View,
};
use paceborne_report::card::{Card, Ground, Shape, Value, MAP_SCALE};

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
        add("Energy", count(k.round() as i64), "kcal", false);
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

/// Makes the picture, `size` pixels wide and high, and offers it to other apps, or saves it on a computer.
/// The drawing and the photo are addresses that hold the data.
pub fn paint(
    app: App,
    drawing: String,
    photo: Option<String>,
    (wide, high): (u32, u32),
    name: String,
    mut busy: Signal<bool>,
) {
    let script = PAINT
        .replace("WIDE", &wide.to_string())
        .replace("HIGH", &high.to_string())
        .replace("DRAWING", &serde_json::json!(drawing).to_string())
        .replace("PHOTO", &serde_json::json!(photo).to_string());
    let (kind, media) = if photo.is_some() { ("jpg", "image/jpeg") } else { ("png", "image/png") };
    let name = format!("{name}.{kind}");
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

const GROUNDS: [Ground; 4] = [Ground::Dark, Ground::Light, Ground::Clear, Ground::Photo];
/// Choices of what is shown of the way. The first is its shape.
const MAP: usize = 1;
const NO_WAY: usize = 2;

/// The map with the way of the card and a place, and whether parts of it are missing.
pub fn map(card: &Card, pin: Option<Pos>, maps: &Maps, units: Units) -> Option<(String, bool)> {
    let (_, _, wide, high) = card.room();
    let area = Bounds::of(card.way.iter().flatten().copied().chain(pin))?;
    let camera = Camera::fit(area, wide / MAP_SCALE, high.max(200.0) / MAP_SCALE, Margin::all(32.0), 16.0);
    let theme = if card.ground == Ground::Light { Theme::Light } else { Theme::Dark };
    let mut view = View::new(camera, Look { theme, side: 1024, contours: None, ..Look::default() });
    view.units = units;
    view.overlays = card.way.iter().map(|piece| Overlay::route(piece.iter().copied(), Tone::Strong)).collect();
    view.overlays.extend(pin.map(|pos| Overlay::Pin { pos, text: String::new() }));
    let (map, missing) = maps.svg(&maps.frame(&view));
    Some((map, missing.is_some()))
}

#[component]
pub fn Picture(id: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let mut ground = use_signal(|| 0usize);
    let mut shape = use_signal(Shape::default);
    let mut way = use_signal(|| 0usize);
    let busy = use_signal(|| false);
    let mut flipped = use_signal(Vec::<String>::new);
    let photos = use_hook(|| app.store().borrow().photos(&id).unwrap_or_default());
    let mut photo = use_signal(|| 0usize);
    let key = id.clone();
    let shown = use_memo(move || {
        let activity = app.activity(&key)?;
        let points = app.store().borrow().points(&key).unwrap_or_default();
        private::shown(&activity, &points, &private::zones(app)?)
    });
    // All of the picture but the map, which takes a moment.
    let plain = use_memo(move || {
        let shown = shown.read();
        let (a, points) = shown.as_ref()?;
        let on = |v: &(Value, bool)| v.1 != flipped.read().contains(&v.0.name);
        Some(Card {
            title: a.title(),
            sub: local(a.start_ms, a.offset_min).format("%-d %B %Y").to_string(),
            values: values(app, a).into_iter().filter(on).map(|v| v.0).collect(),
            way: if way() == NO_WAY { Vec::new() } else { pieces(points) },
            map: None,
            ground: GROUNDS[ground()],
            shape: shape(),
            ..Card::default()
        })
    });
    let made = use_resource(move || {
        let card = plain().filter(|c| way() == MAP && !c.way.is_empty());
        let (shelf, units) = (atlas.shelf(), app.profile.peek().units);
        async move {
            let card = card?;
            let work = move || {
                let (map, gaps) = map(&card, None, &shelf.maps(), units)?;
                Some((card, map, gaps))
            };
            tokio::task::spawn_blocking(work).await.ok().flatten()
        }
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
    let mut names = vec!["Dark".to_string(), "Light".into(), "Clear".into()];
    if !photos.is_empty() {
        names.push("Photo".into());
    }
    let has_way = points.iter().filter(|p| p.pos.is_some()).nth(1).is_some();
    let Some(mut card) = plain() else { return rsx! {} };
    let mut wait = way() == MAP;
    let mut gaps = false;
    if let Some(Some((of, map, missing))) = made.read().as_ref().filter(|_| wait) {
        if *of == card {
            (wait, gaps) = (false, *missing);
            card.map = Some(map.clone());
        }
    }
    let drawing = format!("data:image/svg+xml;base64,{}", STANDARD.encode(card.svg()));
    let below = photos
        .get(photo())
        .filter(|_| card.ground == Ground::Photo)
        .and_then(|p| app.store().borrow().photo(&p.id).ok().flatten());
    let below = below.map(|data| format!("data:image/jpeg;base64,{}", STANDARD.encode(data)));
    let size = card.shape.size();
    let send = {
        let (drawing, below, id) = (drawing.clone(), below.clone(), a.id.clone());
        move |_| {
            let name = format!(
                "paceborne-{}",
                id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect::<String>()
            );
            paint(app, drawing.clone(), below.clone(), size, name, busy);
        }
    };
    rsx! {
        Head { title: "Picture", sub: "To send to others or to keep" }
        div { class: "columns",
            div { class: "{frame(shape())}",
                if wait { p { class: "drawing", role: "status", "Drawing the map\u{2026}" } }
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
                if has_way {
                    div { class: "card form",
                        div { class: "field", span { "Way" }
                            Segments { label: "Way", options: vec!["Shape".into(), "Map".into(), "None".into()], chosen: way(), onchange: move |i| way.set(i) }
                        }
                        p { class: "muted", match way() {
                            MAP => "The map says where it was. Your private places are left out of the way.",
                            NO_WAY => "Only the name and the values.",
                            _ => "Without a map, and without your private places.",
                        } }
                        if gaps { p { class: "muted", "Parts of the map are not on this device, so they are empty here." } }
                    }
                }
                div { class: "rows",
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
            button { class: "button full", disabled: busy() || wait, onclick: send, if busy() { "One moment\u{2026}" } else if system::IS_PHONE { "Send the picture" } else { "Save the picture" } }
        }
    }
}
