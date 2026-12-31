// SPDX-License-Identifier: Apache-2.0
//! The export of Apple Health: one XML file that can have gigabytes, and GPX files for the ways of
//! workouts. It is read as a stream; only heart rates are kept, in few bytes, to give them to the
//! workouts at the end of the file.

use super::{all_bytes, base, daily::nights, ecg, in_folder, track, Item, Sink};
use crate::{
    names,
    noted::{Bleeding, Meal, Mucus, Notice, Rhythm, Sign, What},
    raw::{Build, Raw},
    reading::{Kind, Stage, StageKind},
    time,
    xml::{number, walk, Attrs, Visit},
    zip::{Entry, Zip},
    Reading, Recording, Result, Sleep,
};
use paceborne_core::track::Summary;
use std::{
    collections::BTreeMap,
    io::{BufReader, Read, Seek},
};

const SOURCE: &str = "apple-health-export";

struct Workout {
    build: Build,
    end_ms: i64,
    route: Option<String>,
}

/// Heart rates of one device that lie in the same minute.
#[derive(Default)]
struct Minute {
    start: i64,
    sum: f64,
    n: u32,
    origin: String,
}

struct Reader<'a, 'b> {
    sink: &'a mut Sink<'b>,
    workout: Option<Workout>,
    workouts: Vec<Workout>,
    minute: Minute,
    hearts: Hearts,
    stages: BTreeMap<String, Vec<Stage>>,
    in_bed: BTreeMap<String, Vec<Stage>>,
    /// Upper and lower value by time.
    pressure: BTreeMap<i64, (Option<f64>, Option<f64>)>,
    /// Every nutrient stands in a record of its own; those of one time and one app are one meal.
    meals: BTreeMap<(i64, String), Meal>,
    /// The meal of the record that is open, for the name of the food in it.
    food: Option<(i64, String)>,
}

/// What one unit of the file is in ours.
fn factor(unit: &str) -> f64 {
    match unit {
        "km" => 1000.0,
        "mi" => 1609.344,
        "ft" => 0.3048,
        "in" => 0.0254,
        "cm" => 0.01,
        "lb" => 0.453_592_37,
        "g" => 0.001,
        "st" => 6.350_293,
        "kJ" => 1.0 / 4.184,
        "L" => 1000.0,
        "fl_oz_us" => 29.5735,
        "fl_oz_imp" => 28.4131,
        "s" => 1.0 / 60.0,
        "hr" => 60.0,
        "mg/dL" => 1.0 / 18.0156,
        _ => 1.0,
    }
}

fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "StepCount" => Kind::Steps,
        "DistanceWalkingRunning" => Kind::Distance,
        "FlightsClimbed" => Kind::Floors,
        "ActiveEnergyBurned" => Kind::ActiveEnergy,
        "HeartRate" => Kind::HeartRate,
        "RestingHeartRate" => Kind::RestingHeart,
        "HeartRateVariabilitySDNN" => Kind::HeartVariabilitySdnn,
        "OxygenSaturation" => Kind::Oxygen,
        "RespiratoryRate" => Kind::Breathing,
        "BodyTemperature" => Kind::BodyTemperature,
        "BodyMass" => Kind::Weight,
        "BodyFatPercentage" => Kind::BodyFat,
        "LeanBodyMass" => Kind::LeanMass,
        "Height" => Kind::Height,
        "DietaryWater" => Kind::Water,
        "BloodGlucose" => Kind::Glucose,
        "VO2Max" => Kind::Vo2Max,
        "AppleExerciseTime" => Kind::ActiveMinutes,
        _ => return None,
    })
}

/// The notices that a watch gives on its own.
fn rhythm(name: &str) -> Option<Rhythm> {
    Some(match name {
        "IrregularHeartRhythmEvent" => Rhythm::Irregular,
        "HighHeartRateEvent" => Rhythm::High,
        "LowHeartRateEvent" => Rhythm::Low,
        _ => return None,
    })
}

