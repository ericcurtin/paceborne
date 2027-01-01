// SPDX-License-Identifier: Apache-2.0
//! Missions that somebody wrote: a text with buttons that put in what is needed, and checks.
//! The file is only text, so it can go to a friend as it is.

use super::story::Script;
use crate::{
    model::{App, Screen},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Row, Segments, Sheet},
    },
    ways::share_file,
};
use dioxus::prelude::*;
use paceborne_story::{
    base::ITEMS,
    format::{parse, Beat, Mission},
    library::{library, problems, MUSIC, SFX, STYLES},
};
use paceborne_words::{rsx, say};

const KEY: &str = "own-missions";
/// The text field.
const FIELD: &str = "mission-text";
/// Far more than any mission needs.
const LONGEST: usize = 200_000;

const FIRST: &str = "mission my-mission
title My mission
kind side
minutes 20
summary What it is about, in one or two sentences.

scene start
  sfx radio-on
  NUALA: Courier? Are you there?

scene 50%
  NUALA: That is half of the way.

scene end
  NUALA: Welcome back.
";

#[derive(Clone, Debug, PartialEq)]
pub enum Page {
    List,
    New,
    Edit(String),
}

impl Page {
    pub fn from_name(name: &str) -> Page {
        match name {
            "" => Page::List,
            "new" => Page::New,
            id => Page::Edit(id.into()),
        }
    }
}

/// The texts, each with its own mission id.
fn texts(app: App) -> Vec<String> {
    app.store().borrow().get(KEY).unwrap_or_default()
}

fn keep(app: App, list: &[String]) -> bool {
    let fine = app.store().borrow().put(KEY, &list).is_ok();
    if !fine {
        app.warn("This could not be saved. Is the storage full?");
    }
    fine
}

fn all(app: App) -> Vec<Mission> {
    texts(app).iter().filter_map(|t| parse(t).ok()).collect()
}

/// A mission that came with the app, or one of the user's own.
pub fn find(app: App, id: &str) -> Option<Mission> {
    library().mission(id).cloned().or_else(|| all(app).into_iter().find(|m| m.id == id))
}

pub fn is_own(id: &str) -> bool {
    library().mission(id).is_none()
}

/// What is wrong, in words. `old` is the id under which the text was saved.
fn check(app: App, text: &str, old: Option<&str>) -> Result<Mission, Vec<String>> {
    let mission = parse(text).map_err(|e| vec![say!("Line {}: {}.", e.line, e.text)])?;
    let mut bad: Vec<String> = problems(&mission, library()).into_iter().map(|p| sentence(&p)).collect();
    if mission.title.trim().is_empty() {
        bad.push("It has no title yet.".into());
    }
    let taken = Some(mission.id.as_str()) != old && all(app).iter().any(|m| m.id == mission.id);
    if library().mission(&mission.id).is_some() || taken {
        bad.push(say!("There is already a mission called \u{201c}{}\u{201d}. Change the first line.", mission.id));
    }
    if bad.is_empty() {
        Ok(mission)
    } else {
        Err(bad)
    }
}

fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    format!("{first}{}.", letters.as_str())
}

/// Words, and minutes of talk at the speed of the recorded voices. Only one way of a chase, a
/// choice or a question is heard, so this is the most it can be.
fn talk(mission: &Mission) -> (usize, usize) {
    let mut words = 0;
    mission.walk(&mut |b| {
        if let Beat::Say { text, .. } = b {
            words += text.split_whitespace().count();
        }
    });
    (words, words.div_ceil(155))
}

