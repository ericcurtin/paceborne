// SPDX-License-Identifier: Apache-2.0
//! Photos of the body. They stay on this device, and covered until somebody wants to see them.

use super::weight_text;
use crate::{
    model::{local, App},
    screens::{
        daily::data::Daily,
        photos::{keep_body, Large},
    },
    system,
    ui::{
        icons::{Glyph, Icon},
        pictures,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::{Days, Local, NaiveDate};
use dioxus::prelude::*;
use paceborne_health::Numbers;
use paceborne_store::{Photo, BODY};
use paceborne_words::{rsx, say, Dated};

fn day_of(photo: &Photo) -> Option<NaiveDate> {
    photo.taken_ms.map(|t| local(t, offset_min()).date_naive())
}

fn offset_min() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}

/// The weight on that day, or else the nearest one of the three days before and after.
fn weight_near(weights: &Numbers, day: NaiveDate) -> Option<f64> {
    let (from, to) = (day - Days::new(3), day + Days::new(3));
    weights.range(from..=to).min_by_key(|(d, _)| (**d - day).num_days().abs()).map(|(_, kg)| *kg)
}

#[component]
pub fn Looks(weights: Numbers) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let read = move || app.store().borrow().photos(BODY).unwrap_or_default();
    let mut photos = use_signal(read);
    let mut open = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut large = use_signal(|| None::<Photo>);
    let mut pair = use_signal(|| None::<(String, String)>);
    let add = move |camera: bool| {
        spawn(async move {
            let day = *daily.day.peek();
            let chosen = pictures::choose(camera).await;
            busy.set(true);
            let mut failed = 0;
            for picture in chosen {
                let kept = match picture {
                    Some(p) => keep_body(app, &p, day).await,
                    None => None,
                };
                failed += usize::from(kept.is_none());
            }
            busy.set(false);
            photos.set(read());
            match failed {
                0 => open.set(true),
                1 => app.warn("One picture could not be read."),
                n => app.warn(say!("{n} pictures could not be read.")),
            }
        });
    };
    let list = photos.read();
    let label = |p: &Photo| {
        let day = day_of(p).map_or("No date".into(), |d| d.said("%-d %B %Y"));
        if p.text.is_empty() {
            day
        } else {
            format!("{day}, {}", p.text)
        }
    };
    let chosen = pair.read().clone().or_else(|| Some((list.first()?.id.clone(), list.last()?.id.clone())));
    let sides = chosen.map(|(a, b)| [a, b]).unwrap_or_default();
    rsx! {
        section { class: "card form",
            h2 { "Photos" }
            p { class: "fine", "They stay on this device, without the place where they were taken, and are in your backups. Nobody else gets them." }
            if !list.is_empty() {
                button { class: "button small second", "aria-expanded": open(), onclick: move |_| open.toggle(),
                    Glyph { icon: Icon::Lock, size: 18 }
                    if open() { "Cover them" } else if list.len() == 1 { "Show the photo" } else { "Show {list.len()} photos" }
                }
            }
            if open() && !list.is_empty() {
                if list.len() > 1 {
                    div { class: "compare",
                        for (i, id) in sides.iter().enumerate() {
                            if let Some(p) = list.iter().find(|p| p.id == *id) {
                                figure { key: "{i}",
                                    Side { id: p.id.clone(), text: label(p) }
                                    figcaption {
                                        select { "aria-label": if i == 0 { "Photo on the left" } else { "Photo on the right" },
                                            onchange: { let sides = sides.clone(); move |e: Event<FormData>| {
                                                let mut now = sides.clone();
                                                now[i] = e.value();
                                                let [a, b] = now;
                                                pair.set(Some((a, b)));
                                            } },
                                            for q in list.iter() { option { key: "{q.id}", value: "{q.id}", selected: q.id == *id, "{label(q)}" } }
                                        }
                                        if let Some(kg) = day_of(p).and_then(|d| weight_near(&weights, d)) { span { "{weight_text(kg, app.profile.read().scales(false))}" } }
                                    }
                                }
                            }
                        }
                    }
                }
                div { class: "photos",
                    for p in list.iter() {
                        button { key: "{p.id}", "aria-label": "Photo of {label(p)}", onclick: { let p = p.clone(); move |_| large.set(Some(p.clone())) },
                            img { src: "data:image/jpeg;base64,{STANDARD.encode(&p.small)}", alt: "" }
                            if let Some(d) = day_of(p) { span { {d.said("%-d %b %y")} } }
                        }
                    }
                }
            }
            div { class: "actions",
                if system::IS_ANDROID { button { class: "button small second", disabled: busy(), onclick: move |_| add(true), "Take a photo" } }
                button { class: "button small second", disabled: busy(), onclick: move |_| add(false), if busy() { "One moment\u{2026}" } else { "Add photos" } }
            }
        }
        if let Some(photo) = large.read().clone() {
            Large { key: "{photo.id}", photo, offset_min: offset_min(), onclose: move |()| {
                large.set(None);
                pair.set(None);
                photos.set(read());
            } }
        }
    }
}

#[component]
fn Side(id: String, text: String) -> Element {
    let app = use_context::<App>();
    let data = use_memo(use_reactive!(
        |id| STANDARD.encode(app.store().borrow().photo(&id).ok().flatten().unwrap_or_default())
    ));
    rsx! { img { src: "data:image/jpeg;base64,{data}", alt: "{text}" } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_weight_counts() {
        let day = |d| NaiveDate::from_ymd_opt(2026, 5, d).unwrap();
        let weights = Numbers::from([(day(1), 80.0), (day(9), 79.0), (day(12), 78.0)]);
        assert_eq!(weight_near(&weights, day(10)), Some(79.0));
        assert_eq!(weight_near(&weights, day(5)), None);
        assert_eq!(weight_near(&weights, day(4)), Some(80.0));
    }
}
