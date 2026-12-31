// SPDX-License-Identifier: Apache-2.0
//! The missions, cast and codex that come with the app. The texts live in the `story` folder.

use crate::format::{parse, Beat, Kind, Mission};
use serde::Serialize;
use std::{collections::BTreeSet, sync::OnceLock};

include!(concat!(env!("OUT_DIR"), "/texts.rs"));

/// Sounds that a mission may ask for. The audio crate draws them.
pub const SFX: [&str; 20] = [
    "radio-on",
    "radio-off",
    "static",
    "door",
    "gate",
    "footsteps",
    "bell",
    "foghorn",
    "waves",
    "gulls",
    "wind",
    "rain",
    "thunder",
    "engine",
    "crash",
    "flare",
    "drift-far",
    "drift-near",
    "cheer",
    "heartbeat",
];

pub const MUSIC: [&str; 6] = ["theme", "calm", "tension", "chase", "hope", "loss"];

/// Styles a line may have.
pub const STYLES: [&str; 8] = ["", "whisper", "shout", "radio", "sad", "warm", "afraid", "laughing"];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub role: String,
    pub about: String,
    /// Such as `woman, 34, Scottish`; the voice is chosen to fit.
    pub voice: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub text: String,
}

impl Page {
    /// Somebody wrote it to somebody.
    pub fn is_letter(&self) -> bool {
        self.text.split("\n\n").any(|p| p.trim_start_matches('*').starts_with("Dear "))
    }
}

/// A page from behind the story, open once the mission `needs` is done.
pub struct Extra {
    pub needs: String,
    pub page: Page,
}

#[derive(PartialEq)]
pub struct Puzzle {
    pub needs: String,
    answers: Vec<String>,
    pub hint: String,
    /// What somebody says when it is solved.
    pub found: String,
    pub page: Page,
}

impl Puzzle {
    pub fn is_right(&self, answer: &str) -> bool {
        self.answers.contains(&bare(answer))
    }

    /// The flag in the progress of a person who solved it.
    pub fn flag(&self) -> String {
        format!("solved-{}", self.page.id)
    }
}

