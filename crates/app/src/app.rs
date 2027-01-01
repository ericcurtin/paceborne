// SPDX-License-Identifier: Apache-2.0
use crate::{
    atlas, circle,
    folder::Watch,
    glance,
    lock::{self, Lock},
    model::{App, Screen},
    options::Options,
    run, screens,
    sync::Meet,
    system, tour,
    ui::{
        icons::{Glyph, Icon},
        CSS,
    },
};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use dioxus::desktop as shell;
#[cfg(any(target_os = "android", target_os = "ios"))]
use dioxus::mobile as shell;
use dioxus::prelude::*;
use paceborne_store::{people, profile::Theme, Store};
use paceborne_words::chosen;
use paceborne_words::{rsx, say};

const INDEX: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<title>Paceborne</title>
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover, interactive-widget=resizes-content">
<meta name="color-scheme" content="light dark">
</head>
<body><div id="main"></div></body>
</html>"#;

pub fn launch(options: Options) {
    let mut index = INDEX.replace("</head>", &format!("<style>{CSS}</style></head>"));
    // The page starts in the chosen theme, so a dark app never flashes light.
    let dir = options.data_dir.clone().unwrap_or_else(system::data_dir);
    let crate::model::Look { theme, open } = crate::model::read_first(&options);
    crate::marks::mark("theme known");
    index = index.replace("lang=\"en\"", &format!("lang=\"{}\"", chosen().code()));
    index = index.replace("<html", &format!("<html data-theme=\"{}\"", theme_name(theme)));
    if system::IS_PHONE && open && options.screen.is_none() {
        index = crate::before::into_index(&index, &dir);
    }
    if system::IS_ANDROID {
        let edges = system::Insets::kept(&dir);
        if edges != system::Insets::default() {
            index = index.replace("<html", &format!("<html style=\"{}\"", edges.style()));
        }
    }
    // Shows how the layout holds up with larger system text.
    if let Ok(percent) = std::env::var("PACEBORNE_TEXT") {
        if let Ok(percent) = percent.parse::<u32>() {
            index = index.replace("<html", &format!("<html style=\"font-size:{percent}%\""));
        }
    }
    let mut config = shell::Config::new().with_custom_index(index).with_disable_context_menu(true);
    // A widget, the recording on the lock screen, or a shortcut of the system.
    #[cfg(target_os = "ios")]
    {
        crate::ios::follow();
        config = config.with_custom_event_handler(|event, _| {
            let shell::tao::event::Event::Opened { urls } = event else { return };
            for open in urls.iter().filter_map(|url| crate::said::link(url.as_str())) {
                system::event(&serde_json::json!({ "open": open }).to_string());
            }
        });
    }
    // Same colours as --page in the stylesheet.
    match theme {
        Theme::Light => config = config.with_background_color((0xF6, 0xF5, 0xF2, 0xFF)),
        Theme::Dark => config = config.with_background_color((0x0E, 0x12, 0x17, 0xFF)),
        Theme::System => {}
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let (w, h) = options.size.unwrap_or((1180.0, 820.0));
        // On a Mac the keys for copy and paste belong to the menu, so it stays there.
        #[cfg(not(target_os = "macos"))]
        {
            config = config.with_menu(None);
        }
        config = config.with_window(
            shell::WindowBuilder::new()
                .with_title("Paceborne")
                .with_window_icon(icon())
                .with_maximized(options.full)
                .with_inner_size(shell::LogicalSize::new(w, h))
                .with_min_inner_size(shell::LogicalSize::new(320.0, 480.0)),
        );
        #[cfg(any(windows, target_os = "linux"))]
        {
            config = config.with_data_directory(dir.join("webview"));
        }
    }
    LaunchBuilder::new().with_cfg(config).with_context(options).launch(Root);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn icon() -> Option<shell::tao::window::Icon> {
    let pixels = include_bytes!(concat!(env!("OUT_DIR"), "/icon.rgba"));
    shell::tao::window::Icon::from_rgba(pixels.to_vec(), 128, 128).ok()
}

fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::System => "",
        Theme::Light => "light",
        Theme::Dark => "dark",
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Next {
    Other(u32),
    /// The same person in another language, so that every sentence is made anew.
    Again,
    /// Whoever uses the app goes with all data.
    Leave,
}

/// Gives the app to somebody else on this device.
#[derive(Clone, Copy, PartialEq)]
pub struct Turn {
    next: Signal<Option<Next>>,
    count: Signal<u32>,
    /// The language that was just chosen.
    language: Signal<Option<String>>,
    /// The system tells them once, so they go along.
    insets: Signal<system::Insets>,
}

impl Turn {
    fn go(mut self, app: App, next: Next) {
        // The files can only be moved when nothing holds them.
        match Store::in_memory() {
            Ok(empty) => drop(app.store().replace(empty)),
            Err(e) => return app.warn(say!("This did not work: {e}.")),
        }
        self.insets.set(app.insets.peek().clone());
        self.language.set((next == Next::Again).then(|| app.profile.peek().language.clone()));
        self.next.set(Some(next));
    }

    pub fn to(self, app: App, person: u32) {
        self.go(app, Next::Other(person));
    }

    pub fn speak(self, app: App, language: &str) {
        app.set(|p| p.language = language.into());
        crate::before::forget(&app.dir());
        system::ask(serde_json::json!({ "do": "language", "code": language }));
        self.go(app, Next::Again);
    }

    pub fn leave(self, app: App) {
        self.go(app, Next::Leave);
    }
}

#[component]
fn Root() -> Element {
    let options = use_context::<Options>();
    let mut turn = use_context_provider(|| Turn {
        next: Signal::new(None),
        count: Signal::new(0),
        language: Signal::new(None),
        insets: Signal::new(system::Insets::default()),
    });
    // Runs when the pages of the one before are gone.
    use_effect(move || {
        let Some(next) = *turn.next.read() else { return };
        let dir = options.data_dir.clone().unwrap_or_else(system::data_dir);
        // What went wrong shows when the data is opened again.
        let _ = match next {
            Next::Other(person) => people::turn_to(&dir, person),
            Next::Again => Ok(()),
            Next::Leave => people::leave(&dir).map(|_| ()),
        };
        screens::forget();
        document::eval("window.tops = []; window.away = false;");
        turn.count += 1;
        turn.next.set(None);
    });
    if turn.next.read().is_some() {
        return rsx! {};
    }
    rsx! {
        for count in [*turn.count.read()] {
            Person { key: "{count}", first: count == 0 }
        }
    }
}

/// The app of one person.
#[component]
fn Person(first: bool) -> Element {
    let options = use_context::<Options>();
    let turn = use_context::<Turn>();
    let app = use_hook(|| {
        crate::marks::mark("page asks for its content");
        let language = turn.language.peek().clone();
        let screen = match &language {
            Some(_) => Some("settings".into()),
            None => options.screen.clone().filter(|_| first),
        };
        let mut app = App::create(&Options { screen, language: language.or(options.language.clone()), ..options })?;
        app.insets.set(turn.insets.peek().clone());
        Ok::<_, String>(app)
    });
    crate::marks::use_first_page();
    match app {
        Ok(app) => rsx! { Main { app } },
        Err(why) => rsx! {
            main { class: "page failure",
                Glyph { icon: Icon::Alert, size: 40 }
                h1 { "Your data could not be opened" }
                p { "{why}" }
                p { "Nothing was changed. Install the newest version of Paceborne, or free some storage, and start again." }
            }
        },
    }
}

#[component]
fn Main(app: App) -> Element {
    #[cfg(target_os = "android")]
    use_hook(crate::pulse::start);
    use_context_provider(|| app);
    screens::training::provide(app);
    let training = use_context::<screens::training::Training>();
    let friends = screens::friends::Friends::provide(app);
    let options = use_context::<Options>();
    let tour = options.tour && options.sample;
    use_future(move || circle::join(friends, options.clone()));
    let atlas = atlas::use_atlas(app);
    crate::ui::pictures::use_pictures();
    screens::listen::use_listen();
    screens::daily::provide(app);
    screens::training::advice::follow_readiness(training, use_context());
    let data = screens::data::provide(app, atlas);
    crate::voices::provide();
    crate::ready::provide();
    use_hook(|| crate::night::take_in(app));
    let watch = Watch::provide(app);
    watch.follow(data);
    let online = crate::online::Online::provide(app);
    online.follow(data);
    let meet = Meet::provide(app, data, friends);
    meet.follow();
    crate::given::follow(app);
    glance::follow(app, use_context::<screens::daily::Daily>(), use_context::<screens::training::Training>());
    let lock = Lock::provide(app);
    use_future(move || listen(app, atlas, data, training, watch, online, meet, lock));
    use_future(move || run::follow(app));
    use_future(move || app.settle());
    screens::fresh::use_looks(app);
    crate::before::follow(app);
    screens::quick::use_place(app);
    #[cfg(debug_assertions)]
    use_future(crate::steps::follow);
    use_future(move || async move {
        if tour {
            tour::play(app, training).await;
        }
    });
    use_effect(move || {
        let theme = app.profile.read().theme;
        document::eval(&format!(
            "document.documentElement.dataset.theme = '{}'; document.documentElement.lang = '{}';",
            theme_name(theme),
            chosen().code()
        ));
        let dark = match theme {
            Theme::System => app.phone.read().dark,
            other => other == Theme::Dark,
        };
        system::ask(serde_json::json!({ "do": "bars", "dark": dark }));
    });
    use_effect(move || {
        // Here the activity gives the page its edges, and an iPhone tells them by itself. They are kept for the next start.
        app.insets.read().keep(&app.dir());
    });
    if system::IS_ANDROID {
        use_back_button(app);
    }
    let screen = app.screen();
    let live = screen == Screen::Live;
    if *lock.closed.read() {
        // Whoever holds the phone can stop a recording, and sees nothing else.
        if !live || !run::is_on(&app.live.read()) {
            return rsx! { lock::Closed {} };
        }
    }
    if !app.profile.read().welcomed {
        return rsx! {
            main { class: "page welcome", screens::welcome::Welcome {} }
        };
    }
    let shell = match screen {
        _ if live => "shell is-live",
        Screen::Start(_) => "shell is-start",
        _ => "shell",
    };
    rsx! {
        div { class: "{shell}", onkeydown: move |e| keys(app, &e), tabindex: "-1",
            if !live { Nav {} }
            main { class: "page", id: "page",
                if *app.sample.read() && !live {
                    p { class: "sample", "Sample data: everything here is made up." }
                }
                // Only in a list does a key start a page anew, for one activity after another.
                for screen in [screen] {
                    div { key: "{screen:?}", class: "screen",
                        match screen {
                            Screen::Today => rsx! { screens::today::Today {} },
                            Screen::Train => rsx! { screens::train::Train {} },
                            Screen::Story => rsx! { screens::story::Story {} },
                            Screen::Health => rsx! { screens::health::Health {} },
                            Screen::Start(mission) => rsx! { screens::start::Start { mission } },
                            Screen::Live => rsx! { screens::live::Live {} },
                            Screen::Activity(id) => rsx! { screens::activity::ActivityPage { id } },
                            Screen::Mission(id) => rsx! { screens::story::MissionPage { id } },
                            Screen::Base => rsx! { screens::story::BasePage {} },
                            Screen::Codex => rsx! { screens::story::CodexPage {} },
                            Screen::Series(id) => rsx! { screens::story::SeriesPage { id } },
                            Screen::Settings => rsx! { screens::settings::SettingsPage {} },
                            Screen::People => rsx! { screens::people::PeoplePage {} },
                            Screen::About => rsx! { screens::settings::About {} },
                            Screen::Licences => rsx! { screens::settings::Licences {} },
                            Screen::Sensors => rsx! { screens::sensors::SensorsPage {} },
                            Screen::Values => rsx! { screens::values::Values {} },
                            Screen::Recording => rsx! { screens::recording::Recording {} },
                            Screen::Meters => rsx! { screens::meters::MetersPage {} },
                            Screen::KeepAlive => rsx! { screens::settings::KeepAlive {} },
                            Screen::Connect => rsx! { screens::connect::Connect {} },
                            Screen::HealthPrivacy => rsx! { screens::connect::Privacy {} },
                            Screen::Allowed => rsx! { screens::allowed::Allowed {} },
                            Screen::Picture(id) => rsx! { screens::picture::Picture { key: "{id}", id } },
                            Screen::Certificate(id) => rsx! { screens::certificate::CertificatePage { key: "{id}", id } },
                            Screen::Film(id) => rsx! { screens::film::Film { key: "{id}", id } },
                            Screen::Change(id) => rsx! { screens::edit::change::Change { key: "{id}", id } },
                            Screen::Data => rsx! { screens::data::YourData {} },
                            Screen::NewActivity => rsx! { screens::edit::manual::Manual {} },
                            Screen::Bin => rsx! { screens::edit::Bin {} },
                            Screen::Gear => rsx! { screens::edit::gear::GearPage {} },
                            Screen::Training(page) => rsx! { screens::training::TrainingPage { page } },
                            Screen::Music => rsx! { screens::music::MusicPage {} },
                            Screen::Voices => rsx! { screens::voices::VoicesPage {} },
                            Screen::Map(page) => rsx! { screens::maps::MapScreen { page } },
                            Screen::Kind(kind) => rsx! { screens::daily::kind::KindPage { kind } },
                            Screen::Sleep => rsx! { screens::daily::sleep::SleepPage {} },
                            Screen::Daily(page) => rsx! { screens::daily::DailyPage { page } },
                            Screen::Friends(page) => rsx! { screens::friends::FriendsPage { page } },
                            Screen::Workouts(page) => rsx! { screens::workouts::Workouts { page } },
                            Screen::Builder(page) => rsx! { screens::builder::Builder { page } },
                        }
                    }
                }
            }
            if app.starting.read().is_some() { screens::quick::Quick {} }
            ToastBar {}
        }
    }
}

/// Events from the system.
#[allow(clippy::too_many_arguments)]
async fn listen(
    mut app: App,
    atlas: crate::atlas::Atlas,
    data: screens::data::Data,
    training: screens::training::Training,
    watch: Watch,
    online: crate::online::Online,
    meet: Meet,
    lock: Lock,
) {
    let mut events = system::events();
    while let Some(event) = events.next().await {
        if let Some(insets) = event.insets {
            app.insets.set(insets);
        }
        if let Some(asked) = event.permissions {
            app.asked.set(asked);
            app.phone.set(system::phone());
        }
        if let Some(resumed) = event.resumed {
            lock.seen(resumed);
            // The first start has just read everything, and looks for news once its page is there.
            let back = resumed && !*app.awake.peek();
            app.awake.set(resumed);
            if back {
                run::stir();
                app.phone.set(system::phone());
                crate::night::take_in(app);
                app.reload();
                data.daily.reload();
                screens::connect::refresh(app);
            }
        }
        if event.back.is_some() {
            app.back();
        }
        if let Some(button) = event.player {
            document::eval(&format!("window.player?.({})", serde_json::json!(button)));
        }
        if let Some(name) = event.open {
            // A tap on the notification of a run that was cut off lets it go on.
            if name == "live" && run::is_waiting(app) {
                run::resume(app);
            }
            // The widget, the tile and the shortcut.
            if name == "go" {
                run::quick(app);
            }
            if let Some(what) = name.strip_prefix("said:") {
                crate::said::act(app, what);
            } else if let Some(screen) = Screen::from_name(&name) {
                if screen != Screen::Live || app.link.peek().is_some() {
                    app.open(screen);
                }
            }
        }
        if let Some(code) = event.scanned {
            crate::ui::pictures::scanned(code);
        }
        if event.picked.as_ref().is_some_and(Vec::is_empty) {
            data.takes_routes();
        }
        let picked = event
            .picked
            .and_then(crate::ui::pictures::take)
            .filter(|files| !files.is_empty())
            .map(|files| online.takes(files))
            .map(|files| screens::builder::take(app, files))
            .map(|files| screens::daily::diary::clinic::take(app, files))
            .map(|files| screens::workouts::take(app, training, files))
            .filter(|files| !files.is_empty());
        if let Some(files) = picked.clone().filter(|_| data.takes_routes()) {
            let read = |path: String| {
                let name = std::path::Path::new(&path).file_name()?.to_string_lossy().into_owned();
                let bytes = std::fs::read(&path).ok()?;
                if system::IS_ANDROID {
                    // It is a copy.
                    let _ = std::fs::remove_file(&path);
                }
                Some((name, bytes))
            };
            let files: Vec<_> = files.into_iter().flatten().filter_map(read).collect();
            if !files.is_empty() {
                screens::routes::read_files(app, atlas, files);
            }
        } else if let Some(files) = picked {
            data.files(files);
        }
        if let Some(found) = event.device {
            let mut all = app.found.write();
            match all.iter_mut().find(|f| f.address == found.address) {
                Some(old) => *old = found,
                None => all.push(found),
            }
        }
        if let Some(meter) = event.meter {
            let mut linked = app.linked.write();
            linked.retain(|a| *a != meter.address);
            if meter.state == 1 {
                linked.push(meter.address);
            }
        }
        if let Some(sent) = event.sent {
            screens::meters::take(app, &sent);
            screens::wrist::take(app, &sent);
        }
        if let Some(meters) = event.located {
            app.located.set(Some(meters));
        }
        if let Some(good) = event.unlocked {
            lock.answered(good);
        }
        if let Some(folder) = event.folder {
            if !meet.takes(&folder) {
                watch.choose(folder);
            }
        }
        if let Some(saved) = event.saved {
            data.saved(saved);
        }
        if event.scan_failed.is_some() {
            app.warn(if system::IS_ANDROID {
                "The phone could not search for sensors. Switch Bluetooth off and on, then try again."
            } else {
                "The search for sensors did not start. Is Bluetooth switched on, and may Paceborne use it?"
            });
        }
        if event.records_failed.is_some() {
            app.warn("Health Connect did not give the records. Try again later.");
        }
        if let Some(result) = event.health_written {
            crate::given::written(app, &result);
        }
        if event.steps_counted.is_some() {
            app.reload();
        }
        if let Some(read) = event.health_read {
            screens::fresh::take(app, &read);
        }
    }
}

/// Android asks the app when Back is pressed. Elsewhere Back walks the page history, so one entry stands for
/// "not at the start".
fn use_back_button(app: App) {
    use_future(move || async move {
        if system::IS_ANDROID {
            return;
        }
        let mut back = document::eval(
            "window.away = false;
             window.onpopstate = () => { if (window.away) { window.away = false; dioxus.send(true); } };
             await new Promise(() => {});",
        );
        while back.recv::<bool>().await.is_ok() {
            app.back();
            mark(app);
        }
    });
    let mut told = use_signal(|| None);
    use_effect(move || {
        if !system::IS_ANDROID {
            let _ = app.path.read();
            return mark(app);
        }
        let inside = app.starting.read().is_some() || is_away(&app.path.read());
        if *told.peek() != Some(inside) {
            told.set(Some(inside));
            system::ask(serde_json::json!({ "do": "inside", "on": inside }));
        }
    });
}

fn is_away(path: &[Screen]) -> bool {
    path.len() > 1 || path[0] != Screen::Today
}

fn mark(app: App) {
    let away = is_away(&app.path.peek());
    document::eval(&format!(
        "if ({away} && !window.away) {{ window.away = true; history.pushState(null, ''); }}
         else if (!{away} && window.away) {{ window.away = false; history.back(); }}"
    ));
}

fn keys(app: App, e: &KeyboardEvent) {
    if e.modifiers().intersects(Modifiers::CONTROL | Modifiers::META | Modifiers::ALT) {
        return;
    }
    match e.key() {
        Key::Escape => {
            app.back();
        }
        Key::Character(c) if app.path.peek().len() == 1 => {
            if let Some(tab) = c.parse::<usize>().ok().and_then(|n| Screen::TABS.get(n.wrapping_sub(1))) {
                app.open(tab.clone());
            }
        }
        _ => {}
    }
}

fn tab_icon(tab: &Screen) -> Icon {
    match tab {
        Screen::Train => Icon::Train,
        Screen::Story => Icon::Story,
        Screen::Health => Icon::Health,
        _ => Icon::Today,
    }
}

#[component]
fn Nav() -> Element {
    let app = use_context::<App>();
    let mut press = screens::quick::use_hold(move || run::quick(app));
    let current = app.tab();
    let on = run::is_on(&app.live.read());
    let tab = |tab: Screen| {
        let is_current = tab == current;
        let name = tab.name();
        let icon = tab_icon(&tab);
        rsx! {
            button {
                key: "{name}",
                class: "tab",
                "aria-current": if is_current { "page" },
                onclick: move |_| app.open(tab.clone()),
                Glyph { icon }
                span { "{name}" }
            }
        }
    };
    let [today, train, story, health] = Screen::TABS;
    rsx! {
        nav { class: "nav", "aria-label": "Main",
            div { class: "brand", "aria-hidden": "true",
                Mark {}
                span { "Paceborne" }
            }
            {tab(today)}
            {tab(train)}
            button {
                class: if on { "go is-on" } else { "go" },
                "aria-label": if on { "Back to the recording" } else { "Start a recording" },
                "aria-description": if !on { "Hold it to start the last sport at once" },
                onpointerdown: move |_| press.down(),
                onpointerup: move |_| press.up(),
                onpointerleave: move |_| press.up(),
                onpointercancel: move |_| press.up(),
                onclick: move |_| if press.was_held() {} else if on { app.open(Screen::Live) } else { app.open(Screen::Start(None)) },
                Glyph { icon: if on { Icon::Pulse } else { Icon::Go }, size: 28 }
                span { class: "wide", if on { "Recording" } else { "Start" } }
            }
            {tab(story)}
            {tab(health)}
            button { class: "tab wide last", onclick: move |_| app.open(Screen::Settings),
                Glyph { icon: Icon::Settings }
                span { "Settings" }
            }
        }
    }
}

/// The mark: a path that climbs to a light.
#[component]
pub fn Mark(#[props(default = 28)] size: u32) -> Element {
    rsx! {
        svg { class: "mark", view_box: "0 0 32 32", width: "{size}", height: "{size}", fill: "none", "aria-hidden": "true",
            path { class: "mark-path", d: "M5.500 26.500C13 26.500 10.500 18 16.500 16.500S22.500 11.500 23.300 9.500" }
            circle { class: "mark-lamp", cx: "24", cy: "7.500", r: "4.300" }
        }
    }
}

#[component]
fn ToastBar() -> Element {
    let mut app = use_context::<App>();
    let toast = app.toast.read().clone();
    use_effect(move || {
        let Some(number) = app.toast.read().as_ref().map(|t| t.number) else { return };
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
            if app.toast.peek().as_ref().is_some_and(|t| t.number == number) {
                app.toast.set(None);
            }
        });
    });
    let Some(toast) = toast else { return rsx! {} };
    rsx! {
        div { class: if toast.bad { "toast bad" } else { "toast" }, role: if toast.bad { "alert" } else { "status" }, key: "{toast.number}",
            if toast.cheer { span { class: "cheer", Glyph { icon: Icon::Star, size: 22 } } }
            p { "{toast.text}" }
            if let Some(id) = toast.undo.clone() {
                button { class: "text-button", onclick: move |_| app.undo(&id), "Undo" }
            }
            button { class: "icon-button", "aria-label": "Dismiss", onclick: move |_| app.toast.set(None), Glyph { icon: Icon::Close, size: 20 } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_from_today_does_back_leave_the_app() {
        assert!(!is_away(&[Screen::Today]));
        assert!(is_away(&[Screen::Health]));
        assert!(is_away(&[Screen::Today, Screen::Settings]));
    }
}
