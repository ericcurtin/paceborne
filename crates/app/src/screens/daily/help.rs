// SPDX-License-Identifier: Apache-2.0
//! Answers about the app, with a search. Each one opens the page that it is about.

use super::{open, parts::Typed, Page};
use crate::{
    model::{App, Screen},
    screens::training,
    ui::{
        icons::Icon,
        parts::{Empty, Head},
    },
};
use dioxus::prelude::*;
use paceborne_words::rsx;

struct Answer {
    question: &'static str,
    text: &'static str,
    /// Other words that somebody may look for.
    words: &'static str,
    /// The page by its name, and what its button says.
    to: Option<(&'static str, &'static str)>,
}

const fn a(
    question: &'static str,
    text: &'static str,
    words: &'static str,
    to: Option<(&'static str, &'static str)>,
) -> Answer {
    Answer { question, text, words, to }
}

const PARTS: [(&str, &[Answer]); 5] = [
    (
        "Moving",
        &[
            a("How do I record a run, a walk or a ride?", "Touch the round button in the middle, choose the sport and start. Everything is written down each second, so nothing is lost when the phone stops the app.", "start recording gps activity hike", Some(("start", "Start one"))),
            a("I forgot to record it", "Add it by hand with its sport, time and distance.", "manual entry missing activity", Some(("add", "Add an activity"))),
            a("I deleted something by mistake", "Touch Undo right after it. Deleted activities also wait in their own list for a month and come back from there.", "restore bin undo trash", Some(("deleted", "Deleted activities"))),
            a("Is there a training plan?", "Yes, from the first 5 km to a marathon. It asks for your days and your present level and shows why each session is there.", "marathon beginner schedule", Some(("training:plan", "Open the plan"))),
            a("Where are strength, stretching and yoga?", "Under Workouts. A drawn figure shows each move, a voice counts, and what you lifted is kept for the next time.", "gym exercises push-up squat dumbbell mobility", Some(("daily:workouts", "Open workouts"))),
            a("Can the app put a workout together for me?", "Write a sentence such as: 20 minutes for legs, easy, without jumps. Fixed rules on this device choose the exercises, and you can ask for another one.", "generate custom sentence", Some(("daily:wish", "Try it"))),
        ],
    ),
    (
        "Health",
        &[
            a("How do the values of my watch get here?", "On an Android phone, let the app of the watch write to Health Connect, then allow Paceborne to read it. On a computer you can write values down yourself.", "tracker band ring sync connect", Some(("connect", "Connect a tracker"))),
            a("Two devices count my steps. Are they added?", "No. For each value the source that you put first counts, and the others fill the gaps.", "double twice duplicate priority", Some(("daily:sources", "Choose the sources"))),
            a("Why is there no score yet?", "A score is compared with your own usual values, and those need some days first. Each score says what is missing and does not guess.", "missing empty readiness dash", Some(("daily:readiness", "Open readiness"))),
            a("How are the scores made?", "By published formulas. Each has a page with its method, its source and what it cannot tell.", "formula method science", Some(("daily:explain", "Read about them"))),
            a("What does my usual range mean?", "It is where most of your own values of the last weeks lie. It is not a medical limit.", "normal baseline trend", None),
            a("Does it notice an illness?", "It says when several values are off together. That can be an illness, alcohol, heat or hard training. It is no diagnosis, and it does not notice everything.", "sick fever warning", None),
            a("Can I print something for my doctor?", "Yes. Choose the time and the parts, then print it or save it as a PDF.", "pdf export report paper", Some(("daily:report", "Make a report"))),
        ],
    ),
    (
        "Diary",
        &[
            a("What is the quickest way to write things down?", "Say it in one sentence in the diary, such as: weight 72.4, waist 81, drank 500 ml, two eggs, took ibuprofen. You see how it was understood before anything is saved.", "log fast sentence voice dictate", Some(("daily:diary", "Open the diary"))),
            a("How do I add a food?", "Search for it, describe the meal in a sentence, or use the barcode. Foods that are missing can be typed in from the packet.", "eat calories meal barcode nutrition", Some(("daily:food", "Open food"))),
            a("Does looking up a barcode send something?", "Only when you switch it on. Then the digits of the barcode go to Open Food Facts, with your network address and the name of this app. Nothing about you or your meals goes with them.", "privacy scan product", Some(("daily:add-food:3", "Open the barcode page"))),
            a("Can it remind me of my medicines?", "Yes, at the times of each medicine. On a locked screen that hides private notices it does not say which medicine.", "pill tablet reminder", Some(("daily:reminders", "Open reminders"))),
            a("Who sees my cycle?", "Nobody else. It stays on this device, and the page is off until you choose it.", "period private", Some(("daily:cycle", "Open the cycle"))),
            a("How do I correct an entry?", "Delete it from the list of its day and write it down again. Undo brings a deleted entry back.", "edit change wrong", Some(("daily:diary", "Open the diary"))),
        ],
    ),
    (
        "Goals and coach",
        &[
            a("How do I set a goal?", "Under Goals and badges, with the plus. A goal can count each day, week, month or year.", "target steps", Some(("daily:aims", "Open goals"))),
            a("I missed a day. Is my row gone?", "No. Two of twelve days may be free, for illness and holidays. The same holds for weeks and months.", "streak rest lost", Some(("daily:aims", "Open goals"))),
            a("Is the coach a person or a language model?", "Neither. It is a set of rules on this device, and each piece of advice shows the numbers behind it.", "ai advice", Some(("daily:coach", "Open the coach"))),
            a("Can I ask questions freely?", "Yes, if you enter the address of a language model yourself. It is off at first, and you see the whole text before it is sent.", "chat ai model", Some(("daily:chat", "Set it up"))),
            a("Can another assistant read my values?", "Yes, if it runs on this device and understands the Model Context Protocol. You tick what it may ask for. It is closed at first, and it can change nothing.", "mcp ai connect local", Some(("daily:open", "Set it up"))),
        ],
    ),
    (
        "Your data",
        &[
            a("Where is my data?", "In the folder of the app on this device. No account is needed.", "privacy cloud account storage", None),
            a("What does the app send?", "Nothing about you by itself. The barcode search and the free chat are off at first. Each one says what it sends before you switch it on.", "internet network privacy tracking", None),
            a("Is something locked or paid?", "No. The app is free software, and all of it is open.", "price subscription premium", Some(("about", "About Paceborne"))),
        ],
    ),
];