/// What a category record says about the cycle.
fn sign(name: &str, value: &str) -> Option<What> {
    let value = value.trim_start_matches("HKCategoryValue").trim_start_matches(name);
    Some(match name {
        "MenstrualFlow" => What::Bleeding(match value.trim_start_matches("VaginalBleeding") {
            "None" => Bleeding::None,
            "Light" => Bleeding::Light,
            "Medium" => Bleeding::Medium,
            "Heavy" => Bleeding::Heavy,
            _ => Bleeding::Some,
        }),
        "IntermenstrualBleeding" => What::Bleeding(Bleeding::Spotting),
        "CervicalMucusQuality" => What::Mucus(match value {
            "Dry" => Mucus::Dry,
            "Sticky" => Mucus::Sticky,
            "Creamy" => Mucus::Creamy,
            "Watery" => Mucus::Watery,
            "EggWhite" => Mucus::EggWhite,
            _ => return None,
        }),
        "OvulationTestResult" => What::Ovulation(match value {
            "Positive" | "LuteinizingHormoneSurge" => true,
            "Negative" => false,
            _ => return None,
        }),
        _ => return None,
    })
}

fn convert(kind: Kind, value: f64, unit: &str) -> f64 {
    match (kind, unit) {
        // Shares are written from 0 to 1.
        (Kind::Oxygen | Kind::BodyFat, _) if value <= 1.0 => value * 100.0,
        (Kind::BodyTemperature, "degF") => (value - 32.0) / 1.8,
        (Kind::Water, "mL") => value,
        (Kind::Glucose, u) if u.starts_with("mmol") => value,
        _ => value * factor(unit),
    }
}

impl Reader<'_, '_> {
    fn record(&mut self, a: &Attrs) {
        let name = a.get("type").unwrap_or("");
        let at = |key| a.get(key).and_then(time::iso);
        let Some((start, end)) = at("startDate").zip(at("endDate")) else { return };
        let offset = start.offset_min;
        let (start, end) = (start.ms, end.ms.max(start.ms));
        let origin = a.get("sourceName").unwrap_or("");
        if let Some(name) = name.strip_prefix("HKCategoryTypeIdentifier") {
            let value = a.get("value").unwrap_or("");
            if let Some(what) = sign(name, value).filter(|_| time::is_sane(start)) {
                return (self.sink)(Item::Sign(Sign {
                    start_ms: start,
                    offset_min: offset,
                    what,
                    origin: origin.into(),
                }));
            }
            if let Some(what) = rhythm(name).filter(|_| time::is_sane(start)) {
                let origin = origin.into();
                return (self.sink)(Item::Notice(Notice { start_ms: start, offset_min: offset, what, origin }));
            }
            return self.category(name, value, start, end, origin);
        }
        let name = name.strip_prefix("HKQuantityTypeIdentifier").unwrap_or("");
        let Some(value) = a.number("value") else { return };
        if let Some(name) = name.strip_prefix("Dietary").filter(|n| *n != "Water") {
            return self.eaten(name, value, a.get("unit").unwrap_or(""), start, offset, origin);
        }
        match name {
            "BloodPressureSystolic" => self.pressure.entry(start).or_default().0 = Some(value),
            "BloodPressureDiastolic" => self.pressure.entry(start).or_default().1 = Some(value),
            "HeartRate" => self.heart(start, value, origin),
            _ => {
                let Some(kind) = kind(name) else { return };
                let value = convert(kind, value, a.get("unit").unwrap_or(""));
                if let Some(r) = Reading::new(kind, start, end, value, SOURCE) {
                    (self.sink)(Item::Reading(r.from(origin)));
                }
            }
        }
    }

    fn eaten(&mut self, name: &str, value: f64, unit: &str, start: i64, offset: Option<i32>, origin: &str) {
        let grams = match unit {
            "g" => 1.0,
            "mg" => 0.001,
            "mcg" => 1e-6,
            "kg" => 1000.0,
            "oz" => 28.3495,
            _ => 0.0,
        };
        let energy = if unit == "kJ" { 1.0 / 4.184 } else { 1.0 };
        let factor = if name == "EnergyConsumed" { energy } else { grams };
        if !time::is_sane(start) || !(0.0..=20_000.0).contains(&value) || factor == 0.0 {
            return;
        }
        let mut new = Meal { start_ms: start, offset_min: offset, origin: origin.into(), ..Meal::default() };
        let key = (start, origin.to_string());
        let meal = self.meals.get_mut(&key).unwrap_or(&mut new);
        let (to, factor) = match name {
            "EnergyConsumed" => (&mut meal.kcal, factor),
            "Protein" => (&mut meal.protein, factor),
            "FatTotal" => (&mut meal.fat, factor),
            "FatSaturated" => (&mut meal.saturated, factor),
            "Carbohydrates" => (&mut meal.carbs, factor),
            "Sugar" => (&mut meal.sugar, factor),
            "Fiber" => (&mut meal.fibre, factor),
            // Salt is two and a half times its sodium.
            "Sodium" => (&mut meal.salt, factor * 2.5),
            _ => return,
        };
        *to = Some(to.unwrap_or(0.0) + value * factor);
        self.meals.entry(key.clone()).or_insert(new);
        self.food = Some(key);
    }

