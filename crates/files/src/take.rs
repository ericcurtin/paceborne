// SPDX-License-Identifier: Apache-2.0
//! Import. A file that is brought in twice changes nothing the second time, and an outing that is
//! there already gets only what it lacked.

use crate::{photo, Result};
use paceborne_core::{edit::made_from, track::Activity, Sport};
use paceborne_diary::{other, rhythm, Entry, Item as Noted};
use paceborne_formats::{
    exif,
    export::{self, Item, Picture, Zone},
    noted,
    reading::{Kind as From, StageKind as FromStage},
    twin, Course, Reading as FromReading, Recording, Sleep as FromSleep,
};
use paceborne_health::{connect::Batch, Kind, Reading, Sleep, Stage, StageKind};
use paceborne_store::{new_id, Part, Photo, Store, StoreError};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{Read, Seek},
};

/// `source` of what came from a file.
pub const SOURCE: &str = "file";
const AT_ONCE: usize = 4000;
/// Each has thousands of values.
const TRACES_AT_ONCE: usize = 50;
/// More of these help nobody.
const MOST_PROBLEMS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Files done and files in all, for archives.
    pub done: usize,
    pub of: usize,
    pub activities: usize,
    /// Were there already.
    pub known: usize,
    /// Were there already and gained something, such as a route or the heart rate.
    pub fuller: usize,
    pub readings: usize,
    pub nights: usize,
    /// How many of the values and nights were there already.
    pub again: usize,
    pub photos: usize,
    pub meals: usize,
    /// Calm exercises.
    pub calm: usize,
    /// Days with signs of the cycle.
    pub cycle: usize,
    /// Notices of the watch about the rhythm of the heart.
    pub notices: usize,
    pub traces: usize,
    pub courses: Vec<Course>,
    pub first_ms: Option<i64>,
    pub last_ms: Option<i64>,
    pub problems: Vec<String>,
    /// Values that Paceborne does not keep, with their number.
    pub left_out: BTreeMap<&'static str, usize>,
}

impl Report {
    pub fn is_empty(&self) -> bool {
        let diary = self.meals + self.calm + self.cycle + self.notices + self.traces;
        self.activities + self.known + self.fuller + self.readings + self.nights + diary + self.courses.len() == 0
    }

    /// Puts the report of the next file to this one.
    pub fn add(&mut self, r: Report) {
        self.activities += r.activities;
        self.known += r.known;
        self.fuller += r.fuller;
        self.readings += r.readings;
        self.nights += r.nights;
        self.again += r.again;
        self.photos += r.photos;
        self.meals += r.meals;
        self.calm += r.calm;
        self.cycle += r.cycle;
        self.notices += r.notices;
        self.traces += r.traces;
        self.courses.extend(r.courses);
        if let (Some(from), Some(to)) = (r.first_ms, r.last_ms) {
            self.span(from, to);
        }
        self.problems.extend(r.problems);
        for (what, n) in r.left_out {
            *self.left_out.entry(what).or_default() += n;
        }
    }

    fn span(&mut self, from: i64, to: i64) {
        self.first_ms = Some(self.first_ms.map_or(from, |f| f.min(from)));
        self.last_ms = Some(self.last_ms.map_or(to, |l| l.max(to)));
    }
}

