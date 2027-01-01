// SPDX-License-Identifier: Apache-2.0
//! A route on one page: the map, the numbers and the turns, for a pocket, a wall or a website.

use super::private;
use crate::{
    atlas::Atlas,
    model::App,
    system,
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
    ways::{file_name, share_file, Saved},
};
use dioxus::prelude::*;
use paceborne_core::{geo::Bounds, units::Units};
use paceborne_map::{
    draw::Look,
    view::{Camera, Margin},
    Overlay, Tone, View,
};
use paceborne_words::{chosen, rsx, say};
use serde_json::json;
use std::fmt::Write as _;

/// The map in the pixels of a page. It fits on A4 and on US letter with the turns below.
const WIDE: f64 = 680.0;
const HIGH: f64 = 560.0;

const STYLE: &str = "@page{margin:14mm}body{margin:0 auto;max-width:45rem;padding:1rem;font:15px/1.45 system-ui,sans-serif;color:#171c23;background:#fff}\
@media print{body{padding:0}}h1{font-size:1.6rem;line-height:1.2;margin:0 0 .25rem}p{margin:0 0 1rem}svg{display:block;width:100%;height:auto}\
ol{list-style:none;margin:1rem 0 0;padding:0;columns:2 15rem;column-gap:2rem}li{display:flex;justify-content:space-between;gap:1rem;padding:.25rem 0;\
border-bottom:1px solid #d8d5ce;break-inside:avoid}b{font-variant-numeric:tabular-nums;white-space:nowrap}";

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The whole page. `map` is SVG that was made here.
fn page(route: &Saved, map: &str, units: Units) -> String {
    let name = escape(&route.course.name);
    let mut out = format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{name}</title><style>{STYLE}</style></head><body><h1>{name}</h1><p>{}",
        chosen().code(),
        units.distance_named(route.course.meters())
    );
    if let Some(up) = route.up {
        let _ = write!(out, "{}", say!(", {} up", units.height(up)));
    }
    let _ = write!(out, "</p>{map}");
    if !route.course.cues.is_empty() {
        out += "<ol>";
        for cue in &route.course.cues {
            let what = escape(&super::routes::phrase(cue, units));
            let _ = write!(out, "<li><span>{what}</span><b>{}</b></li>", units.distance_named(cue.dist));
        }
        out += "</ol>";
    }
    out + "</body></html>"
}

/// A page that was made here, with the button that prints it and what else can be done with it.
/// `name` is that of the file.
#[component]
pub(super) fn Printed(name: &'static str, text: String, children: Element) -> Element {
    let app = use_context::<App>();
    let page = text.clone();
    let print = move |_| {
        if !system::IS_PHONE {
            document::eval("const page = document.querySelector('.paper').contentWindow; page.focus(); page.print();");
            return;
        }
        let file = format!("{name}.html");
        if std::fs::write(system::share_dir().join(&file), &page).is_ok() {
            system::ask(json!({ "do": "print", "name": file }));
        } else {
            app.warn("The page could not be written. Is the storage full?");
        }
    };
    rsx! {
        div { class: "actions",
            button { class: "button lamp", onclick: print, "Print or save as PDF" }
            {children}
        }
        iframe { class: "paper tall", title: "The page", srcdoc: "{text}", "sandbox": "allow-same-origin allow-modals" }
    }
}

#[component]
pub fn PaperPage(id: String) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let units = app.profile.read().units;
    let route = use_hook(|| atlas.book.get(&id));
    let leave_out = use_signal(|| true);
    let zones = use_hook(|| private::zones(app));
    let hidden = route.as_ref().zip(zones.as_ref()).is_some_and(|(r, z)| private::touches(&r.line(), z));
    let of_route = route.clone();
    let made = use_resource(move || {
        let mut route = of_route.clone();
        if let Some(r) = route.as_mut().filter(|_| hidden && leave_out()) {
            match private::shown_route(&r.course, zones.as_deref().unwrap_or_default()) {
                Some(course) => (r.course, r.up) = (course, None),
                None => route = None,
            }
        }
        let shelf = atlas.shelf();
        async move {
            let route = route?;
            let work = move || {
                let line = route.line();
                let camera = Camera::fit(Bounds::of(line.iter().copied())?, WIDE, HIGH, Margin::all(40.0), 16.0);
                // Paper is white, whatever the screen is.
                let mut view = View::new(camera, Look { contours: None, ..Look::default() });
                (view.units, view.scale) = (units, true);
                let marks: Vec<_> = route.course.places.iter().map(|p| (p.pos, p.dist)).collect();
                view.overlays = vec![
                    Overlay::route(line.iter().copied(), Tone::Strong),
                    Overlay::Arrows { way: line.into() },
                    Overlay::Marks { way: marks.into() },
                ];
                let maps = shelf.maps();
                let (map, missing) = maps.svg(&maps.frame(&view));
                Some((page(&route, &map, units), missing.is_some()))
            };
            tokio::task::spawn_blocking(work).await.ok().flatten()
        }
    });
    let Some(route) = route else {
        return rsx! {
            Head { title: "Print" }
            Empty { icon: Icon::Route, title: "This route is gone", text: "It was deleted." }
        };
    };
    let name = route.course.name.clone();
    let save = move |_| {
        // The page on the screen is the old one while a new one is drawn.
        if !made.finished() || private::to_leave_out(app, true).is_none() {
            return;
        }
        if let Some((text, _)) = made.peek().iter().flatten().next() {
            share_file(app, &format!("{}.html", file_name(&name)), "text/html", text);
        }
    };
    let made = made.read();
    rsx! {
        Head { title: "Print", sub: route.course.name.clone() }
        if hidden {
            div { class: "rows", private::LeaveOut { hidden, on: leave_out } }
        }
        match &*made {
            None => rsx! { p { class: "muted", role: "status", "Drawing the map\u{2026}" } },
            Some(None) => rsx! { p { class: "muted", role: "status", "There is no way to draw. All of it may lie in your private places." } },
            Some(Some((text, gaps))) => rsx! {
                if *gaps { p { class: "muted", "Parts of the map are not on this device, so they are empty here." } }
                Printed { name: "route", text: text.clone(),
                    button { class: "button", onclick: save, "For a website" }
                }
                p { class: "fine", "For a website you get one file with everything in it. It loads nothing from elsewhere and fits into a frame of any size." }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::{geo::Pos, Sport};
    use paceborne_formats::course::{Course, Cue, Turn};

    #[test]
    fn a_page_has_the_turns_and_no_foreign_code() {
        let units = Units::Metric;
        let start = Pos::new(-48.9, -12.3);
        let places = (0..=10).map(|i| (start.moved(90.0, f64::from(i) * 100.0), None));
        let mut course = Course::new("Up & <script>down</script>", Sport::Run, places);
        course.add_place(Cue {
            pos: start.moved(90.0, 500.0),
            turn: Turn::Left,
            name: "Quay <b>".into(),
            ..Cue::default()
        });
        let text = page(&Saved::from_course(course, 0), "<svg></svg>", units);
        assert!(text.contains("<h1>Up &amp; &lt;script&gt;down&lt;/script&gt;</h1>") && !text.contains("<script"));
        assert!(
            text.contains("Quay &lt;b&gt;")
                && text.contains("<svg></svg>")
                && text.contains(&units.distance_named(500.0)),
            "{text}"
        );
    }
}