    fn food_name(&mut self, name: &str) {
        let Some(meal) = self.food.as_ref().and_then(|key| self.meals.get_mut(key)) else { return };
        let name = name.trim();
        // The name stands in the record of every nutrient.
        if name.is_empty() || meal.name.split(", ").any(|n| n == name) || meal.name.len() + name.len() > 200 {
            return;
        }
        if !meal.name.is_empty() {
            meal.name.push_str(", ");
        }
        meal.name.push_str(name);
    }

    fn heart(&mut self, ms: i64, value: f64, origin: &str) {
        if !(20.0..=250.0).contains(&value) || !time::is_sane(ms) {
            return;
        }
        self.hearts.push(((ms / 1000) as u32, value.round() as u8));
        let start = ms.div_euclid(60_000) * 60_000;
        if self.minute.start != start || self.minute.origin != origin {
            self.end_minute();
            self.minute = Minute { start, origin: origin.into(), ..Minute::default() };
        }
        self.minute.sum += value;
        self.minute.n += 1;
    }

    fn end_minute(&mut self) {
        let m = std::mem::take(&mut self.minute);
        if m.n > 0 {
            let mean = (m.sum / f64::from(m.n)).round();
            if let Some(r) = Reading::new(Kind::HeartRate, m.start, m.start + 60_000, mean, SOURCE) {
                (self.sink)(Item::Reading(r.from(&m.origin)));
            }
        }
    }

    fn category(&mut self, name: &str, value: &str, start_ms: i64, end_ms: i64, origin: &str) {
        if name == "MindfulSession" {
            let minutes = (end_ms - start_ms) as f64 / 60_000.0;
            if let Some(r) = Reading::new(Kind::Mindful, start_ms, end_ms, minutes, SOURCE) {
                (self.sink)(Item::Reading(r.from(origin)));
            }
            return;
        }
        if name != "SleepAnalysis" || !time::is_sane(start_ms) || !time::is_sane(end_ms) {
            return;
        }
        let kind = match value.trim_start_matches("HKCategoryValueSleepAnalysis") {
            "InBed" => {
                let s = Stage { kind: StageKind::Asleep, start_ms, end_ms };
                return self.in_bed.entry(origin.into()).or_default().push(s);
            }
            "Awake" => StageKind::Awake,
            "AsleepCore" => StageKind::Light,
            "AsleepDeep" => StageKind::Deep,
            "AsleepREM" => StageKind::Rem,
            _ => StageKind::Asleep,
        };
        self.stages.entry(origin.into()).or_default().push(Stage { kind, start_ms, end_ms });
    }

    fn begin_workout(&mut self, a: &Attrs) {
        let start = a.get("startDate").and_then(time::iso);
        let end = a.get("endDate").and_then(time::iso);
        let Some((start, end)) = start.zip(end) else { return };
        let of = |value: &str, unit: &str| a.number(value).map(|v| v * factor(a.get(unit).unwrap_or("")));
        let elapsed = (end.ms - start.ms).max(0) as f64 / 1000.0;
        let said = Summary {
            meters: of("totalDistance", "totalDistanceUnit").unwrap_or(0.0),
            moving_s: of("duration", "durationUnit").map_or(elapsed, |m| m * 60.0),
            elapsed_s: elapsed,
            kcal: of("totalEnergyBurned", "totalEnergyBurnedUnit"),
            ..Summary::default()
        };
        let build = Build {
            sport: names::sport_like(a.get("workoutActivityType").unwrap_or("")),
            origin: a.get("sourceName").unwrap_or("").into(),
            start_ms: Some(start.ms),
            offset_min: start.offset_min,
            said,
            ..Build::default()
        };
        self.workout = Some(Workout { build, end_ms: end.ms, route: None });
    }

