// SPDX-License-Identifier: Apache-2.0
//! Finds activities by the words, days and sports that someone types.

use crate::day_of;
use paceborne_core::{sport::Rate, track::Activity, Sport};
use paceborne_words::{meant, Dated};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Newest,
    Longest,
    Climb,
    /// Only fair within one sport.
    Fastest,
}

impl Order {
    pub fn name(self) -> &'static str {
        match self {
            Order::Newest => "Newest",
            Order::Longest => meant("Longest (activities)"),
            Order::Climb => "Climb",
            Order::Fastest => "Fastest",
        }
    }

    /// The orders that make sense for a sport, or for all of them together.
    pub fn choices(sport: Option<Sport>) -> &'static [Order] {
        match sport {
            Some(s) if s.rate() == Rate::None => &[Order::Newest, Order::Longest],
            Some(_) => &[Order::Newest, Order::Longest, Order::Climb, Order::Fastest],
            None => &[Order::Newest, Order::Longest, Order::Climb],
        }
    }

    pub fn sort(self, list: &mut [&Activity]) {
        let by = |value: fn(&Activity) -> f64, list: &mut [&Activity]| {
            list.sort_by(|a, b| value(b).total_cmp(&value(a)).then(b.start_ms.cmp(&a.start_ms)));
        };
        match self {
            Order::Newest => list.sort_by_key(|a| std::cmp::Reverse(a.start_ms)),
            Order::Longest if list.iter().all(|a| a.summary.meters < 10.0) => by(|a| a.summary.moving_s, list),
            Order::Longest => by(|a| a.summary.meters, list),
            Order::Climb => by(|a| a.summary.ascent.unwrap_or(0.0), list),
            Order::Fastest => by(|a| a.summary.avg_speed.unwrap_or(0.0), list),
        }
    }
}

/// Small letters without accents, and a space for everything that is no letter or number.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à'..='å' | 'ā' | 'ă' | 'ą' => out.push('a'),
            'æ' => out.push_str("ae"),
            'ç' | 'ć' | 'č' => out.push('c'),
            'è'..='ë' | 'ē' | 'ę' | 'ě' => out.push('e'),
            'ì'..='ï' | 'ī' | 'ı' => out.push('i'),
            'ñ' | 'ń' | 'ň' => out.push('n'),
            'ò'..='ö' | 'ø' | 'ō' | 'ő' => out.push('o'),
            'œ' => out.push_str("oe"),
            'ś' | 'š' | 'ş' => out.push('s'),
            'ß' => out.push_str("ss"),
            'ù'..='ü' | 'ū' | 'ű' | 'ů' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ź' | 'ż' | 'ž' => out.push('z'),
            'ł' => out.push('l'),
            // The dot that a large I with a dot leaves behind, and an apostrophe within a word.
            '\u{307}' | '\'' | '\u{2019}' => {}
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

/// Everything an activity can be found by: name, note, sport, day and what else is given.
pub fn words_of(a: &Activity, more: &[&str]) -> String {
    let day = day_of(a).said("%A %-d %B %Y");
    plain(&format!("{} {} {} {day} {}", a.title(), a.note, a.sport.name(), more.join(" ")))
}

/// What was typed, ready to be held against `words_of`.
pub struct Wanted(Vec<String>);

impl Wanted {
    pub fn new(text: &str) -> Wanted {
        Wanted(plain(text).split_whitespace().map(String::from).collect())
    }

    /// Every word typed begins a word of the activity. Days and other short numbers have to be the same.
    pub fn fits(&self, words: &str) -> bool {
        self.0.iter().all(|w| {
            let whole = w.len() < 3 && w.bytes().all(|b| b.is_ascii_digit());
            words.split_whitespace().any(|have| if whole { have == w } else { have.starts_with(w.as_str()) })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(name: &str, sport: Sport, day: i64, meters: f64) -> Activity {
        let mut a =
            Activity { name: name.into(), sport, start_ms: day * 86_400_000 + 36_000_000, ..Default::default() };
        a.summary.meters = meters;
        a.summary.moving_s = meters / 3.0;
        a.summary.avg_speed = Some(3.0 + day as f64 / 1e5);
        a
    }

    #[test]
    fn words_days_and_sports_find_an_activity() {
        // 14 November 2025.
        let mut a = activity("Café to the Höhe", Sport::Ride, 20_406, 30_000.0);
        a.note = "With Zoë's group".into();
        let words = words_of(&a, &["Commute", "Blue bike"]);
        for text in ["", "cafe", "HÖHE ride", "zoes", "november 2025", "14 nov", "friday", "blue comm", "  bike, 2025 "]
        {
            assert!(Wanted::new(text).fits(&words), "{text}: {words}");
        }
        for text in ["run", "1 nov", "2024", "afe", "cafe tea"] {
            assert!(!Wanted::new(text).fits(&words), "{text}");
        }
    }

    #[test]
    fn orders_put_the_right_one_first() {
        let list = [
            activity("a", Sport::Run, 3, 5000.0),
            activity("b", Sport::Run, 1, 9000.0),
            activity("c", Sport::Run, 2, 9000.0),
        ];
        let names = |order: Order| {
            let mut l: Vec<&Activity> = list.iter().collect();
            order.sort(&mut l);
            l.iter().map(|a| a.name.as_str()).collect::<String>()
        };
        assert_eq!(names(Order::Newest), "acb");
        assert_eq!(names(Order::Longest), "cba");
        assert_eq!(names(Order::Fastest), "acb");
        assert!(!Order::choices(None).contains(&Order::Fastest));
    }

    #[test]
    fn without_a_distance_the_longest_is_the_one_that_took_longest() {
        let mut long = activity("long", Sport::Yoga, 1, 0.0);
        long.summary.moving_s = 3600.0;
        let short = activity("short", Sport::Yoga, 2, 0.0);
        let mut l = vec![&short, &long];
        Order::Longest.sort(&mut l);
        assert_eq!(l[0].name, "long");
    }
}
