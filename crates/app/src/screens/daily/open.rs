// SPDX-License-Identifier: Apache-2.0
//! An assistant on this device can ask for values that somebody ticked. Nothing listens until it is
//! switched on, and then only for programs on the same device.

use super::{
    chat::{keep_key, with_data},
    data::Daily,
};
use crate::{
    model::App,
    ui::{
        icons::{Glyph, Icon},
        parts::{Head, Switch},
    },
};
use chrono::Local;
use dioxus::{core::Task, prelude::*};
use paceborne_coach::{
    chat::Share,
    open::{self, answer, new_key, Head as Asked, PATH, PORT, WHAT_IS_OPEN},
};
use paceborne_words::rsx;
use std::{io, net::Ipv4Addr, path::PathBuf, rc::Rc, time::Duration};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
};

/// The first lines of a request are not longer.
const LONGEST_HEAD: usize = 16 << 10;
/// Requests at the same time.
const MOST: usize = 8;
/// So many answers are listed on the page.
const LISTED: usize = 20;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Closed,
    Open,
    /// Another program has the port.
    Taken,
}

#[derive(Clone, Copy, PartialEq)]
struct Desk {
    state: Signal<State>,
    /// The key is made on this device and lies in a file of its own. A backup brings the settings to
    /// another device and not the key, so nothing is open there.
    key: Signal<String>,
    /// What was given out since the app was started, the newest first.
    given: Signal<Vec<(String, Share)>>,
}

fn key_file(app: App) -> PathBuf {
    app.dir().join("open-key")
}

pub fn follow(app: App, daily: Daily) {
    let mut desk = use_context_provider(|| Desk {
        state: Signal::new(State::Closed),
        key: Signal::new(std::fs::read_to_string(key_file(app)).unwrap_or_default()),
        given: Signal::new(Vec::new()),
    });
    let on = use_memo(move || daily.settings.read().open.on && !desk.key.read().is_empty());
    let mut task = use_signal(|| None::<Task>);
    use_effect(move || {
        let on = on();
        if let Some(old) = task.write().take() {
            old.cancel();
        }
        desk.state.set(State::Closed);
        if on {
            task.set(Some(spawn(listen(app, daily, desk))));
        }
    });
}

async fn listen(app: App, daily: Daily, mut desk: Desk) {
    let busy = Rc::new(());
    loop {
        let Ok(door) = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)).await else {
            desk.state.set(State::Taken);
            tokio::time::sleep(Duration::from_secs(30)).await;
            continue;
        };
        desk.state.set(State::Open);
        // A phone may close it while the app rests. Then it is opened again.
        while let Ok((line, _)) = door.accept().await {
            if Rc::strong_count(&busy) > MOST {
                continue;
            }
            let one = busy.clone();
            spawn(async move {
                let key = desk.key.peek().clone();
                let talk = talk(line, &key, |body| reply(app, daily, desk, body));
                let _ = tokio::time::timeout(Duration::from_secs(10), talk).await;
                drop(one);
            });
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

fn reply(app: App, daily: Daily, mut desk: Desk, body: &str) -> Option<String> {
    let open = daily.settings.peek().open.clone();
    // It may have been switched off since the request began.
    if !open.on {
        return None;
    }
    let known = daily.known.peek().clone();
    let reply = match known {
        Some(k) => with_data(app, daily, &k, |data| answer(body, &open.share, Some(data))),
        None => answer(body, &open.share, None),
    };
    if let Some(share) = reply.seen {
        let mut given = desk.given.write();
        given.insert(0, (Local::now().format("%H:%M").to_string(), share));
        given.truncate(LISTED);
    }
    reply.text
}

async fn send(line: &mut TcpStream, status: u16, text: &str) -> io::Result<()> {
    let name = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        _ => "Request Header Fields Too Large",
    };
    let more = match status {
        401 => "WWW-Authenticate: Bearer\r\n",
        405 => "Allow: POST\r\n",
        _ => "",
    };
    let head = format!(
        "HTTP/1.1 {status} {name}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{more}Connection: close\r\n\r\n",
        text.len()
    );
    line.write_all(head.as_bytes()).await?;
    line.write_all(text.as_bytes()).await?;
    line.shutdown().await
}

/// One request and its answer.
async fn talk(mut line: TcpStream, key: &str, reply: impl FnOnce(&str) -> Option<String>) -> io::Result<()> {
    let mut got = Vec::new();
    let end = loop {
        if let Some(n) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break n;
        }
        if got.len() > LONGEST_HEAD {
            return send(&mut line, 431, "").await;
        }
        if line.read_buf(&mut got).await? == 0 {
            return Ok(());
        }
    };
    let Some(head) = std::str::from_utf8(&got[..end]).ok().and_then(Asked::read) else {
        return send(&mut line, 400, "").await;
    };
    let length = match head.check(key) {
        Ok(length) => length,
        Err(status) => return send(&mut line, status, "").await,
    };
    let mut body = got.split_off(end + 4);
    if head.waits && body.len() < length {
        line.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
    }
    while body.len() < length {
        if line.read_buf(&mut body).await? == 0 {
            return Ok(());
        }
    }
    body.truncate(length);
    let Ok(body) = String::from_utf8(body) else { return send(&mut line, 400, "").await };
    match reply(&body) {
        Some(text) => send(&mut line, 200, &text).await,
        None => send(&mut line, 202, "").await,
    }
}