    /// Newer exports give distance, energy and heart rate in lines of their own.
    fn statistics(&mut self, a: &Attrs) {
        let Some(w) = &mut self.workout else { return };
        let said = &mut w.build.said;
        let sum = a.number("sum").map(|v| v * factor(a.get("unit").unwrap_or("")));
        let name = a.get("type").unwrap_or("").trim_start_matches("HKQuantityTypeIdentifier");
        match name {
            "ActiveEnergyBurned" => said.kcal = sum.or(said.kcal),
            "StepCount" => said.steps = sum.map(|s| s as u32),
            "HeartRate" => (said.avg_heart, said.max_heart) = (a.number("average"), a.number("maximum")),
            _ if name.starts_with("Distance") => said.meters = sum.unwrap_or(said.meters),
            _ => {}
        }
    }
}

impl Visit for Reader<'_, '_> {
    fn open(&mut self, path: &[String], attrs: &Attrs) -> Result<()> {
        match path[path.len() - 1].as_str() {
            // Records inside of a correlation stand outside of it as well.
            "Record" if path.len() == 2 => {
                self.food = None;
                self.record(attrs);
            }
            "MetadataEntry" if path.len() == 3 && attrs.get("key") == Some("HKFoodType") => {
                self.food_name(attrs.get("value").unwrap_or(""));
            }
            "Workout" => self.begin_workout(attrs),
            "WorkoutStatistics" => self.statistics(attrs),
            "MetadataEntry" if attrs.get("key") == Some("HKIndoorWorkout") && attrs.get("value") == Some("1") => {
                if let Some(w) = &mut self.workout {
                    use paceborne_core::sport::Sport;
                    w.build.sport = match w.build.sport {
                        Sport::Run => Sport::Treadmill,
                        Sport::Walk => Sport::TreadmillWalk,
                        Sport::Ride => Sport::IndoorRide,
                        s => s,
                    };
                }
            }
            "FileReference" => {
                if let Some(w) = &mut self.workout {
                    w.route = attrs.get("path").map(str::to_string);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self, path: &[String], _text: &str) -> Result<()> {
        match path[path.len() - 1].as_str() {
            "Workout" => self.workouts.extend(self.workout.take()),
            "Record" => self.food = None,
            _ => {}
        }
        Ok(())
    }
}

/// Seconds and beats, in order.
type Hearts = Vec<(u32, u8)>;

/// Reads the XML and gives everything but the workouts, which need their ways first.
fn values(from: impl std::io::BufRead, sink: &mut Sink) -> Result<(Vec<Workout>, Hearts)> {
    let mut r = Reader {
        sink,
        workout: None,
        workouts: Vec::new(),
        minute: Minute::default(),
        hearts: Vec::new(),
        stages: BTreeMap::new(),
        in_bed: BTreeMap::new(),
        pressure: BTreeMap::new(),
        meals: BTreeMap::new(),
        food: None,
    };
    let result = walk(from, &mut r);
    r.end_minute();
    let mut asleep: Vec<Sleep> = Vec::new();
    for (origin, list) in std::mem::take(&mut r.stages) {
        asleep.extend(nights(list, SOURCE).into_iter().map(|s| Sleep { origin: origin.clone(), ..s }));
    }
    for (origin, list) in std::mem::take(&mut r.in_bed) {
        for bed in nights(list, SOURCE) {
            // Time in bed only counts where nobody measured the sleep.
            let known = |s: &Sleep| s.start_ms < bed.end_ms && bed.start_ms < s.end_ms;
            if !asleep.iter().any(known) {
                asleep.push(Sleep { origin: origin.clone(), stages: Vec::new(), ..bed });
            }
        }
    }
    asleep.sort_by_key(|s| s.start_ms);
    asleep.into_iter().for_each(|s| (r.sink)(Item::Sleep(s)));
    for (ms, (high, low)) in std::mem::take(&mut r.pressure) {
        if let Some(mut p) = high.and_then(|h| Reading::new(Kind::BloodPressure, ms, ms, h, SOURCE)) {
            p.second = low.filter(|l| number(&l.to_string()).is_some());
            (r.sink)(Item::Reading(p));
        }
    }
    for meal in std::mem::take(&mut r.meals).into_values() {
        // Vitamins and the like alone make no meal.
        if meal.kcal.or(meal.protein).or(meal.fat).or(meal.carbs).is_some_and(|v| v > 0.0) {
            (r.sink)(Item::Meal(meal));
        }
    }
    if let Err(err) = result {
        // A cut file still gave what came before the cut.
        if r.workouts.is_empty() && r.hearts.is_empty() {
            return Err(err);
        }
        (r.sink)(Item::Problem(format!("export.xml: {err}")));
    }
    let mut hearts = r.hearts;
    hearts.sort_unstable();
    Ok((r.workouts, hearts))
}

fn finish(mut w: Workout, way: Option<Recording>, hearts: &[(u32, u8)]) -> Option<Recording> {
    let start = w.build.start_ms?;
    if let Some(r) = way {
        let from = r.activity.start_ms;
        w.build.raws = r
            .points
            .iter()
            .map(|p| Raw {
                ms: from + i64::from(p.t),
                pos: p.pos,
                alt: p.alt.map(f64::from),
                dist: Some(p.dist),
                speed: p.speed.map(f64::from),
                gap: !p.moving && p.t > 0,
                ..Raw::default()
            })
            .collect();
    }
    let first = hearts.partition_point(|h| i64::from(h.0) * 1000 < start);
    let inside = hearts[first..].iter().take_while(|h| i64::from(h.0) * 1000 <= w.end_ms);
    w.build.raws.extend(inside.map(|h| Raw { ms: i64::from(h.0) * 1000, heart: Some(h.1.into()), ..Raw::default() }));
    w.build.finish()
}

/// The XML alone.
pub fn read(from: impl std::io::BufRead, sink: &mut Sink) -> Result<()> {
    let (workouts, hearts) = values(from, sink)?;
    for w in workouts {
        if let Some(r) = finish(w, None, &hearts) {
            sink(Item::Recording(Box::new(r)));
        }
    }
    Ok(())
}

pub fn read_archive<R: Read + Seek>(zip: &mut Zip<R>, list: &[Entry], xml: &Entry, sink: &mut Sink) -> Result<()> {
    let from = zip.read(xml)?;
    let (workouts, hearts) = values(BufReader::with_capacity(1 << 18, from), sink)?;
    for e in list.iter().filter(|e| in_folder(&e.name, "electrocardiograms") && e.name.ends_with(".csv")) {
        match all_bytes(&mut zip.read(e)?) {
            Ok(data) => match ecg::read(&data) {
                Some(trace) => sink(Item::Trace(trace)),
                None => sink(Item::Problem(format!("{}: this heart trace could not be read", base(&e.name)))),
            },
            Err(err) => sink(Item::Problem(format!("{}: {err}", base(&e.name)))),
        }
    }
    let count = workouts.len();
    for (i, w) in workouts.into_iter().enumerate() {
        sink(Item::Progress(i, count));
        let entry = w.route.as_deref().and_then(|p| list.iter().find(|e| base(&e.name) == base(p)));
        let mut way = None;
        if let Some(e) = entry {
            match all_bytes(&mut zip.read(e)?).and_then(|d| track(&d)) {
                Ok(found) => way = found.recordings.into_iter().next(),
                Err(err) => sink(Item::Problem(format!("{}: {err}", base(&e.name)))),
            }
        }
        if let Some(r) = finish(w, way, &hearts) {
            sink(Item::Recording(Box::new(r)));
        }
    }
    sink(Item::Progress(count, count));
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        export::{
            ecg::tests::{file, ENGLISH},
            read_all,
            tests::{zip, UTC},
        },
        gpx,
        noted::{Bleeding, Mucus, Rhythm, What},
        raw,
        reading::Kind,
    };
    use paceborne_core::sport::Sport;

    fn record(name: &str, unit: &str, from: &str, to: &str, value: &str) -> String {
        format!("<Record type=\"HK{name}\" sourceName=\"Tom&apos;s Watch\" unit=\"{unit}\" startDate=\"2026-05-01 {from} +0200\" endDate=\"2026-05-01 {to} +0200\" value=\"{value}\"/>\n")
    }

    fn xml() -> String {
        let q = |n: &str| format!("QuantityTypeIdentifier{n}");
        let sleep = |a, b, v| {
            record("CategoryTypeIdentifierSleepAnalysis", "", a, b, &format!("HKCategoryValueSleepAnalysis{v}"))
        };
        let mut s = String::from("<?xml version=\"1.0\"?>\n<!DOCTYPE HealthData [\n<!ELEMENT HealthData (Record*)>\n]>\n<HealthData locale=\"en\">\n<Me/>\n");
        s += &record(&q("StepCount"), "count", "09:00:00", "09:10:00", "512");
        s += &record(&q("HeartRate"), "count/min", "10:00:05", "10:00:05", "120");
        s += &record(&q("HeartRate"), "count/min", "10:00:35", "10:00:35", "130");
        s += &record(&q("HeartRate"), "count/min", "10:05:00", "10:05:00", "150");
        s += &record(&q("OxygenSaturation"), "%", "03:00:00", "03:00:00", "0.97");
        s += &record(&q("BodyMass"), "lb", "07:00:00", "07:00:00", "165.3");
        s += &record(&q("BloodPressureSystolic"), "mmHg", "07:00:00", "07:00:00", "121");
        s += &record(&q("BloodPressureDiastolic"), "mmHg", "07:00:00", "07:00:00", "79");
        s += &sleep("00:10:00", "06:50:00", "InBed");
        s += &sleep("00:30:00", "02:00:00", "AsleepCore");
        s += &sleep("02:00:00", "03:00:00", "AsleepDeep");
        s += &sleep("03:00:00", "03:10:00", "Awake");
        s += "<Workout workoutActivityType=\"HKWorkoutActivityTypeRunning\" duration=\"15\" durationUnit=\"min\" sourceName=\"Watch\" startDate=\"2026-05-01 10:00:00 +0200\" endDate=\"2026-05-01 10:16:00 +0200\">
            <WorkoutStatistics type=\"HKQuantityTypeIdentifierDistanceWalkingRunning\" sum=\"2.7\" unit=\"km\"/>
            <WorkoutRoute><FileReference path=\"/workout-routes/route_1.gpx\"/></WorkoutRoute></Workout>\n";
        s + "</HealthData>"
    }

    #[test]
    fn reads_notices_and_heart_traces() {
        let mut s = String::from("<HealthData locale=\"en\">");
        for (name, at) in
            [("IrregularHeartRhythm", "02:14:00"), ("HighHeartRate", "15:00:00"), ("LowHeartRate", "04:00:00")]
        {
            s += &record(&format!("CategoryTypeIdentifier{name}Event"), "", at, at, "HKCategoryValueNotApplicable");
        }
        s += "</HealthData>";
        let trace = file(ENGLISH, 15_360);
        let data = zip(&[
            ("apple_health_export/export.xml", s.as_bytes()),
            ("apple_health_export/electrocardiograms/ecg_2026-05-01.csv", trace.as_bytes()),
            ("apple_health_export/electrocardiograms/ecg_2026-05-02.csv", b"Name,Tom\n"),
        ]);
        let found = read_all("export.zip", &data, UTC).unwrap();
        let what: Vec<Rhythm> = found.notices.iter().map(|n| n.what).collect();
        assert_eq!(what, [Rhythm::Irregular, Rhythm::High, Rhythm::Low]);
        assert_eq!((found.notices[0].offset_min, found.notices[0].origin.as_str()), (Some(120), "Tom's Watch"));
        assert_eq!((found.traces.len(), found.traces[0].class.as_str()), (1, "Sinus Rhythm"));
        assert_eq!(found.problems, ["ecg_2026-05-02.csv: this heart trace could not be read"]);
        // One of them alone.
        assert_eq!(read_all("ecg_2026-05-01.csv", trace.as_bytes(), UTC).unwrap().traces, found.traces);
    }

    #[test]
    fn reads_meals_and_the_cycle() {
        let q = |n: &str, unit, at, v| record(&format!("QuantityTypeIdentifierDietary{n}"), unit, at, at, v);
        let c = |n: &str, at, v: &str| {
            record(&format!("CategoryTypeIdentifier{n}"), "", at, at, &format!("HKCategoryValue{v}"))
        };
        let named = |line: String, name: &str| {
            line.replace("/>", &format!("><MetadataEntry key=\"HKFoodType\" value=\"{name}\"/></Record>"))
        };
        let mut s = String::from("<HealthData locale=\"en\">");
        s += &named(q("EnergyConsumed", "kcal", "12:30:00", "300"), "Bread");
        s += &named(q("EnergyConsumed", "kJ", "12:30:00", "418.4"), "Cheese");
        s += &named(q("Protein", "g", "12:30:00", "9"), "Bread");
        s += &q("Sodium", "mg", "12:30:00", "800");
        s += &q("EnergyConsumed", "kcal", "19:00:00", "650");
        s += &q("VitaminC", "mg", "08:00:00", "80");
        s += &q("Water", "mL", "08:00:00", "250");
        s += &format!("<Correlation>{}</Correlation>", q("EnergyConsumed", "kcal", "19:00:00", "650"));
        s += &c("MenstrualFlow", "09:00:00", "MenstrualFlowMedium");
        s += &c("MenstrualFlow", "09:01:00", "VaginalBleedingUnspecified");
        s += &c("IntermenstrualBleeding", "09:02:00", "NotApplicable");
        s += &c("CervicalMucusQuality", "09:03:00", "CervicalMucusQualityEggWhite");
        s += &c("OvulationTestResult", "09:04:00", "OvulationTestResultLuteinizingHormoneSurge");
        s += &c("OvulationTestResult", "09:05:00", "OvulationTestResultIndeterminate");
        s += &c("MindfulSession", "09:06:00", "NotApplicable");
        s += "</HealthData>";
        let f = read_all("export.xml", s.as_bytes(), UTC).unwrap();
        assert_eq!(f.meals.len(), 2, "{:?}", f.meals);
        let lunch = &f.meals[0];
        assert_eq!((lunch.name.as_str(), lunch.offset_min, lunch.protein), ("Bread, Cheese", Some(120), Some(9.0)));
        assert!((lunch.kcal.unwrap() - 400.0).abs() < 0.01 && (lunch.salt.unwrap() - 2.0).abs() < 1e-9);
        assert_eq!((f.meals[1].kcal, f.meals[1].name.as_str(), f.meals[1].fat), (Some(650.0), "", None));
        assert!(f.readings.iter().all(|r| r.kind != Kind::Food));
        let signs: Vec<What> = f.signs.iter().map(|s| s.what).collect();
        assert_eq!(
            signs,
            [
                What::Bleeding(Bleeding::Medium),
                What::Bleeding(Bleeding::Some),
                What::Bleeding(Bleeding::Spotting),
                What::Mucus(Mucus::EggWhite),
                What::Ovulation(true),
            ]
        );
    }

    #[test]
    fn reads_values_nights_and_workouts() {
        let mut way = raw::tests::sample();
        way.points.iter_mut().for_each(|p| (p.heart, p.power) = (None, None));
        let data = zip(&[
            ("apple_health_export/export.xml", xml().as_bytes()),
            ("apple_health_export/workout-routes/route_1.gpx", gpx::write(&way).unwrap().as_bytes()),
        ]);
        let f = read_all("export.zip", &data, UTC).unwrap();
        let get = |k| f.readings.iter().filter(|r| r.kind == k).map(|r| r.value).collect::<Vec<_>>();
        assert_eq!((get(Kind::Steps), get(Kind::Oxygen)), (vec![512.0], vec![97.0]));
        assert_eq!(get(Kind::HeartRate), [125.0, 150.0], "one for each minute");
        assert!((get(Kind::Weight)[0] - 74.98).abs() < 0.01);
        let p = f.readings.iter().find(|r| r.kind == Kind::BloodPressure).unwrap();
        assert_eq!((p.value, p.second), (121.0, Some(79.0)));
        assert_eq!((f.sleeps.len(), f.sleeps[0].asleep_min(), f.sleeps[0].origin.as_str()), (1, 150.0, "Tom's Watch"));
        let r = &f.recordings[0];
        assert_eq!((r.activity.sport, r.activity.offset_min, r.activity.summary.meters), (Sport::Run, 120, 2700.0));
        assert_eq!(r.points.iter().filter(|p| p.heart.is_some()).count(), 3);
        assert!(r.points.len() >= 901 && r.points.iter().filter(|p| p.pos.is_some()).count() == 901);
        assert!(f.problems.is_empty(), "{:?}", f.problems);
    }

    #[test]
    fn the_file_alone_and_a_cut_one() {
        let text = xml();
        let f = read_all("export.xml", text.as_bytes(), UTC).unwrap();
        assert_eq!((f.recordings.len(), f.recordings[0].points.len()), (1, 3));
        let f = read_all("export.xml", &text.as_bytes()[..text.len() - 300], UTC).unwrap();
        assert_eq!((f.recordings.len(), f.problems.len()), (0, 1));
    }
}
