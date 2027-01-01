// SPDX-License-Identifier: Apache-2.0
//! The mission text format. `docs/MISSIONS.md` describes it for people who write their own.

use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Story,
    Side,
    Interval,
    Race,
    Beginner,
    Radio,
    /// Calm, and without a fixed end.
    Supply,
    /// Exercises in a room, led by the story. No distance.
    Home,
}

impl Kind {
    pub const ALL: [(Kind, &'static str); 8] = [
        (Kind::Story, "story"),
        (Kind::Side, "side"),
        (Kind::Interval, "interval"),
        (Kind::Race, "race"),
        (Kind::Beginner, "beginner"),
        (Kind::Radio, "radio"),
        (Kind::Supply, "supply"),
        (Kind::Home, "home"),
    ];

    pub fn name(self) -> &'static str {
        Kind::ALL.iter().find(|k| k.0 == self).map_or("story", |k| k.1)
    }

    fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.iter().find(|k| k.1 == name).map(|k| k.0)
    }
}

/// When a scene begins, as a share of the planned run.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum When {
    Start,
    /// 0.0 to 1.0
    At(f32),
    /// When the planned time or distance is reached.
    End,
}

impl When {
    pub fn share(self) -> f32 {
        match self {
            When::Start => 0.0,
            When::At(x) => x,
            When::End => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effort {
    Easy,
    Steady,
    Hard,
}

impl Effort {
    pub fn name(self) -> &'static str {
        match self {
            Effort::Easy => "easy",
            Effort::Steady => "steady",
            Effort::Hard => "hard",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Beat {
    /// `who` is a cast id in lower case, `style` is empty or one word such as `whisper`.
    Say {
        who: String,
        style: String,
        text: String,
    },
    Sfx(String),
    Music(String),
    Pause(f32),
    Give {
        item: String,
        count: u32,
    },
    Set(String),
    Codex(String),
    Effort {
        effort: Effort,
        seconds: u32,
    },
    /// An exercise of the app's own collection, shown while it is done.
    Move {
        exercise: String,
        seconds: u32,
    },
    Chase {
        name: String,
        seconds: u32,
        win: Vec<Beat>,
        lose: Vec<Beat>,
    },
    Choice {
        id: String,
        seconds: u32,
        options: [String; 2],
        a: Vec<Beat>,
        b: Vec<Beat>,
    },
    If {
        flag: String,
        yes: Vec<Beat>,
        no: Vec<Beat>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub when: When,
    pub beats: Vec<Beat>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mission {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    /// The short series outside the big story that it belongs to, by its id.
    #[serde(default)]
    pub series: Option<String>,
    pub season: u32,
    /// Place in the season's order, or in that of the series.
    pub number: u32,
    pub minutes: u32,
    pub needs: Option<String>,
    pub summary: String,
    pub want: Vec<String>,
    /// Times of the day that a radio programme is best for. Without any: all of them.
    #[serde(default)]
    pub fits: Vec<String>,
    /// For a special: the first and the last day of the year it is made for, as month and day.
    pub days: Option<[(u32, u32); 2]>,
    /// Exercises to do before setting off, each with how many times.
    #[serde(default)]
    pub drills: Vec<(String, u32)>,
    pub scenes: Vec<Scene>,
}

/// Marks that are there by themselves, by the time at the start of the run.
pub const TIMES: [&str; 4] = ["morning", "afternoon", "evening", "night"];

pub fn time_of_day(hour: u32) -> &'static str {
    match hour {
        5..12 => "morning",
        12..17 => "afternoon",
        17..22 => "evening",
        _ => "night",
    }
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("line {line}: {text}")]
pub struct ParseError {
    pub line: usize,
    pub text: String,
}

fn fail<T>(line: usize, text: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError { line, text: text.into() })
}

/// The name of a recorded line. It changes when the words change, so an old recording is never
/// played for a new text.
pub fn clip_id(mission: &str, who: &str, style: &str, text: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for byte in [who, "\u{1}", style, "\u{1}", &words].iter().flat_map(|s| s.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{mission}-{:010x}", hash >> 24)
}

struct Lines<'a> {
    all: Vec<(usize, &'a str)>,
    at: usize,
}

impl<'a> Lines<'a> {
    fn next(&mut self) -> Option<(usize, &'a str)> {
        let line = self.all.get(self.at).copied();
        self.at += 1;
        line
    }

    fn last(&self) -> usize {
        self.all.last().map_or(1, |l| l.0)
    }
}

fn word(text: &str) -> (&str, &str) {
    text.split_once(char::is_whitespace).map_or((text, ""), |(a, b)| (a, b.trim()))
}

fn is_id(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn id(line: usize, text: &str, what: &str) -> Result<String, ParseError> {
    if is_id(text) {
        Ok(text.to_string())
    } else {
        fail(line, format!("{what} must use small letters, digits and dashes, found \"{text}\""))
    }
}

fn seconds(line: usize, text: &str, from: u32, to: u32) -> Result<u32, ParseError> {
    match text.parse() {
        Ok(n) if (from..=to).contains(&n) => Ok(n),
        _ => fail(line, format!("expected {from} to {to} seconds, found \"{text}\"")),
    }
}

/// A spoken line: `NAME: text` or `NAME (style): text`.
fn spoken(line: usize, text: &str) -> Result<Option<Beat>, ParseError> {
    let Some((head, words)) = text.split_once(':') else { return Ok(None) };
    let (name, style) = match head.split_once('(') {
        Some((name, rest)) => match rest.strip_suffix(')') {
            Some(style) => (name.trim(), style.trim()),
            None => return Ok(None),
        },
        None => (head.trim(), ""),
    };
    let upper = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-' || c == ' ';
    if name.is_empty() || !name.chars().all(upper) || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return Ok(None);
    }
    let words = words.trim();
    if words.is_empty() {
        return fail(line, format!("{name} says nothing"));
    }
    if !style.is_empty() && !is_id(style) {
        return fail(line, format!("a style is one word in small letters, found \"{style}\""));
    }
    Ok(Some(Beat::Say { who: name.to_lowercase().replace(' ', "-"), style: style.into(), text: words.into() }))
}

/// Reads beats up to one of `stops`, which is returned.
fn beats<'a>(lines: &mut Lines<'a>, stops: &[&'a str]) -> Result<(Vec<Beat>, &'a str), ParseError> {
    let mut out = Vec::new();
    while let Some((n, text)) = lines.next() {
        if let Some(stop) = stops.iter().find(|s| **s == text) {
            return Ok((out, stop));
        }
        if text.starts_with("scene ") && stops.is_empty() {
            lines.at -= 1;
            return Ok((out, ""));
        }
        if let Some(beat) = spoken(n, text)? {
            out.push(beat);
            continue;
        }
        let (key, rest) = word(text);
        out.push(match key {
            "sfx" => Beat::Sfx(id(n, rest, "a sound")?),
            "music" => Beat::Music(id(n, rest, "music")?),
            "pause" => match rest.parse() {
                Ok(s) if (0.1..=30.0).contains(&s) => Beat::Pause(s),
                _ => return fail(n, "a pause lasts 0.1 to 30 seconds"),
            },
            "give" => {
                let (item, count) = word(rest);
                let count = if count.is_empty() { Some(1) } else { count.parse().ok() };
                match count {
                    Some(count @ 1..=20) => Beat::Give { item: id(n, item, "an item")?, count },
                    _ => return fail(n, "give ITEM 1 to 20"),
                }
            }
            "set" => Beat::Set(id(n, rest, "a mark")?),
            "codex" => Beat::Codex(id(n, rest, "a codex page")?),
            "effort" => {
                let (name, time) = word(rest);
                let effort = match name {
                    "easy" => Effort::Easy,
                    "steady" => Effort::Steady,
                    "hard" => Effort::Hard,
                    _ => return fail(n, "effort is easy, steady or hard"),
                };
                Beat::Effort { effort, seconds: seconds(n, time, 5, 3600)? }
            }
            "move" => {
                let (name, time) = word(rest);
                Beat::Move { exercise: id(n, name, "an exercise")?, seconds: seconds(n, time, 5, 300)? }
            }
            "chase" => {
                let (name, time) = word(rest);
                let name = id(n, name, "a chase")?;
                let seconds = seconds(n, time, 20, 240)?;
                let (before, _) = beats(lines, &["win"])?;
                if !before.is_empty() {
                    return fail(n, "after chase comes \"win\"");
                }
                let (win, _) = beats(lines, &["lose"])?;
                let (lose, _) = beats(lines, &["end"])?;
                Beat::Chase { name, seconds, win, lose }
            }
            "choice" => {
                let (name, rest) = word(rest);
                let (time, texts) = word(rest);
                let name = id(n, name, "a choice")?;
                let seconds = seconds(n, time, 10, 60)?;
                let texts: Vec<&str> = texts.split('"').map(str::trim).filter(|t| !t.is_empty()).collect();
                let [first, second] = texts[..] else {
                    return fail(n, "a choice has two texts in quotes");
                };
                let (before, _) = beats(lines, &["a"])?;
                if !before.is_empty() {
                    return fail(n, "after choice comes \"a\"");
                }
                let (a, _) = beats(lines, &["b"])?;
                let (b, _) = beats(lines, &["end"])?;
                Beat::Choice { id: name, seconds, options: [first.into(), second.into()], a, b }
            }
            "if" => {
                let flag = id(n, rest, "a mark")?;
                let (yes, stop) = beats(lines, &["else", "end"])?;
                let no = if stop == "else" { beats(lines, &["end"])?.0 } else { Vec::new() };
                Beat::If { flag, yes, no }
            }
            _ => return fail(n, format!("\"{key}\" is not known here")),
        });
    }
    if stops.is_empty() {
        Ok((out, ""))
    } else {
        fail(lines.last(), format!("\"{}\" is missing", stops.join("\" or \"")))
    }
}

/// `12-30` is the 30th of December.
fn day(text: &str) -> Option<(u32, u32)> {
    let (month, day) = text.trim().split_once('-')?;
    let (month, day) = (month.parse().ok()?, day.parse().ok()?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((month, day))
}

pub fn parse(text: &str) -> Result<Mission, ParseError> {
    let all = text
        .lines()
        .enumerate()
        .map(|(n, l)| (n + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let mut lines = Lines { all, at: 0 };
    let mut mission = Mission { minutes: 30, ..Mission::default() };
    while let Some((n, text)) = lines.next() {
        let (key, rest) = word(text);
        let number = |from: u32, to: u32| match rest.parse() {
            Ok(v) if (from..=to).contains(&v) => Ok(v),
            _ => fail(n, format!("{key} is a number from {from} to {to}")),
        };
        match key {
            "mission" => mission.id = id(n, rest, "a mission")?,
            "title" => mission.title = rest.into(),
            "kind" => match Kind::from_name(rest) {
                Some(kind) => mission.kind = kind,
                None => return fail(n, format!("\"{rest}\" is not a kind of mission")),
            },
            "series" if !is_id(rest) => {
                return fail(n, "a series has a short name of small letters, digits and dashes")
            }
            "series" => mission.series = Some(rest.into()),
            "season" => mission.season = number(0, 99)?,
            "number" => mission.number = number(0, 999)?,
            "minutes" => mission.minutes = number(5, 240)?,
            "needs" => mission.needs = Some(id(n, rest, "a mission")?),
            "summary" => mission.summary = rest.into(),
            "want" => mission.want = rest.split(',').map(|w| id(n, w.trim(), "an item")).collect::<Result<_, _>>()?,
            "fits" => {
                mission.fits = rest.split(',').map(|t| t.trim().to_string()).collect();
                if let Some(time) = mission.fits.iter().find(|t| !TIMES.contains(&t.as_str())) {
                    return fail(n, format!("\"{time}\" is not a time of the day"));
                }
            }
            "days" => match rest.split_once(" to ").map(|(from, to)| (day(from), day(to))) {
                Some((Some(from), Some(to))) => mission.days = Some([from, to]),
                _ => return fail(n, "the days are written like 12-30 to 01-06, the month first"),
            },
            "drills" => {
                for part in rest.split(',') {
                    let (name, times) = part.trim().rsplit_once(' ').unwrap_or((part.trim(), ""));
                    match times.parse() {
                        Ok(times @ 1..=100) => mission.drills.push((id(n, name.trim(), "an exercise")?, times)),
                        _ => return fail(n, "a drill is an exercise and how many times, 1 to 100"),
                    }
                }
            }
            "scene" => {
                let when = match rest {
                    "start" => When::Start,
                    "end" => When::End,
                    _ => match rest.strip_suffix('%').and_then(|p| p.trim().parse::<f32>().ok()) {
                        Some(p) if p > 0.0 && p < 100.0 => When::At(p / 100.0),
                        _ => return fail(n, "a scene is at start, 1% to 99%, or end"),
                    },
                };
                if mission.scenes.last().is_some_and(|s| s.when.share() >= when.share()) {
                    return fail(n, "scenes must come in the order of the run");
                }
                let (beats, _) = beats(&mut lines, &[])?;
                if beats.is_empty() {
                    return fail(n, "the scene is empty");
                }
                mission.scenes.push(Scene { when, beats });
            }
            _ => return fail(n, format!("\"{key}\" is not known here")),
        }
    }
    let end = lines.last();
    if mission.id.is_empty() {
        return fail(1, "the first line is \"mission\" and an id");
    }
    if mission.title.is_empty() {
        return fail(end, "the title is missing");
    }
    if mission.scenes.is_empty() {
        return fail(end, "there is no scene");
    }
    Ok(mission)
}

fn write_beats(out: &mut String, beats: &[Beat], depth: usize) {
    let pad = "  ".repeat(depth);
    for beat in beats {
        let _ = match beat {
            Beat::Say { who, style, text } => {
                let name = who.to_uppercase();
                if style.is_empty() {
                    writeln!(out, "{pad}{name}: {text}")
                } else {
                    writeln!(out, "{pad}{name} ({style}): {text}")
                }
            }
            Beat::Sfx(name) => writeln!(out, "{pad}sfx {name}"),
            Beat::Music(name) => writeln!(out, "{pad}music {name}"),
            Beat::Pause(s) => writeln!(out, "{pad}pause {s}"),
            Beat::Give { item, count } => writeln!(out, "{pad}give {item} {count}"),
            Beat::Set(flag) => writeln!(out, "{pad}set {flag}"),
            Beat::Codex(page) => writeln!(out, "{pad}codex {page}"),
            Beat::Effort { effort, seconds } => writeln!(out, "{pad}effort {} {seconds}", effort.name()),
            Beat::Move { exercise, seconds } => writeln!(out, "{pad}move {exercise} {seconds}"),
            Beat::Chase { name, seconds, win, lose } => {
                let _ = writeln!(out, "{pad}chase {name} {seconds}\n{pad}win");
                write_beats(out, win, depth + 1);
                let _ = writeln!(out, "{pad}lose");
                write_beats(out, lose, depth + 1);
                writeln!(out, "{pad}end")
            }
            Beat::Choice { id, seconds, options, a, b } => {
                let _ = writeln!(out, "{pad}choice {id} {seconds} \"{}\" \"{}\"\n{pad}a", options[0], options[1]);
                write_beats(out, a, depth + 1);
                let _ = writeln!(out, "{pad}b");
                write_beats(out, b, depth + 1);
                writeln!(out, "{pad}end")
            }
            Beat::If { flag, yes, no } => {
                let _ = writeln!(out, "{pad}if {flag}");
                write_beats(out, yes, depth + 1);
                if !no.is_empty() {
                    let _ = writeln!(out, "{pad}else");
                    write_beats(out, no, depth + 1);
                }
                writeln!(out, "{pad}end")
            }
        };
    }
}

impl Mission {
    /// The mission as text, ready to share.
    pub fn to_text(&self) -> String {
        let mut out = format!("mission {}\ntitle {}\nkind {}\n", self.id, self.title, self.kind.name());
        if let Some(series) = &self.series {
            let _ = writeln!(out, "series {series}");
        }
        for (key, value) in [("season", self.season), ("number", self.number)] {
            if value > 0 {
                let _ = writeln!(out, "{key} {value}");
            }
        }
        let _ = writeln!(out, "minutes {}", self.minutes);
        if let Some(needs) = &self.needs {
            let _ = writeln!(out, "needs {needs}");
        }
        if !self.summary.is_empty() {
            let _ = writeln!(out, "summary {}", self.summary);
        }
        if !self.want.is_empty() {
            let _ = writeln!(out, "want {}", self.want.join(", "));
        }
        if let Some([from, to]) = self.days {
            let _ = writeln!(out, "days {:02}-{:02} to {:02}-{:02}", from.0, from.1, to.0, to.1);
        }
        if !self.fits.is_empty() {
            let _ = writeln!(out, "fits {}", self.fits.join(", "));
        }
        if !self.drills.is_empty() {
            let list: Vec<String> = self.drills.iter().map(|(name, times)| format!("{name} {times}")).collect();
            let _ = writeln!(out, "drills {}", list.join(", "));
        }
        for scene in &self.scenes {
            let _ = match scene.when {
                When::Start => writeln!(out, "\nscene start"),
                When::End => writeln!(out, "\nscene end"),
                When::At(x) => writeln!(out, "\nscene {}%", (x * 1000.0).round() / 10.0),
            };
            write_beats(&mut out, &scene.beats, 1);
        }
        out
    }

    /// Every beat, inner ones included, in the order of the text.
    pub fn walk<'a>(&'a self, visit: &mut dyn FnMut(&'a Beat)) {
        self.walk_scenes(&mut |_, beat| visit(beat));
    }

    /// The same, with the number of the scene, from 0.
    pub fn walk_scenes<'a>(&'a self, visit: &mut dyn FnMut(usize, &'a Beat)) {
        fn go<'a>(beats: &'a [Beat], visit: &mut dyn FnMut(&'a Beat)) {
            for beat in beats {
                visit(beat);
                match beat {
                    Beat::Chase { win: a, lose: b, .. }
                    | Beat::Choice { a, b, .. }
                    | Beat::If { yes: a, no: b, .. } => {
                        go(a, visit);
                        go(b, visit);
                    }
                    _ => {}
                }
            }
        }
        for (n, scene) in self.scenes.iter().enumerate() {
            go(&scene.beats, &mut |beat| visit(n, beat));
        }
    }

    /// A special on one of its days. They may go over the turn of the year.
    pub fn is_for(&self, month: u32, day: u32) -> bool {
        self.days.is_some_and(|[from, to]| {
            let now = (month, day);
            if from <= to {
                (from..=to).contains(&now)
            } else {
                now >= from || now <= to
            }
        })
    }

    /// A short series says on its page whether somebody comes after the runner. Then nobody else does.
    /// Neither does anybody in a race, or where the voices lead through runs and rests.
    pub fn is_quiet(&self) -> bool {
        (self.series.is_some() || self.kind == Kind::Race || self.is_led()) && self.chases() == 0
    }

    /// Its voices say when to run and when to walk.
    pub fn is_led(&self) -> bool {
        let mut led = false;
        self.walk(&mut |b| led |= matches!(b, Beat::Effort { .. }));
        led
    }

    pub fn chases(&self) -> usize {
        let mut n = 0;
        self.walk(&mut |b| n += usize::from(matches!(b, Beat::Chase { .. })));
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"
# A comment
mission s01m01
title The Long Light
kind story
season 1
number 1
minutes 25
summary A first run.
want rope, lamp-oil

scene start
  sfx radio-on
  IONA: Can you hear me?
  OLD TAM (whisper): Quiet: they are close.
  pause 1.5
  give rope 2
scene 40%
  chase quickened 60
  win
    IONA: You did it.
  lose
    if scared
      IONA: Again?
    else
      IONA: You lost the rope.
    end
  end
  choice road 25 "The bridge" "The tunnel"
  a
    set bridge
  b
    effort hard 45
    move side-plank 30
  end
scene end
  IONA: Home.
"#;

    #[test]
    fn reads_and_writes_the_same_mission() {
        let m = parse(TEXT).unwrap();
        assert_eq!((m.id.as_str(), m.minutes, m.scenes.len(), m.chases()), ("s01m01", 25, 3, 1));
        assert_eq!(
            m.scenes[0].beats[2],
            Beat::Say { who: "old-tam".into(), style: "whisper".into(), text: "Quiet: they are close.".into() }
        );
        // OLD TAM is written back as OLD-TAM, which reads the same.
        assert_eq!(parse(&m.to_text()).unwrap(), m);
    }

    #[test]
    fn says_what_is_wrong_and_where() {
        for (text, line, part) in [
            ("mission A\n", 1, "small letters"),
            ("mission a\ntitle T\nscene start\n  shout loud\n", 4, "not known"),
            ("mission a\ntitle T\nscene 40%\n  IONA: Hi\nscene 20%\n  IONA: Hi\n", 5, "order"),
            ("mission a\ntitle T\nscene start\n  chase x 60\n  win\n  lose\n", 6, "missing"),
            ("mission a\ntitle T\n", 2, "no scene"),
            ("mission a\ntitle T\ndrills squat\n", 3, "how many times"),
            ("mission a\ntitle T\nscene start\n  IONA:\n", 4, "says nothing"),
            ("mission a\ntitle T\nscene start\n  move plank 2\n", 4, "5 to 300"),
            ("mission a\ntitle T\nscene start\n  chase x 5\n  win\n  lose\n  end\n", 4, "20 to 240"),
        ] {
            let e = parse(text).unwrap_err();
            assert_eq!(e.line, line, "{e}");
            assert!(e.text.contains(part), "{e}");
        }
    }

    #[test]
    fn clip_names_follow_the_words() {
        let a = clip_id("m", "iona", "", "Can you hear me?");
        assert_eq!(a, clip_id("m", "iona", "", "Can  you hear me? "));
        assert_ne!(a, clip_id("m", "iona", "", "Can you hear us?"));
        assert_ne!(a, clip_id("m", "iona", "whisper", "Can you hear me?"));
    }
}