/// The name of a screen as somebody else may write it, or one of these pages.
fn screen(name: &str) -> Option<Screen> {
    Some(match name {
        "start" => Screen::Start(None),
        "add" => Screen::NewActivity,
        "deleted" => Screen::Bin,
        "connect" => Screen::Connect,
        "about" => Screen::About,
        _ => match name.split_once(':')? {
            ("daily", page) => Screen::Daily(Page::from_name(page)?),
            ("training", page) => Screen::Training(training::Page::from_name(page)?),
            _ => return None,
        },
    })
}

/// Every word has to be there. Words with a plural `s` find the ones without it.
fn fits(a: &Answer, query: &str) -> bool {
    let text = format!("{} {} {}", a.question, a.text, a.words).to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| {
        let short = w.strip_suffix('s').filter(|s| s.len() > 2).unwrap_or(w);
        text.contains(short)
    })
}

#[component]
pub fn HelpPage() -> Element {
    let app = use_context::<App>();
    let query = use_signal(String::new);
    let text = query.read().trim().to_string();
    let found: Vec<(&str, Vec<&'static Answer>)> = PARTS
        .iter()
        .map(|(name, list)| (*name, list.iter().filter(|a| fits(a, &text)).collect::<Vec<_>>()))
        .filter(|(_, list)| !list.is_empty())
        .collect();
    rsx! {
        Head { title: "Help" }
        label { class: "field search", span { "Search the answers" } Typed { kind: "search", value: query } }
        if found.is_empty() {
            section { class: "card",
                Empty { icon: Icon::Info, title: "No answer with these words", text: "Try fewer or other words. For a value or a score, look at how it is worked out.",
                    button { class: "button second", onclick: move |_| open(app, Page::Explanations), "How everything is worked out" }
                }
            }
        }
        for (name, list) in found {
            section { key: "{name}",
                div { class: "section-head sub", h2 { "{name}" } }
                div { class: "rows answers",
                    for a in list {
                        details { key: "{a.question}",
                            summary { "{a.question}" }
                            p { "{a.text}" }
                            if let Some((to, says)) = a.to {
                                button { class: "button small second", onclick: move |_| if let Some(s) = screen(to) { app.open(s); }, "{says}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_answer_leads_somewhere() {
        for a in PARTS.iter().flat_map(|p| p.1) {
            assert!(a.text.ends_with('.'), "{}", a.question);
            if let Some((to, _)) = a.to {
                assert!(screen(to).is_some(), "{to}");
            }
        }
    }

    #[test]
    fn finds_by_other_words() {
        let hits = |q: &str| PARTS.iter().flat_map(|p| p.1).filter(|a| fits(a, q)).count();
        assert!(hits("calories") == 1 && hits("steps two") >= 1 && hits("") > 20);
        assert_eq!(hits("submarine"), 0);
    }
}
