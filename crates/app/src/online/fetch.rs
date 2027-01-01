// SPDX-License-Identifier: Apache-2.0
//! Asks the service for everything since the last time, one kind of value after the other. What comes
//! goes the same way as a file that somebody opens, so nothing is counted twice.

use super::{
    sign::{again, encoded, Client, OVER},
    KEY,
};
use crate::{net, screens::data::zone, secret};
use paceborne_files::take::{take, Report};
use paceborne_store::Store;
use paceborne_words::say;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::BTreeMap, io::Cursor, path::Path, time::Duration};

const DAY: i64 = 86_400_000;
/// Trackers hand in late what they measured, so the last days are asked for again.
const AGAIN: i64 = 3;
const PAGE: u32 = 5000;
/// Of one answer. A day of heart rate is the longest.
const MOST: u64 = 24 << 20;

/// The connection, as the store keeps it. The keys are not in here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub address: String,
    pub client: Client,
    pub scopes: Vec<String>,
    /// The first day that is asked for, counted from 1970.
    pub since: i64,
    /// Up to which day each kind is here.
    #[serde(default)]
    pub done: BTreeMap<String, i64>,
    #[serde(default)]
    pub last_ms: Option<i64>,
    #[serde(default)]
    pub failed: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Kept {
    pub secret: String,
    pub lasting: String,
}

#[derive(Clone, Copy)]
enum By {
    Interval,
    Sample,
    Date,
    Session,
    Night,
}

struct Type {
    name: &'static str,
    /// Part of the name of the scope that it needs.
    scope: &'static str,
    by: By,
    /// Asked for at once.
    days: i64,
}

const fn of(name: &'static str, scope: &'static str, by: By, days: i64) -> Type {
    Type { name, scope, by, days }
}

const TYPES: &[Type] = &[
    of("exercise", "activity", By::Session, 30),
    of("sleep", "sleep", By::Night, 30),
    of("steps", "activity", By::Interval, 7),
    of("distance", "activity", By::Interval, 7),
    of("floors", "activity", By::Interval, 30),
    of("active-energy-burned", "activity", By::Interval, 7),
    of("daily-vo2-max", "activity", By::Date, 90),
    of("daily-resting-heart-rate", "metrics", By::Date, 90),
    of("daily-heart-rate-variability", "metrics", By::Date, 90),
    of("daily-oxygen-saturation", "metrics", By::Date, 90),
    of("daily-respiratory-rate", "metrics", By::Date, 90),
    of("weight", "metrics", By::Sample, 90),
    of("body-fat", "metrics", By::Sample, 90),
    of("core-body-temperature", "metrics", By::Sample, 90),
    of("blood-glucose", "metrics", By::Sample, 30),
    of("hydration-log", "nutrition", By::Session, 30),
    of("heart-rate", "metrics", By::Sample, 1),
];

/// Whether Paceborne has a use for what this scope opens.
pub fn is_useful(scope: &str) -> bool {
    scope.ends_with(".readonly") && (scope.contains("location") || TYPES.iter().any(|t| scope.contains(t.scope)))
}