/// Takes files that begin like a mission, and gives back the others.
pub fn take(app: App, files: Vec<Option<String>>) -> Vec<Option<String>> {
    let mut rest = Vec::new();
    let mut last = None;
    let mut list = texts(app);
    for file in files {
        let small = file.as_ref().filter(|f| std::fs::metadata(f).is_ok_and(|m| m.len() < LONGEST as u64));
        let text = small.and_then(|f| std::fs::read_to_string(f).ok()).filter(|t| looks_like_one(t));
        let Some(text) = text else {
            rest.push(file);
            continue;
        };
        if let Some(copy) = file.as_ref().filter(|_| system::IS_ANDROID) {
            let _ = std::fs::remove_file(copy);
        }
        match parse(&text) {
            Err(e) => app.warn(say!("This mission cannot be read. Line {}: {}.", e.line, e.text)),
            Ok(m) if !problems(&m, library()).is_empty() => {
                app.warn(say!("\u{201c}{}\u{201d} has a mistake: {}.", m.title, problems(&m, library()).join(", ")));
            }
            Ok(m) if library().mission(&m.id).is_some() => {
                app.warn(say!("\u{201c}{}\u{201d} is already part of the app.", m.title));
            }
            Ok(m) => {
                list.retain(|t| parse(t).map_or(true, |o| o.id != m.id));
                list.push(text);
                last = Some(m.id);
            }
        }
    }
    if let Some(id) = last {
        if keep(app, &list) {
            app.open(Screen::Builder(Page::List));
            app.open(Screen::Mission(id));
        }
    }
    rest
}

fn looks_like_one(text: &str) -> bool {
    let first = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
    first.is_some_and(|l| l.starts_with("mission "))
}

#[component]
pub fn Builder(page: Page) -> Element {
    match page {
        Page::List => rsx! { List {} },
        Page::New => rsx! { Editor { old: None::<String>, first: FIRST.to_string() } },
        Page::Edit(id) => {
            let text = texts(use_context::<App>()).into_iter().find(|t| parse(t).is_ok_and(|m| m.id == id));
            match text {
                Some(first) => rsx! { Editor { key: "{id}", old: id, first } },
                None => rsx! {
                    Head { title: "Your mission" }
                    Empty { icon: Icon::Info, title: "This mission is gone", text: "It was deleted." }
                },
            }
        }
    }
}

#[component]
fn List() -> Element {
    let app = use_context::<App>();
    let mine = all(app);
    rsx! {
        Head { title: "Your missions" }
        if mine.is_empty() {
            Empty { icon: Icon::Story, title: "Write a mission", text: "A mission is a short text: who says what, and when. Start with the example, or open one that a friend sent you. The voice of the phone reads it." }
        } else {
            div { class: "rows",
                for m in mine {
                    Row { key: "{m.id}", icon: Icon::Story, title: m.title.clone(), text: "{m.minutes} min \u{b7} {crate::ui::counted(m.scenes.len(), \"part\", \"parts\")}", onclick: move |()| app.open(Screen::Mission(m.id.clone())) }
                }
            }
        }
        button { class: "button lamp full", onclick: move |_| app.open(Screen::Builder(Page::New)), Glyph { icon: Icon::Plus } "New mission" }
        button { class: "button second full", onclick: move |_| system::act("pick"), "Open a file" }
    }
}

/// The buttons over a mission of the user.
#[component]
pub fn OwnActions(id: String) -> Element {
    let app = use_context::<App>();
    let mut sure = use_signal(|| false);
    let (edit, send, gone) = (id.clone(), id.clone(), id.clone());
    let share = move |_| {
        if let Some(text) = texts(app).into_iter().find(|t| parse(t).is_ok_and(|m| m.id == send)) {
            share_file(app, &format!("{send}.mission"), "text/plain", &text);
        }
    };
    rsx! {
        div { class: "own-add",
            button { class: "button second", onclick: move |_| app.open(Screen::Builder(Page::Edit(edit.clone()))), Glyph { icon: Icon::Edit } "Change" }
            button { class: "button second", onclick: share, Glyph { icon: Icon::Share } if system::IS_PHONE { "Send" } else { "Save as a file" } }
            button { class: "icon-button", "aria-label": "Delete", onclick: move |_| sure.set(true), Glyph { icon: Icon::Trash } }
        }
        if *sure.read() {
            Sheet { title: "Delete this mission?", onclose: move |()| sure.set(false),
                p { "The text is gone then. Runs that you made with it stay." }
                button { class: "button bad full", onclick: move |_| {
                    let mut list = texts(app);
                    list.retain(|t| parse(t).map_or(true, |m| m.id != gone));
                    if keep(app, &list) {
                        app.back();
                        app.say("Mission deleted");
                    }
                }, "Delete" }
            }
        }
    }
}

/// Where the next part could begin, in percent.
fn next_share(text: &str) -> u32 {
    let part = |l: &str| l.trim().strip_prefix("scene ")?.trim().strip_suffix('%')?.parse::<u32>().ok();
    text.lines().filter_map(part).max().map_or(10, |last| (last / 5 * 5 + 10).min(95))
}

