// SPDX-License-Identifier: Apache-2.0
//! For the owner of the server: what people reported.

use super::{open, use_ask, view, Friends, Page};
use crate::{
    model::{ago, App},
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use dioxus::prelude::*;
use paceborne_social::*;
use paceborne_words::rsx;

#[component]
pub fn ReportsPage() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let got = use_ask(|| Reports {});
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) if all.is_empty() => {
            rsx! { Empty { icon: Icon::Check, title: "Nothing to do", text: "When somebody reports something, it stands here." } }
        }
        Ok(all) => rsx! { for r in all {
            {
                let (away, stay, page) = (r.id.clone(), r.id.clone(), match r.about {
                    About::Item => Some(Page::Item(r.target.clone())),
                    About::Person => Some(Page::Person(r.target.clone())),
                    About::Club => Some(Page::Club(r.target.clone())),
                    About::Segment => Some(Page::Segment(r.target.clone())),
                    About::Comment => None,
                });
                let kind = match r.about {
                    About::Item => "Something shared",
                    About::Comment => "A comment",
                    About::Person => "A person",
                    About::Club => "A club",
                    About::Segment => "A segment",
                };
                rsx! {
                    section { key: "{r.id}", class: "card form",
                        div { h2 { "{kind}" } p { class: "fine", "From {r.by.shown}, {ago(r.at_ms)}" } }
                        blockquote { "{r.shown}" }
                        p { class: "prose", "{r.text}" }
                        div { class: "chips",
                            if let Some(page) = page { button { class: "button small second", onclick: move |_| open(app, page.clone()), "Look at it" } }
                            button { class: "button small second", onclick: move |_| friends.send(Decide { id: stay.clone(), away: false }, "It stays."), "It is fine" }
                            button { class: "button small bad", onclick: move |_| friends.send(Decide { id: away.clone(), away: true }, "Done."), if r.about == About::Person { "Close the account" } else { "Hide it" } }
                        }
                    }
                }
            }
        } },
    };
    rsx! { Head { title: "Reports" } {list} }
}