/// A day as `2026-05-01`.
fn date(day: i64) -> String {
    chrono::DateTime::from_timestamp_millis(day * DAY).map(|t| t.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

fn filter(t: &Type, from: i64, to: i64) -> String {
    let (field, rest) = match t.by {
        By::Interval => ("interval.start_time", "T00:00:00Z"),
        By::Sample => ("sample_time.physical_time", "T00:00:00Z"),
        By::Night => ("interval.end_time", "T00:00:00Z"),
        By::Session => ("interval.civil_start_time", ""),
        By::Date => ("date", ""),
    };
    let field = format!("{}.{field}", t.name.replace('-', "_"));
    format!("{field} >= \"{}{rest}\" AND {field} < \"{}{rest}\"", date(from), date(to))
}

pub enum Ended {
    Stopped,
    /// Nobody can go on before the user does something.
    Over(String),
}

enum Got {
    Text(String),
    /// Not offered, or not allowed.
    No,
}

struct Line<'a> {
    link: &'a Link,
    kept: &'a mut Kept,
    file: &'a Path,
    short: String,
    pause: Duration,
}

impl Line<'_> {
    fn renew(&mut self) -> Result<(), Ended> {
        let client = Client { secret: self.kept.secret.clone(), ..self.link.client.clone() };
        let keys = again(&client, &self.kept.lasting).map_err(Ended::Over)?;
        self.short = keys.short;
        // Some services give a new lasting key each time, and the old one ends.
        if !keys.lasting.is_empty() && keys.lasting != self.kept.lasting {
            self.kept.lasting = keys.lasting;
            keep(self.file, self.kept).map_err(Ended::Over)?;
        }
        Ok(())
    }

    fn get(&mut self, path: &str, go: &mut dyn FnMut() -> bool) -> Result<Got, Ended> {
        let url = format!("{}/v4/{path}", self.link.address);
        let (mut wait, mut renewed) = (Duration::from_secs(2), false);
        for _ in 0..8 {
            if self.short.is_empty() {
                self.renew()?;
            }
            if !go() {
                return Err(Ended::Stopped);
            }
            std::thread::sleep(self.pause);
            let headers = vec![("Authorization".to_string(), format!("Bearer {}", self.short))];
            let asked =
                net::wait(&net::Ask { url: url.clone(), headers, seconds: 60, most: MOST, ..net::Ask::default() });
            match asked {
                Ok((200, text)) => return Ok(Got::Text(text)),
                Ok((401, _)) if renewed => return Err(Ended::Over(OVER.into())),
                Ok((401, _)) => {
                    renewed = true;
                    self.short.clear();
                }
                // Too much at once, or the service has trouble: wait, each time longer.
                Ok((429 | 500..=599, _)) | Err(_) => {
                    for _ in 0..wait.as_millis() / 250 {
                        if !go() {
                            return Err(Ended::Stopped);
                        }
                        std::thread::sleep(self.pause.min(Duration::from_millis(250)));
                    }
                    wait = (wait * 2).min(Duration::from_secs(32));
                }
                Ok(_) => return Ok(Got::No),
            }
        }
        Err(Ended::Over(
            "The service does not answer at the moment. What came is kept, and the next time goes on from there."
                .into(),
        ))
    }

    /// Every point of one kind between two days. The pages are joined, because a quarter of an hour
    /// can lie on two of them.
    fn points(
        &mut self,
        t: &Type,
        from: i64,
        to: i64,
        go: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Vec<Value>>, Ended> {
        let size = if matches!(t.name, "exercise" | "sleep") { 25 } else { PAGE };
        let asked = format!(
            "users/me/dataTypes/{}/dataPoints:reconcile?pageSize={size}&filter={}",
            t.name,
            encoded(&filter(t, from, to))
        );
        let (mut all, mut next) = (Vec::new(), String::new());
        loop {
            let page = if next.is_empty() { asked.clone() } else { format!("{asked}&pageToken={}", encoded(&next)) };
            let Got::Text(text) = self.get(&page, go)? else { return Ok(None) };
            let Ok(mut answer) = serde_json::from_str::<Value>(&text) else { return Ok(None) };
            if let Some(Value::Array(points)) = answer.get_mut("dataPoints").map(Value::take) {
                all.extend(points);
            }
            let token = answer["nextPageToken"].as_str().unwrap_or("");
            if token.is_empty() || token == next {
                return Ok(Some(all));
            }
            next = token.into();
        }
    }
}

pub fn keep(file: &Path, kept: &Kept) -> Result<(), String> {
    let text = serde_json::to_string(kept).unwrap_or_default();
    secret::keep(file, &text).map_err(|_| "The key could not be saved. Is the storage full?".into())
}

fn bring(store: &mut Store, name: &str, data: Vec<u8>, sum: &mut Report) -> Result<(), Ended> {
    match take(store, name, Cursor::new(data), &zone, &mut |_| true) {
        Ok(r) => {
            sum.add(r);
            Ok(())
        }
        Err(paceborne_files::Error::Store(e)) => Err(Ended::Over(say!("It could not be saved: {e}."))),
        Err(e) => {
            sum.problems.push(format!("{name}: {e}"));
            Ok(())
        }
    }
}

/// Fetches what is new. `tell` hears what is being asked for and how far it is, and ends the work
/// with `false`.
pub fn fetch(
    store: &mut Store,
    file: &Path,
    today: i64,
    tell: &mut dyn FnMut(&str, f64) -> bool,
) -> Result<Report, Ended> {
    fetch_at(store, file, today, Duration::from_millis(400), tell)
}

fn fetch_at(
    store: &mut Store,
    file: &Path,
    today: i64,
    pause: Duration,
    tell: &mut dyn FnMut(&str, f64) -> bool,
) -> Result<Report, Ended> {
    let Some(mut link) = store.get::<Option<Link>>(KEY).ok().flatten() else { return Err(Ended::Stopped) };
    let kept = secret::read(file).and_then(|t| serde_json::from_str::<Kept>(&t).ok());
    let Some(mut kept) = kept else { return Err(Ended::Over(OVER.into())) };
    let asked = link.clone();
    let mut line = Line { link: &asked, kept: &mut kept, file, short: String::new(), pause };
    let has = |word: &str| asked.scopes.iter().any(|s| s.contains(word));
    let types: Vec<&Type> = TYPES.iter().filter(|t| has(t.scope)).collect();
    let mut sum = Report::default();
    let end = today + 1;
    for (i, t) in types.iter().enumerate() {
        let first = link.done.get(t.name).map_or(link.since, |d| (d - AGAIN).max(link.since));
        let mut from = first;
        while from < end {
            let to = (from + t.days).min(end);
            let part = (i as f64 + (from - first) as f64 / (end - first) as f64) / types.len() as f64;
            let what = t.name.trim_start_matches("daily-").replace('-', " ");
            let mut go = || tell(&what, part);
            let Some(points) = line.points(t, from, to, &mut go)? else {
                sum.problems.push(say!("The service does not give this to you: {what}."));
                break;
            };
            let ways: Vec<String> = points
                .iter()
                .filter(|p| has("location") && p.get("exercise").is_some())
                .filter_map(|p| p["name"].as_str().or(p["dataPointName"].as_str()).map(str::to_string))
                .collect();
            if !points.is_empty() {
                let page = json!({ "dataPoints": points }).to_string().into_bytes();
                bring(store, &format!("{}.json", t.name), page, &mut sum)?;
            }
            for name in ways {
                // An exercise without a way has nothing to give here.
                if let Got::Text(text) = line.get(&format!("{name}:exportExerciseTcx?alt=media"), &mut go)? {
                    if text.contains("<Trackpoint") {
                        bring(store, "exercise.tcx", text.into_bytes(), &mut sum)?;
                    }
                }
            }
            // The user may have ended the connection in the meantime.
            if store.get::<Option<Link>>(KEY).ok().flatten().is_none() {
                return Err(Ended::Stopped);
            }
            link.done.insert(t.name.into(), to.min(today));
            let _ = store.put(KEY, &Some(&link));
            from = to;
        }
    }
    // The way of an activity that is new itself is no second piece of news.
    sum.fuller = sum.fuller.saturating_sub(sum.activities);
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        extract::{Path as Part, Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
        Router,
    };
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<String>>>;

    fn ok(v: &Value) -> (StatusCode, String) {
        (StatusCode::OK, v.to_string())
    }

    /// A service with two pages of steps that share a quarter of an hour, and one run with its way.
    async fn points(
        State(seen): State<Seen>,
        Part(path): Part<String>,
        Query(q): Query<BTreeMap<String, String>>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        let first = {
            let mut seen = seen.lock().unwrap();
            seen.push(format!("{path} {}", q.get("filter").cloned().unwrap_or_default()));
            seen.iter().filter(|s| s.starts_with("users/me/dataTypes/steps")).count() == 1
        };
        if headers["authorization"] != "Bearer short-2" {
            return (StatusCode::UNAUTHORIZED, String::new());
        }
        let steps = |minute: u32| {
            json!({ "steps": { "count": "50", "interval": {
                "startTime": format!("2026-05-02T08:{minute:02}:00Z"), "endTime": format!("2026-05-02T08:{:02}:00Z", minute + 1) } } })
        };
        if path.contains("/steps/") {
            if first {
                return (StatusCode::TOO_MANY_REQUESTS, String::new());
            }
            return match q.get("pageToken") {
                None => ok(&json!({ "dataPoints": [steps(3)], "nextPageToken": "a/b" })),
                Some(t) => {
                    assert_eq!(t, "a/b");
                    ok(&json!({ "dataPoints": [steps(1)] }))
                }
            };
        }
        if path.ends_with(":exportExerciseTcx") {
            let point = |s: u32, lat: f64| {
                format!("<Trackpoint><Time>2026-05-02T10:{:02}:{:02}Z</Time><Position><LatitudeDegrees>{lat}</LatitudeDegrees><LongitudeDegrees>-6.1</LongitudeDegrees></Position></Trackpoint>", s / 60, s % 60)
            };
            let track: String = (0..120).map(|n| point(n * 10, 53.3 + f64::from(n) * 0.00025)).collect();
            return (StatusCode::OK, format!("<?xml version=\"1.0\"?><TrainingCenterDatabase xmlns=\"http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2\"><Activities><Activity Sport=\"Running\"><Id>2026-05-02T10:00:00Z</Id><Lap StartTime=\"2026-05-02T10:00:00Z\"><TotalTimeSeconds>1190</TotalTimeSeconds><Track>{track}</Track></Lap></Activity></Activities></TrainingCenterDatabase>"));
        }
        if path.contains("/exercise/") {
            return ok(
                &json!({ "dataPoints": [{ "dataPointName": "users/me/dataTypes/exercise/dataPoints/7", "exercise": {
                "exerciseType": "TRAIL_RUN", "activeDuration": "1190s", "interval": { "startTime": "2026-05-02T10:00:00Z", "endTime": "2026-05-02T10:19:50Z" },
                "metricsSummary": { "distanceMillimeters": 3_310_000.0 } } }] }),
            );
        }
        if path.contains("/floors/") {
            return (StatusCode::FORBIDDEN, String::new());
        }
        ok(&json!({}))
    }

    async fn token(body: String) -> (StatusCode, String) {
        if body.contains("refresh_token=gone") {
            return (StatusCode::BAD_REQUEST, r#"{"error":"invalid_grant"}"#.into());
        }
        assert!(body.contains("client_secret=hush") && body.contains("grant_type=refresh_token"), "{body}");
        ok(&json!({ "access_token": "short-2", "expires_in": 3599 }))
    }

    async fn service() -> (String, Seen) {
        let seen = Seen::default();
        let app = Router::new().route("/v4/{*path}", get(points)).route("/token", post(token)).with_state(seen.clone());
        let ear = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", ear.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(ear, app).await.unwrap() });
        (address, seen)
    }

    #[test]
    fn each_kind_is_asked_for_by_its_own_time() {
        let of = |name: &str| filter(TYPES.iter().find(|t| t.name == name).unwrap(), 20_575, 20_576);
        assert_eq!(of("heart-rate"), "heart_rate.sample_time.physical_time >= \"2026-05-02T00:00:00Z\" AND heart_rate.sample_time.physical_time < \"2026-05-03T00:00:00Z\"");
        assert_eq!(of("daily-vo2-max"), "daily_vo2_max.date >= \"2026-05-02\" AND daily_vo2_max.date < \"2026-05-03\"");
        assert!(of("exercise").starts_with("exercise.interval.civil_start_time >= \"2026-05-02\" AND"));
        assert!(of("sleep").starts_with("sleep.interval.end_time >= \"2026-05-02T00:00:00Z\""));
        assert!(is_useful("https://a.example/x.sleep.readonly") && !is_useful("https://a.example/x.sleep.writeonly"));
        assert!(!is_useful("https://a.example/x.profile.readonly"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn everything_comes_once_and_the_next_time_goes_on_from_there() {
        let (address, seen) = service().await;
        tokio::task::spawn_blocking(move || {
            let dir = std::env::temp_dir().join(format!("paceborne-online-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("online-key");
            let mut store = Store::in_memory().unwrap();
            let client = Client { id: "me".into(), token: format!("{address}/token"), ..Client::default() };
            let scopes = vec!["x.activity.readonly".to_string(), "x.location.readonly".to_string()];
            store.put(KEY, &Some(Link { address, client, scopes, since: 20_570, ..Link::default() })).unwrap();
            let none = Duration::ZERO;
            assert!(
                matches!(fetch_at(&mut store, &file, 20_576, none, &mut |_, _| true), Err(Ended::Over(_))),
                "no key yet"
            );

            keep(&file, &Kept { secret: "hush".into(), lasting: "long".into() }).unwrap();
            let Ok(sum) = fetch_at(&mut store, &file, 20_576, none, &mut |_, p| (0.0..1.0).contains(&p)) else {
                panic!("it ended")
            };
            assert_eq!((sum.activities, sum.fuller, sum.readings), (1, 0, 1), "{sum:?}");
            assert!(sum.problems.iter().any(|p| p.contains("floors")), "{:?}", sum.problems);
            let run = &store.activities().unwrap()[0];
            assert_eq!(run.sport, paceborne_core::Sport::TrailRun);
            let asked = seen.lock().unwrap().drain(..).collect::<Vec<_>>();
            assert!(asked.iter().all(|a| !a.contains("heart-rate") && !a.contains("sleep")), "{asked:?}");

            let Ok(sum) = fetch_at(&mut store, &file, 20_576, none, &mut |_, _| true) else { panic!("it ended") };
            assert_eq!((sum.activities, sum.fuller, sum.again), (0, 0, 1), "{sum:?}");
            let asked = seen.lock().unwrap().clone();
            assert!(asked.iter().any(|a| a.contains("dataTypes/steps") && a.contains(">= \"2026-04-30T")), "{asked:?}");

            assert!(matches!(fetch_at(&mut store, &file, 20_576, none, &mut |_, _| false), Err(Ended::Stopped)));
            keep(&file, &Kept { secret: "hush".into(), lasting: "gone".into() }).unwrap();
            let Err(Ended::Over(why)) = fetch_at(&mut store, &file, 20_576, none, &mut |_, _| true) else {
                panic!("it went on")
            };
            assert_eq!(why, OVER);
            secret::forget(&file);
            std::fs::remove_dir_all(&dir).unwrap();
        })
        .await
        .unwrap();
    }
}
