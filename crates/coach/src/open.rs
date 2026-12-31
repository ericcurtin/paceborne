// SPDX-License-Identifier: Apache-2.0
//! Values for an assistant that runs on the same device. It speaks the Model Context Protocol, an open
//! format of questions and answers in JSON over HTTP. Off until it is switched on. This file holds no
//! connection: it checks one request and makes the answer. Nothing can be changed through it.

use crate::chat::{part, Data, Share};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const PORT: u16 = 27431;
pub const PATH: &str = "/mcp";
/// A longer request is not read.
pub const LONGEST: usize = 64 << 10;

/// The newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// Shown beside the switch.
pub const WHAT_IS_OPEN: &str = "An assistant on this device can ask for the kinds of data that you tick, and for nothing \
else. It can only read. Programs on other devices cannot reach it, and every request needs the key below. What the assistant \
does with the answers is up to the assistant: one that runs elsewhere takes them there.";

const ABOUT: &str =
    "Values of one person, measured or entered in the app Paceborne on this device. Read only. Empty means \
that nothing is known, not zero. These are no medical findings.";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    pub share: BTreeSet<Share>,
}

/// Long enough that nobody finds it by trying.
pub fn new_key() -> Option<String> {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What the switch on the page says.
pub fn title(share: Share) -> &'static str {
    match share {
        Share::Person => "Age and sex",
        Share::Training => "Training, without places",
        Share::Movement => "Steps and active minutes",
        Share::Sleep => "Time asleep",
        Share::Advice => "Today's advice of the coach",
    }
}

fn name(share: Share) -> &'static str {
    match share {
        Share::Person => "person",
        Share::Training => "training",
        Share::Movement => "movement",
        Share::Sleep => "sleep",
        Share::Advice => "advice",
    }
}

fn about(share: Share) -> &'static str {
    match share {
        Share::Person => "Age and sex as entered.",
        Share::Training => "Each training with its day, sport, distance and moving time.",
        Share::Movement => "Steps and active minutes of each day.",
        Share::Sleep => "Time asleep in the night that ended on each day.",
        Share::Advice => "What the rules of the app advise today, each with its reasons.",
    }
}

fn has_days(share: Share) -> bool {
    matches!(share, Share::Training | Share::Movement | Share::Sleep)
}

fn tool(share: Share) -> Value {
    let days = json!({ "type": "integer", "minimum": 1, "maximum": 366,
        "description": "How many days back from today, 28 without it." });
    let properties = if has_days(share) { json!({ "days": days }) } else { json!({}) };
    json!({
        "name": name(share),
        "title": title(share),
        "description": about(share),
        "inputSchema": { "type": "object", "properties": properties },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
    })
}

/// The first lines of a request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Head {
    pub method: String,
    pub path: String,
    pub host: String,
    pub origin: Option<String>,
    pub key: Option<String>,
    pub length: Option<usize>,
    /// The other side waits for a word before it sends the rest.
    pub waits: bool,
}

/// A name of this device, with or without a port.
fn is_here(host: &str) -> bool {
    let name = host.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).map_or(host, |h| h.0);
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|own| own.eq_ignore_ascii_case(name))
}