/// Where a part that begins at `share` percent belongs: before the first later one.
fn place_for(text: &str, share: u32) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let when = line.trim().strip_prefix("scene ").map(str::trim);
        let later = when.is_some_and(|w| {
            w == "end" || w.strip_suffix('%').and_then(|n| n.trim().parse::<u32>().ok()).is_some_and(|n| n > share)
        });
        if later {
            return text[..at].trim_end().len();
        }
        at += line.len();
    }
    text.trim_end().len()
}

/// Puts whole lines after the line of the cursor, or at a place counted in UTF-16 units.
/// Only the title and the like can stand above the first part: from there it goes to the end of that part.
fn insert(lines: String, at: Option<usize>) {
    let lines = serde_json::json!(lines);
    let field = serde_json::json!(FIELD);
    let at = serde_json::json!(at);
    document::eval(&format!(
        "const e = document.getElementById({field}); const first = e.value.search(/^scene /m); \
         const next = e.value.indexOf('\\n', e.selectionEnd); \
         const part = e.value.slice(Math.max(first, 0)).search(/\\s*\\nscene /); \
         const here = e.selectionEnd >= first ? next : part < 0 ? -1 : first + part; \
         const to = {at} ?? (here < 0 ? e.value.length : here); e.setRangeText('\\n' + {lines}, to, to, 'end'); \
         e.dispatchEvent(new Event('input', {{ bubbles: true }})); e.focus();"
    ));
}

#[derive(Clone, Copy, PartialEq)]
enum Add {
    Line,
    Sound,
    Music,
    Item,
    Part,
}

#[component]
fn Editor(old: Option<String>, first: String) -> Element {
    let app = use_context::<App>();
    let begin = use_hook(|| first.clone());
    let mut text = use_signal(|| first.clone());
    let mut view = use_signal(|| 0usize);
    let mut adding = use_signal(|| None::<Add>);
    let id = old.clone();
    let checked = use_memo(move || check(app, &text.read(), id.as_deref()));
    let save = move |_| {
        let Ok(mission) = checked.peek().clone() else { return };
        let mut list = texts(app);
        let place = list.iter().position(|t| parse(t).is_ok_and(|m| Some(&m.id) == old.as_ref()));
        match place {
            Some(i) => list[i] = text.peek().clone(),
            None => list.push(text.peek().clone()),
        }
        if keep(app, &list) {
            // The page of the mission may be the one below, under its old name.
            app.back();
            if old.as_ref() == Some(&mission.id) {
                app.say("Mission saved");
            } else if old.is_some() {
                app.replace(Screen::Mission(mission.id));
            } else {
                app.open(Screen::Mission(mission.id));
            }
        }
    };
    let part = move |share: u32| {
        let text = text.peek();
        let at = text[..place_for(&text, share)].encode_utf16().count();
        insert(format!("\nscene {share}%\n  NUALA: "), Some(at));
    };
    let good = checked.read().is_ok();
    rsx! {
        Head { title: "Write a mission" }
        Segments { label: "View", options: vec!["Write".into(), "Read".into()], chosen: *view.read(), onchange: move |i: usize| view.set(i) }
        // The field stays, so that the cursor does.
        div { class: "form", hidden: *view.read() != 0,
            div { class: "chips", role: "group", "aria-label": "Put in",
                for (name, add) in [("Someone speaks", Add::Line), ("Sound", Add::Sound), ("Music", Add::Music), ("Something found", Add::Item), ("Part", Add::Part)] {
                    button { key: "{name}", class: "chip", style: "padding-left:1rem", onclick: move |_| adding.set(Some(add)), "{name}" }
                }
                button { class: "chip", style: "padding-left:1rem", onclick: move |_| insert("  chase chase-1 60\n  win\n    NUALA: You got away.\n  lose\n    NUALA: They caught up with you.\n  end".into(), None), "Chase" }
                button { class: "chip", style: "padding-left:1rem", onclick: move |_| insert("  choice way 20 \"Left\" \"Right\"\n  a\n    NUALA: Left it is.\n  b\n    NUALA: Right it is.\n  end".into(), None), "Choice" }
            }
            label { class: "field", span { "The text" }
                textarea { id: FIELD, class: "script", rows: "18", spellcheck: "true", autocapitalize: "none", maxlength: "{LONGEST}", initial_value: "{begin}", oninput: move |e| text.set(e.value()) }
            }
        }
        match &*checked.read() {
            Ok(mission) => {
                let (words, minutes) = talk(mission);
                rsx! {
                    p { class: "plan-note", role: "status", Glyph { icon: Icon::Check, size: 18 }
                        span { "Ready to run. {crate::ui::counted(mission.scenes.len(), \"part\", \"parts\")} and {words} words, at most about {minutes} min of talk in {mission.minutes} min." }
                    }
                    if *view.read() == 1 { Script { mission: mission.clone(), open: true } }
                }
            }
            Err(bad) => rsx! {
                section { class: "card", role: "status",
                    h2 { "Not yet right" }
                    for (i, b) in bad.iter().enumerate() { p { key: "{i}", "{b}" } }
                }
            },
        }
        div { class: "dock", button { class: "button lamp full", disabled: !good, onclick: save, "Save" } }
        if let Some(add) = *adding.read() { Choose { add, count: next_share(&text.read()), onclose: move |()| adding.set(None), onpart: part } }
    }
}

