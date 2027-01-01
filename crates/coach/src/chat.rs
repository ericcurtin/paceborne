// SPDX-License-Identifier: Apache-2.0
//! A chat with a language model at an address that somebody enters, such as a server on the own
//! computer. It speaks the widespread `chat/completions` format. Off until it is switched on. This
//! file only builds the request and reads the answer. `Request::shown` is what the screen shows
//! before it is sent, and it is made from the very same bytes.

use crate::advice::Advice;
use chrono::{Days, NaiveDate};
use paceborne_core::{address, Units};
use paceborne_drive::facts::{Facts, What};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Shown beside the switch.
pub const WHAT_IS_SENT: &str = "Your question, the last messages of this chat and the kinds of data that you tick go to the \
address that you enter, and to nobody else. You see the whole text before the first message and whenever you like. The one who \
runs that address can read it. With a server on your own computer it stays with you.";

/// Shown under every answer.
pub const CARE: &str = "Written by a language model. It can be wrong. It is no doctor and does not replace one.";

const MOST_MESSAGES: usize = 12;
const MOST_LETTERS: usize = 4000;
const JPEG: &str = "data:image/jpeg;base64,";

/// Kinds of data. Each one is off until it is ticked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Share {
    /// Age and sex as entered.
    Person,
    /// Sport, distance and time of the last four weeks.
    Training,
    /// Steps and active minutes of the last two weeks.
    Movement,
    Sleep,
    /// What the coach on the device says today, with its reasons.
    Advice,
}

impl Share {
    pub const ALL: [Share; 5] = [Share::Person, Share::Training, Share::Movement, Share::Sleep, Share::Advice];

    pub fn name(self) -> &'static str {
        match self {
            Share::Person => "Age and sex",
            Share::Training => "Training of the last four weeks, without places",
            Share::Movement => "Steps and active minutes of the last two weeks",
            Share::Sleep => "Time asleep in the last two weeks",
            Share::Advice => "Today's advice of the coach",
        }
    }
}

/// How the answers should be written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Length {
    #[default]
    Short,
    Full,
}

impl Length {
    pub const ALL: [Length; 2] = [Length::Short, Length::Full];

    pub fn name(self) -> &'static str {
        match self {
            Length::Short => "Short",
            Length::Full => "In detail",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Length::Short => "Answer in at most four sentences.",
            Length::Full => "Explain your answer step by step.",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    #[default]
    Plain,
    Warm,
    Direct,
}

impl Tone {
    pub const ALL: [Tone; 3] = [Tone::Plain, Tone::Warm, Tone::Direct];

    pub fn name(self) -> &'static str {
        match self {
            Tone::Plain => "Plain",
            Tone::Warm => "Warm",
            Tone::Direct => "Direct",
        }
    }

    fn rule(self) -> &'static str {
        match self {
            Tone::Plain => "Keep to the facts, without praise.",
            Tone::Warm => "Be friendly and encouraging, without overstating anything.",
            Tone::Direct => "Say clearly what should change, without softening it, and stay polite.",
        }
    }
}

/// The key is a secret: the app keeps it in the safe place of the system and not in these settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Such as `http://localhost:8080/v1`.
    pub address: String,
    pub model: String,
    pub share: BTreeSet<Share>,
    /// Photos of food and of laboratory sheets may go to the model as well.
    pub photos: bool,
    pub length: Length,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Who,
    pub content: String,
}

pub struct Data<'a> {
    pub today: NaiveDate,
    /// Such as `34 years, female`.
    pub person: Option<String>,
    pub facts: &'a Facts,
    pub advice: &'a [Advice],
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Off,
    /// Only https, or http on this device and in the home network.
    Address,
    /// The name of the model is missing.
    Model,
    Empty,
}

/// What a photo shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Photo {
    Food,
    /// The paper of a laboratory.
    Sheet,
}