/// Only what counts in an answer: small letters and digits.
fn bare(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Takes the lines with these keys off the head of a page.
fn take_keys<const N: usize>(page: &mut Page, keys: [&str; N]) -> [String; N] {
    let (head, body) = page.text.split_once("\n\n").unwrap_or((&page.text, ""));
    let found = keys.map(|key| {
        let line = head.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '));
        line.unwrap_or_default().trim().to_string()
    });
    page.text = body.trim().into();
    found
}

fn extras(text: &str) -> Vec<Extra> {
    pages(text)
        .into_iter()
        .map(|mut page| {
            let [needs] = take_keys(&mut page, ["needs"]);
            Extra { needs, page }
        })
        .collect()
}

fn puzzles(text: &str) -> Vec<Puzzle> {
    pages(text)
        .into_iter()
        .map(|mut page| {
            let [needs, answer, hint, found] = take_keys(&mut page, ["needs", "answer", "hint", "found"]);
            Puzzle { needs, answers: answer.split('|').map(bare).collect(), hint, found, page }
        })
        .collect()
}

/// A page of the walking story.
pub struct Stretch {
    /// The steps of all days since the beginning that open it.
    pub at: u32,
    pub page: Page,
}

fn walk(text: &str) -> Vec<Stretch> {
    let mut at = 0;
    let mut out = Vec::new();
    for mut page in pages(text) {
        let [steps] = take_keys(&mut page, ["steps"]);
        at += steps.parse().unwrap_or(5000);
        out.push(Stretch { at, page });
    }
    out
}

/// A few missions that belong together and stand outside the big story, with the letters that
/// open on the way.
pub struct Series {
    /// One line for the list.
    pub short: String,
    pub page: Page,
    pub letters: Vec<Extra>,
}

/// The parts with `needs` are the letters of the series before them.
fn series(text: &str) -> Vec<Series> {
    let mut out: Vec<Series> = Vec::new();
    for mut page in pages(text) {
        let [needs, short] = take_keys(&mut page, ["needs", "short"]);
        match out.last_mut() {
            Some(last) if !needs.is_empty() => last.letters.push(Extra { needs, page }),
            _ => out.push(Series { short, page, letters: Vec::new() }),
        }
    }
    out
}

pub struct Library {
    pub missions: Vec<Mission>,
    pub cast: Vec<Person>,
    pub codex: Vec<Page>,
    pub extras: Vec<Extra>,
    pub puzzles: Vec<Puzzle>,
    pub series: Vec<Series>,
    /// The slow story that goes on with the steps of every day.
    pub walk: Vec<Stretch>,
}

impl Library {
    pub fn mission(&self, id: &str) -> Option<&Mission> {
        self.missions.iter().find(|m| m.id == id)
    }

    /// The missions that come after this one in its part of the story.
    pub fn after(&self, id: &str) -> impl Iterator<Item = &Mission> {
        let place = self.missions.iter().position(|m| m.id == id);
        let part = |m: &Mission| (m.series.is_none().then_some(m.kind), m.series.clone());
        let here = place.map(|i| part(&self.missions[i]));
        self.missions
            .iter()
            .skip(place.map_or(usize::MAX, |i| i + 1))
            .filter(move |m| here.as_ref().is_some_and(|h| *h == part(m)))
    }

    /// The missions of a series in their order.
    pub fn in_series<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Mission> + 'a {
        self.missions.iter().filter(move |m| m.series.as_deref() == Some(id))
    }

    /// The radio programmes that can go out now, the best one first: not heard before, and made for
    /// this time of the day. `done` knows the missions that were finished.
    pub fn programmes(&self, time: &str, done: impl Fn(&str) -> bool) -> Vec<&Mission> {
        let open = |m: &&Mission| m.kind == Kind::Radio && m.needs.as_deref().is_none_or(&done);
        let mut all: Vec<&Mission> = self.missions.iter().filter(open).collect();
        let fits = |m: &Mission| match m.fits.as_slice() {
            [] => 1,
            fits if fits.iter().any(|f| f == time) => 0,
            _ => 2,
        };
        all.sort_by_key(|m| (done(&m.id), fits(m)));
        all
    }

    /// The mission that opens a page of the codex, and the number of the scene.
    pub fn opened_in(&self, page: &str) -> Option<(&Mission, usize)> {
        self.missions.iter().find_map(|m| {
            let mut scene = None;
            m.walk_scenes(&mut |n, beat| {
                if matches!(beat, Beat::Codex(p) if p == page) {
                    scene = scene.or(Some(n));
                }
            });
            Some((m, scene?))
        })
    }

    /// How many pages of the walking story are open after so many steps.
    pub fn pages_after(&self, steps: f64) -> usize {
        self.walk.iter().take_while(|s| f64::from(s.at) <= steps).count()
    }

    pub fn person(&self, id: &str) -> Option<&Person> {
        self.cast.iter().find(|p| p.id == id)
    }

    pub fn season(&self, season: u32) -> impl Iterator<Item = &Mission> {
        self.missions.iter().filter(move |m| m.season == season && m.kind == Kind::Story)
    }
}

/// The seasons of the story in order, with their names.
pub const SEASONS: [&str; 5] =
    ["Somebody Answers", "Voices by Hand", "The Standing Winter", "The Boats", "Slack Water"];

/// `## id: Title`, then paragraphs, up to the next heading.
fn pages(text: &str) -> Vec<Page> {
    text.split("\n## ")
        .skip(1)
        .filter_map(|part| {
            let (head, body) = part.split_once('\n')?;
            let (id, title) = head.split_once(':')?;
            Some(Page { id: id.trim().into(), title: title.trim().into(), text: body.trim().into() })
        })
        .collect()
}

/// `## id: Name`, then the lines `role`, `voice` and `about`.
fn cast(text: &str) -> Vec<Person> {
    let field = |page: &Page, key: &str| {
        let line = page.text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(' '));
        line.unwrap_or_default().trim().to_string()
    };
    pages(text)
        .into_iter()
        .map(|p| Person {
            role: field(&p, "role"),
            voice: field(&p, "voice"),
            about: field(&p, "about"),
            id: p.id,
            name: p.title,
        })
        .collect()
}

