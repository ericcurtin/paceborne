// SPDX-License-Identifier: Apache-2.0
//! Reads HealthKit, the store where the phone, a watch and other apps keep health data.

use block2::RcBlock;
use objc2::{rc::Retained, runtime::Bool, AnyThread};
use objc2_foundation::{NSArray, NSDate, NSError, NSSet, NSString, NSTimeZone};
use objc2_health_kit::{
    HKAnchoredObjectQuery, HKCategorySample, HKDeletedObject, HKHealthStore, HKObjectType, HKQuantitySample, HKQuery,
    HKQueryAnchor, HKQueryOptions, HKSample, HKSampleType, HKUnit, HKWorkout,
};
use paceborne_health::{
    apple::{self, Sample},
    connect::Batch,
};
use std::{
    ptr::NonNull,
    sync::mpsc::{channel, Sender},
    time::Duration,
};

pub const OWN: &str = "io.github.ericcurtin.paceborne";
const WAIT: Duration = Duration::from_secs(60);

pub fn is_there() -> bool {
    // SAFETY: a question to the class.
    unsafe { HKHealthStore::isHealthDataAvailable() }
}

fn sample_type(id: &str) -> Option<Retained<HKSampleType>> {
    let id = NSString::from_str(id);
    // SAFETY: an unknown name gives nothing.
    unsafe {
        if id.to_string().starts_with("HKCategoryType") {
            HKObjectType::categoryTypeForIdentifier(&id).map(Retained::into_super)
        } else {
            HKObjectType::quantityTypeForIdentifier(&id).map(Retained::into_super)
        }
    }
}

fn workouts() -> Retained<HKSampleType> {
    // SAFETY: a constant of the system.
    Retained::into_super(unsafe { HKObjectType::workoutType() })
}

/// Shows the page of the system where somebody chooses what may be read. Only reading is asked for.
/// The system does not tell what was chosen; `done` hears whether the page could be shown.
pub fn ask(done: impl Fn(Result<(), String>) + 'static) {
    let names = apple::QUANTITIES.iter().map(|q| q.id).chain(apple::NOTED).chain([
        apple::SLEEP,
        apple::SYSTOLIC,
        apple::DIASTOLIC,
    ]);
    let types: Vec<Retained<HKObjectType>> =
        names.filter_map(sample_type).chain([workouts()]).map(Retained::into_super).collect();
    let types = NSSet::from_retained_slice(&types);
    // SAFETY: the block owns everything that it uses; the reason is in Info.plist.
    unsafe {
        let store = HKHealthStore::new();
        let hold = store.clone();
        let answer = RcBlock::new(move |good: Bool, error: *mut NSError| {
            let _ = &hold;
            done(if good.as_bool() { Ok(()) } else { Err(why(error)) });
        });
        store.requestAuthorizationToShareTypes_readTypes_completion(None, Some(&types), &answer);
    }
}

fn why(error: *mut NSError) -> String {
    // SAFETY: the system passes an object or nothing.
    unsafe { error.as_ref() }.map_or_else(|| "no reason given".into(), |e| e.localizedDescription().to_string())
}

/// What came with one sample besides the number.
fn common(sample: &HKSample, value: f64) -> Sample {
    // SAFETY: plain values of an object that lives through the call.
    unsafe {
        let start = sample.startDate();
        let device = sample.device();
        let text = |t: Option<Retained<NSString>>| t.map(|t| t.to_string()).unwrap_or_default();
        let name = device.map(|d| [text(d.manufacturer()), text(d.model())].join(" ").trim().to_string());
        Sample {
            id: sample.UUID().UUIDString().to_string(),
            app: sample.sourceRevision().source().bundleIdentifier().to_string(),
            device: name.unwrap_or_default(),
            offset_min: (NSTimeZone::localTimeZone().secondsFromGMTForDate(&start) / 60) as i32,
            start_ms: crate::ms(&start),
            end_ms: crate::ms(&sample.endDate()),
            value,
        }
    }
}

type Answer<T> = Result<(Vec<T>, Vec<String>), String>;