/// What most assistants take as their setting for a connection.
fn setup(key: &str) -> String {
    let one = serde_json::json!({ "mcpServers": { "paceborne": {
        "type": "http",
        "url": format!("http://127.0.0.1:{PORT}{PATH}"),
        "headers": { "Authorization": format!("Bearer {key}") },
    } } });
    serde_json::to_string_pretty(&one).unwrap_or_default()
}

/// Puts the setting on the clipboard. The page has no secure origin, so the newer way is not there.
const COPY: &str = r#"
const box = document.createElement("textarea");
box.value = document.getElementById("open-setup").textContent;
box.style.position = "fixed";
document.body.append(box);
box.select();
let done = false;
try { done = document.execCommand("copy"); } catch (e) {}
box.remove();
return done;
"#;

#[component]
pub fn OpenPage() -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut desk = use_context::<Desk>();
    let open::Settings { on, share } = daily.settings.read().open.clone();
    let key = desk.key.read().clone();
    let on = on && !key.is_empty();
    let fresh = move || {
        let new = new_key().filter(|k| keep_key(&key_file(app), k).is_ok());
        match new {
            Some(k) => {
                desk.key.set(k);
                true
            }
            None => {
                app.warn("The key could not be saved.");
                false
            }
        }
    };
    let turn = move |_| {
        let mut fresh = fresh;
        if on {
            daily.set(|s| s.open.on = false);
        } else if !desk.key.peek().is_empty() || fresh() {
            daily.set(|s| s.open.on = true);
        }
    };
    let copy = move |_| async move {
        if document::eval(COPY).join::<bool>().await.unwrap_or(false) {
            app.say("Copied");
        } else {
            app.warn("Hold a finger on the text to copy it.");
        }
    };
    let state = *desk.state.read();
    rsx! {
        Head { title: "Other assistants" }
        div { class: "columns",
            section { class: "card form",
                p { class: "with-icon", Glyph { icon: Icon::Lock, size: 20 } b { if on { "Open for programs on this device" } else { "Closed" } } }
                p { "{WHAT_IS_OPEN}" }
                if state == State::Taken { p { class: "said wrong", role: "alert", "Another program uses port {PORT}. Close it, and this opens by itself within half a minute." } }
                button { class: if on { "button second full" } else { "button lamp full" }, onclick: turn, if on { "Close" } else { "Open" } }
            }
            section {
                div { class: "section-head sub", h2 { "What they may ask for" } }
                div { class: "rows",
                    for one in Share::ALL {
                        Switch { key: "{one:?}", title: open::title(one), on: share.contains(&one), onchange: move |yes| daily.set(|s| if yes { s.open.share.insert(one); } else { s.open.share.remove(&one); }) }
                    }
                }
                p { class: "fine", if on && share.is_empty() { "Nothing is ticked, so an assistant finds nothing here." } else { "Your name, places and routes are never given out." } }
            }
            if on {
                section {
                    div { class: "section-head sub", h2 { "Connect an assistant" } }
                    div { class: "card form",
                        p { "Give this to an assistant that understands the Model Context Protocol. It works while the app is open." }
                        pre { id: "open-setup", class: "sent", "{setup(&key)}" }
                        button { class: "button second", onclick: copy, "Copy" }
                        button { class: "text-button", onclick: move |_| { let mut fresh = fresh; if fresh() { app.say("The old key no longer works"); } }, "Make a new key" }
                    }
                }
                section {
                    div { class: "section-head sub", h2 { "Given out" } }
                    if desk.given.read().is_empty() {
                        p { class: "note", "Nothing since the app was started." }
                    } else {
                        div { class: "card",
                            for (i, (at, what)) in desk.given.read().iter().enumerate() {
                                p { key: "{i}", "{at} {open::title(*what)}" }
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

    async fn ask(parts: &[&str]) -> String {
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let mut out = TcpStream::connect(door.local_addr().unwrap()).await.unwrap();
        let (line, _) = door.accept().await.unwrap();
        let asks = async {
            for part in parts {
                out.write_all(part.as_bytes()).await.unwrap();
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let mut text = String::new();
            out.read_to_string(&mut text).await.unwrap();
            text
        };
        let answers = talk(line, "abc", |body| (body != "silent").then(|| format!("<{body}>")));
        let (text, done) = tokio::join!(asks, answers);
        done.unwrap();
        text
    }

    #[test]
    fn requests_in_pieces_get_one_answer() {
        let head = "POST /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer abc\r\nContent-Length: 6\r\n";
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let whole = ask(&[head, "\r\nsi", "xxxx"]).await;
            assert!(whole.starts_with("HTTP/1.1 200 OK\r\n") && whole.ends_with("\r\n\r\n<sixxxx>"), "{whole}");
            assert!(ask(&[head, "\r\nsilent"]).await.starts_with("HTTP/1.1 202 "));
            assert!(ask(&[head, "Expect: 100-continue\r\n\r\n", "sixxxx"])
                .await
                .starts_with("HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 "));
            assert!(ask(&[&head.replace("abc", "abd"), "\r\n"]).await.starts_with("HTTP/1.1 401 "));
            assert!(ask(&["nonsense\r\n\r\n"]).await.starts_with("HTTP/1.1 400 "));
        });
    }

    #[test]
    fn the_setup_names_address_and_key() {
        let s: serde_json::Value = serde_json::from_str(&setup("abc")).unwrap();
        assert_eq!(s["mcpServers"]["paceborne"]["url"], "http://127.0.0.1:27431/mcp");
        assert_eq!(s["mcpServers"]["paceborne"]["headers"]["Authorization"], "Bearer abc");
    }
}
