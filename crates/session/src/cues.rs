// SPDX-License-Identifier: Apache-2.0
//! What the coach's voice says during a run, as a list of short recorded clips. The clips are
//! listed in `cues.txt`.

use paceborne_core::{
    sport::{Rate, Sport},
    units::Units,
    workout::{Placed, StepKind},
    Live,
};
use paceborne_formats::course::{Cue, Turn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Every {
    Never,
    /// Kilometres or miles.
    Long(f64),
    Minutes(f64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CueSettings {
    pub every: Every,
    pub time: bool,
    pub distance: bool,
    pub pace: bool,
    pub split: bool,
    pub heart: bool,
    /// Start, pause, satellites and sensors.
    pub events: bool,
    /// Minutes from one reminder to drink to the next.
    pub drink: Option<u16>,
    pub loud: Loud,
    pub music: Music,
    pub coach: Coach,
}

/// Whose voice says the cues.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Coach {
    #[default]
    Recorded,
    Deeper,
    Brighter,
    /// The speech engine of the phone.
    Phone,
}

impl Coach {
    /// How much higher than the recording.
    pub fn pitch(self) -> f32 {
        match self {
            Coach::Recorded | Coach::Phone => 1.0,
            Coach::Deeper => 0.84,
            Coach::Brighter => 1.16,
        }
    }
}

/// Music that the app itself plays for the whole run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Music {
    #[default]
    None,
    /// Made by the app. Without a rate it follows the steps.
    Beat { rate: Option<u8> },
    /// The files that the runner brought.
    Files { mixed: bool },
}

/// How loud each part is, in per cent of its full strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Loud {
    pub cues: u8,
    /// Own music and the beat.
    pub music: u8,
}

impl Default for Loud {
    fn default() -> Self {
        Loud { cues: 100, music: 100 }
    }
}

impl Default for CueSettings {
    fn default() -> Self {
        CueSettings {
            every: Every::Long(1.0),
            time: true,
            distance: true,
            pace: true,
            split: false,
            heart: false,
            events: true,
            drink: None,
            loud: Loud::default(),
            music: Music::None,
            coach: Coach::Recorded,
        }
    }
}

pub type Clips = Vec<String>;

fn say(out: &mut Clips, ids: &[&str]) {
    out.extend(ids.iter().map(|s| s.to_string()));
}

/// 0 to 999.
fn number(out: &mut Clips, n: u32) {
    let n = n.min(999);
    if n >= 100 {
        say(out, &[&format!("n-{}", n / 100), "hundred"]);
        if n.is_multiple_of(100) {
            return;
        }
    }
    say(out, &[&format!("n-{}", n % 100)]);
}

/// One digit after the point, none when it is zero. True when the value was exactly one.
fn decimal(out: &mut Clips, value: f64) -> bool {
    let tenths = (value * 10.0 + 1e-6).floor() as u32;
    number(out, tenths / 10);
    if !tenths.is_multiple_of(10) {
        say(out, &["point", &format!("n-{}", tenths % 10)]);
    }
    tenths == 10
}

fn time(out: &mut Clips, seconds: f64) {
    let s = seconds.round() as u32;
    let mut part = |n: u32, one: &str, many: &str| {
        if n > 0 {
            number(out, n);
            say(out, &[if n == 1 { one } else { many }]);
        }
    };
    part(s / 3600, "hour", "hours");
    part(s / 60 % 60, "minute", "minutes");
    if s < 3600 {
        part(s % 60, "second", "seconds");
    }
}

fn distance(out: &mut Clips, units: Units, meters: f64) {
    let one = decimal(out, meters / units.long());
    say(
        out,
        &[match (units, one) {
            (Units::Metric, true) => "kilometre",
            (Units::Metric, false) => "kilometres",
            (Units::Imperial, true) => "mile",
            (Units::Imperial, false) => "miles",
        }],
    );
}

fn rate(out: &mut Clips, units: Units, sport: Sport, speed: f64) {
    if sport.rate() == Rate::Speed {
        decimal(out, speed * 3600.0 / units.long());
        say(out, &[if units == Units::Metric { "kilometres-per-hour" } else { "miles-per-hour" }]);
    } else {
        time(out, units.long() / speed);
        say(out, &[if units == Units::Metric { "per-kilometre" } else { "per-mile" }]);
    }
}

