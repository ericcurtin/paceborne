// SPDX-License-Identifier: Apache-2.0
//! Computers can look into a folder for new activity files while the app is open.

use crate::{
    model::App,
    screens::data::{zone, Data},
    system,
    ui::icons::{Glyph, Icon},
};
use dioxus::prelude::*;
use paceborne_files::{
    take::Report,
    watch::{Folder, KEY},
    Error,
};
use paceborne_store::Store;
use paceborne_words::{rsx, say};
use std::{path::PathBuf, time::Duration};

const PAUSE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, PartialEq)]
pub struct Watch {
    app: App,
    path: Signal<Option<PathBuf>>,
    /// The folder is away, such as a drive that was taken out.
    gone: Signal<bool>,
}

impl Watch {
    pub fn provide(app: App) -> Watch {
        use_context_provider(|| {
            let kept = app.store().borrow().get::<Option<Folder>>(KEY).ok().flatten();
            Watch { app, path: Signal::new(kept.map(|f| f.path)), gone: Signal::new(false) }
        })
    }

    pub fn choose(mut self, path: PathBuf) {
        if self.app.store().borrow().put(KEY, &Some(Folder::new(path.clone()))).is_err() {
            return self.app.warn("This could not be saved. Is the storage full?");
        }
        self.gone.set(false);
        self.path.set(Some(path));
    }

    fn stop(mut self) {
        let _ = self.app.store().borrow().put(KEY, &None::<Folder>);
        self.path.set(None);
    }

    /// Looks now and then for as long as the app is open.
    pub fn follow(mut self, data: Data) {
        use_future(move || async move {
            if system::IS_PHONE || *self.app.sample.peek() {
                return;
            }
            loop {
                tokio::time::sleep(PAUSE).await;
                if self.path.peek().is_none() || data.is_working() {
                    continue;
                }
                // A folder on the network can take its time.
                let (sender, answer) = tokio::sync::oneshot::channel();
                let dir = self.app.dir();
                std::thread::spawn(move || {
                    let _ = sender.send(look(&dir));
                });
                match answer.await {
                    Ok(Ok(Some(report))) => {
                        let text = said(&report);
                        data.came_in(&report);
                        self.app.say(text);
                    }
                    Ok(Err(Error::Io(_))) => self.gone.set(true),
                    Ok(Ok(None)) if *self.gone.peek() => self.gone.set(false),
                    _ => {}
                }
            }
        });
    }
}

fn look(dir: &std::path::Path) -> Result<Option<Report>, Error> {
    let mut store = Store::open(dir)?;
    match store.get::<Option<Folder>>(KEY)? {
        Some(mut folder) => folder.look(&mut store, &zone),
        None => Ok(None),
    }
}

fn said(r: &Report) -> String {
    let count = crate::ui::counted;
    match (r.activities, r.fuller, r.problems.len()) {
        (0, 0, 0) => "The new files in your folder hold nothing new.".into(),
        (0, 0, n) => say!("{} in your folder could not be read.", count(n, "file", "files")),
        (a, f, _) => say!("From your folder: {}.", count(a + f, "activity", "activities")),
    }
}

#[component]
pub fn Setting() -> Element {
    let watch = use_context::<Watch>();
    let path = watch.path.read().clone();
    rsx! {
        section { class: "card data",
            h2 { "Watch a folder" }
            if let Some(path) = path {
                p { "New activity files in this folder come in by themselves while Paceborne is open." }
                p { class: "path", "{path.display()}" }
                if *watch.gone.read() { p { class: "care", role: "status", "The folder cannot be read at the moment." } }
                button { class: "button second", onclick: move |_| watch.stop(), "Stop watching" }
            } else {
                p { "Choose the folder that your watch or another program copies its files into. Paceborne reads them there and changes nothing." }
                button { class: "button second", onclick: move |_| system::act("folder"), Glyph { icon: Icon::Plus, size: 20 } "Choose the folder" }
            }
        }
    }
}