/// The kind here, and the factor from the unit of the file. The error says why it is left out.
fn kind(from: From) -> std::result::Result<(Kind, f64), &'static str> {
    Ok(match from {
        From::Steps => (Kind::Steps, 1.0),
        From::Distance => (Kind::Distance, 1.0),
        From::Floors => (Kind::Floors, 1.0),
        From::ActiveEnergy => (Kind::ActiveEnergy, 1.0),
        From::TotalEnergy => (Kind::Energy, 1.0),
        From::HeartRate => (Kind::Heart, 1.0),
        From::RestingHeart => (Kind::RestingHeart, 1.0),
        From::HeartVariability => (Kind::Hrv, 1.0),
        From::Oxygen => (Kind::Oxygen, 1.0),
        From::Breathing => (Kind::Breathing, 1.0),
        From::SkinTemperatureChange => (Kind::SkinTemperature, 1.0),
        From::BodyTemperature => (Kind::BodyTemperature, 1.0),
        From::Weight => (Kind::Weight, 1.0),
        From::BodyFat => (Kind::BodyFat, 1.0),
        From::Water => (Kind::Water, 0.001),
        From::Food => (Kind::Food, 1.0),
        From::Glucose => (Kind::Glucose, 1.0),
        From::BloodPressure => (Kind::BloodPressure, 1.0),
        From::Vo2Max => (Kind::Vo2Max, 1.0),
        From::HeartVariabilitySdnn => {
            return Err("heart-rate variability as SDNN, which cannot be compared with the RMSSD used here")
        }
        From::LeanMass => return Err("lean mass"),
        From::Height => return Err("height, which is in your settings"),
        From::Stress => return Err("stress numbers of the maker, whose method is not public"),
        From::Mindful => return Err("calm exercises shorter than half a minute"),
        From::ActiveMinutes => return Err("active minutes of the maker; Paceborne counts its own"),
    })
}

fn reading(r: &FromReading) -> std::result::Result<Option<Reading>, &'static str> {
    let (kind, factor) = kind(r.kind)?;
    let value = r.value * factor;
    Ok(kind.is_possible(value).then(|| Reading {
        kind,
        start_ms: r.start_ms,
        end_ms: r.end_ms,
        value,
        value2: r.second,
        source: SOURCE.into(),
        origin: if r.origin.is_empty() { r.source.clone() } else { r.origin.clone() },
        device: String::new(),
        // The same value from the same file has the same name each time.
        record: format!("file-{}-{:x}", kind.key(), r.start_ms),
    }))
}

fn night(s: &FromSleep, zone: &Zone) -> Sleep {
    let origin = if s.origin.is_empty() { s.source.clone() } else { s.origin.clone() };
    Sleep {
        record: format!("file-{origin}-{:x}", s.start_ms),
        start_ms: s.start_ms,
        end_ms: s.end_ms,
        offset_min: s.offset_min.unwrap_or_else(|| zone(s.start_ms)),
        stages: s
            .stages
            .iter()
            .map(|t| Stage {
                from_ms: t.start_ms,
                to_ms: t.end_ms,
                kind: match t.kind {
                    FromStage::Awake | FromStage::Restless => StageKind::Awake,
                    FromStage::Asleep => StageKind::Asleep,
                    FromStage::Light => StageKind::Light,
                    FromStage::Deep => StageKind::Deep,
                    FromStage::Rem => StageKind::Rem,
                },
            })
            .collect(),
        source: SOURCE.into(),
        origin,
        device: String::new(),
    }
}

fn meal(m: &noted::Meal, zone: &Zone) -> Entry {
    let offset_min = m.offset_min.unwrap_or_else(|| zone(m.start_ms));
    other::meal(format!("file-meal-{}-{:x}", m.origin, m.start_ms), m, offset_min)
}

fn calm(r: &FromReading, zone: &Zone) -> Entry {
    let id = format!("file-calm-{}-{:x}", r.origin, r.start_ms);
    other::calm(id, r.start_ms, zone(r.start_ms), r.value, &r.origin)
}

struct Taking<'a> {
    store: &'a mut Store,
    zone: &'a Zone<'a>,
    /// All activities in the order of their start, to find the same outing quickly.
    known: BTreeMap<(i64, String), Activity>,
    batch: Batch,
    entries: Vec<Entry>,
    signs: Vec<(noted::Sign, i32)>,
    notices: Vec<rhythm::Notice>,
    traces: Vec<rhythm::Trace>,
    report: Report,
    failed: Option<StoreError>,
    /// What was here before an own archive came in: second, value and origin.
    here: HashMap<Kind, HashSet<(i64, i64, String)>>,
    /// The outing that came last, and whether it takes photos.
    last: Option<(Activity, bool)>,
    /// Outings that have got photos from this file.
    pictured: HashSet<String>,
}