/// The summary that is read out on the way.
pub fn progress(live: &Live, split: Option<f64>, units: Units, settings: &CueSettings) -> Clips {
    let mut out = Clips::new();
    if settings.distance && live.meters > 1.0 {
        say(&mut out, &["distance"]);
        distance(&mut out, units, live.meters);
    }
    if settings.time {
        say(&mut out, &["time"]);
        time(&mut out, live.moving_s);
    }
    let sport = live.sport;
    let known = |v: Option<f64>| v.filter(|s| *s > units.long() / 3000.0);
    if let Some(speed) = known(live.avg_speed).filter(|_| settings.pace) {
        say(&mut out, &[if sport.rate() == Rate::Speed { "average-speed" } else { "average-pace" }]);
        rate(&mut out, units, sport, speed);
    }
    if let Some(speed) = known(split).filter(|_| settings.split) {
        say(&mut out, &["split"]);
        rate(&mut out, units, sport, speed);
    }
    if let Some(heart) = live.heart.filter(|_| settings.heart) {
        say(&mut out, &["heart-rate"]);
        number(&mut out, u32::from(heart));
    }
    out
}

pub fn step(placed: &Placed) -> Clips {
    if let Some(station) = &placed.step.station {
        return one(if station.is_run() { "run-now" } else { "go" });
    }
    let mut out = Clips::new();
    if placed.rounds > 1 && placed.round == placed.rounds && placed.step.kind == StepKind::Work {
        say(&mut out, &["last-one"]);
    }
    say(
        &mut out,
        &[match placed.step.kind {
            StepKind::WarmUp => "warm-up",
            StepKind::Work => "hard-now",
            StepKind::Recover => "easy-now",
            StepKind::Walk => "walk-now",
            StepKind::CoolDown => "cool-down",
        }],
    );
    out
}

/// "Ahead by twelve seconds." Nothing when it is even.
pub fn gap(ahead: f64) -> Clips {
    let mut out = Clips::new();
    if ahead.abs() >= 0.5 {
        say(&mut out, &[if ahead > 0.0 { "ahead-by" } else { "behind-by" }]);
        time(&mut out, ahead.abs());
    }
    out
}

/// In the middle of a segment, with the seconds ahead of the time that is raced.
pub fn half_of_segment(ahead: Option<f64>) -> Clips {
    let mut out = one("halfway");
    out.extend(ahead.map(gap).unwrap_or_default());
    out
}

/// The time on a segment at its end, and the seconds ahead of the best one before.
pub fn segment(seconds: f64, ahead: Option<f64>) -> Clips {
    let mut out = Clips::new();
    if ahead.is_some_and(|a| a > 0.0) {
        say(&mut out, &["personal-best"]);
    }
    say(&mut out, &["time"]);
    time(&mut out, seconds);
    out.extend(ahead.map(gap).unwrap_or_default());
    out
}

pub fn one(id: &str) -> Clips {
    vec![id.to_string()]
}

/// Said at the start.
pub fn began(sport: Sport) -> &'static str {
    match sport {
        s if s.is_run() => "run-started",
        s if s.is_walk() => "walk-started",
        s if s.is_ride() => "ride-started",
        _ => "workout-started",
    }
}

/// Said at the end.
pub fn ended(sport: Sport) -> &'static str {
    match sport {
        s if s.is_run() => "run-finished",
        s if s.is_walk() => "walk-finished",
        s if s.is_ride() => "ride-finished",
        _ => "workout-finished",
    }
}

/// The way to go, or nothing for a mere note.
fn turn(turn: Turn) -> Option<&'static str> {
    Some(match turn {
        Turn::Left => "turn-left",
        Turn::Right => "turn-right",
        Turn::SharpLeft => "turn-sharp-left",
        Turn::SharpRight => "turn-sharp-right",
        Turn::SlightLeft => "keep-left",
        Turn::SlightRight => "keep-right",
        Turn::Straight => "straight-on",
        Turn::UTurn => "turn-around",
        _ => return None,
    })
}

pub fn turn_now(at: Turn) -> Clips {
    turn(at).map(one).unwrap_or_default()
}

/// The name of a clip with these words. It changes when they do.
fn place_id(words: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in words.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("place-{:010x}", hash >> 24)
}

/// The words at a place on the route, with the name of their clip. No voice pack has them, so the
/// speech engine of the phone says them.
pub fn place(cue: &Cue) -> Option<(String, String)> {
    if cue.turn.is_way() {
        return None;
    }
    let kind = if cue.turn == Turn::Note { "" } else { cue.turn.name() };
    let name = if cue.name.trim().is_empty() { kind } else { cue.name.trim() };
    let note = if cue.note.trim() == name { "" } else { cue.note.trim() };
    let words = [name, note].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(". ");
    let words: String = words.chars().take(200).collect();
    (!words.is_empty()).then(|| (place_id(&words), words))
}

