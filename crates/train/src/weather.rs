// SPDX-License-Identifier: Apache-2.0
//! The weather of an activity and of the day, from the open service of open-meteo.com (data under CC BY 4.0).
//! Only asked when it is switched on. It gets a place rounded to about ten kilometres and a day.

use chrono::{DateTime, NaiveDate, Utc};
use paceborne_core::{geo::Pos, units::Scales, Units};
use paceborne_words::say;
use serde::{Deserialize, Serialize};

/// The name under which an activity keeps it.
pub const KEY: &str = "weather";
pub const SOURCE: &str = "open-meteo.com";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub celsius: f64,
    /// Per cent.
    pub humidity: Option<f64>,
    /// Millimetres in that hour.
    pub rain: Option<f64>,
    /// Metres per second.
    pub wind: Option<f64>,
    /// Where the wind comes from, in degrees.
    pub from: Option<f64>,
    /// A number of the World Meteorological Organization, table 4677.
    pub code: Option<u8>,
}

/// Recent days come from the forecast service, older ones from the archive.
pub fn address(pos: Pos, start_ms: i64, now_ms: i64) -> Option<String> {
    let day = DateTime::<Utc>::from_timestamp_millis(start_ms)?.date_naive();
    let age = (DateTime::<Utc>::from_timestamp_millis(now_ms)?.date_naive() - day).num_days();
    if !(0..=30_000).contains(&age) || day < NaiveDate::from_ymd_opt(1940, 1, 2)? {
        return None;
    }
    let host = if age <= 60 { "api.open-meteo.com/v1/forecast" } else { "archive-api.open-meteo.com/v1/archive" };
    Some(format!(
        "https://{host}?latitude={:.1}&longitude={:.1}&start_date={day}&end_date={day}\
         &hourly=temperature_2m,relative_humidity_2m,precipitation,weather_code,wind_speed_10m,wind_direction_10m\
         &wind_speed_unit=ms&timezone=GMT",
        pos.lat, pos.lon
    ))
}

#[derive(Deserialize)]
struct Answer {
    hourly: Hourly,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f64>>,
    #[serde(default)]
    relative_humidity_2m: Vec<Option<f64>>,
    #[serde(default)]
    precipitation: Vec<Option<f64>>,
    #[serde(default)]
    weather_code: Vec<Option<f64>>,
    #[serde(default)]
    wind_speed_10m: Vec<Option<f64>>,
    #[serde(default)]
    wind_direction_10m: Vec<Option<f64>>,
}

/// The hour that is nearest to the moment, if it is in the answer.
pub fn read(json: &[u8], at_ms: i64) -> Option<Weather> {
    let h = serde_json::from_slice::<Answer>(json).ok()?.hourly;
    let hour = DateTime::<Utc>::from_timestamp_millis(at_ms)?.format("%Y-%m-%dT%H:00").to_string();
    let i = h.time.iter().position(|t| *t == hour)?;
    let value =
        |all: &[Option<f64>], low: f64, high: f64| all.get(i).copied().flatten().filter(|v| (low..=high).contains(v));
    Some(Weather {
        celsius: value(&h.temperature_2m, -90.0, 65.0)?,
        humidity: value(&h.relative_humidity_2m, 0.0, 100.0),
        rain: value(&h.precipitation, 0.0, 500.0),
        wind: value(&h.wind_speed_10m, 0.0, 120.0),
        from: value(&h.wind_direction_10m, 0.0, 360.0),
        code: value(&h.weather_code, 0.0, 99.0).map(|c| c as u8),
    })
}

/// The sky in words, by the WMO number.
fn sky(code: u8) -> Option<&'static str> {
    Some(match code {
        0 => "Clear sky",
        1 => "Mostly clear",
        2 => "Some clouds",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61 => "Light rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71..=77 => "Snow",
        80 | 81 => "Showers",
        82 => "Heavy showers",
        85 | 86 => "Snow showers",
        95..=99 => "Thunderstorm",
        _ => return None,
    })
}

impl Weather {
    pub fn sky(&self) -> Option<&'static str> {
        sky(self.code?)
    }

    /// The side the wind comes from.
    pub fn wind_from(&self) -> Option<&'static str> {
        let names = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];
        self.wind.filter(|w| *w >= 0.5)?;
        Some(names[((self.from? + 22.5) / 45.0) as usize % 8])
    }
}

