// SPDX-License-Identifier: Apache-2.0
//! My account on the server: what others see, my devices, and the way out.

use super::{open, use_ask, view, Face, Friends, Page};
use crate::{
    model::{ago, year, App, Screen},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Row, Segments, Sheet, Switch},
        pictures,
    },
};
use dioxus::prelude::*;
use paceborne_core::units::Scales;
use paceborne_social::*;
use paceborne_words::{rsx, say};

/// Chooses a picture. It is drawn again and smaller, so nothing that the camera wrote into the file,
/// such as the place, goes along.
#[component]
pub fn PictureInput(label: String, #[props(default)] large: bool, onpicture: EventHandler<Option<String>>) -> Element {
    let app = use_context::<App>();
    let read = move |_| {
        let side = if large { 1280 } else { 320 };
        spawn(async move {
            // Only one is needed.
            let Some(picture) = pictures::choose(false).await.into_iter().next() else { return };
            let script =
                DRAW.replace("SQUARE", if large { "false" } else { "true" }).replace("SIDE", &side.to_string());
            let drawn = match picture {
                Some(p) => pictures::draw::<String>(&p.bytes, &script).await,
                None => None,
            };
            match drawn {
                Some(data) => onpicture.call(Some(data)),
                None => app.warn("This picture could not be read."),
            }
        });
    };
    rsx! {
        button { class: "button second", onclick: read, Glyph { icon: Icon::Plus, size: 20 } "{label}" }
    }
}

const DRAW: &str = "
const w = img.naturalWidth, h = img.naturalHeight, s = Math.min(w, h);
const canvas = document.createElement('canvas'), draw = canvas.getContext('2d');
let side = SIDE, quality = 0.85;
for (;;) {
    const by = Math.min(1, side / (SQUARE ? s : Math.max(w, h)));
    canvas.width = Math.max(1, Math.round((SQUARE ? s : w) * by));
    canvas.height = Math.max(1, Math.round((SQUARE ? s : h) * by));
    draw.fillStyle = '#fff';
    draw.fillRect(0, 0, canvas.width, canvas.height);
    if (SQUARE) draw.drawImage(img, (w - s) / 2, (h - s) / 2, s, s, 0, 0, canvas.width, canvas.height);
    else draw.drawImage(img, 0, 0, canvas.width, canvas.height);
    const data = canvas.toDataURL('image/jpeg', quality).split(',')[1];
    if (data.length < 380000 || side < 200) return data;
    if (quality > 0.6) quality -= 0.1; else side *= 0.8;
}";