/// "One hundred and fifty metres. Turn left."
pub fn turn_soon(at: Turn, meters: f64, units: Units) -> Clips {
    let Some(turn) = turn(at) else { return Clips::new() };
    let mut out = Clips::new();
    let (value, name) = if units == Units::Metric { (meters, "metres") } else { (meters / 0.3048, "feet") };
    let step = if value < 95.0 { 10.0 } else { 50.0 };
    number(&mut out, ((value / step).round() * step) as u32);
    say(&mut out, &[name, turn]);
    out
}

/// The clips to read instead of hearing them: "Distance 5.2 kilometres. Time 31 minutes."
pub fn words(clips: &[String]) -> String {
    let texts: HashMap<&str, &str> = include_str!("../cues.txt").lines().filter_map(|l| l.split_once(": ")).collect();
    let mut out = String::new();
    let mut whole: Option<u32> = None;
    let mut clips = clips.iter().map(String::as_str).peekable();
    while let Some(clip) = clips.next() {
        if let Some(n) = clip.strip_prefix("n-").and_then(|n| n.parse::<u32>().ok()) {
            if out.ends_with('.') {
                out.push_str(&n.to_string());
            } else {
                whole = Some(whole.unwrap_or_default() + n);
            }
        } else if clip == "hundred" {
            whole = whole.map(|n| n * 100);
        } else if let Some(text) = texts.get(clip).filter(|_| clip != "point") {
            if !out.is_empty() {
                out.push_str(if text.starts_with(char::is_uppercase) { ". " } else { " " });
            }
            out.push_str(text);
        }
        let more = clips.peek().is_some_and(|next| next.starts_with("n-") || *next == "hundred");
        if let Some(n) = whole.filter(|_| !more) {
            // A number at the start begins a new sentence, as in "Last one. 150 metres".
            out.push_str(if out.is_empty() { "" } else { " " });
            out.push_str(&n.to_string());
            whole = None;
            if clips.peek() == Some(&"point") {
                out.push('.');
            }
        }
    }
    if !out.is_empty() {
        out.push('.');
    }
    out
}