/// What a day is going to be like in the area.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub day: NaiveDate,
    pub low: f64,
    pub high: f64,
    /// Rain and melted snow in millimetres.
    pub rain: Option<f64>,
    /// Per cent.
    pub chance: Option<f64>,
    /// The most of the day in metres per second.
    pub wind: Option<f64>,
    pub code: Option<u8>,
}

/// Today and tomorrow, with days as they are counted at the place.
pub fn days_address(pos: Pos) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.1}&longitude={:.1}\
         &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,precipitation_probability_max,\
         wind_speed_10m_max&forecast_days=2&wind_speed_unit=ms&timezone=auto",
        pos.lat, pos.lon
    )
}

#[derive(Deserialize)]
struct Days {
    daily: Daily,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<NaiveDate>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_sum: Vec<Option<f64>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f64>>,
    #[serde(default)]
    wind_speed_10m_max: Vec<Option<f64>>,
    #[serde(default)]
    weather_code: Vec<Option<f64>>,
}

/// Days without a temperature are left out.
pub fn read_days(json: &[u8]) -> Vec<Day> {
    let Ok(Days { daily: d }) = serde_json::from_slice(json) else { return Vec::new() };
    let value = |all: &[Option<f64>], i: usize, low: f64, high: f64| {
        all.get(i).copied().flatten().filter(|v| (low..=high).contains(v))
    };
    let one = |(i, day): (usize, &NaiveDate)| {
        Some(Day {
            day: *day,
            low: value(&d.temperature_2m_min, i, -90.0, 65.0)?,
            high: value(&d.temperature_2m_max, i, -90.0, 65.0)?,
            rain: value(&d.precipitation_sum, i, 0.0, 2000.0),
            chance: value(&d.precipitation_probability_max, i, 0.0, 100.0),
            wind: value(&d.wind_speed_10m_max, i, 0.0, 120.0),
            code: value(&d.weather_code, i, 0.0, 99.0).map(|c| c as u8),
        })
    };
    d.time.iter().enumerate().filter_map(one).collect()
}

impl Day {
    /// `Light rain, 2 to 5 \u{b0}C, 82 % chance of rain or snow, wind up to 29 km/h`
    pub fn text(&self, scales: Scales) -> String {
        let warmth = |c: f64| scales.warmth(c).round() as i32;
        let (low, high) = (warmth(self.low), warmth(self.high));
        let range = if low == high { format!("{high}") } else { say!("{low} to {high}") };
        let mut parts: Vec<String> = self.code.and_then(sky).map(String::from).into_iter().collect();
        parts.push(say!("{range}\u{a0}{}", scales.warmth_unit()));
        if let Some(c) = self.chance.filter(|c| *c >= 10.0) {
            parts.push(say!("{c:.0}\u{a0}% chance of rain or snow"));
        }
        if let Some(w) = self.wind.filter(|w| *w >= 5.0) {
            let (speed, unit) =
                if scales.distance == Units::Imperial { (w * 2.236_94, "mph") } else { (w * 3.6, "km/h") };
            parts.push(say!("wind up to {speed:.0} {unit}"));
        }
        parts.join(", ")
    }

