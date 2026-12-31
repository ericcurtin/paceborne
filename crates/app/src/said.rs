// SPDX-License-Identifier: Apache-2.0
//! What somebody said to the assistant of the phone: start, pause, resume or finish a recording.

use crate::{
    model::{App, Screen},
    run::{self, Choice},
    system,
};
use dioxus::prelude::{ReadableExt, WritableExt};
use paceborne_core::{Command, Sport};
use paceborne_tracker::link::Ask;

/// The sport for a word like "running" or "a bike ride".
pub fn sport(words: &str) -> Option<Sport> {
    const PARTS: &[(&str, Sport)] = &[
        ("trail", Sport::TrailRun),
        ("treadmill", Sport::Treadmill),
        ("run", Sport::Run),
        ("jog", Sport::Run),
        ("walk", Sport::Walk),
        ("hik", Sport::Hike),
        ("mountain bik", Sport::MountainBike),
        ("spinning", Sport::IndoorRide),
        ("indoor cycl", Sport::IndoorRide),
        ("cycling", Sport::Ride),
        ("exercise bik", Sport::IndoorRide),
        ("bik", Sport::Ride),
        ("bicycl", Sport::Ride),
        ("open water", Sport::OpenSwim),
        ("swim", Sport::PoolSwim),
        ("row", Sport::Row),
        ("weight", Sport::Strength),
        ("strength", Sport::Strength),
        ("interval", Sport::Hiit),
    ];
    let words = words.trim().to_lowercase();
    if words.is_empty() {
        return None;
    }
    let same = |s: &&Sport| s.key().replace('-', " ") == words || s.name().to_lowercase() == words;
    let part = || PARTS.iter().find(|p| words.contains(p.0)).map(|p| p.1);
    let named = || Sport::ALL.iter().find(|s| **s != Sport::Other && words.contains(&s.name().to_lowercase())).copied();
    Sport::ALL.iter().find(same).copied().or_else(part).or_else(named)
}

/// `what` is `start`, `start:running`, `pause`, `resume` or `finish`.
pub fn act(mut app: App, what: &str) {
    let (what, words) = what.split_once(':').unwrap_or((what, ""));
    if app.link.peek().is_none() && run::is_waiting(app) {
        run::resume(app);
    }
    let on = app.link.peek().is_some();
    match what {
        "start" if !on => {
            let sport = sport(words).unwrap_or(app.profile.peek().last_sport);
            app.phone.set(system::phone());
            if run::missing(app, sport).is_empty() {
                run::begin(app, &Choice::free(sport));
            } else {
                // The start screen asks for what is missing.
                app.set(|p| p.last_sport = sport);
                app.open(Screen::Start(None));
            }
        }
        "start" => app.open(Screen::Live),
        _ if !on => app.warn("Nothing is being recorded."),
        "pause" => run::tell(app, Ask::Do(Command::Pause)),
        "resume" => run::tell(app, Ask::Do(Command::Resume)),
        "finish" => run::finish(app),
        _ => {}
    }
}

/// What a link into the app asks for: `paceborne://start?sport=running`, `pause`, `resume`,
/// `finish`, or `open/` and the name of a page.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub fn link(url: &str) -> Option<String> {
    let rest = url.strip_prefix("paceborne://")?;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path = path.trim_end_matches('/');
    match path {
        "start" => {
            let sport = query.split('&').find_map(|part| part.strip_prefix("sport=")).unwrap_or_default();
            Some(format!("said:start:{}", sport.replace("%20", " ").replace('+', " ")))
        }
        "pause" | "resume" | "finish" => Some(format!("said:{path}")),
        _ => path.strip_prefix("open/").map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_say_the_same_as_words() {
        let open = |url: &str| link(url).unwrap_or_default();
        assert_eq!(open("paceborne://start"), "said:start:");
        assert_eq!(open("paceborne://start/?sport=trail%20running"), "said:start:trail running");
        assert_eq!(open("paceborne://finish"), "said:finish");
        assert_eq!(open("paceborne://open/daily:water"), "daily:water");
        assert_eq!((link("paceborne://delete"), link("https://example.org/start")), (None, None));
    }

    #[test]
    fn spoken_sports_are_found() {
        for (words, want) in [
            ("Running", Sport::Run),
            ("a morning run", Sport::Run),
            ("trail running", Sport::TrailRun),
            ("bike ride", Sport::Ride),
            ("Mountain biking", Sport::MountainBike),
            ("open water swim", Sport::OpenSwim),
            ("swimming", Sport::PoolSwim),
            ("yoga", Sport::Yoga),
            ("Table tennis", Sport::TableTennis),
            ("cross-country skiing", Sport::NordicSki),
            ("lifting weights", Sport::Strength),
        ] {
            assert_eq!(sport(words), Some(want), "{words}");
        }
        assert_eq!(sport(""), None);
        assert_eq!(sport("chess"), None);
    }

    #[test]
    fn every_sport_is_found_by_its_own_name() {
        for s in Sport::ALL {
            assert_eq!(sport(s.name()), Some(*s));
        }
    }
}