impl Taking<'_> {
    fn item(&mut self, item: Item) -> std::result::Result<(), StoreError> {
        match item {
            Item::Recording(r) => self.recording(*r)?,
            Item::Picture(p) => self.picture(*p)?,
            Item::LeftOut(what) => *self.report.left_out.entry(what).or_default() += 1,
            Item::Course(c) => self.report.courses.push(*c),
            Item::Meal(m) => {
                self.report.span(m.start_ms, m.start_ms);
                // An older import kept only the energy.
                self.batch.deleted.push(format!("file-{}-{:x}", Kind::Food.key(), m.start_ms));
                self.entries.push(meal(&m, self.zone));
            }
            Item::Sign(s) => {
                self.report.span(s.start_ms, s.start_ms);
                let offset_min = s.offset_min.unwrap_or_else(|| (self.zone)(s.start_ms));
                self.signs.push((s, offset_min));
            }
            Item::Notice(n) => {
                self.report.span(n.start_ms, n.start_ms);
                let offset_min = n.offset_min.unwrap_or_else(|| (self.zone)(n.start_ms));
                self.notices.push(rhythm::Notice::of_file(&n, offset_min));
            }
            Item::Trace(t) => {
                self.report.span(t.start_ms, t.start_ms);
                let offset_min = t.offset_min.unwrap_or_else(|| (self.zone)(t.start_ms));
                self.traces.push(rhythm::Trace::of_file(t, offset_min));
            }
            Item::Reading(r) if r.kind == From::Mindful && r.value >= 0.5 => {
                self.report.span(r.start_ms, r.end_ms);
                self.entries.push(calm(&r, self.zone));
            }
            Item::Reading(r) => match reading(&r) {
                // The archive of this device holds values that are still here.
                Ok(Some(new)) if r.source == export::OWN && self.has(&new)? => {}
                Ok(Some(r)) => {
                    self.report.span(r.start_ms, r.end_ms);
                    self.report.readings += 1;
                    self.batch.readings.push(r);
                }
                Ok(None) => *self.report.left_out.entry("values that cannot be true").or_default() += 1,
                Err(why) => *self.report.left_out.entry(why).or_default() += 1,
            },
            Item::Sleep(s) if s.source == export::OWN && self.has_night(&s)? => {}
            Item::Sleep(s) => {
                self.report.span(s.start_ms, s.end_ms);
                self.report.nights += 1;
                self.batch.sleeps.push(night(&s, self.zone));
            }
            Item::Problem(p) if self.report.problems.len() < MOST_PROBLEMS => self.report.problems.push(p),
            Item::Problem(_) => {}
            Item::Progress(done, of) => (self.report.done, self.report.of) = (done, of),
        }
        let many = self.batch.readings.len() + self.batch.sleeps.len() + self.entries.len() + self.notices.len();
        if many >= AT_ONCE || self.traces.len() >= TRACES_AT_ONCE {
            self.write()?;
        }
        Ok(())
    }

    /// Whether the store has this value from before. The archive has whole seconds and two places after
    /// the point.
    fn has(&mut self, new: &Reading) -> std::result::Result<bool, StoreError> {
        let mark = |r: &Reading| (r.start_ms.div_euclid(1000), (r.value * 100.0).round() as i64, r.origin.clone());
        if !self.here.contains_key(&new.kind) {
            let all = self.store.readings_of(new.kind, i64::MIN / 4, i64::MAX / 4)?;
            self.here.insert(new.kind, all.iter().map(mark).collect());
        }
        Ok(self.here[&new.kind].contains(&mark(new)))
    }

    fn has_night(&self, new: &FromSleep) -> std::result::Result<bool, StoreError> {
        let second = |ms: i64| ms.div_euclid(1000);
        let near = |s: &Sleep| second(s.start_ms) == second(new.start_ms) && s.origin == new.origin;
        // The end of the archive lost its part of a second, so the night here ends a little later.
        Ok(self.store.sleeps(new.start_ms, new.end_ms + 1000)?.iter().any(near))
    }

    fn write(&mut self) -> std::result::Result<(), StoreError> {
        let batch = std::mem::take(&mut self.batch);
        self.store.save_batch(&batch)?;
        let (meals, calm): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.entries).into_iter().partition(|e| matches!(e.item, Noted::Meal(_)));
        self.report.meals += self.store.add_new_entries(&meals)?;
        self.report.calm += self.store.add_new_entries(&calm)?;
        self.report.notices += self.store.keep_new(&std::mem::take(&mut self.notices))?;
        self.report.traces += self.store.keep_new(&std::mem::take(&mut self.traces))?;
        Ok(())
    }

    /// A day that the person has noted already gets only what it lacks.
    fn write_cycle(&mut self) -> std::result::Result<(), StoreError> {
        let days = other::days("file", std::mem::take(&mut self.signs));
        self.report.cycle += self.store.add_cycle(&days)?;
        Ok(())
    }

    /// The outing that is the same as this one. Nothing on foot or on wheels lasts longer than four days.
    fn same(&self, a: &Activity) -> Option<Activity> {
        const LONG: i64 = 4 * 86_400_000;
        let near = (a.start_ms - LONG, String::new())..=(a.end_ms() + 120_000, String::from("\u{10ffff}"));
        self.known.range(near).map(|(_, b)| b).find(|b| twin::is_same(b, a)).cloned()
    }

    /// A photo of the outing that came before it. One that had photos already gets none, so that no
    /// photo is there twice.
    fn picture(&mut self, p: Picture) -> std::result::Result<(), StoreError> {
        let Some((activity, takes)) = self.last.as_mut() else { return Ok(()) };
        if !*takes {
            return Ok(());
        }
        if !self.pictured.contains(&activity.id) {
            *takes = self.store.photos(&activity.id)?.is_empty();
            if !*takes {
                return Ok(());
            }
            self.pictured.insert(activity.id.clone());
        }
        let Some(drawn) = photo::draw(&p.data) else {
            *self.report.left_out.entry("photos that could not be read").or_default() += 1;
            return Ok(());
        };
        let said = exif::read(&p.data[..p.data.len().min(photo::HEAD)]);
        let new = Photo {
            id: new_id(activity.start_ms.wrapping_add(self.report.photos as i64)),
            activity: activity.id.clone(),
            taken_ms: p.taken_ms.or_else(|| said.at_ms(activity.offset_min)),
            pos: p.pos.or(said.pos),
            text: p.text,
            small: drawn.small,
        };
        self.store.add_photo(&new, &drawn.large)?;
        self.report.photos += 1;
        Ok(())
    }

    fn recording(&mut self, mut new: Recording) -> std::result::Result<(), StoreError> {
        self.report.span(new.activity.start_ms, new.activity.end_ms());
        let Some(old) = self.same(&new.activity) else {
            new.activity.id = new_id(new.activity.start_ms.wrapping_add(self.report.activities as i64));
            if new.activity.source.is_empty() {
                new.activity.source = SOURCE.into();
            }
            self.store.save(&new.activity, Some(&new.points))?;
            self.report.activities += 1;
            self.last = Some((new.activity.clone(), true));
            self.known.insert((new.activity.start_ms, new.activity.id.clone()), new.activity);
            return Ok(());
        };
        self.last = Some((old.clone(), true));
        // What the person has cut or joined stays the way they made it.
        let mut full = (!made_from(&old).is_empty()).then_some(old.clone());
        if full.is_none() {
            let points = self.store.points(&old.id)?;
            let had = (richness(&points), old.summary.clone());
            let mut both = twin::merge(Recording { activity: old.clone(), points }, new);
            let more = richness(&both.points) > had.0 || lacks(&had.1) > lacks(&both.activity.summary);
            // The name and the words of the person come first.
            both.activity = Activity {
                id: old.id.clone(),
                name: first(&old.name, &both.activity.name),
                note: first(&old.note, &both.activity.note),
                source: old.source.clone(),
                origin: old.origin.clone(),
                gear: old.gear.clone().or(both.activity.gear),
                felt: old.felt.or(both.activity.felt),
                commute: old.commute || both.activity.commute,
                race: old.race || both.activity.race,
                hidden: old.hidden,
                // A file often knows only "running" where the person or another file said "trail run".
                sport: if old.sport == Sport::Other { both.activity.sport } else { old.sport },
                ..both.activity
            };
            if more {
                self.store.save(&both.activity, Some(&both.points))?;
                self.known.remove(&(old.start_ms, old.id.clone()));
                self.known.insert((both.activity.start_ms, old.id.clone()), both.activity);
                self.report.fuller += 1;
                return Ok(());
            }
            full = Some(old);
        }
        self.report.known += usize::from(full.is_some());
        Ok(())
    }
}