impl Photo {
    fn question(self) -> &'static str {
        match self {
            Photo::Food => {
                "Which foods are in this photo? Write each one on a line of its own: the weight in grams that you \
estimate, and then a common English name of the food, such as `150 g boiled rice`. Write nothing else. When you see no food, \
write `none`."
            }
            Photo::Sheet => {
                "This is a photo of a laboratory sheet. Copy the day the sample was taken and every line with a value, \
each on a line of its own and exactly as printed: name, value, unit, reference range. Leave out names of people, addresses and \
numbers of patients. Do not explain or correct anything. When you cannot read a value, leave out its line. When this is no \
laboratory sheet, write `none`."
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

/// Never writes the key into a log.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Request to {} with {} bytes", self.url, self.body.len())
    }
}

/// One kind of data as plain text, for so many days back from today. Empty when nothing is known.
pub(crate) fn part(share: Share, days: u64, d: &Data) -> String {
    let mut out = String::new();
    let mut add = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            out.push_str(&format!("\n{title}:\n{}\n", lines.join("\n")));
        }
    };
    let from = d.today - Days::new(days.saturating_sub(1));
    let of = |what: What| -> Vec<String> {
        let all = d.facts.numbers(what).range(from..=d.today);
        all.map(|(day, v)| format!("{day}: {}", what.text(*v, d.units))).collect()
    };
    match share {
        Share::Person => add("Person", d.person.iter().cloned().collect()),
        Share::Training => {
            let line = |e: &paceborne_train::totals::Entry| {
                let far = What::Meters.text(e.meters, d.units);
                format!("{}: {}, {far}, {:.0} min", e.day, e.sport.name(), e.moving_s / 60.0)
            };
            add("Training", d.facts.entries.iter().filter(|e| e.day >= from && e.day <= d.today).map(line).collect());
        }
        Share::Movement => {
            add("Steps", of(What::Steps));
            add("Active minutes", of(What::Active));
        }
        Share::Sleep => add("Time asleep", of(What::Sleep)),
        Share::Advice => {
            let line = |a: &Advice| format!("{}: {} ({})", a.title, a.text, a.because.join("; "));
            add("Advice of today by fixed rules", d.advice.iter().map(line).collect());
        }
    }
    out
}

/// The ticked data as plain text.
pub fn context(share: &BTreeSet<Share>, d: &Data) -> String {
    let days = |one: Share| if one == Share::Training { 28 } else { 14 };
    share.iter().map(|one| part(*one, days(*one), d)).collect()
}

const RULES: &str = "You help somebody with running, movement and sleep. Answer in plain words and in the language \
of the question. Use only the data below, and say so when something is missing. Do not invent values. You are no doctor: do not \
name illnesses or change medicines, and advise a doctor for pain, chest tightness, fainting or anything that worries.";

fn ready(s: &Settings) -> Result<(), Refused> {
    if !s.on {
        return Err(Refused::Off);
    }
    if !address::is_safe(base(s)) {
        return Err(Refused::Address);
    }
    if s.model.trim().is_empty() {
        return Err(Refused::Model);
    }
    Ok(())
}

fn base(s: &Settings) -> &str {
    s.address.trim().trim_end_matches('/')
}

/// `key` may be empty, since many servers at home need none.
pub fn request(s: &Settings, key: &str, chat: &[Message], data: &Data) -> Result<Request, Refused> {
    ready(s)?;
    if chat.last().is_none_or(|m| m.role != Who::User || m.content.trim().is_empty()) {
        return Err(Refused::Empty);
    }
    let mut messages = vec![
        json!({ "role": "system", "content": format!("{RULES} {} {}\n{}", s.length.rule(), s.tone.rule(), context(&s.share, data)) }),
    ];
    for m in &chat[chat.len().saturating_sub(MOST_MESSAGES)..] {
        let text: String = m.content.chars().take(MOST_LETTERS).collect();
        messages.push(json!({ "role": m.role, "content": text }));
    }
    post(s, key, &messages)
}

/// A question about a photo, a JPEG in base64. Nothing else about the person goes with it.
pub fn look(s: &Settings, key: &str, what: Photo, jpeg: &str) -> Result<Request, Refused> {
    ready(s)?;
    if !s.photos {
        return Err(Refused::Off);
    }
    if jpeg.is_empty() {
        return Err(Refused::Empty);
    }
    let picture = json!({ "type": "image_url", "image_url": { "url": format!("{JPEG}{jpeg}") } });
    let words = json!({ "type": "text", "text": what.question() });
    post(s, key, &[json!({ "role": "user", "content": [words, picture] })])
}