/// Every clip that can be asked for.
pub fn all() -> Vec<String> {
    let mut out: Clips = (0..100).map(|n| format!("n-{n}")).collect();
    say(
        &mut out,
        &[
            "hundred",
            "point",
            "kilometre",
            "kilometres",
            "mile",
            "miles",
            "minute",
            "minutes",
            "second",
            "seconds",
            "hour",
            "hours",
            "distance",
            "time",
            "average-pace",
            "average-speed",
            "split",
            "per-kilometre",
            "per-mile",
            "kilometres-per-hour",
            "miles-per-hour",
            "heart-rate",
            "last-one",
            "warm-up",
            "hard-now",
            "easy-now",
            "walk-now",
            "run-now",
            "cool-down",
            "run-started",
            "run-finished",
            "walk-started",
            "walk-finished",
            "ride-started",
            "ride-finished",
            "workout-started",
            "workout-finished",
            "paused",
            "resumed",
            "gps-lost",
            "gps-found",
            "heart-rate-lost",
            "heart-rate-connected",
            "speed-up",
            "slow-down",
            "ten-seconds",
            "halfway",
            "goal-reached",
            "lap",
            "metres",
            "feet",
            "turn-left",
            "turn-right",
            "turn-sharp-left",
            "turn-sharp-right",
            "keep-left",
            "keep-right",
            "straight-on",
            "turn-around",
            "arrived",
            "off-route",
            "back-on-route",
            "drink",
        ],
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(clips: Clips) -> String {
        clips.join(" ")
    }

    #[test]
    fn can_be_read_instead() {
        let live =
            Live { meters: 5230.0, moving_s: 2023.0, avg_speed: Some(2.59), heart: Some(138), ..Live::default() };
        let all = CueSettings { heart: true, ..CueSettings::default() };
        assert_eq!(
            super::words(&progress(&live, None, Units::Metric, &all)),
            "Distance 5.2 kilometres. Time 33 minutes 43 seconds. Average pace 6 minutes 26 seconds per kilometre. Heart rate 138."
        );
        assert_eq!(super::words(&turn_soon(Turn::Left, 131.0, Units::Metric)), "150 metres. Turn left.");
        assert_eq!(super::words(&turn_soon(Turn::Left, 100.0, Units::Metric)), "100 metres. Turn left.");
        assert_eq!(super::words(&gap(12.0)), "Ahead by 12 seconds.");
        assert_eq!(super::words(&one("paused")), "Paused.");
        assert_eq!(super::words(&[]), "");
        assert!(all_clips_have_words());
    }

    fn all_clips_have_words() -> bool {
        all().iter().filter(|c| *c != "hundred" && *c != "point").all(|c| super::words(&one(c)).len() > 1)
    }

    #[test]
    fn everything_that_is_said_was_recorded() {
        let lines = include_str!("../cues.txt");
        let recorded: Vec<&str> = lines.lines().filter_map(|l| Some(l.split_once(": ")?.0)).collect();
        for clip in all() {
            assert!(recorded.contains(&clip.as_str()), "{clip}");
        }
        let known = all();
        for sport in Sport::ALL {
            assert!([began(*sport), ended(*sport)].iter().all(|c| known.contains(&c.to_string())), "{sport:?}");
        }
    }

    #[test]
    fn says_the_name_of_a_place() {
        let cue = |turn, name: &str, note: &str| Cue { turn, name: name.into(), note: note.into(), ..Cue::default() };
        let words = |c| place(&c).map(|p| p.1);
        assert_eq!(words(cue(Turn::Note, "Old pump", "Safe to drink")).as_deref(), Some("Old pump. Safe to drink"));
        assert_eq!(words(cue(Turn::Water, "", "")).as_deref(), Some("Water"));
        assert_eq!(words(cue(Turn::Note, " ", "")), None);
        assert_eq!(words(cue(Turn::Left, "High Street", "")), None);
        let id = |name| place(&cue(Turn::Note, name, "")).unwrap().0;
        assert!(id("Pump") == id("Pump") && id("Pump") != id("Bench"));
    }

    #[test]
    fn says_turns_with_round_distances() {
        assert_eq!(words(turn_soon(Turn::Left, 131.0, Units::Metric)), "n-1 hundred n-50 metres turn-left");
        assert_eq!(words(turn_soon(Turn::SlightRight, 43.0, Units::Metric)), "n-40 metres keep-right");
        assert_eq!(words(turn_soon(Turn::UTurn, 100.0, Units::Imperial)), "n-3 hundred n-50 feet turn-around");
        assert!(turn_soon(Turn::Water, 100.0, Units::Metric).is_empty() && turn_now(Turn::Note).is_empty());
        let known = all();
        for t in Turn::ALL {
            assert!(turn_now(t).iter().all(|c| known.contains(c)), "{t:?}");
        }
    }

    #[test]
    fn reads_numbers_as_people_do() {
        let live = Live { meters: 5004.0, moving_s: 1507.0, avg_speed: Some(5004.0 / 1507.0), ..Live::default() };
        let text = words(progress(&live, None, Units::Metric, &CueSettings::default()));
        assert_eq!(
            text,
            "distance n-5 kilometres time n-25 minutes n-7 seconds average-pace n-5 minutes n-1 second per-kilometre"
        );
        let live = Live { heart: Some(152), sport: Sport::Ride, avg_speed: Some(7.5), ..live };
        let settings = CueSettings { heart: true, time: false, ..CueSettings::default() };
        let text = words(progress(&live, None, Units::Metric, &settings));
        assert_eq!(text, "distance n-5 kilometres average-speed n-27 kilometres-per-hour heart-rate n-1 hundred n-52");
        let live = Live { meters: Units::Imperial.long(), moving_s: 3720.0, ..Live::default() };
        let text = words(progress(&live, None, Units::Imperial, &CueSettings::default()));
        assert_eq!(text, "distance n-1 mile time n-1 hour n-2 minutes");
        let live = Live { meters: 1500.0, ..Live::default() };
        assert!(
            words(progress(&live, None, Units::Metric, &CueSettings::default())).contains("n-1 point n-5 kilometres")
        );
    }

    #[test]
    fn asks_only_for_listed_clips() {
        let all = all();
        for meters in [900.0, 1000.0, 12_345.0, 112_000.0] {
            for sport in [Sport::Run, Sport::Ride] {
                for units in [Units::Metric, Units::Imperial] {
                    let live = Live {
                        sport,
                        meters,
                        moving_s: meters / 2.9,
                        avg_speed: Some(2.9),
                        heart: Some(200),
                        ..Live::default()
                    };
                    let settings = CueSettings { split: true, heart: true, ..CueSettings::default() };
                    for clip in progress(&live, Some(3.1), units, &settings) {
                        assert!(all.contains(&clip), "{clip}");
                    }
                }
            }
        }
    }
}