fn first(a: &str, b: &str) -> String {
    if a.is_empty() { b } else { a }.into()
}

/// How many kinds of values the points have.
fn richness(points: &[paceborne_core::track::Point]) -> u32 {
    let has = |f: fn(&paceborne_core::track::Point) -> bool| u32::from(points.iter().any(f));
    has(|p| p.pos.is_some())
        + has(|p| p.heart.is_some())
        + has(|p| p.cadence.is_some())
        + has(|p| p.power.is_some())
        + has(|p| p.alt.is_some())
        + u32::from(!points.is_empty())
}

fn lacks(s: &paceborne_core::track::Summary) -> u32 {
    u32::from(s.avg_heart.is_none())
        + u32::from(s.avg_power.is_none())
        + u32::from(s.avg_cadence.is_none())
        + u32::from(s.ascent.is_none())
        + u32::from(s.meters <= 0.0)
}

/// Brings one file in, or a whole archive. `tell` hears about the progress and ends the work with
/// `false`; what is in by then stays.
pub fn take(
    store: &mut Store,
    name: &str,
    from: impl Read + Seek,
    zone: &Zone,
    tell: &mut dyn FnMut(&Report) -> bool,
) -> Result<Report> {
    let known = store.activities()?.into_iter().map(|a| ((a.start_ms, a.id.clone()), a)).collect();
    let before = store.count(Part::Measured)?;
    let mut taking = Taking {
        store,
        zone,
        known,
        batch: Batch::default(),
        entries: Vec::new(),
        signs: Vec::new(),
        notices: Vec::new(),
        traces: Vec::new(),
        report: Report::default(),
        failed: None,
        here: HashMap::new(),
        last: None,
        pictured: HashSet::new(),
    };
    let mut on = true;
    let mut count = 0u32;
    let read = export::read(name, from, zone, &mut |item| {
        if !on || taking.failed.is_some() {
            return;
        }
        count += 1;
        let progress = matches!(item, Item::Progress(..));
        if let Err(e) = taking.item(item) {
            taking.failed = Some(e);
        } else if progress || count % 500 == 0 {
            on = tell(&taking.report);
        }
    });
    taking.write()?;
    taking.write_cycle()?;
    if let Some(e) = taking.failed {
        return Err(e.into());
    }
    if on {
        read?;
        let added = taking.store.count(Part::Measured)?.saturating_sub(before) as usize;
        taking.report.again = (taking.report.readings + taking.report.nights).saturating_sub(added);
        Ok(taking.report)
    } else {
        Err(crate::Error::Stopped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use paceborne_core::{geo::Pos, track::Point};
    use paceborne_diary::{
        cycle::{Flow, Signs},
        food::Meal,
    };
    use paceborne_formats::{gpx, tcx, zip::ZipWriter};
    use std::io::Cursor;

    fn bring(store: &mut Store, name: &str, data: &[u8]) -> Result<Report> {
        take(store, name, Cursor::new(data.to_vec()), &|_| 60, &mut |_| true)
    }

    #[test]
    fn heart_traces_and_notices_come_in_once_and_stay_deleted() {
        let at = "2026-05-01 02:14:00 +0200";
        let xml = format!("<HealthData><Record type=\"HKCategoryTypeIdentifierIrregularHeartRhythmEvent\" sourceName=\"Watch\" startDate=\"{at}\" endDate=\"{at}\" value=\"HKCategoryValueNotApplicable\"/></HealthData>");
        let mut csv = format!(
            "Name,Tom\nRecorded Date,{at}\nClassification,Sinus Rhythm\nDevice,Watch\nSample Rate,512 hertz\n\n"
        );
        csv.extend((0..15_360).map(|i| format!("{}\n", i % 100)));
        let mut zip = ZipWriter::new();
        zip.add("export/export.xml", xml.as_bytes()).unwrap();
        zip.add("export/electrocardiograms/ecg_1.csv", csv.as_bytes()).unwrap();
        let data = zip.close().unwrap();
        let mut store = Store::in_memory().unwrap();
        let report = bring(&mut store, "export.zip", &data).unwrap();
        assert_eq!((report.notices, report.traces, report.problems.len()), (1, 1, 0));
        let list = store.kept::<rhythm::Title>().unwrap();
        assert_eq!((list[0].class.as_str(), list[0].offset_min), ("Sinus Rhythm", 120));
        let trace = store.kept_one::<rhythm::Trace>(&list[0].id).unwrap().unwrap();
        assert_eq!(trace.uv.len(), 3840);
        let notice = store.kept::<rhythm::Notice>().unwrap().remove(0);
        store.unkeep::<rhythm::Notice>(&notice.id).unwrap();
        assert!(bring(&mut store, "export.zip", &data).unwrap().is_empty());
        assert!(store.kept::<rhythm::Notice>().unwrap().is_empty());
        assert_eq!(store.count(paceborne_store::Part::Medical).unwrap(), 2);
        store.forget(paceborne_store::Part::Medical).unwrap();
        assert!(store.kept::<rhythm::Title>().unwrap().is_empty());
    }

    fn run() -> Recording {
        let points = (0..600u32)
            .map(|i| Point {
                t: i * 1000,
                pos: Some(Pos::new(-48.9, -12.3).moved(90.0, f64::from(i) * 3.0)),
                dist: f64::from(i) * 3.0,
                speed: Some(3.0),
                heart: Some(140),
                moving: true,
                ..Point::default()
            })
            .collect::<Vec<_>>();
        let activity = Activity {
            sport: Sport::Run,
            start_ms: 1_777_622_400_000,
            summary: paceborne_core::track::summarize(&points),
            ..Activity::default()
        };
        Recording { activity, points }
    }

    #[test]
    fn a_file_twice_is_there_once() {
        let mut store = Store::in_memory().unwrap();
        let file = tcx::write(&run());
        let r = bring(&mut store, "a.tcx", file.as_bytes()).unwrap();
        assert_eq!((r.activities, r.known, r.fuller), (1, 0, 0));
        let r = bring(&mut store, "a.tcx", file.as_bytes()).unwrap();
        assert_eq!((r.activities, r.known, r.fuller), (0, 1, 0));
        let r = bring(&mut store, "a.gpx", gpx::write(&run()).unwrap().as_bytes()).unwrap();
        assert_eq!((r.activities, r.known), (0, 1));
        assert_eq!(store.activities().unwrap().len(), 1);
    }

    #[test]
    fn values_that_were_here_are_counted_apart() {
        let mut store = Store::in_memory().unwrap();
        let table = "Date,Steps\n2026-05-01,8000\n2026-05-02,9000\n";
        let r = bring(&mut store, "a.csv", table.as_bytes()).unwrap();
        assert_eq!((r.readings, r.again), (2, 0));
        let more = format!("{table}2026-05-03,7000\n");
        let r = bring(&mut store, "a.csv", more.as_bytes()).unwrap();
        assert_eq!((r.readings, r.again), (3, 2));
    }

    #[test]
    fn a_file_adds_what_was_missing_and_keeps_the_words_of_the_person() {
        let mut store = Store::in_memory().unwrap();
        let mut poor = run();
        poor.points.iter_mut().for_each(|p| (p.pos, p.heart) = (None, None));
        poor.activity.summary = paceborne_core::track::summarize(&poor.points);
        poor.activity.id = "mine".into();
        poor.activity.name = "With Sam".into();
        poor.activity.sport = Sport::TrailRun;
        store.save(&poor.activity, Some(&poor.points)).unwrap();
        let mut rich = run();
        rich.activity.name = "Morning run".into();
        let r = bring(&mut store, "a.tcx", tcx::write(&rich).as_bytes()).unwrap();
        assert_eq!((r.activities, r.known, r.fuller), (0, 0, 1));
        let all = store.activities().unwrap();
        assert_eq!((all.len(), all[0].id.as_str(), all[0].name.as_str()), (1, "mine", "With Sam"));
        assert_eq!(all[0].summary.avg_heart, Some(140.0));
        assert!(store.points("mine").unwrap().iter().any(|p| p.pos.is_some()));
    }

    #[test]
    fn meals_calm_minutes_and_the_cycle_go_to_the_diary_once() {
        let line = |kind: &str, from: &str, to: &str, rest: &str| {
            format!("<Record type=\"HK{kind}\" sourceName=\"Tea\" startDate=\"2026-05-01 {from}:00 +0100\" endDate=\"2026-05-01 {to}:00 +0100\" {rest}/>")
        };
        let c = |name: &str, at: &str, value: &str| {
            line(&format!("CategoryTypeIdentifier{name}"), at, at, &format!("value=\"HKCategoryValue{value}\""))
        };
        let mut s = String::from("<HealthData locale=\"en\">");
        for (what, unit, v) in [("EnergyConsumed", "kcal", 420), ("Protein", "g", 20)] {
            let rest = format!("unit=\"{unit}\" value=\"{v}\"");
            s += &line(&format!("QuantityTypeIdentifierDietary{what}"), "12:30", "12:30", &rest);
        }
        s += &line("CategoryTypeIdentifierMindfulSession", "21:00", "21:10", "value=\"0\"");
        s += &c("MenstrualFlow", "09:00", "MenstrualFlowMedium");
        s += &c("OvulationTestResult", "09:00", "OvulationTestResultNegative");
        s += "</HealthData>";
        let day: NaiveDate = "2026-05-01".parse().unwrap();
        let mut store = Store::in_memory().unwrap();
        let mine = Signs { symptoms: vec!["Cramps".into()], ..Signs::default() };
        store
            .save_entry(&Entry {
                id: "mine".into(),
                at_ms: 1_777_622_400_000,
                offset_min: 60,
                note: String::new(),
                item: Noted::Cycle(mine),
            })
            .unwrap();
        let r = bring(&mut store, "export.xml", s.as_bytes()).unwrap();
        assert_eq!((r.meals, r.calm, r.cycle, r.readings), (1, 1, 1, 0), "{r:?}");
        let all = store.entries(&[], day, day).unwrap();
        assert_eq!(all.len(), 3);
        let eaten = all.iter().find_map(|e| if let Noted::Meal(m) = &e.item { Some(m) } else { None }).unwrap();
        assert_eq!((eaten.app(), eaten.name.as_str(), eaten.meal), (Some("Tea"), "Lunch", Meal::Lunch));
        assert_eq!((eaten.nutrients().kcal, eaten.nutrients().protein), (Some(420.0), Some(20.0)));
        assert!(all.iter().any(|e| matches!(&e.item, Noted::Calm(c) if c.minutes == 10.0)));
        assert!(all.iter().any(|e| matches!(&e.item, Noted::Cycle(s)
            if e.id == "mine" && s.flow == Flow::Medium && s.ovulation_test == Some(false) && s.symptoms.len() == 1)));
        assert_eq!(store.readings_of(Kind::Food, 0, i64::MAX / 4).unwrap().len(), 1);
        let meal = all.iter().find(|e| matches!(e.item, Noted::Meal(_))).unwrap().id.clone();
        store.delete_entry(&meal).unwrap();
        let r = bring(&mut store, "export.xml", s.as_bytes()).unwrap();
        assert_eq!((r.meals, r.calm, r.cycle), (0, 0, 0), "{r:?}");
        assert_eq!(store.entries(&[], day, day).unwrap().len(), 2);
    }

    #[test]
    fn an_archive_can_be_stopped_and_problems_are_told() {
        let mut store = Store::in_memory().unwrap();
        let mut w = ZipWriter::new();
        w.add("activities/1.tcx", tcx::write(&run()).as_bytes()).unwrap();
        w.add("activities/2.gpx", b"<gpx><trk><trkseg><trkpt").unwrap();
        let zip = w.finish();
        let r = bring(&mut store, "all.zip", &zip).unwrap();
        assert_eq!(r.activities, 1, "{r:?}");
        assert!(!r.problems.is_empty());
        let stopped = take(&mut store, "all.zip", Cursor::new(zip), &|_| 0, &mut |_| false);
        assert!(matches!(stopped, Err(crate::Error::Stopped)));
        assert!(bring(&mut store, "x.txt", b"hello").is_err());
    }

    #[test]
    fn photos_come_with_their_outing_and_only_once() {
        let picture = |w: u32, h: u32| {
            let mut out = Vec::new();
            let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
            img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg).unwrap();
            out
        };
        let table = "Activity ID,Activity Date,Activity Type,Elapsed Time,Distance,Media
1,\"May 1, 2026, 8:00:00 AM\",Run,960,2.70,media/a.jpg|media/b.jpg|media/c.mp4|media/d.jpg
";
        let mut w = ZipWriter::new();
        w.add("activities.csv", table.as_bytes()).unwrap();
        w.add("media.csv", b"Media Filename,Media Caption\nmedia/b.jpg,The pier\n").unwrap();
        w.add("media/a.jpg", &picture(2400, 1200)).unwrap();
        w.add("media/b.jpg", &picture(300, 200)).unwrap();
        w.add("media/c.mp4", b"film").unwrap();
        w.add("media/d.jpg", b"no picture").unwrap();
        let zip = w.finish();
        let mut store = Store::in_memory().unwrap();
        let r = bring(&mut store, "export.zip", &zip).unwrap();
        assert_eq!((r.activities, r.photos, r.left_out.values().sum::<usize>()), (1, 2, 2), "{r:?}");
        let id = store.activities().unwrap()[0].id.clone();
        let size = |data: &[u8]| {
            let img = image::load_from_memory(data).unwrap();
            (img.width(), img.height())
        };
        let mut photos = store.photos(&id).unwrap();
        photos.sort_by_key(|p| p.text.clone());
        assert_eq!((photos.len(), photos[1].text.as_str()), (2, "The pier"));
        assert_eq!((size(&photos[0].small), size(&photos[1].small)), ((480, 240), (300, 200)));
        assert_eq!(size(&store.photo(&photos[0].id).unwrap().unwrap()), (1920, 960));

        let r = bring(&mut store, "export.zip", &zip).unwrap();
        assert_eq!((r.known, r.photos, store.photos(&id).unwrap().len()), (1, 0, 2));

        // The own archive brings them back to another device, words and all.
        let mut out = Cursor::new(Vec::new());
        crate::give::everything(&store, &mut out, &[], &mut |_, _| true).unwrap();
        let mut other = Store::in_memory().unwrap();
        let r = bring(&mut other, "own.zip", out.get_ref()).unwrap();
        assert_eq!((r.activities, r.photos), (1, 2), "{r:?}");
        let id = other.activities().unwrap()[0].id.clone();
        assert!(other.photos(&id).unwrap().iter().any(|p| p.text == "The pier"));
        assert_eq!(bring(&mut other, "own.zip", out.get_ref()).unwrap().photos, 0);
    }

    #[test]
    fn values_get_the_units_of_the_app() {
        let r = |kind, value| {
            let r = FromReading::new(kind, 1_777_622_400_000, 1_777_622_400_000, value, "x").unwrap();
            reading(&r).map(|r| r.map(|r| (r.kind, r.value)))
        };
        assert_eq!(r(From::Water, 250.0), Ok(Some((Kind::Water, 0.25))));
        assert_eq!(r(From::Weight, 70.0), Ok(Some((Kind::Weight, 70.0))));
        assert_eq!(r(From::RestingHeart, 200.0), Ok(None));
        assert!(r(From::HeartVariabilitySdnn, 50.0).is_err());
    }
}