pub fn library() -> &'static Library {
    static LIBRARY: OnceLock<Library> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let mut missions: Vec<Mission> = MISSIONS.iter().filter_map(|(_, text)| parse(text).ok()).collect();
        missions.sort_by(|a, b| (a.season, a.number, &a.id).cmp(&(b.season, b.number, &b.id)));
        Library {
            missions,
            cast: cast(CAST),
            codex: pages(CODEX),
            extras: extras(EXTRAS),
            puzzles: puzzles(PUZZLES),
            series: series(SERIES),
            walk: walk(STEPS),
        }
    })
}

/// Everything wrong with a mission beyond its form. Empty when it is fine.
pub fn problems(mission: &Mission, library: &Library) -> Vec<String> {
    let mut out = BTreeSet::new();
    mission.walk(&mut |beat| {
        let bad = match beat {
            Beat::Say { who, style, text } => {
                if library.person(who).is_none() {
                    Some(format!("nobody is called \"{who}\""))
                } else if !STYLES.contains(&style.as_str()) {
                    Some(format!("there is no style \"{style}\""))
                } else {
                    (text.len() > 600).then(|| format!("a line of {who} is longer than 600 letters"))
                }
            }
            Beat::Sfx(name) => (!SFX.contains(&name.as_str())).then(|| format!("there is no sound \"{name}\"")),
            Beat::Music(name) => (!MUSIC.contains(&name.as_str())).then(|| format!("there is no music \"{name}\"")),
            Beat::Give { item, .. } => {
                (!crate::base::ITEMS.iter().any(|i| i.id == item)).then(|| format!("there is no item \"{item}\""))
            }
            Beat::Codex(page) => {
                (!library.codex.iter().any(|p| p.id == *page)).then(|| format!("there is no codex page \"{page}\""))
            }
            _ => None,
        };
        out.extend(bad);
    });
    for item in &mission.want {
        if !crate::base::ITEMS.iter().any(|i| i.id == item) {
            out.insert(format!("there is no item \"{item}\""));
        }
    }
    if let Some(needs) = mission.needs.as_ref().filter(|n| library.mission(n).is_none()) {
        out.insert(format!("it needs the unknown mission \"{needs}\""));
    }
    if let Some(id) = mission.series.as_ref().filter(|id| !library.series.iter().any(|s| s.page.id == **id)) {
        out.insert(format!("there is no series \"{id}\""));
    }
    if !matches!(mission.scenes.first().map(|s| s.when), Some(crate::format::When::Start)) {
        out.insert("the first scene must be at the start".into());
    }
    if mission.scenes.len() < 2 || mission.scenes.last().map(|s| s.when) != Some(crate::format::When::End) {
        out.insert("the last scene must be at the end".into());
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::TIMES;

    #[test]
    fn extras_and_puzzles_open_with_missions_that_exist() {
        let l = library();
        let needs = l.extras.iter().map(|e| (&e.needs, &e.page)).chain(l.puzzles.iter().map(|p| (&p.needs, &p.page)));
        for (needs, page) in needs {
            assert!(l.mission(needs).is_some() && !page.text.is_empty(), "{}: {needs}", page.id);
        }
        for p in &l.puzzles {
            assert!(!p.hint.is_empty() && !p.found.is_empty(), "{}", p.page.id);
            assert!(p.answers.iter().all(|a| !a.is_empty()) && !p.is_right(""), "{}", p.page.id);
        }
        let puzzle = |id: &str| l.puzzles.iter().find(|p| p.page.id == id).unwrap();
        assert!(puzzle("one-along").is_right(" Keep talking! ") && !puzzle("one-along").is_right("keep"));
        assert!(puzzle("when-they-pass").is_right("17:20"));
        // The code really says it.
        let read: String = "LFFQ UBMLJOH".chars().map(|c| if c == ' ' { c } else { (c as u8 - 1) as char }).collect();
        assert!(puzzle("one-along").is_right(&read));
    }

    #[test]
    fn every_series_has_missions_in_a_row_and_a_letter_for_each() {
        let l = library();
        assert!(l.series.len() >= 4);
        for s in &l.series {
            let missions: Vec<&Mission> = l.in_series(&s.page.id).collect();
            assert!(missions.len() >= 3 && !s.short.is_empty() && !s.page.text.is_empty(), "{}", s.page.id);
            for (i, m) in missions.iter().enumerate() {
                let before = i.checked_sub(1).map(|b| missions[b].id.clone());
                assert_eq!((m.number, &m.needs), (i as u32 + 1, &before), "{}", m.id);
                assert_eq!(parse(&m.to_text()).as_ref(), Ok(*m));
                let rest: Vec<&str> = l.after(&m.id).map(|m| m.id.as_str()).collect();
                assert_eq!(rest, missions[i + 1..].iter().map(|m| m.id.as_str()).collect::<Vec<_>>());
            }
            let letters: Vec<&str> = s.letters.iter().map(|e| e.needs.as_str()).collect();
            assert_eq!(letters, missions.iter().map(|m| m.id.as_str()).collect::<Vec<_>>());
            assert!(s.letters.iter().all(|e| !e.page.text.is_empty()));
        }
        assert!(l.after("side01").all(|m| m.series.is_none()));
        assert_eq!(
            l.missions.iter().find(|m| m.kind == Kind::Race && m.series.is_none()).map(|m| m.id.as_str()),
            Some("race01")
        );
    }

    #[test]
    fn the_walking_story_goes_on_with_the_steps() {
        let l = library();
        assert!(l.walk.len() >= 20 && l.walk[0].at == 0);
        for pair in l.walk.windows(2) {
            let more = pair[1].at - pair[0].at;
            assert!(
                (2000..=8000).contains(&more) && !pair[1].page.text.contains("steps \n"),
                "{}: {more}",
                pair[1].page.id
            );
        }
        let last = l.walk.last().unwrap().at;
        assert_eq!([0.0, 2999.0, 3000.0, f64::from(last)].map(|s| l.pages_after(s)), [1, 1, 2, l.walk.len()]);
    }

    #[test]
    fn all_missions_are_sound() {
        let library = library();
        let mut bad = Vec::new();
        for (file, text) in MISSIONS {
            match parse(text) {
                Err(e) => bad.push(format!("{file}: {e}")),
                Ok(m) => {
                    bad.extend(problems(&m, library).into_iter().map(|p| format!("{file}: {p}")));
                    if !file.ends_with(&format!("{}.mission", m.id)) {
                        bad.push(format!("{file}: the file is not named after the mission"));
                    }
                }
            }
        }
        let ids: BTreeSet<&str> = library.missions.iter().map(|m| m.id.as_str()).collect();
        if bad.is_empty() && ids.len() != MISSIONS.len() {
            bad.push("two missions have the same id".into());
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// Plays a mission from start to end and returns the second at which it was over.
    fn play(mission: &Mission, flags: BTreeSet<String>, quick: bool) -> Option<u32> {
        use crate::{chase::ChaseSettings, director::*};
        let plan = Plan::Seconds(f64::from(mission.minutes) * 60.0);
        let setup = Setup { plan, chase: ChaseSettings::default(), flags, from_scene: 0, seed: 5 };
        let mut director = Director::new(mission.clone(), setup);
        let mut playing: Option<(u32, f32)> = None;
        for second in 0..mission.minutes * 60 + 900 {
            let hurry = quick && (director.is_chasing() || second % 60 > 45);
            let speed = Some(if hurry { 3.4 } else { 2.5 });
            let mut actions = director.tick(Tick { seconds: f64::from(second), speed, ..Tick::default() });
            if let Some((number, left)) = playing.as_mut() {
                *left -= 1.0;
                if *left <= 0.0 {
                    let number = *number;
                    playing = None;
                    actions.extend(director.played(number));
                }
            }
            for action in actions {
                match action {
                    Action::Play { number, sounds } => {
                        let long = |s: &Sound| match s {
                            Sound::Voice { text, .. } => text.len() as f32 / 15.0,
                            Sound::Pause(s) => *s,
                            Sound::Sfx(_) => 2.0,
                            Sound::Music(_) => 6.0,
                        };
                        playing = Some((number, sounds.iter().map(long).sum()));
                    }
                    Action::Finished => return Some(second),
                    _ => {}
                }
            }
        }
        None
    }

    #[test]
    fn every_mission_fits_into_its_time() {
        let library = library();
        let mut bad = Vec::new();
        for quick in [true, false] {
            for m in library.missions.iter().filter(|m| m.kind != Kind::Supply) {
                match play(m, BTreeSet::new(), quick) {
                    Some(second) if second <= m.minutes * 60 + 240 => {}
                    end => bad.push(format!("{} of {} minutes ends at {end:?}", m.id, m.minutes)),
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn missions_ask_only_for_marks_that_exist() {
        let library = library();
        let (mut left, mut asked) = (BTreeSet::from(TIMES.map(String::from)), Vec::new());
        for m in &library.missions {
            m.walk(&mut |beat| match beat {
                Beat::Set(flag) => drop(left.insert(flag.clone())),
                Beat::Choice { id, .. } => left.extend([format!("{id}-a"), format!("{id}-b")]),
                Beat::If { flag, .. } => asked.push((m.id.clone(), flag.clone())),
                _ => {}
            });
        }
        let bad: Vec<_> = asked.iter().filter(|(_, flag)| !left.contains(flag)).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn the_radio_fits_the_hour_and_what_was_heard() {
        let ids = |time, done: &[&str]| -> Vec<String> {
            library().programmes(time, |id| done.contains(&id)).iter().map(|m| m.id.clone()).collect()
        };
        assert!(ids("evening", &[]).is_empty());
        assert_eq!(ids("evening", &["s01m05", "s01m08"]), ["radio-01", "radio-03"]);
        assert_eq!(ids("morning", &["s01m05", "s01m08"]), ["radio-03", "radio-01"]);
        assert_eq!(ids("morning", &["s01m05", "s01m08", "radio-03"]), ["radio-01", "radio-03"]);
    }

    #[test]
    fn every_page_is_opened_somewhere() {
        let library = library();
        let lost: Vec<_> = library.codex.iter().filter(|p| library.opened_in(&p.id).is_none()).map(|p| &p.id).collect();
        assert!(lost.is_empty(), "{lost:?}");
        let letters = library.codex.iter().filter(|p| p.is_letter()).count();
        assert!(letters >= 5, "{letters}");
    }

    #[test]
    fn the_guide_is_true() {
        let guide = include_str!("../../../docs/MISSIONS.md");
        let example = guide.split("```mission\n").nth(1).and_then(|t| t.split("\n```").next()).unwrap();
        let mission = parse(example).unwrap();
        assert_eq!((mission.id.as_str(), mission.scenes.len(), mission.chases()), ("night-bread", 3, 1));
        assert_eq!(problems(&mission, library()), Vec::<String>::new());
        assert_eq!(parse(&mission.to_text()).unwrap(), mission);
        let items = crate::base::ITEMS.map(|i| i.id);
        for name in SFX.iter().chain(&MUSIC).chain(&STYLES).chain(&items).filter(|n| !n.is_empty()) {
            assert!(guide.contains(&format!("`{name}`")), "the guide does not name {name}");
        }
    }

    #[test]
    fn missions_at_home_have_no_chases() {
        let home: Vec<_> = library().missions.iter().filter(|m| m.kind == Kind::Home).collect();
        assert!(home.len() >= 6);
        for m in home {
            assert_eq!(m.chases(), 0, "{}", m.id);
            assert_eq!(parse(&m.to_text()).as_ref(), Ok(m));
        }
    }

    #[test]
    fn every_season_has_a_name_and_missions() {
        let library = library();
        for (i, name) in SEASONS.iter().enumerate() {
            assert!(library.season(i as u32 + 1).count() >= 30, "{name}");
        }
        assert_eq!(library.season(SEASONS.len() as u32 + 1).count(), 0);
    }

    #[test]
    fn the_cast_is_complete() {
        for p in &library().cast {
            assert!(!p.voice.is_empty() && !p.role.is_empty() && !p.about.is_empty(), "{}", p.id);
        }
    }
}