/// All samples of one kind since a moment, and the names of those that are gone. Waits for them.
fn samples<T: Send + 'static>(
    store: &HKHealthStore,
    of: &HKSampleType,
    since_ms: i64,
    read: impl Fn(&HKSample) -> Option<T> + 'static,
) -> Answer<T> {
    let (sender, answer) = channel::<Answer<T>>();
    let handler = RcBlock::new(
        move |_: NonNull<HKAnchoredObjectQuery>,
              found: *mut NSArray<HKSample>,
              gone: *mut NSArray<HKDeletedObject>,
              _: *mut HKQueryAnchor,
              error: *mut NSError| {
            let sender: &Sender<_> = &sender;
            // SAFETY: the system passes objects or nothing.
            let (found, gone) = unsafe { (found.as_ref(), gone.as_ref()) };
            let _ = sender.send(match found {
                None => Err(why(error)),
                Some(found) => Ok((
                    found.iter().filter_map(|s| read(&s)).collect(),
                    // SAFETY: a plain value.
                    gone.map(|g| g.iter().map(|d| unsafe { d.UUID() }.UUIDString().to_string()).collect())
                        .unwrap_or_default(),
                )),
            });
        },
    );
    // SAFETY: the block owns everything that it uses, and the query keeps a copy of it.
    unsafe {
        let from = NSDate::dateWithTimeIntervalSince1970(since_ms as f64 / 1000.0);
        let when =
            HKQuery::predicateForSamplesWithStartDate_endDate_options(Some(&from), None, HKQueryOptions::empty());
        let query = HKAnchoredObjectQuery::initWithType_predicate_anchor_limit_resultsHandler(
            HKAnchoredObjectQuery::alloc(),
            of,
            Some(&when),
            None,
            0,
            &handler,
        );
        store.executeQuery(&query);
        let got = answer.recv_timeout(WAIT);
        store.stopQuery(&query);
        got.unwrap_or_else(|_| Err("no answer".into()))
    }
}

/// What one read brought.
#[derive(Debug, Default)]
pub struct Read {
    pub count: usize,
    pub failed: Vec<(String, String)>,
}

/// Reads everything since a moment and gives it kind by kind. Has to run on a thread of its own.
pub fn read(since_ms: i64, mut give: impl FnMut(Batch) -> bool) -> Read {
    // SAFETY: the store may be used from every thread.
    let store = unsafe { HKHealthStore::new() };
    let mut out = Read::default();
    let mut keep = |name: &str, count: usize, batch: Batch| {
        if give(apple::foreign(batch, OWN)) {
            out.count += count;
        } else {
            out.failed.push((name.into(), "could not be stored".into()));
        }
    };
    let mut failed = Vec::new();
    let numbers = |id: &str, unit: &'static str| {
        let of = sample_type(id).ok_or("this phone does not know it")?;
        samples(&store, &of, since_ms, move |s| {
            let s = s.downcast_ref::<HKQuantitySample>()?;
            // SAFETY: the unit fits the kind, as the table says.
            let value = unsafe { s.quantity().doubleValueForUnit(&HKUnit::unitFromString(&NSString::from_str(unit))) };
            Some(common(s, value))
        })
    };
    for q in &apple::QUANTITIES {
        match numbers(q.id, q.unit) {
            Ok((all, deleted)) => {
                keep(q.id, all.len(), Batch { readings: apple::readings(q, &all), deleted, ..Batch::default() });
            }
            Err(why) => failed.push((q.id.into(), why)),
        }
    }
    match (numbers(apple::SYSTOLIC, apple::PRESSURE_UNIT), numbers(apple::DIASTOLIC, apple::PRESSURE_UNIT)) {
        (Ok((high, deleted)), Ok((low, _))) => {
            keep(
                apple::SYSTOLIC,
                high.len(),
                Batch { readings: apple::pressure(&high, &low), deleted, ..Batch::default() },
            );
        }
        (Err(why), _) | (_, Err(why)) => failed.push((apple::SYSTOLIC.into(), why)),
    }
    let words = |id: &str| {
        let of = sample_type(id).ok_or("this phone does not know it")?;
        samples(&store, &of, since_ms, |s| {
            // SAFETY: a plain value.
            let word = unsafe { s.downcast_ref::<HKCategorySample>()?.value() };
            Some(common(s, word as f64))
        })
    };
    for id in apple::NOTED {
        match words(id) {
            Ok((all, deleted)) => {
                // Nothing of its own comes back: Paceborne writes none of these.
                keep(id, all.len(), Batch { deleted, ..apple::noted(id, &all) });
            }
            Err(why) => failed.push((id.into(), why)),
        }
    }
    match words(apple::SLEEP) {
        Ok((all, _)) => keep(apple::SLEEP, all.len(), Batch { sleeps: apple::sleeps(&all), ..Batch::default() }),
        Err(why) => failed.push((apple::SLEEP.into(), why)),
    }
    let found = samples(&store, &workouts(), since_ms, |s| {
        let w = s.downcast_ref::<HKWorkout>()?;
        // SAFETY: plain values; the length is in a unit of length.
        let (kind, meters) = unsafe {
            #[allow(deprecated)]
            let meters = w.totalDistance().map(|d| d.doubleValueForUnit(&HKUnit::meterUnit()));
            (w.workoutActivityType().0, meters)
        };
        Some((common(s, kind as f64), meters))
    });
    match found {
        Ok((all, deleted)) => {
            let activities = all.iter().map(|(s, meters)| (apple::activity(s, *meters), Vec::new())).collect();
            keep("workouts", all.len(), Batch { activities, deleted, ..Batch::default() });
        }
        Err(why) => failed.push(("workouts".into(), why)),
    }
    out.failed.extend(failed);
    out
}
