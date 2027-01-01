// SPDX-License-Identifier: Apache-2.0
//! Parts that several screens use.

use super::icons::{Glyph, Icon};
use crate::model::{App, Screen};
use dioxus::prelude::*;
use paceborne_words::rsx;

/// The top of a screen that was opened over another one.
#[component]
pub fn Head(title: String, #[props(default)] sub: String, children: Element) -> Element {
    let app = use_context::<App>();
    rsx! {
        header { class: "head",
            button { class: "icon-button", "aria-label": "Back", onclick: move |_| { app.back(); }, Glyph { icon: Icon::Back } }
            div { class: "head-text",
                h1 { "{title}" }
                if !sub.is_empty() { p { "{sub}" } }
            }
            div { class: "head-actions", {children} }
        }
    }
}

/// The top of a tab.
#[component]
pub fn TabHead(title: String, #[props(default)] sub: String) -> Element {
    let app = use_context::<App>();
    rsx! {
        header { class: "tab-head",
            div {
                if !sub.is_empty() { p { class: "over", "{sub}" } }
                h1 { "{title}" }
            }
            button { class: "icon-button narrow", "aria-label": "Settings", onclick: move |_| app.open(Screen::Settings), Glyph { icon: Icon::Settings } }
        }
    }
}

/// `1,640 ft` in its number and its unit.
fn apart(value: &str) -> Option<(&str, &str)> {
    let (number, unit) = value.rsplit_once(' ')?;
    let known = ["m", "ft", "km", "mi", "cm", "in", "kg", "lb"].contains(&unit);
    (known && number.ends_with(|c: char| c.is_ascii_digit())).then_some((number, unit))
}

/// A number with its name. A unit at the end of the value is shown as one.
#[component]
pub fn Stat(name: String, value: String, #[props(default)] unit: String) -> Element {
    let (value, unit) = match apart(&value).filter(|_| unit.is_empty()) {
        Some((number, unit)) => (number.to_string(), unit.to_string()),
        None => (value, unit),
    };
    rsx! {
        div { class: "stat",
            dt { "{name}" }
            dd {
                "{value}"
                if !unit.is_empty() { small { " {unit}" } }
            }
        }
    }
}

/// Paragraphs with `*slanted*` and `**heavy**` words, as in the texts of the story.
#[component]
pub fn Prose(text: String) -> Element {
    rsx! {
        div { class: "prose",
            for (i, part) in text.split("\n\n").enumerate() {
                p { key: "{i}",
                    for (n, piece) in part.split("**").enumerate() {
                        if n % 2 == 1 {
                            b { key: "{n}", "{piece}" }
                        } else {
                            for (m, word) in piece.split('*').enumerate() {
                                if m % 2 == 1 { em { key: "{n}-{m}", "{word}" } } else { span { key: "{n}-{m}", "{word}" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A row that opens something.
#[component]
pub fn Row(
    icon: Option<Icon>,
    title: String,
    #[props(default)] text: String,
    #[props(default)] value: String,
    #[props(default)] tone: String,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        button { class: "row", onclick: move |_| onclick.call(()),
            if let Some(icon) = icon {
                span { class: "badge {tone}", Glyph { icon, size: 22 } }
            }
            span { class: "row-text",
                b { "{title}" }
                if !text.is_empty() { span { "{text}" } }
            }
            if !value.is_empty() { span { class: "row-value", "{value}" } }
            Glyph { icon: Icon::Next, size: 18 }
        }
    }
}

#[component]
pub fn Switch(title: String, #[props(default)] text: String, on: bool, onchange: EventHandler<bool>) -> Element {
    rsx! {
        button { class: "row switch-row", role: "switch", "aria-checked": "{on}", onclick: move |_| onchange.call(!on),
            span { class: "row-text",
                b { "{title}" }
                if !text.is_empty() { span { "{text}" } }
            }
            span { class: if on { "switch on" } else { "switch" }, "aria-hidden": "true", i {} }
        }
    }
}

/// One of a few.
#[component]
pub fn Segments(label: String, options: Vec<String>, chosen: usize, onchange: EventHandler<usize>) -> Element {
    rsx! {
        div { class: "segments", role: "radiogroup", "aria-label": "{label}",
            for (i, option) in options.iter().enumerate() {
                button { key: "{option}", role: "radio", "aria-checked": "{i == chosen}", onclick: move |_| onchange.call(i), "{option}" }
            }
        }
    }
}

/// A number that goes up and down in steps.
#[component]
pub fn Stepper(label: String, text: String, onstep: EventHandler<i32>) -> Element {
    rsx! {
        div { class: "stepper", role: "group", "aria-label": "{label}",
            button { class: "round-button", "aria-label": "Less", onclick: move |_| onstep.call(-1), Glyph { icon: Icon::Minus, size: 22 } }
            output { "aria-live": "polite", "{text}" }
            button { class: "round-button", "aria-label": "More", onclick: move |_| onstep.call(1), Glyph { icon: Icon::Plus, size: 22 } }
        }
    }
}

/// A sheet over the screen. A press outside or Escape closes it.
#[component]
pub fn Sheet(title: String, onclose: EventHandler<()>, children: Element) -> Element {
    rsx! {
        div { class: "shade", onclick: move |_| onclose.call(()),
            div {
                class: "sheet",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": "{title}",
                tabindex: "-1",
                onmounted: move |e| async move { let _ = e.set_focus(true).await; },
                onclick: move |e| e.stop_propagation(),
                onkeydown: move |e| if e.key() == Key::Escape { e.stop_propagation(); onclose.call(()) },
                h2 { "{title}" }
                {children}
            }
        }
    }
}

#[component]
pub fn Empty(icon: Icon, title: String, text: String, children: Element) -> Element {
    rsx! {
        div { class: "empty",
            span { class: "empty-icon", Glyph { icon, size: 32 } }
            h2 { "{title}" }
            p { "{text}" }
            {children}
        }
    }
}

/// A part of a whole as an arc.
#[component]
pub fn Ring(
    part: f64,
    #[props(default = 148)] size: u32,
    #[props(default)] tone: String,
    children: Element,
) -> Element {
    // Three quarters of a circle, open at the bottom.
    const LENGTH: f64 = 2.0 * std::f64::consts::PI * 44.0;
    let all = LENGTH * 0.78;
    let done = all * part.clamp(0.0, 1.0);
    rsx! {
        div { class: "ring {tone}", style: "width:{f64::from(size) / 16.0}rem",
            svg { view_box: "0 0 100 100", "aria-hidden": "true",
                circle { class: "ring-track", cx: "50", cy: "50", r: "44", stroke_dasharray: "{all:.1} {LENGTH:.1}" }
                if done > 0.5 {
                    circle { class: "ring-done", cx: "50", cy: "50", r: "44", stroke_dasharray: "{done:.1} {LENGTH:.1}" }
                }
            }
            div { class: "ring-text", {children} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_at_the_end_is_found() {
        assert_eq!(apart("1,640 ft"), Some(("1,640", "ft")));
        assert_eq!(apart("12.34 km"), Some(("12.34", "km")));
        assert_eq!(apart("12:34"), None);
        assert_eq!(apart("Held 5 kg or more"), None);
    }
}