#[component]
pub fn Account() -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    use_future(move || async move { friends.refresh().await });
    let me = friends.me.read().clone();
    let kept = friends.kept.read().clone();
    let mut sheet = use_signal(|| None::<Out>);
    let invites = me.as_ref().is_some_and(|m| m.owner || !m.person.name.is_empty());
    rsx! {
        Head { title: "Account", sub: "@{kept.name} on {kept.title}" }
        div { class: "columns",
            div {
                if let Some(me) = me { Profile { key: "{me.person.name}", me } } else { p { class: "waiting", "One moment\u{2026}" } }
            }
            div {
                div { class: "rows",
                    Row { icon: Icon::Lock, title: "Private places", text: "Cut out of everything before it leaves this device", onclick: move |()| super::private_places(app) }
                    Row { icon: Icon::People, title: "Followers", onclick: move |()| open(app, Page::Followers) }
                    if invites { Row { icon: Icon::Link, title: "Invite somebody", onclick: move |()| sheet.set(Some(Out::Invite)) } }
                    Row { icon: Icon::Lock, title: "Change the password", onclick: move |()| sheet.set(Some(Out::Password)) }
                    Row { icon: Icon::Today, title: "Devices", text: "Where you are signed in", onclick: move |()| sheet.set(Some(Out::Devices)) }
                }
                div { class: "section-head", h2 { "This week" } }
                p { class: "muted", "In the list of the week you see those you follow, and those who follow you see you. Only what you switch on here is sent." }
                div { class: "rows",
                    Switch { title: "My steps", on: kept.week.steps, onchange: move |on| { friends.set(|k| k.week.steps = on); super::boards::send_week(friends); } }
                    Switch { title: "My distance", on: kept.week.meters, onchange: move |on| { friends.set(|k| k.week.meters = on); super::boards::send_week(friends); } }
                    Switch { title: "My effort", on: kept.week.effort, onchange: move |on| { friends.set(|k| k.week.effort = on); super::boards::send_week(friends); } }
                }
                div { class: "section-head", h2 { "Leave" } }
                div { class: "rows",
                    Row { icon: Icon::Download, title: "Everything the server has about me", text: "As a file", onclick: move |()| export(app, friends) }
                    Row { icon: Icon::Back, title: "Sign out on this device", onclick: move |()| {
                        spawn(async move {
                            // Without the network the device forgets it all the same.
                            crate::sending::end(app).await;
                            let _ = friends.ask(SignOut {}).await;
                            friends.forget();
                            app.replace(Screen::Friends(Page::Home));
                        });
                    } }
                    Row { icon: Icon::Trash, title: "Delete the account", onclick: move |()| sheet.set(Some(Out::Leave)) }
                }
            }
        }
        match &*sheet.read() {
            Some(Out::Invite) => rsx! { Invite { onclose: move |()| sheet.set(None) } },
            Some(Out::Password) => rsx! { Password { onclose: move |()| sheet.set(None) } },
            Some(Out::Devices) => rsx! { DeviceList { onclose: move |()| sheet.set(None) } },
            Some(Out::Leave) => rsx! { Goodbye { onclose: move |()| sheet.set(None) } },
            None => rsx! {},
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Out {
    Invite,
    Password,
    Devices,
    Leave,
}

fn export(app: App, friends: Friends) {
    spawn(async move {
        let Some(all) = friends.tell(Export {}).await else { return };
        let name = "paceborne-server.json";
        let text = serde_json::to_string_pretty(&all).unwrap_or_default();
        if std::fs::write(system::share_dir().join(name), text).is_err() {
            return app.warn("The file could not be written. Is the storage full?");
        }
        system::ask(serde_json::json!({ "do": "save", "name": name, "type": "application/json" }));
    });
}

const SEXES: [(Sex, &str); 4] =
    [(Sex::Unsaid, "Not said"), (Sex::Female, "Woman"), (Sex::Male, "Man"), (Sex::Other, "Other")];

/// A group by weight, such as "65 to 75 kg".
pub fn class_name(from: u8, scales: Scales) -> String {
    let shown = |kg: u8| (f64::from(kg) / scales.weight_factor()).round();
    let unit = scales.weight_unit();
    match CLASSES.iter().find(|c| **c > from) {
        Some(to) if from == 0 => say!("Under {} {unit}", shown(*to)),
        Some(to) => say!("{} to {} {unit}", shown(from), shown(*to)),
        None => say!("{} {unit} or more", shown(from)),
    }
}

#[component]
fn Profile(me: Me) -> Element {
    let app = use_context::<App>();
    let mut friends = use_context::<Friends>();
    let mut mine = use_signal(|| me.mine.clone());
    let mut born = use_signal(|| me.mine.born.map(|b| b.to_string()).unwrap_or_default());
    let has_picture = me.person.has_picture;
    let name = me.person.name.clone();
    let picture = move |picture: Option<String>| {
        let name = name.clone();
        spawn(async move {
            if friends.tell(SetPicture { picture }).await.is_some() {
                friends.faces.write().remove(&name);
                friends.refresh().await;
            }
        });
    };
    let clear = picture.clone();
    let save = move |_| {
        let mut mine = mine.peek().clone();
        mine.born = match born.peek().trim() {
            "" => None,
            text => match text.parse::<u16>().ok().filter(|y| (1900..=year() as u16 - 5).contains(y)) {
                Some(year) => Some(year),
                None => return app.warn("The year of birth has four digits."),
            },
        };
        spawn(async move {
            if let Some(me) = friends.tell(SetMe { mine }).await {
                friends.me.set(Some(me));
                app.say("Saved.");
                friends.again();
            }
        });
    };
    let m = mine.read().clone();
    let scales = app.profile.read().scales(false);
    let sex = SEXES.iter().position(|s| s.0 == m.sex).unwrap_or(0);
    rsx! {
        section { class: "card form",
            div { class: "profile-head",
                Face { person: me.person.clone(), big: true }
                div { class: "form",
                    PictureInput { label: "Choose a picture", onpicture: picture }
                    if has_picture { button { class: "text-button", onclick: move |_| clear(None), "Take the picture away" } }
                }
            }
            label { class: "field", span { "Name that others see" }
                input { initial_value: "{m.shown}", maxlength: "60", oninput: move |e| mine.write().shown = e.value() }
            }
            label { class: "field", span { "About you" }
                textarea { rows: "3", maxlength: "2000", initial_value: "{m.text}", oninput: move |e| mine.write().text = e.value() }
            }
            Switch { title: "I let followers in myself", text: "People have to ask first", on: m.approves, onchange: move |on| mine.write().approves = on }
            Switch { title: "Others find me by name", on: m.findable, onchange: move |on| mine.write().findable = on }
            div { class: "field", span { "For groups in lists of times" }
                Segments { label: "Sex", options: SEXES.iter().map(|s| s.1.to_string()).collect::<Vec<_>>(), chosen: sex, onchange: move |i: usize| mine.write().sex = SEXES[i].0 }
            }
            label { class: "field", span { "Year of birth" }
                input { inputmode: "numeric", maxlength: "4", placeholder: "optional", initial_value: "{born}", oninput: move |e| born.set(e.value()) }
            }
            label { class: "field", span { "Weight group" }
                select { onchange: move |e| mine.write().heavy = e.value().parse().ok(),
                    option { value: "", selected: m.heavy.is_none(), "Not said" }
                    for c in CLASSES { option { key: "{c}", value: "{c}", selected: m.heavy == Some(c), {class_name(c, scales)} } }
                }
            }
            p { class: "fine", "Nobody is shown these three, and your weight itself is not sent, but whoever looks at the list of a group can tell that you are in it. Leave them empty to be in no group." }
            button { class: "button", disabled: m.shown.trim().is_empty(), onclick: save, "Save" }
        }
    }
}

#[component]
fn Invite(onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let code = use_resource(move || async move { friends.ask(NewInvite {}).await });
    let address = friends.kept.read().address.clone();
    rsx! {
        Sheet { title: "Invite somebody", onclose,
            match &*code.read() {
                Some(Ok(code)) => rsx! {
                    p { "They choose Use a server in Settings, Friends, and enter these two. The code works once and for 30 days." }
                    super::LinkField { label: "Address", link: address }
                    super::LinkField { label: "Invitation", link: code.clone() }
                },
                Some(Err(text)) => rsx! { p { class: "wrong", role: "alert", "{text}" } },
                None => rsx! { p { class: "waiting", "One moment\u{2026}" } },
            }
        }
    }
}

#[component]
fn Password(onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut old = use_signal(String::new);
    let mut new = use_signal(String::new);
    let mut bad = use_signal(String::new);
    let save = move |e: FormEvent| {
        e.prevent_default();
        spawn(async move {
            match friends.ask(SetPassword { old: old.peek().clone(), new: new.peek().clone() }).await {
                Ok(()) => {
                    app.say("The password is changed. Other devices have to sign in again.");
                    onclose.call(());
                }
                Err(e) => bad.set(e),
            }
        });
    };
    rsx! {
        Sheet { title: "Change the password", onclose,
            form { class: "form", onsubmit: save,
                label { class: "field", span { "The old one" } input { r#type: "password", autocomplete: "current-password", initial_value: "{old}", oninput: move |e| old.set(e.value()) } }
                label { class: "field", span { "A new one, at least {super::join::SHORTEST} characters" } input { r#type: "password", autocomplete: "new-password", initial_value: "{new}", oninput: move |e| new.set(e.value()) } }
                if !bad.read().is_empty() { p { class: "wrong", role: "alert", "{bad}" } }
                button { class: "button full", r#type: "submit", disabled: old.read().is_empty() || new.read().chars().count() < super::join::SHORTEST, "Change it" }
            }
        }
    }
}

#[component]
fn DeviceList(onclose: EventHandler<()>) -> Element {
    let friends = use_context::<Friends>();
    let got = use_ask(|| Devices {});
    let list = match view(got) {
        Err(wait) => wait,
        Ok(all) => rsx! {
            div { class: "rows",
                for d in all {
                    div { key: "{d.id}", class: "row",
                        span { class: "row-text", b { "{d.label}" } span { if d.this { "This device" } else { "Last used {ago(d.used_ms)}" } } }
                        if !d.this { button { class: "button small second", onclick: move |_| friends.send(EndDevice { id: d.id.clone() }, "Signed out there."), "Sign out" } }
                    }
                }
            }
        },
    };
    rsx! { Sheet { title: "Devices", onclose, {list} } }
}

#[component]
fn Goodbye(onclose: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let friends = use_context::<Friends>();
    let mut password = use_signal(String::new);
    let mut bad = use_signal(String::new);
    let go = move |e: FormEvent| {
        e.prevent_default();
        spawn(async move {
            match friends.ask(Leave { password: password.peek().clone() }).await {
                Ok(()) => {
                    friends.forget();
                    app.replace(Screen::Friends(Page::Home));
                    app.say("The account is deleted.");
                }
                Err(e) => bad.set(e),
            }
        });
    };
    rsx! {
        Sheet { title: "Delete the account", onclose,
            form { class: "form", onsubmit: go,
                p { "Everything you shared, wrote and measured there is deleted at once and does not come back. What is on this device stays." }
                label { class: "field", span { "Your password" } input { r#type: "password", autocomplete: "current-password", initial_value: "{password}", oninput: move |e| password.set(e.value()) } }
                if !bad.read().is_empty() { p { class: "wrong", role: "alert", "{bad}" } }
                button { class: "button full bad", r#type: "submit", disabled: password.read().is_empty(), "Delete it for good" }
            }
        }
    }
}