impl Head {
    /// Without the empty line at the end.
    pub fn read(text: &str) -> Option<Head> {
        let mut lines = text.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, path) = (first.next()?.to_string(), first.next()?);
        if !first.next()?.starts_with("HTTP/1.") {
            return None;
        }
        let path = path.split('?').next()?.to_string();
        let mut head = Head { method, path, ..Head::default() };
        for line in lines {
            let (name, value) = line.split_once(':')?;
            let value = value.trim();
            match name.to_ascii_lowercase().as_str() {
                "host" => head.host = value.into(),
                "origin" => head.origin = Some(value.into()),
                "authorization" => {
                    head.key = value
                        .split_once(' ')
                        .filter(|(way, _)| way.eq_ignore_ascii_case("bearer"))
                        .map(|v| v.1.trim().into());
                }
                "content-length" => head.length = Some(value.parse().ok()?),
                "expect" => head.waits = true,
                _ => {}
            }
        }
        Some(head)
    }

    /// The status of a refusal, or how long the request is. A page in a browser has another origin, and
    /// a name on the internet that points to this device has another host.
    pub fn check(&self, key: &str) -> Result<usize, u16> {
        let foreign =
            self.origin.as_deref().is_some_and(|o| !o.split_once("://").is_some_and(|(_, host)| is_here(host)));
        if foreign || !is_here(&self.host) {
            return Err(403);
        }
        let given = self.key.as_deref().unwrap_or_default().as_bytes();
        // Every byte is looked at, so the time tells nothing.
        let same = given.len() == key.len() && given.iter().zip(key.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0;
        if key.is_empty() || !same {
            return Err(401);
        }
        if self.path != PATH {
            return Err(404);
        }
        if self.method != "POST" {
            return Err(405);
        }
        match self.length {
            None => Err(411),
            Some(n) if n > LONGEST => Err(413),
            Some(n) => Ok(n),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// Nothing when the request wants no answer.
    pub text: Option<String>,
    /// What was given out.
    pub seen: Option<Share>,
}

/// `data` is missing while the values are worked out for the first time.
pub fn answer(body: &str, share: &BTreeSet<Share>, data: Option<&Data>) -> Reply {
    let fault = |id: Value, code: i32, why: &str| {
        let error = json!({ "code": code, "message": why });
        Reply { text: Some(json!({ "jsonrpc": "2.0", "id": id, "error": error }).to_string()), seen: None }
    };
    let Ok(ask) = serde_json::from_str::<Value>(body) else { return fault(Value::Null, -32700, "This is no JSON.") };
    let Some(method) = ask["method"].as_str() else {
        return fault(Value::Null, -32600, "One request with a method is needed.");
    };
    let id = match &ask["id"] {
        Value::Null => return Reply::default(),
        id @ (Value::String(_) | Value::Number(_)) => id.clone(),
        _ => return fault(Value::Null, -32600, "The id has to be a text or a number."),
    };
    let good = |result: Value, seen| Reply {
        text: Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()),
        seen,
    };
    match method {
        "initialize" => {
            let wanted = ask["params"]["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS.into_iter().find(|v| *v == wanted).unwrap_or(VERSIONS[0]);
            good(
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "paceborne", "title": "Paceborne", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": ABOUT,
                }),
                None,
            )
        }
        "ping" => good(json!({}), None),
        "tools/list" => good(json!({ "tools": share.iter().map(|s| tool(*s)).collect::<Vec<_>>() }), None),
        "tools/call" => {
            let wanted = ask["params"]["name"].as_str().unwrap_or_default();
            let Some(one) = share.iter().copied().find(|s| name(*s) == wanted) else {
                return fault(id, -32602, "There is no such tool, or it is switched off in the app.");
            };
            let days = &ask["params"]["arguments"]["days"];
            let days = match days.as_u64() {
                Some(n @ 1..=366) => n,
                None if days.is_null() => 28,
                _ => return fault(id, -32602, "The days have to be a whole number from 1 to 366."),
            };
            let said =
                |text: &str, wrong: bool| json!({ "content": [{ "type": "text", "text": text }], "isError": wrong });
            let Some(data) = data else {
                return good(said("The app is still working out the values. Ask again in a few seconds.", true), None);
            };
            let text = part(one, days, data);
            let text = if text.is_empty() { "Nothing is known for this time." } else { text.trim() };
            good(said(text, false), Some(one))
        }
        _ => fault(id, -32601, "This is not known here."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use paceborne_core::{Sport, Units};
    use paceborne_drive::facts::{Facts, What};
    use paceborne_health::Numbers;
    use paceborne_train::totals::Entry;

    const GOOD: &str = "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:27431\r\nAuthorization: Bearer abc\r\nContent-Length: 20";

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 5, d).unwrap()
    }

    fn ask(body: &str, share: &[Share]) -> (Value, Option<Share>) {
        let run = Entry {
            id: "secret-id".into(),
            day: day(1),
            sport: Sport::Run,
            meters: 5000.0,
            moving_s: 1800.0,
            ..Entry::default()
        };
        let facts = Facts::new(vec![run]).with(What::Steps, Numbers::from([(day(1), 8000.0), (day(9), 9000.0)]));
        let data =
            Data { today: day(10), person: Some("34 years".into()), facts: &facts, advice: &[], units: Units::Metric };
        let r = answer(body, &share.iter().copied().collect(), Some(&data));
        (serde_json::from_str(&r.text.unwrap()).unwrap(), r.seen)
    }

    #[test]
    fn only_this_device_with_the_key_gets_in() {
        let with = |from: &str, to: &str| Head::read(&GOOD.replace(from, to)).unwrap().check("abc");
        assert_eq!(with("", ""), Ok(20));
        assert_eq!(with("Host: 127.0.0.1", "Origin: http://localhost:3000\r\nHost: localhost"), Ok(20));
        assert_eq!(with("127.0.0.1:27431", "example.org:27431"), Err(403));
        assert_eq!(with("Host", "Origin: https://example.org\r\nHost"), Err(403));
        assert_eq!(with("Host", "Origin: null\r\nHost"), Err(403));
        assert_eq!(with("abc", "abd"), Err(401));
        assert_eq!(with("Bearer abc", "Basic abc"), Err(401));
        assert_eq!(with("/mcp", "/"), Err(404));
        assert_eq!(with("POST", "GET"), Err(405));
        assert_eq!(with("\r\nContent-Length: 20", ""), Err(411));
        assert_eq!(with("20", "2000000"), Err(413));
        assert_eq!(Head::read(GOOD).unwrap().check(""), Err(401));
        for broken in ["", "GET", "GET / FTP", "POST /mcp HTTP/1.1\r\nHost", "POST /mcp HTTP/1.1\r\nContent-Length: -1"]
        {
            assert!(Head::read(broken).is_none(), "{broken}");
        }
    }

    #[test]
    fn every_key_is_new() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert!(a.len() == 48 && a != b);
    }

    #[test]
    fn says_what_it_is_and_offers_only_what_is_ticked() {
        let (hello, _) =
            ask(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#, &[]);
        assert_eq!((&hello["id"], &hello["result"]["protocolVersion"]), (&json!(1), &json!("2025-03-26")));
        let (hello, _) = ask(r#"{"id":"a","method":"initialize","params":{"protocolVersion":"1"}}"#, &[]);
        assert_eq!(hello["result"]["protocolVersion"], VERSIONS[0]);
        let list = r#"{"id":2,"method":"tools/list"}"#;
        assert_eq!(ask(list, &[]).0["result"]["tools"], json!([]));
        let tools = ask(list, &[Share::Person, Share::Sleep]).0["result"]["tools"].clone();
        assert_eq!(tools.as_array().unwrap().iter().map(|t| &t["name"]).collect::<Vec<_>>(), ["person", "sleep"]);
        assert!(
            tools[0]["inputSchema"]["properties"]["days"].is_null()
                && tools[1]["inputSchema"]["properties"]["days"].is_object()
        );
        assert_eq!(answer(r#"{"method":"notifications/initialized"}"#, &BTreeSet::new(), None), Reply::default());
    }

    #[test]
    fn gives_the_wanted_days_and_nothing_that_is_off() {
        let call = |name: &str, days: &str| {
            format!(r#"{{"id":3,"method":"tools/call","params":{{"name":"{name}","arguments":{{{days}}}}}}}"#)
        };
        let all = [Share::Training, Share::Movement];
        let (v, seen) = ask(&call("movement", ""), &all);
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("2026-05-01: 8,000") && text.contains("2026-05-09: 9,000"), "{text}");
        assert_eq!(seen, Some(Share::Movement));
        let v = ask(&call("movement", r#""days":2"#), &all).0;
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("2026-05-01") && text.contains("2026-05-09"), "{text}");
        let v = ask(&call("training", ""), &all).0.to_string();
        assert!(v.contains("Run") && !v.contains("secret-id"), "{v}");
        assert!(ask(&call("training", r#""days":3"#), &all).0.to_string().contains("Nothing is known"));
        for (name, days) in [("sleep", ""), ("nothing", ""), ("training", r#""days":0"#), ("training", r#""days":"x""#)]
        {
            let (v, seen) = ask(&call(name, days), &all);
            assert_eq!((&v["error"]["code"], seen), (&json!(-32602), None), "{name} {days}");
        }
        let early = answer(&call("training", ""), &all.into_iter().collect(), None);
        assert!(early.text.unwrap().contains("a few seconds") && early.seen.is_none());
    }

    #[test]
    fn nonsense_is_answered_with_an_error() {
        for (body, code) in [
            ("{", -32700),
            ("[]", -32600),
            ("{}", -32600),
            (r#"{"id":[],"method":"ping"}"#, -32600),
            (r#"{"id":1,"method":"x"}"#, -32601),
        ] {
            assert_eq!(ask(body, &[]).0["error"]["code"], code, "{body}");
        }
    }
}