    /// What somebody should mind who goes out, the most important first. The limits are our own.
    pub fn care(&self) -> Option<&'static str> {
        let wet = self.rain.is_some_and(|r| r >= 0.2);
        match self.code {
            Some(95..=99) => Some(
                "Thunderstorms are possible. Stay near a house, and wait until half an hour after the last thunder.",
            ),
            Some(66 | 67) => Some("Freezing rain makes paths very slippery. A day for indoors."),
            _ if self.wind.is_some_and(|w| w >= 17.0) => {
                Some("Strong wind. Keep away from trees, cliffs and the open sea front.")
            }
            Some(71..=77 | 85 | 86) => Some("Snow or slush on the paths. Go slower, with short steps."),
            _ if self.low <= 0.0 && wet => Some("Wet paths can freeze. Look out for ice, mostly early and late."),
            _ if self.high >= 28.0 => Some("It gets hot. Go early or late, slower than usual, and drink enough."),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;
    // 2026-12-28 13:20 UTC.
    const AT: i64 = 1_798_416_000_000 + 13 * 3_600_000 + 20 * 60_000;

    #[test]
    fn asks_with_a_rough_place() {
        let pos = Pos { lat: 52.123_456, lon: -7.987_654 };
        let url = address(pos, AT, AT + DAY).unwrap();
        assert!(
            url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=52.1&longitude=-8.0&start_date="),
            "{url}"
        );
        assert!(!url.contains("123") && !url.contains("987") && !url.contains(' '));
        assert!(address(pos, AT, AT + 200 * DAY).unwrap().contains("archive-api"));
        assert_eq!(address(pos, AT + 3 * DAY, AT), None);
    }

    #[test]
    fn reads_the_hour() {
        let hour =
            |h: i64| DateTime::<Utc>::from_timestamp_millis(AT + h * 3_600_000).unwrap().format("%Y-%m-%dT%H:00");
        let json = format!(
            r#"{{"hourly":{{"time":["{}","{}"],"temperature_2m":[7.5,8.0],"relative_humidity_2m":[81,null],
            "precipitation":[0.4,0],"weather_code":[61,3],"wind_speed_10m":[4.2,0.1],"wind_direction_10m":[350,90]}}}}"#,
            hour(0),
            hour(1)
        );
        let w = read(json.as_bytes(), AT).unwrap();
        assert_eq!(
            (w.celsius, w.humidity, w.sky(), w.wind_from()),
            (7.5, Some(81.0), Some("Light rain"), Some("north"))
        );
        let next = read(json.as_bytes(), AT + 3_600_000).unwrap();
        assert_eq!((next.humidity, next.sky(), next.wind_from()), (None, Some("Cloudy"), None));
        assert_eq!(read(json.as_bytes(), AT + DAY), None);
        assert_eq!(read(b"<html>", AT), None);
    }
    #[test]
    fn asks_for_two_days_with_a_rough_place() {
        let url = days_address(Pos { lat: 52.123_456, lon: -7.987_654 });
        assert!(url.contains("latitude=52.1&longitude=-8.0&daily=weather_code,") && !url.contains(' '), "{url}");
        assert!(url.contains(",wind_speed_10m_max&forecast_days=2"), "{url}");
    }

    #[test]
    fn reads_and_tells_the_days() {
        let json = br#"{"daily":{"time":["2026-12-31","2027-01-01","2027-01-02"],"weather_code":[53,71,null],
            "temperature_2m_max":[5.3,3.6,null],"temperature_2m_min":[2.2,0.4,1],"precipitation_sum":[2.3,4.4,0],
            "precipitation_probability_max":[82,null,5],"wind_speed_10m_max":[8.1,4.0,1]}}"#;
        let days = read_days(json);
        assert_eq!(days.len(), 2);
        assert_eq!(
            days[0].text(Scales::default()),
            "Drizzle, 2 to 5\u{a0}\u{b0}C, 82\u{a0}% chance of rain or snow, wind up to 29 km/h"
        );
        assert_eq!(
            days[0].text(Scales { distance: Units::Imperial, warmth: Units::Imperial, ..Scales::default() }),
            "Drizzle, 36 to 42\u{a0}\u{b0}F, 82\u{a0}% chance of rain or snow, wind up to 18 mph"
        );
        assert_eq!(days[1].text(Scales::default()), "Snow, 0 to 4\u{a0}\u{b0}C");
        assert!(days[0].care().is_none() && days[1].care().unwrap().contains("Snow"));
        assert!(read_days(b"<html>").is_empty());
    }

    #[test]
    fn care_names_the_worst_first() {
        let day = NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        let mild = Day { day, low: 12.0, high: 20.0, rain: Some(0.0), chance: None, wind: Some(4.0), code: Some(1) };
        assert_eq!(mild.care(), None);
        let says = |d: Day, word: &str| assert!(d.care().unwrap().contains(word), "{d:?}");
        says(Day { high: 31.0, ..mild }, "hot");
        says(Day { high: 31.0, code: Some(95), wind: Some(20.0), ..mild }, "Thunder");
        says(Day { low: -2.0, rain: Some(1.0), ..mild }, "ice");
        assert_eq!(Day { low: -2.0, ..mild }.care(), None);
    }
}