fn post(s: &Settings, key: &str, messages: &[Value]) -> Result<Request, Refused> {
    let body = json!({ "model": s.model.trim(), "messages": messages, "stream": false });
    let mut headers = vec![("Content-Type", "application/json".to_string())];
    // A line break in a key could add a header of its own.
    if !key.trim().is_empty() && key.trim().chars().all(|c| c.is_ascii_graphic()) {
        headers.push(("Authorization", format!("Bearer {}", key.trim())));
    }
    let body = serde_json::to_string_pretty(&body).map_err(|_| Refused::Empty)?;
    Ok(Request { url: format!("{}/chat/completions", base(s)), headers, body })
}

impl Request {
    /// All of it as text. Only the key is covered, and a photo is given by its size.
    pub fn shown(&self) -> String {
        let headers = self.headers.iter().map(|(name, value)| match *name {
            "Authorization" => format!("{name}: Bearer (your key)\n"),
            _ => format!("{name}: {value}\n"),
        });
        let body = match self.body.split_once(JPEG) {
            Some((before, rest)) => {
                let end = rest.find('"').unwrap_or(rest.len());
                format!("{before}{JPEG} (the photo, {} kB){}", (end * 3 / 4).div_ceil(1000), &rest[end..])
            }
            None => self.body.clone(),
        };
        format!("To {}\n{}\n{body}", self.url, headers.collect::<String>())
    }
}

/// The words of the answer, or what went wrong. The answer is text from a stranger: it is shown as
/// plain text, and nothing in it is ever carried out.
pub fn read(status: u16, body: &str) -> Result<String, String> {
    let json: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    match status {
        200..=299 => {}
        401 | 403 => return Err("The address did not accept the key.".into()),
        404 => return Err("There is no chat at this address, or it does not know the model.".into()),
        429 => return Err("The address has too much to do or a limit is reached. Try again later.".into()),
        _ => return Err(paceborne_words::say!("The address answered with error {status}.")),
    }
    let text = json["choices"][0]["message"]["content"].as_str().unwrap_or_default();
    let text: String = text.chars().filter(|c| !c.is_control() || *c == '\n').take(20_000).collect();
    if text.trim().is_empty() {
        return Err("The answer was empty or in a form that is not known here.".into());
    }
    Ok(text.trim().to_string())
}

