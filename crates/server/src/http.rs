// SPDX-License-Identifier: Apache-2.0
//! The server on the network. It speaks plain HTTP; a proxy in front of it adds TLS.

use crate::*;
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path as At, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use paceborne_social::*;
use std::sync::Arc;

/// Room for a long track.
const BODY: usize = 8 << 20;

fn status(why: Why) -> StatusCode {
    match why {
        Why::SignIn => StatusCode::UNAUTHORIZED,
        Why::NotFound => StatusCode::NOT_FOUND,
        Why::NotAllowed => StatusCode::FORBIDDEN,
        Why::Wrong => StatusCode::BAD_REQUEST,
        Why::TooMany => StatusCode::TOO_MANY_REQUESTS,
        Why::Broken => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

macro_rules! dispatch {
    ($($call:ident)*) => {
        /// Answers the question at a path with JSON.
        pub fn answer(server: &Server, path: &str, token: Option<&str>, body: &[u8]) -> Res<String> {
            match path {
                $(<$call as Call>::PATH => {
                    let call: $call = serde_json::from_slice(body)
                        .or_else(|e| no(Why::Wrong, &format!("The server does not understand this question: {e}")))?;
                    server.call(token, call).map(|a| json(&a))
                })*
                _ => no(Why::NotFound, "This server does not know the question. It may be older than the app."),
            }
        }

        #[cfg(test)]
        pub const KNOWN: &[&str] = &[$(<$call as Call>::PATH,)*];
    };
}

dispatch! {
    Hello SignUp SignIn SignOut GetMe SetMe SetPicture GetPicture SetPassword Devices EndDevice NewInvite Leave Export
    Find GetProfile SetFollow Asks AnswerAsk DropFollower Followers SetBlock SetMute
    Share Post GetItemPicture GetNews SetSeen Unshare SharedKeys Feed GetItem GetTrack GetTogether LeaveTogether MuteItem Cheer Cheers Say Unsay
    Threads NewThread Read Write GetSentRoute LeaveThread
    Clubs SetClub GetClub JoinClub SetRole EndClub
    Events SetEvent Come EndEvent
    Challenges SetChallenge JoinChallenge GetBoard GetTold EndChallenge SetWeek Weeks
    AddSegment Segments GetSegment SetDangerous EndSegment Heat
    StartLive SendLive EndLive Lives
    Tell Reports Decide
    Files PutFile GetFile DropFile
}

/// The database works on its own thread, so that slow questions do not stop the others from coming in.
async fn work(server: Arc<Server>, job: impl FnOnce(&Server) -> Res<String> + Send + 'static) -> Res<String> {
    tokio::task::spawn_blocking(move || job(&server))
        .await
        .unwrap_or_else(|_| no(Why::Broken, "The server has a problem. Its owner finds more in the log."))
}

async fn api(State(server): State<Arc<Server>>, At(path): At<String>, head: HeaderMap, body: Bytes) -> Response {
    let token = head
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(String::from);
    let done = work(server, move |s| answer(s, &path, token.as_deref(), &body)).await;
    let (code, text) = match done {
        Ok(text) => (StatusCode::OK, text),
        Err(e) => (status(e.why), json(&e)),
    };
    (code, [(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], text).into_response()
}

fn shown(done: Res<String>, kind: &'static str) -> Response {
    sent(done, kind, "'none'")
}

/// `frames` are the web pages that may show this inside of them.
fn sent(done: Res<String>, kind: &'static str, frames: &str) -> Response {
    let (code, kind, text) = match done {
        Ok(text) => (StatusCode::OK, kind, text),
        Err(e) => {
            let body = format!("<h1>Not here</h1><p>{}</p>", pages::safe(&e.text));
            (status(e.why), "text/html; charset=utf-8", pages::page("Not here", "", &body))
        }
    };
    let safety = format!(
        "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors {frames}"
    );
    let head = [
        (header::CONTENT_TYPE, kind.into()),
        (header::CONTENT_SECURITY_POLICY, safety),
        (header::REFERRER_POLICY, "no-referrer".into()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        (header::CACHE_CONTROL, "no-store".into()),
    ];
    (code, head, text).into_response()
}

const HTML: &str = "text/html; charset=utf-8";

async fn home(State(s): State<Arc<Server>>) -> Response {
    shown(work(s, Server::home).await, HTML)
}

async fn activity(State(s): State<Arc<Server>>, At(id): At<String>) -> Response {
    shown(work(s, move |s| s.activity_page(&id)).await, HTML)
}

/// The same for a frame in the web page of somebody else.
async fn embed(State(s): State<Arc<Server>>, At(id): At<String>) -> Response {
    sent(work(s, move |s| s.embed_page(&id)).await, HTML, "*")
}

async fn live(State(s): State<Arc<Server>>, At(token): At<String>) -> Response {
    shown(work(s, move |s| s.live_page(&token)).await, HTML)
}

async fn event(State(s): State<Arc<Server>>, At(id): At<String>) -> Response {
    shown(work(s, move |s| s.event_file(id.trim_end_matches(".ics"))).await, "text/calendar; charset=utf-8")
}

pub fn routes(server: Arc<Server>) -> Router {
    let most = BODY.max(server.conf.room as usize + 10_000);
    Router::new()
        .route("/", get(home))
        .route("/a/{id}", get(activity))
        .route("/embed/{id}", get(embed))
        .route("/live/{token}", get(live))
        .route("/event/{id}", get(event))
        .route("/robots.txt", get(|| async { "User-agent: *\nDisallow: /\n" }))
        .route("/health", get(|| async { "ok" }))
        .route("/api/{path}", post(api).layer(DefaultBodyLimit::max(most)))
        .with_state(server)
}
