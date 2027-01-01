// SPDX-License-Identifier: Apache-2.0
//! Fitness, records, race times, zones, the training log and plans.

pub mod advice;
mod ask;
mod compare;
pub mod curves;
mod explain;
pub mod extra;
pub mod find;
mod fitness;
pub mod found;
pub mod home;
mod log;
pub mod parts;
mod plan;
pub mod races;
mod records;
pub mod repeats;
pub mod session;
pub mod state;
mod vo2;
mod zones;

use dioxus::prelude::*;
use paceborne_train::plan::Aim;
use paceborne_words::rsx;
pub use {
    ask::Drawn,
    plan::begin_earlier,
    state::{provide, Training},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    Fitness,
    Records,
    Races,
    Vo2,
    Zones,
    Log,
    Find,
    Ask,
    /// The plan, or the choice of one.
    Plan,
    /// Settings for a new plan.
    New(Aim),
    Session(u32),
    /// How something is worked out; without a key all of it.
    Explain(Option<String>),
}

impl Page {
    pub fn name(&self) -> &'static str {
        match self {
            Page::Fitness => "Fitness and form",
            Page::Records => "Records",
            Page::Races => "Race times",
            Page::Vo2 => "VO₂ max",
            Page::Zones => "Zones",
            Page::Log => "Training log",
            Page::Find => "Find an activity",
            Page::Ask => "Ask about your data",
            Page::Plan => "Training plan",
            Page::New(aim) => aim.name(),
            Page::Session(_) => "Session",
            Page::Explain(_) => "How this is worked out",
        }
    }

    pub fn from_name(name: &str) -> Option<Page> {
        Some(match name {
            "fitness" => Page::Fitness,
            "records" => Page::Records,
            "races" => Page::Races,
            "vo2" => Page::Vo2,
            "zones" => Page::Zones,
            "log" => Page::Log,
            "find" => Page::Find,
            "ask" => Page::Ask,
            "plan" => Page::Plan,
            "explain" => Page::Explain(None),
            _ => {
                let (kind, rest) = name.split_once(':')?;
                match kind {
                    "new" => Page::New(serde_json::from_value(rest.into()).ok()?),
                    "session" => Page::Session(rest.parse().ok()?),
                    "explain" => Page::Explain(Some(paceborne_train::explain::topic(rest)?.key.into())),
                    _ => return None,
                }
            }
        })
    }
}

#[component]
pub fn TrainingPage(page: Page) -> Element {
    match page {
        Page::Fitness => rsx! { fitness::Fitness {} },
        Page::Records => rsx! { records::RecordsPage {} },
        Page::Races => rsx! { races::Races {} },
        Page::Vo2 => rsx! { vo2::Vo2 {} },
        Page::Zones => rsx! { zones::ZonesPage {} },
        Page::Log => rsx! { log::Log {} },
        Page::Find => rsx! { find::Find {} },
        Page::Ask => rsx! { ask::Ask {} },
        Page::Plan => rsx! { plan::PlanPage {} },
        Page::New(aim) => rsx! { plan::New { aim } },
        Page::Session(id) => rsx! { session::SessionPage { id } },
        Page::Explain(key) => rsx! { explain::Explain { topic: key } },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_have_names_for_the_command_line() {
        assert_eq!(Page::from_name("new:half"), Some(Page::New(Aim::Half)));
        assert_eq!(Page::from_name("session:12"), Some(Page::Session(12)));
        assert_eq!(Page::from_name("explain:fitness"), Some(Page::Explain(Some("fitness".into()))));
        for name in ["", "new:moon", "session:x", "explain:nothing"] {
            assert_eq!(Page::from_name(name), None, "{name}");
        }
    }
}