/// What can be put in, from what there is.
#[component]
fn Choose(add: Add, count: u32, onclose: EventHandler<()>, onpart: EventHandler<u32>) -> Element {
    let mut style = use_signal(String::new);
    let mut share = use_signal(|| count);
    let list: Vec<(String, String)> = match add {
        Add::Line => library()
            .cast
            .iter()
            .map(|p| {
                let how = if style.read().is_empty() { String::new() } else { format!(" ({style})") };
                (format!("{}, {}", p.name, p.role), format!("  {}{how}: ", p.id.to_uppercase()))
            })
            .collect(),
        Add::Sound => SFX.iter().map(|s| (s.replace('-', " "), format!("  sfx {s}"))).collect(),
        Add::Music => MUSIC.iter().map(|s| (s.to_string(), format!("  music {s}"))).collect(),
        Add::Item => ITEMS.iter().map(|i| (i.name.to_string(), format!("  give {} 1", i.id))).collect(),
        Add::Part => Vec::new(),
    };
    let title = match add {
        Add::Line => "Who speaks?",
        Add::Sound => "Which sound?",
        Add::Music => "Which music?",
        Add::Item => "What is found?",
        Add::Part => "When does it begin?",
    };
    rsx! {
        Sheet { title, onclose,
            if add == Add::Line {
                label { class: "field", span { "How" }
                    select { onchange: move |e| style.set(e.value()),
                        for s in STYLES { option { key: "{s}", value: "{s}", if s.is_empty() { "As usual" } else { "{s}" } } }
                    }
                }
            }
            if add == Add::Part {
                p { class: "muted", "Between the parts the runner hears their own music. The part is put in the right order." }
                crate::ui::parts::Stepper { label: "Begins at", text: "{share} %", onstep: move |d: i32| share.with_mut(|s| *s = s.saturating_add_signed(d * 5).clamp(5, 95)) }
                button { class: "button full", onclick: move |_| { onclose.call(()); onpart.call(*share.peek()); }, "Put it in" }
            }
            div { class: "rows",
                for (name, lines) in list { Row { key: "{name}", title: name, onclick: move |()| { onclose.call(()); insert(lines.clone(), None); } } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_text_is_sound() {
        let mission = parse(FIRST).unwrap();
        assert_eq!(problems(&mission, library()), Vec::<String>::new());
        assert!(is_own(&mission.id) && looks_like_one(FIRST));
        assert!(!looks_like_one("<gpx/>") && !looks_like_one(""));
        assert_eq!((talk(&mission).1, next_share(FIRST), next_share("")), (1, 60, 10));
        let with = |share| {
            let at = place_for(FIRST, share);
            format!("{}\n\nscene {share}%\n  NUALA: Hm.{}", &FIRST[..at], &FIRST[at..])
        };
        for share in [10, 60, 95] {
            assert_eq!(parse(&with(share)).unwrap().scenes.len(), 4);
        }
        assert_eq!(sentence("nobody is called \"x\""), "Nobody is called \"x\".");
    }
}