/// The lines of an answer about a photo, without signs of a list. Nothing when the model saw nothing.
pub fn lines(answer: &str) -> Option<String> {
    let clean = |l: &str| {
        let l = l.trim().trim_start_matches(['-', '*', '•', '|', '`']).trim_end_matches(['|', '`']).trim();
        let l = l.replace("**", "").replace(" | ", " ");
        // `1. ` and `2) ` count the lines.
        match l.split_once(' ') {
            Some((n, rest)) if n.strip_suffix(['.', ')']).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) => {
                rest.trim().to_string()
            }
            _ => l,
        }
    };
    let all: Vec<String> =
        answer.lines().map(clean).filter(|l| l.chars().any(char::is_alphanumeric)).take(80).collect();
    let nothing = all.is_empty() || all[0].trim_end_matches('.').eq_ignore_ascii_case("none");
    (!nothing).then(|| all.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::Sport;
    use paceborne_health::Numbers;
    use paceborne_train::totals::Entry;

    fn ask(text: &str) -> Vec<Message> {
        vec![Message { role: Who::User, content: text.into() }]
    }

    fn settings(share: &[Share]) -> Settings {
        let share = share.iter().copied().collect();
        Settings {
            on: true,
            address: "http://localhost:8080/v1/".into(),
            model: "small".into(),
            share,
            ..Settings::default()
        }
    }

    fn facts() -> Facts {
        let day = NaiveDate::from_ymd_opt(2026, 5, 9).unwrap();
        let run = Entry {
            id: "secret-id".into(),
            day,
            sport: Sport::Run,
            meters: 5000.0,
            moving_s: 1800.0,
            ..Entry::default()
        };
        Facts::new(vec![run])
            .with(What::Steps, Numbers::from([(day, 8000.0)]))
            .with(What::Sleep, Numbers::from([(day, 400.0)]))
    }

    fn data(facts: &Facts) -> Data<'_> {
        let today = NaiveDate::from_ymd_opt(2026, 5, 10).unwrap();
        Data { today, person: Some("34 years".into()), facts, advice: &[], units: Units::Metric }
    }

    #[test]
    fn off_until_all_is_set() {
        let f = facts();
        let d = data(&f);
        assert_eq!(request(&Settings::default(), "", &ask("Hi"), &d).unwrap_err(), Refused::Off);
        let with = |change: fn(&mut Settings)| {
            let mut s = settings(&[]);
            change(&mut s);
            request(&s, "", &ask("Hi"), &d).unwrap_err()
        };
        assert_eq!(with(|s| s.address = "http://example.org/v1".into()), Refused::Address);
        assert_eq!(with(|s| s.model.clear()), Refused::Model);
        assert_eq!(request(&settings(&[]), "", &ask(" "), &d).unwrap_err(), Refused::Empty);
    }

    #[test]
    fn sends_only_what_is_ticked_and_shows_it() {
        let f = facts();
        let none = request(&settings(&[]), "abc", &ask("How was my week?"), &data(&f)).unwrap();
        for word in ["34 years", "5.0", "2026-05", "8000", "8,000"] {
            assert!(!none.body.contains(word), "{word}");
        }
        assert_eq!(none.url, "http://localhost:8080/v1/chat/completions");
        let shown = none.shown();
        assert!(shown.contains(&none.body) && shown.contains("How was my week?") && !shown.contains("abc"));
        assert!(!format!("{none:?}").contains("abc"));
        let some = request(&settings(&[Share::Training, Share::Person]), "", &ask("Hi"), &data(&f)).unwrap();
        assert!(some.body.contains("2026-05-09: Run") && some.body.contains("34 years"));
        assert!(!some.body.contains("Steps:") && !some.body.contains("asleep:") && !some.body.contains("secret-id"));
        assert_eq!(some.headers.len(), 1);
        assert_eq!(request(&settings(&[]), "a\r\nX: y", &ask("Hi"), &data(&f)).unwrap().headers.len(), 1);
    }

    #[test]
    fn a_photo_goes_alone_and_only_when_allowed() {
        let mut s = settings(&[Share::Person, Share::Training]);
        assert_eq!(look(&s, "", Photo::Food, "AAAA").unwrap_err(), Refused::Off);
        s.photos = true;
        assert_eq!(look(&s, "", Photo::Food, "").unwrap_err(), Refused::Empty);
        let r = look(&s, "abc", Photo::Food, &"A".repeat(8000)).unwrap();
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["messages"].as_array().unwrap().len(), 1);
        assert!(v["messages"][0]["content"][1]["image_url"]["url"].as_str().unwrap().ends_with("AAAA"));
        let shown = r.shown();
        assert!(shown.contains("(the photo, 6 kB)\"") && shown.contains("Which foods") && !shown.contains("AAAA"));
        s.on = false;
        assert_eq!(look(&s, "", Photo::Sheet, "AAAA").unwrap_err(), Refused::Off);
    }

    #[test]
    fn signs_of_a_list_fall_away() {
        let text = "Here:\n- 150 g boiled rice\n2. **80 g** chicken breast\n\n| TSH | 2.1 | mIU/L |\n---";
        assert_eq!(lines(text).unwrap(), "Here:\n150 g boiled rice\n80 g chicken breast\nTSH 2.1 mIU/L");
        assert_eq!(lines("None."), None);
        assert_eq!(lines(" \n"), None);
        assert_eq!(lines("1.5 l water").unwrap(), "1.5 l water");
    }

    #[test]
    fn long_chats_are_cut() {
        let f = facts();
        let chat: Vec<_> = (0..41)
            .map(|n| Message { role: if n % 2 == 0 { Who::User } else { Who::Assistant }, content: "x".repeat(9000) })
            .collect();
        let r = request(&settings(&[]), "", &chat, &data(&f)).unwrap();
        let v: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(v["messages"].as_array().unwrap().len(), 13);
        assert_eq!(v["messages"][12]["content"].as_str().unwrap().len(), 4000);
    }

    #[test]
    fn reads_answers_and_errors() {
        let good = r#"{"choices":[{"message":{"role":"assistant","content":" Rest \u001b[31mtoday. "}}]}"#;
        assert_eq!(read(200, good).unwrap(), "Rest [31mtoday.");
        assert!(read(200, "<html>").is_err() && read(200, r#"{"choices":[]}"#).is_err());
        assert!(read(401, "").unwrap_err().contains("key"));
        assert!(read(500, good).unwrap_err().contains("500"));
    }
}
